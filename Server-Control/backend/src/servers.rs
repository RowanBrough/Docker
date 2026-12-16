//! Game server endpoints: create, list, start, stop, save, delete, logs.

use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::response::Response;
use axum::Json;
use chrono::Utc;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::auth::{CurrentUser, Role};
use crate::error::{AppError, AppResult};
use crate::templates::Template;
use crate::{audit, console, docker, limits, AppState};

/// One row of the `servers` table.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ServerRow {
    pub id: String,
    pub name: String,
    pub template_id: String,
    pub owner_id: String,
    pub container_name: String,
    pub port_base: i64,
    pub port_count: i64,
    pub settings: String,
    pub console_password: String,
    pub state: String,
    pub state_message: String,
    pub created_at: String,
}

/// What the web page gets for each server.
#[derive(Serialize)]
pub struct ServerView {
    id: String,
    name: String,
    template_id: String,
    template_name: String,
    owner_id: String,
    owner_name: String,
    owner_avatar: Option<String>,
    /// Our own setup state: installing, ready or error.
    state: String,
    state_message: String,
    /// Docker's view: running, exited, missing...
    status: String,
    ports: Vec<PortView>,
    settings: Value,
    created_at: String,
    can_control: bool,
    can_manage: bool,
    /// Everything the viewer may do here: start, stop, console, files...
    perms: Vec<&'static str>,
    /// The game has a save command we can send through its console.
    has_save: bool,
    /// The game has a console we can send commands to.
    has_console: bool,
    /// Text players need to join (e.g. a Game ID), if the template has one.
    connect_code: Option<String>,
    /// The template's config files, as paths inside the server's folder.
    config_files: Vec<String>,
}

#[derive(Serialize)]
struct PortView {
    name: String,
    protocol: String,
    host: u16,
}

// ------------------------------------------------------------ permissions

/// What a player added to a server can be allowed to do there.
pub const MEMBER_PERMS: [&str; 6] = ["start", "stop", "restart", "save", "logs", "console"];
/// Every server permission. Creators get all of these on their own servers,
/// minus any feature the owner switched off for them.
const ALL_PERMS: [&str; 11] = [
    "start", "stop", "restart", "save", "logs", "console", "edit", "files", "delete", "backups", "members",
];

/// The member's permission list, or None if they aren't a member.
async fn member_perms(state: &AppState, server_id: &str, user_id: &str) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT perms FROM server_members WHERE server_id = ? AND user_id = ?")
        .bind(server_id)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    Ok(row.map(|(p,)| p))
}

/// Owner role, or the creator who made this server.
fn can_manage(user: &CurrentUser, s: &ServerRow) -> bool {
    user.role == Role::Owner || s.owner_id == user.id
}

/// Everything this person may do on this server.
pub async fn perms_for(state: &AppState, user: &CurrentUser, s: &ServerRow) -> AppResult<Vec<&'static str>> {
    if can_manage(user, s) {
        // Feature switches use the same names as the permissions they block.
        return Ok(ALL_PERMS.into_iter().filter(|p| user.has_feature(p)).collect());
    }
    let Some(list) = member_perms(state, &s.id, &user.id).await? else { return Ok(vec![]) };
    let list = crate::auth::split_list(&list);
    Ok(MEMBER_PERMS.into_iter().filter(|p| list.iter().any(|x| x == p)).collect())
}

/// Owners and creators see every server; players only ones they're added to.
pub async fn can_view(state: &AppState, user: &CurrentUser, s: &ServerRow) -> AppResult<bool> {
    Ok(user.role != Role::Player || member_perms(state, &s.id, &user.id).await?.is_some())
}

/// Loads a server and checks the user has `perm` on it. With `need_ready`,
/// also refuses while it's still being set up.
pub async fn require(state: &AppState, user: &CurrentUser, id: &str, perm: &str, need_ready: bool) -> AppResult<ServerRow> {
    let s = load(state, id).await?;
    if !can_view(state, user, &s).await? {
        return Err(AppError::NotFound);
    }
    if !perms_for(state, user, &s).await?.contains(&perm) {
        return Err(AppError::Forbidden);
    }
    if need_ready && s.state != "ready" {
        return Err(AppError::Conflict("The server is still being set up".into()));
    }
    Ok(s)
}

async fn load(state: &AppState, id: &str) -> AppResult<ServerRow> {
    sqlx::query_as("SELECT * FROM servers WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn template_for(state: &AppState, s: &ServerRow) -> AppResult<Template> {
    state
        .templates
        .read()
        .await
        .get(&s.template_id)
        .cloned()
        .ok_or_else(|| AppError::Conflict(format!("Template {} is no longer installed", s.template_id)))
}

async fn set_state(state: &AppState, id: &str, st: &str, msg: &str) {
    let _ = sqlx::query("UPDATE servers SET state = ?, state_message = ? WHERE id = ?")
        .bind(st)
        .bind(msg)
        .bind(id)
        .execute(&state.db)
        .await;
}

/// Turns the template's container paths (e.g. /data/server.properties) into
/// paths inside the server's folder (server.properties), so the file manager
/// can open them.
fn relative_config_files(t: &Template) -> Vec<String> {
    let mounts: Vec<(String, String)> = if t.volumes.is_empty() {
        vec![(t.data_path.clone(), String::new())]
    } else {
        t.volumes.iter().map(|v| (v.path.clone(), v.name.clone())).collect()
    };
    t.config_files
        .iter()
        .filter_map(|f| {
            mounts.iter().find_map(|(container, host)| {
                let rest = f.strip_prefix(container.trim_end_matches('/'))?.trim_start_matches('/');
                Some(if host.is_empty() { rest.to_string() } else { format!("{host}/{rest}") })
            })
        })
        .collect()
}

async fn view(state: &AppState, user: &CurrentUser, s: ServerRow) -> AppResult<ServerView> {
    let template = state.templates.read().await.get(&s.template_id).cloned();
    let ports = template
        .as_ref()
        .map(|t| {
            docker::map_ports(t, s.port_base as u16)
                .into_iter()
                .filter_map(|p| p.host.map(|host| PortView { name: p.name, protocol: p.protocol, host }))
                .collect()
        })
        .unwrap_or_default();
    let (owner_name, owner_avatar): (String, Option<String>) = sqlx::query_as(
        "SELECT COALESCE(display_name, username), '/avatars/' || avatar FROM users WHERE id = ?",
    )
    .bind(&s.owner_id)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or(("(deleted)".into(), None));
    let connect_code = template.as_ref().and_then(|t| t.connect_info_file.as_ref()).and_then(|f| {
        let path = state.cfg.data_dir.join("servers").join(&s.id).join(f);
        let text = std::fs::read_to_string(path).ok()?;
        let text = text.trim_start_matches('\u{feff}');
        let text = match template.as_ref().and_then(|t| t.connect_info_json.as_deref()) {
            Some(pointer) => connect_value_from_json(text, pointer)?,
            None => text.trim().to_string(),
        };
        (!text.is_empty() && text.len() <= 200).then_some(text)
    });
    let config_files = template.as_ref().map(relative_config_files).unwrap_or_default();
    let status = if s.state == "ready" { docker::status(&state.docker, &s.container_name).await } else { s.state.clone() };
    let perms = perms_for(state, user, &s).await?;
    Ok(ServerView {
        perms: perms.clone(),
        can_control: ["start", "stop", "restart", "save"].iter().any(|p| perms.contains(p)),
        can_manage: perms.contains(&"members"),
        has_console: template.as_ref().is_some_and(|t| t.control.is_some()),
        has_save: template.as_ref().is_some_and(|t| t.control.as_ref().is_some_and(|c| c.save_command.is_some())),
        template_name: template.map(|t| t.name).unwrap_or_else(|| s.template_id.clone()),
        settings: serde_json::from_str(&s.settings).unwrap_or(Value::Null),
        owner_name,
        owner_avatar,
        status,
        connect_code,
        config_files,
        ports,
        id: s.id,
        name: s.name,
        template_id: s.template_id,
        owner_id: s.owner_id,
        state: s.state,
        state_message: s.state_message,
        created_at: s.created_at,
    })
}

// --------------------------------------------------------------- handlers

pub async fn list(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<Vec<ServerView>>> {
    let rows: Vec<ServerRow> = sqlx::query_as("SELECT * FROM servers ORDER BY name").fetch_all(&state.db).await?;
    let mut out = Vec::new();
    for s in rows {
        if can_view(&state, &user, &s).await? {
            out.push(view(&state, &user, s).await?);
        }
    }
    Ok(Json(out))
}

pub async fn get(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<Json<ServerView>> {
    let s = load(&state, &id).await?;
    if !can_view(&state, &user, &s).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(view(&state, &user, s).await?))
}

#[derive(Deserialize)]
pub struct NewServer {
    name: String,
    template_id: String,
    #[serde(default)]
    settings: Map<String, Value>,
}

/// Merges the form values over the template defaults, keeping only keys the
/// template knows about so nobody can sneak in other environment variables.
fn build_settings(t: &Template, given: &Map<String, Value>) -> AppResult<Map<String, Value>> {
    let mut out = Map::new();
    for def in &t.settings {
        let value = given.get(&def.key).cloned().or_else(|| def.default.clone()).unwrap_or(Value::Null);
        let empty = matches!(&value, Value::Null) || value.as_str().is_some_and(|s| s.trim().is_empty());
        if def.required && empty {
            return Err(AppError::BadRequest(format!("{} is required", def.label)));
        }
        if let (Some(options), Some(v)) = (&def.options, value.as_str()) {
            if !options.iter().any(|o| o == v) {
                return Err(AppError::BadRequest(format!("{} must be one of: {}", def.label, options.join(", "))));
            }
        }
        if let Some(s) = value.as_str() {
            if s.contains('\n') && def.kind != "list" {
                return Err(AppError::BadRequest(format!("{} can't contain line breaks", def.label)));
            }
        }
        out.insert(def.key.clone(), value);
    }
    Ok(out)
}

/// Finds the lowest free block of `count` host ports in the configured range.
async fn allocate_ports(state: &AppState, count: u16, exclude: Option<&str>) -> AppResult<u16> {
    let used: Vec<(i64, i64)> = sqlx::query_as("SELECT port_base, port_count FROM servers WHERE id != ?")
        .bind(exclude.unwrap_or(""))
        .fetch_all(&state.db)
        .await?;
    let (lo, hi) = state.cfg.port_range;
    let mut base = lo;
    'search: while base as u32 + count as u32 - 1 <= hi as u32 {
        for (b, c) in &used {
            let (b, c) = (*b as u32, *c as u32);
            let (start, end) = (base as u32, base as u32 + count as u32); // end is exclusive
            if start < b + c && b < end {
                base = (b + c) as u16; // jump past the clash
                continue 'search;
            }
        }
        return Ok(base);
    }
    Err(AppError::Conflict("No free ports left in the configured range".into()))
}

pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<NewServer>,
) -> AppResult<Json<ServerView>> {
    if user.role == Role::Player {
        return Err(AppError::Forbidden);
    }
    let name = body.name.trim().to_string();
    if name.is_empty() || name.len() > 48 {
        return Err(AppError::BadRequest("Give the server a name of up to 48 characters".into()));
    }
    let template = state
        .templates
        .read()
        .await
        .get(&body.template_id)
        .cloned()
        .ok_or_else(|| AppError::BadRequest("Unknown game template".into()))?;
    let settings = build_settings(&template, &body.settings)?;
    limits::check_can_create(&state, &user.id).await?;
    // If the creator is already at their running limit, set the server up
    // but leave it stopped.
    let start_after = limits::check_can_start(&state, &user.id, "").await.is_ok();

    let id = uuid::Uuid::new_v4().to_string();
    let container_name = format!("sc-{}", &id[..8]);
    let (_, count) = template.port_span();

    // Hold a lock while choosing ports so two creates can't pick the same ones.
    let row = {
        let _guard = state.create_lock.lock().await;
        let port_base = allocate_ports(&state, count.max(1), None).await?;
        let row = ServerRow {
            id: id.clone(),
            name,
            template_id: template.id.clone(),
            owner_id: user.id.clone(),
            container_name,
            port_base: port_base as i64,
            port_count: count as i64,
            settings: Value::Object(settings).to_string(),
            console_password: crate::auth::random_token()[..32].to_string(),
            state: "installing".into(),
            state_message: "Queued".into(),
            created_at: Utc::now().to_rfc3339(),
        };
        sqlx::query(
            "INSERT INTO servers (id, name, template_id, owner_id, container_name, port_base, port_count, settings, console_password, state, state_message, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&row.id)
        .bind(&row.name)
        .bind(&row.template_id)
        .bind(&row.owner_id)
        .bind(&row.container_name)
        .bind(row.port_base)
        .bind(row.port_count)
        .bind(&row.settings)
        .bind(&row.console_password)
        .bind(&row.state)
        .bind(&row.state_message)
        .bind(&row.created_at)
        .execute(&state.db)
        .await?;
        row
    };
    audit::log(&state, Some(&user.id), Some(&id), "server.create", &template.id).await;

    // Pulling an image can take minutes, so do it in the background. The web
    // page polls the server and shows `state_message` meanwhile.
    tokio::spawn(install(state.clone(), template, row.clone(), true, start_after));

    Ok(Json(view(&state, &user, row).await?))
}

/// Sets up a server's container in the background: downloads the image
/// (always for new servers, only if missing for rebuilds), creates the
/// container, and starts it if asked.
async fn install(state: AppState, template: Template, row: ServerRow, always_pull: bool, start_after: bool) {
    let result: anyhow::Result<()> = async {
        let have_image = state.docker.inspect_image(template.image(), None::<bollard::query_parameters::InspectImageOptions>).await.is_ok();
        if always_pull || !have_image {
        set_state(&state, &row.id, "installing", &format!("Downloading {}", template.image())).await;
        // Progress lines arrive very fast, so remember the latest one and
        // copy it to the database every two seconds from a helper task.
        let latest = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let ticker = {
            let (state, id, latest) = (state.clone(), row.id.clone(), latest.clone());
            tokio::spawn(async move {
                let mut last = String::new();
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    let now = latest.lock().unwrap().clone();
                    if !now.is_empty() && now != last {
                        set_state(&state, &id, "installing", &now).await;
                        last = now;
                    }
                }
            })
        };
        let pulled = docker::pull_image(&state.docker, template.image(), |line| *latest.lock().unwrap() = line).await;
        ticker.abort();
        pulled?;
        }

        set_state(&state, &row.id, "installing", "Creating container").await;
        let settings: Map<String, Value> = serde_json::from_str(&row.settings)?;
        docker::create_container(
            &state.docker,
            &state.cfg,
            &template,
            docker::ContainerSpec {
                container_name: &row.container_name,
                server_id: &row.id,
                server_name: &row.name,
                port_base: row.port_base as u16,
                settings: &settings,
                console_password: &row.console_password,
            },
        )
        .await?;
        if start_after {
            docker::start(&state.docker, &row.container_name).await?;
        }
        Ok(())
    }
    .await;

    match result {
        Ok(()) => set_state(&state, &row.id, "ready", "").await,
        Err(e) => {
            tracing::error!("installing server {} failed: {e:#}", row.id);
            set_state(&state, &row.id, "error", &format!("{e:#}")).await;
        }
    }
}

#[derive(Deserialize)]
pub struct EditServer {
    name: String,
    #[serde(default)]
    settings: Map<String, Value>,
}

/// Changes a server's name and settings. Settings are environment variables,
/// which Docker can't change on an existing container, so the container is
/// rebuilt. The server's files are untouched.
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<EditServer>,
) -> AppResult<Json<ServerView>> {
    let s = require(&state, &user, &id, "edit", false).await?;
    if s.state == "installing" {
        return Err(AppError::Conflict("The server is still being set up".into()));
    }
    let template = template_for(&state, &s).await?;
    let name = body.name.trim().to_string();
    if name.is_empty() || name.len() > 48 {
        return Err(AppError::BadRequest("Give the server a name of up to 48 characters".into()));
    }
    let settings = build_settings(&template, &body.settings)?;

    let was_running = s.state == "ready" && docker::status(&state.docker, &s.container_name).await == "running";
    if s.state == "ready" {
        graceful_stop(&state, &s).await?;
    }
    docker::remove(&state.docker, &s.container_name).await?;

    // If the template now needs a different number of ports, find a new block.
    let row = {
        let _guard = state.create_lock.lock().await;
        let (_, count) = template.port_span();
        let port_base = if count as i64 == s.port_count {
            s.port_base
        } else {
            allocate_ports(&state, count.max(1), Some(&id)).await? as i64
        };
        sqlx::query("UPDATE servers SET name = ?, settings = ?, port_base = ?, port_count = ?, state = 'installing', state_message = 'Rebuilding container' WHERE id = ?")
            .bind(&name)
            .bind(Value::Object(settings).to_string())
            .bind(port_base)
            .bind(count as i64)
            .bind(&id)
            .execute(&state.db)
            .await?;
        load(&state, &id).await?
    };
    audit::log(&state, Some(&user.id), Some(&id), "server.edit", &name).await;
    // Back up first (the server is stopped now, so the files are settled),
    // then rebuild. Switching a Minecraft loader can't be undone otherwise.
    let (st, t2, r2) = (state.clone(), template.clone(), row.clone());
    tokio::spawn(async move {
        set_state(&st, &r2.id, "installing", "Backing up before the change").await;
        if let Err(e) = crate::backups::create(&st, &r2, Some(&t2), "before-edit").await {
            tracing::warn!("backup before edit of {} failed: {e:?}", r2.id);
        }
        install(st, t2, r2, false, was_running).await;
    });
    Ok(Json(view(&state, &user, row).await?))
}

/// Runs a console command on the server's game, if the template has one.
pub async fn run_console(state: &AppState, s: &ServerRow, t: &Template, command: &str) -> anyhow::Result<String> {
    let control = t.control.as_ref().ok_or_else(|| anyhow::anyhow!("This game has no console"))?;
    if control.kind == "exec" {
        let script = control.exec.as_deref().unwrap_or_default();
        return docker::exec(&state.docker, &s.container_name, script, command).await;
    }
    let port = docker::map_ports(t, s.port_base as u16)
        .into_iter()
        .find(|p| Some(&p.name) == control.port.as_ref())
        .map(|p| p.container)
        .ok_or_else(|| anyhow::anyhow!("console port missing"))?;
    // Containers on the shared network can reach each other by name.
    console::send(&control.kind, &s.container_name, port, &s.console_password, command).await
}

pub async fn start(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    let s = require(&state, &user, &id, "start", true).await?;
    // The owner can always override a creator's running limit.
    if user.role != Role::Owner {
        limits::check_can_start(&state, &s.owner_id, &s.id).await?;
    }
    docker::start(&state.docker, &s.container_name).await?;
    audit::log(&state, Some(&user.id), Some(&id), "server.start", "").await;
    Ok(())
}

/// Shared by stop and restart: ask the game to shut down cleanly first.
pub async fn graceful_stop(state: &AppState, s: &ServerRow) -> AppResult<()> {
    let t = template_for(state, s).await?;
    if let Some(cmd) = t.control.as_ref().and_then(|c| c.stop_command.clone()) {
        if docker::status(&state.docker, &s.container_name).await == "running" {
            if let Err(e) = run_console(state, s, &t, &cmd).await {
                tracing::warn!("console stop for {} failed, stopping via Docker: {e:#}", s.id);
            }
        }
    }
    docker::stop(&state.docker, &s.container_name, t.stop_timeout).await?;
    Ok(())
}

pub async fn stop(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    let s = require(&state, &user, &id, "stop", true).await?;
    graceful_stop(&state, &s).await?;
    audit::log(&state, Some(&user.id), Some(&id), "server.stop", "").await;
    Ok(())
}

pub async fn restart(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    let s = require(&state, &user, &id, "restart", true).await?;
    graceful_stop(&state, &s).await?;
    docker::start(&state.docker, &s.container_name).await?;
    audit::log(&state, Some(&user.id), Some(&id), "server.restart", "").await;
    Ok(())
}

#[derive(Serialize)]
pub struct ConsoleReply {
    output: String,
}

pub async fn save(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<Json<ConsoleReply>> {
    let s = require(&state, &user, &id, "save", true).await?;
    let t = template_for(&state, &s).await?;
    let cmd = t
        .control
        .as_ref()
        .and_then(|c| c.save_command.clone())
        .ok_or_else(|| AppError::BadRequest("This game has no save command".into()))?;
    let output = run_console(&state, &s, &t, &cmd).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    audit::log(&state, Some(&user.id), Some(&id), "server.save", "").await;
    Ok(Json(ConsoleReply { output }))
}

pub async fn delete(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    let s = require(&state, &user, &id, "delete", false).await?;
    if s.state == "installing" {
        return Err(AppError::Conflict("Wait for setup to finish before deleting".into()));
    }
    if s.state == "ready" {
        let _ = graceful_stop(&state, &s).await;
    }
    docker::remove(&state.docker, &s.container_name).await?;

    // Keep the files: move them to data/deleted/ instead of erasing them.
    let from = state.cfg.data_dir.join("servers").join(&s.id);
    if from.exists() {
        let to_dir = state.cfg.data_dir.join("deleted");
        std::fs::create_dir_all(&to_dir)?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let to = to_dir.join(format!("{}-{}-{stamp}", s.name.replace(['/', '\\', ':'], "_"), &s.id[..8]));
        std::fs::rename(&from, &to)?;
        touch(&to);
    }
    // The clean-up counts days from when the server was deleted, so mark now.
    touch(&state.cfg.data_dir.join("backups").join(&s.id));
    sqlx::query("DELETE FROM servers WHERE id = ?").bind(&id).execute(&state.db).await?;
    audit::log(&state, Some(&user.id), Some(&id), "server.delete", &s.name).await;
    Ok(())
}

/// Sets a folder's modified time to now (best effort).
fn touch(path: &std::path::Path) {
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

// ---------------------------------------------------------------- members

#[derive(Serialize, sqlx::FromRow)]
pub struct Member {
    id: String,
    perms: String,
    username: String,
    role: String,
    display_name: Option<String>,
    avatar: Option<String>,
}

pub async fn list_members(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<Json<Vec<Member>>> {
    let s = load(&state, &id).await?;
    if !can_view(&state, &user, &s).await? {
        return Err(AppError::NotFound);
    }
    let rows = sqlx::query_as(
        "SELECT u.id, m.perms, u.username, u.role, u.display_name, '/avatars/' || u.avatar AS avatar FROM server_members m JOIN users u ON u.id = m.user_id WHERE m.server_id = ? ORDER BY u.username",
    )
    .bind(&id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct AddMember {
    user_id: String,
}

pub async fn add_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<AddMember>,
) -> AppResult<()> {
    require(&state, &user, &id, "members", false).await?;
    sqlx::query("INSERT OR IGNORE INTO server_members (server_id, user_id) VALUES (?, ?)")
        .bind(&id)
        .bind(&body.user_id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), Some(&id), "member.add", &audit::who(&state, &body.user_id).await).await;
    Ok(())
}

pub async fn remove_member(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((id, member_id)): Path<(String, String)>,
) -> AppResult<()> {
    require(&state, &user, &id, "members", false).await?;
    sqlx::query("DELETE FROM server_members WHERE server_id = ? AND user_id = ?")
        .bind(&id)
        .bind(&member_id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), Some(&id), "member.remove", &audit::who(&state, &member_id).await).await;
    Ok(())
}

#[derive(Deserialize)]
pub struct MemberPerms {
    perms: Vec<String>,
}

/// PUT /api/servers/{id}/members/{user_id}: what this player may do here.
pub async fn set_member_perms(
    State(state): State<AppState>,
    user: CurrentUser,
    Path((id, member_id)): Path<(String, String)>,
    Json(body): Json<MemberPerms>,
) -> AppResult<()> {
    require(&state, &user, &id, "members", false).await?;
    let perms: Vec<&str> = MEMBER_PERMS.into_iter().filter(|p| body.perms.iter().any(|x| x == p)).collect();
    let value = perms.join(",");
    sqlx::query("UPDATE server_members SET perms = ? WHERE server_id = ? AND user_id = ?")
        .bind(&value)
        .bind(&id)
        .bind(&member_id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), Some(&id), "member.perms", &format!("{}: {value}", audit::who(&state, &member_id).await)).await;
    Ok(())
}

// ---------------------------------------------------------------- console

#[derive(Deserialize)]
pub struct ConsoleCommand {
    command: String,
}

/// POST /api/servers/{id}/command: sends one line to the game's console
/// (RCON, Telnet or stdin) and returns what it answered.
pub async fn command(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<ConsoleCommand>,
) -> AppResult<Json<ConsoleReply>> {
    let s = require(&state, &user, &id, "console", true).await?;
    let cmd = body.command.trim();
    if cmd.is_empty() || cmd.len() > 1000 || cmd.contains(['\n', '\r']) {
        return Err(AppError::BadRequest("Send one command of up to 1000 characters".into()));
    }
    if docker::status(&state.docker, &s.container_name).await != "running" {
        return Err(AppError::Conflict("Start the server first".into()));
    }
    let t = template_for(&state, &s).await?;
    let output = run_console(&state, &s, &t, cmd).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    audit::log(&state, Some(&user.id), Some(&id), "server.command", cmd).await;
    Ok(Json(ConsoleReply { output }))
}

// ------------------------------------------------------------------- logs

/// WebSocket that streams the container's log lines to the browser.
pub async fn logs(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    ws: WebSocketUpgrade,
) -> AppResult<Response> {
    let s = require(&state, &user, &id, "logs", true).await?;
    Ok(ws.on_upgrade(move |socket| stream_logs(state, s.container_name, socket)))
}

async fn stream_logs(state: AppState, container: String, mut socket: WebSocket) {
    let mut lines = Box::pin(docker::logs(&state.docker, &container, 300));
    loop {
        tokio::select! {
            line = lines.next() => match line {
                Some(text) => {
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        break; // browser went away
                    }
                }
                None => {
                    // The container stopped; tell the page and close.
                    let _ = socket.send(Message::Text("[log stream ended: server stopped]\n".into())).await;
                    break;
                }
            },
            msg = socket.recv() => {
                if !matches!(msg, Some(Ok(_))) {
                    break;
                }
            }
        }
    }
}

/// Pulls one value out of a JSON file, for games that keep their join code
/// inside a bigger settings file.
fn connect_value_from_json(text: &str, pointer: &str) -> Option<String> {
    let doc: Value = serde_json::from_str(text).ok()?;
    match doc.pointer(pointer)? {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod connect_tests {
    use super::connect_value_from_json;

    #[test]
    fn reads_invite_code_from_json() {
        let text = r#"{"Version":1,"ServerDescription_Persistent":{"InviteCode":"abc123","MaxPlayerCount":4}}"#;
        assert_eq!(connect_value_from_json(text, "/ServerDescription_Persistent/InviteCode").as_deref(), Some("abc123"));
        assert_eq!(connect_value_from_json(text, "/Nope").as_deref(), None);
        assert_eq!(connect_value_from_json("not json", "/a").as_deref(), None);
    }
}
