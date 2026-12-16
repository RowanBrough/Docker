//! Append-only record of who did what.

use crate::AppState;

/// "Display name (@username)" for the detail text, or the id if they're gone.
pub async fn who(state: &AppState, user_id: &str) -> String {
    let row: Option<(String, Option<String>)> = sqlx::query_as("SELECT username, display_name FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    match row {
        Some((u, Some(d))) if !d.trim().is_empty() && d != u => format!("{d} (@{u})"),
        Some((u, _)) => format!("@{u}"),
        None => user_id.to_string(),
    }
}

/// Writes one audit entry. Failures are logged but never stop the action.
pub async fn log(state: &AppState, user_id: Option<&str>, server_id: Option<&str>, action: &str, detail: &str) {
    let result = sqlx::query("INSERT INTO audit_log (user_id, server_id, action, detail, at) VALUES (?, ?, ?, ?, ?)")
        .bind(user_id)
        .bind(server_id)
        .bind(action)
        .bind(detail)
        .bind(chrono::Utc::now().to_rfc3339())
        .execute(&state.db)
        .await;
    if let Err(e) = result {
        tracing::warn!("could not write audit log: {e}");
    }
}

// ------------------------------------------------------------- activity page

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentUser;
use crate::error::AppResult;

#[derive(Deserialize)]
pub struct AuditQuery {
    /// Only entries older than this id (for "load more").
    before: Option<i64>,
    user_id: Option<String>,
    server_id: Option<String>,
    /// e.g. "server." for all server actions.
    action: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Entry {
    id: i64,
    at: String,
    action: String,
    detail: String,
    user_id: Option<String>,
    user_name: Option<String>,
    user_avatar: Option<String>,
    server_id: Option<String>,
    server_name: Option<String>,
}

const PAGE: i64 = 100;

/// GET /api/audit: owner only. Newest first, 100 at a time.
pub async fn list(State(state): State<AppState>, user: CurrentUser, Query(q): Query<AuditQuery>) -> AppResult<Json<Vec<Entry>>> {
    user.require_owner()?;
    // Optional filters are written as "? IS NULL OR column = ?" so the SQL
    // text never changes; only the bound values do.
    let rows = sqlx::query_as(
        "SELECT a.id, a.at, a.action, a.detail, a.user_id,
                COALESCE(u.display_name, u.username) AS user_name, '/avatars/' || u.avatar AS user_avatar,
                a.server_id, s.name AS server_name
         FROM audit_log a
         LEFT JOIN users u ON u.id = a.user_id
         LEFT JOIN servers s ON s.id = a.server_id
         WHERE (?1 IS NULL OR a.id < ?1)
           AND (?2 IS NULL OR a.user_id = ?2)
           AND (?3 IS NULL OR a.server_id = ?3)
           AND (?4 IS NULL OR a.action LIKE ?4 || '%')
         ORDER BY a.id DESC LIMIT ?5",
    )
    .bind(q.before)
    .bind(q.user_id.filter(|s| !s.is_empty()))
    .bind(q.server_id.filter(|s| !s.is_empty()))
    .bind(q.action.filter(|s| !s.is_empty()))
    .bind(PAGE)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}
