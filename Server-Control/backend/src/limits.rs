//! Limits on what creators can do: how many servers they may own, and how
//! many may run at once. The owner sets a default for all creators and can
//! override it per person. The owner account itself has no limits.

use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::{self, CurrentUser, Role};
use crate::error::{AppError, AppResult};
use crate::{audit, docker, AppState};

/// `None` means unlimited.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct Limits {
    pub max_servers: Option<i64>,
    pub max_running: Option<i64>,
}

async fn setting(state: &AppState, key: &str) -> AppResult<Option<i64>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await?;
    Ok(row.and_then(|(v,)| v.trim().parse().ok()))
}

async fn set_setting(state: &AppState, key: &str, value: Option<i64>) -> AppResult<()> {
    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(value.map(|v| v.to_string()).unwrap_or_default())
        .execute(&state.db)
        .await?;
    Ok(())
}

pub async fn defaults(state: &AppState) -> AppResult<Limits> {
    Ok(Limits {
        max_servers: setting(state, "creator_max_servers").await?,
        max_running: setting(state, "creator_max_running").await?,
    })
}

/// The limits that apply to one user: their override, else the default.
/// Owners are never limited.
pub async fn for_user(state: &AppState, user_id: &str) -> AppResult<Limits> {
    let row: Option<(String, Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT role, max_servers, max_running FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
    let Some((role, own_servers, own_running)) = row else { return Ok(Limits::default()) };
    if role == Role::Owner.as_str() {
        return Ok(Limits::default());
    }
    let d = defaults(state).await?;
    Ok(Limits {
        max_servers: own_servers.or(d.max_servers),
        max_running: own_running.or(d.max_running),
    })
}

/// How many servers a user owns, and how many of those are running
/// (not counting `except`, the server about to be started).
pub async fn usage(state: &AppState, user_id: &str, except: Option<&str>) -> AppResult<(i64, i64)> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT id, container_name, state FROM servers WHERE owner_id = ?")
            .bind(user_id)
            .fetch_all(&state.db)
            .await?;
    let mut running = 0;
    for (id, container, st) in &rows {
        if Some(id.as_str()) == except {
            continue;
        }
        // A server still installing may start when it finishes, and a
        // crash-looping one ("restarting") is still using the machine.
        let busy = match st.as_str() {
            "installing" => true,
            "ready" => matches!(
                docker::status(&state.docker, container).await.as_str(),
                "running" | "restarting" | "paused"
            ),
            _ => false,
        };
        if busy {
            running += 1;
        }
    }
    Ok((rows.len() as i64, running))
}

/// Called before creating a server.
pub async fn check_can_create(state: &AppState, user_id: &str) -> AppResult<()> {
    if let Some(max) = for_user(state, user_id).await?.max_servers {
        let (owned, _) = usage(state, user_id, None).await?;
        if owned >= max {
            return Err(AppError::Conflict(format!(
                "You can have at most {max} server{}. Delete one first, or ask the owner to raise your limit.",
                if max == 1 { "" } else { "s" }
            )));
        }
    }
    Ok(())
}

/// Called before starting a server. The limit belongs to the server's
/// creator, whoever presses Start.
pub async fn check_can_start(state: &AppState, server_owner_id: &str, server_id: &str) -> AppResult<()> {
    if let Some(max) = for_user(state, server_owner_id).await?.max_running {
        let (_, running) = usage(state, server_owner_id, Some(server_id)).await?;
        if running >= max {
            return Err(AppError::Conflict(format!(
                "Only {max} of this creator's servers can run at once. Stop another one first."
            )));
        }
    }
    Ok(())
}

// --------------------------------------------------------------- handlers

/// GET/PUT /api/limits: the defaults for every creator.
#[derive(Debug, Serialize, Deserialize)]
pub struct CreatorDefaults {
    pub max_servers: Option<i64>,
    pub max_running: Option<i64>,
    /// Features switched off for creators who follow the default.
    /// Left out of a PUT = unchanged.
    #[serde(default)]
    pub disabled_features: Option<Vec<String>>,
}

pub async fn get_defaults(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<CreatorDefaults>> {
    user.require_owner()?;
    let l = defaults(&state).await?;
    Ok(Json(CreatorDefaults {
        max_servers: l.max_servers,
        max_running: l.max_running,
        disabled_features: Some(auth::split_list(&auth::default_disabled(&state).await?)),
    }))
}

fn validate(l: &Limits) -> AppResult<()> {
    for v in [l.max_servers, l.max_running].into_iter().flatten() {
        if !(0..=1000).contains(&v) {
            return Err(AppError::BadRequest("Limits must be between 0 and 1000".into()));
        }
    }
    Ok(())
}

pub async fn set_defaults(State(state): State<AppState>, user: CurrentUser, Json(body): Json<CreatorDefaults>) -> AppResult<()> {
    user.require_owner()?;
    validate(&Limits { max_servers: body.max_servers, max_running: body.max_running })?;
    set_setting(&state, "creator_max_servers", body.max_servers).await?;
    set_setting(&state, "creator_max_running", body.max_running).await?;
    if let Some(list) = &body.disabled_features {
        auth::check_features(list)?;
        sqlx::query("INSERT INTO settings (key, value) VALUES ('default_disabled_features', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(list.join(","))
            .execute(&state.db)
            .await?;
        // Turning invites off by default cancels unused links from creators who follow it.
        if list.iter().any(|f| f == "invites") {
            sqlx::query(
                "DELETE FROM invites WHERE used_by IS NULL AND created_by IN
                   (SELECT id FROM users WHERE role != 'owner' AND features_override = 0)",
            )
            .execute(&state.db)
            .await?;
        }
    }
    audit::log(&state, Some(&user.id), None, "limits.defaults", &format!("{body:?}")).await;
    Ok(())
}

/// Sets one user's overrides. Send null to fall back to the default.
pub async fn set_user(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<Limits>,
) -> AppResult<()> {
    user.require_owner()?;
    validate(&body)?;
    sqlx::query("UPDATE users SET max_servers = ?, max_running = ? WHERE id = ?")
        .bind(body.max_servers)
        .bind(body.max_running)
        .bind(&id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), None, "limits.user", &format!("{id}: {body:?}")).await;
    Ok(())
}

#[derive(Serialize)]
pub struct MyLimits {
    limits: Limits,
    servers: i64,
    running: i64,
}

/// The signed-in user's limits and current usage, for the servers page.
pub async fn mine(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<MyLimits>> {
    let limits = for_user(&state, &user.id).await?;
    let (servers, running) = usage(&state, &user.id, None).await?;
    Ok(Json(MyLimits { limits, servers, running }))
}
