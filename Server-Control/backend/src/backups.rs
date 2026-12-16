//! Zip backups of a server's files: made by hand, on a schedule, and
//! automatically before an edit or a restore. Old automatic backups and
//! deleted servers' files are cleaned up after a while.
//!
//! Backups live in data/backups/<server id>/<date>_<reason>.zip.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::servers::{self, ServerRow};
use crate::templates::Template;
use crate::{audit, docker, AppState};

// ------------------------------------------------------------- settings

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct BackupSettings {
    /// Hours between automatic backups of each server; 0 turns them off.
    pub interval_hours: i64,
    /// How many automatic backups to keep per server. Manual ones are never
    /// removed automatically.
    pub keep: i64,
    /// Days to keep a deleted server's files and backups.
    pub deleted_keep_days: i64,
}

async fn setting(state: &AppState, key: &str, default: i64) -> i64 {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    row.and_then(|(v,)| v.trim().parse().ok()).unwrap_or(default)
}

pub async fn settings(state: &AppState) -> BackupSettings {
    BackupSettings {
        interval_hours: setting(state, "backup_interval_hours", 24).await,
        keep: setting(state, "backup_keep", 7).await,
        deleted_keep_days: setting(state, "deleted_keep_days", 14).await,
    }
}

/// GET /api/backup-settings (owner)
pub async fn get_settings(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<BackupSettings>> {
    user.require_owner()?;
    Ok(Json(settings(&state).await))
}

/// PUT /api/backup-settings (owner)
pub async fn set_settings(State(state): State<AppState>, user: CurrentUser, Json(b): Json<BackupSettings>) -> AppResult<()> {
    user.require_owner()?;
    if !(0..=24 * 30).contains(&b.interval_hours) || !(1..=100).contains(&b.keep) || !(0..=365).contains(&b.deleted_keep_days) {
        return Err(AppError::BadRequest("Hours 0-720, keep 1-100, days 0-365".into()));
    }
    for (k, v) in [("backup_interval_hours", b.interval_hours), ("backup_keep", b.keep), ("deleted_keep_days", b.deleted_keep_days)] {
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
            .bind(k)
            .bind(v.to_string())
            .execute(&state.db)
            .await?;
    }
    audit::log(&state, Some(&user.id), None, "backups.settings", &format!("every {}h, keep {}, deleted {}d", b.interval_hours, b.keep, b.deleted_keep_days)).await;
    Ok(())
}

// --------------------------------------------------------------- making

#[derive(Serialize, Clone)]
pub struct BackupInfo {
    name: String,
    size: u64,
    created_at: String,
    /// manual, auto, before-edit or before-restore
    reason: String,
}

fn server_dir(state: &AppState, id: &str) -> PathBuf {
    state.cfg.data_dir.join("servers").join(id)
}
fn backup_dir(state: &AppState, id: &str) -> PathBuf {
    state.cfg.data_dir.join("backups").join(id)
}

/// Only one backup or restore per server at a time.
fn busy() -> &'static Mutex<HashSet<String>> {
    static BUSY: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    BUSY.get_or_init(Default::default)
}
struct BusyGuard(String);
impl BusyGuard {
    fn take(id: &str) -> AppResult<Self> {
        if !busy().lock().unwrap().insert(id.to_string()) {
            return Err(AppError::Conflict("A backup or restore of this server is already running".into()));
        }
        Ok(BusyGuard(id.to_string()))
    }
}
impl Drop for BusyGuard {
    fn drop(&mut self) {
        busy().lock().unwrap().remove(&self.0);
    }
}

/// Which top-level paths a backup covers, as (paths, excluded) relative to
/// the server folder. `backup_paths` wins if any of them exist.
fn scope(root: &Path, t: Option<&Template>) -> (Vec<PathBuf>, Vec<String>) {
    let include: Vec<PathBuf> = t
        .map(|t| t.backup_paths.iter().map(|p| PathBuf::from(p.trim_matches('/'))).filter(|p| root.join(p).exists()).collect())
        .unwrap_or_default();
    if !include.is_empty() {
        return (include, vec![]);
    }
    let exclude = t.map(|t| t.backup_exclude.iter().map(|p| p.trim_matches('/').to_string()).collect()).unwrap_or_default();
    (vec![PathBuf::new()], exclude)
}

/// A file's modified time in zip form (zip can't hold dates before 1980).
fn zip_time(meta: &std::fs::Metadata) -> zip::DateTime {
    use chrono::{Datelike, Timelike};
    meta.modified()
        .ok()
        .map(|t| DateTime::<Utc>::from(t).naive_utc())
        .and_then(|t| {
            zip::DateTime::from_date_and_time(t.year() as u16, t.month() as u8, t.day() as u8, t.hour() as u8, t.minute() as u8, t.second() as u8).ok()
        })
        .unwrap_or_default()
}

/// Writes the zip. Blocking: call from spawn_blocking.
fn write_zip(root: &Path, include: &[PathBuf], exclude: &[String], out: &Path) -> anyhow::Result<()> {
    let file = std::fs::File::create(out)?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    let mut stack: Vec<PathBuf> = include.to_vec();
    while let Some(rel) = stack.pop() {
        let full = root.join(&rel);
        let meta = std::fs::symlink_metadata(&full)?;
        let name = rel.to_string_lossy().replace('\\', "/");
        if exclude.iter().any(|e| name == *e || name.starts_with(&format!("{e}/"))) {
            continue;
        }
        if meta.is_dir() {
            if !name.is_empty() {
                zip.add_directory(format!("{name}/"), opts)?;
            }
            for entry in std::fs::read_dir(&full)? {
                stack.push(rel.join(entry?.file_name()));
            }
        } else if meta.is_file() {
            zip.start_file(name, opts.last_modified_time(zip_time(&meta)))?;
            std::io::copy(&mut std::fs::File::open(&full)?, &mut zip)?;
        }
        // Symlinks are skipped on purpose.
    }
    zip.finish()?.flush()?;
    Ok(())
}

/// Makes a backup now. If the server is running, asks the game to save first.
pub async fn create(state: &AppState, s: &ServerRow, t: Option<&Template>, reason: &str) -> AppResult<BackupInfo> {
    let _guard = BusyGuard::take(&s.id)?;
    if let Some(t) = t {
        let running = s.state == "ready" && docker::status(&state.docker, &s.container_name).await == "running";
        if let (true, Some(cmd)) = (running, t.control.as_ref().and_then(|c| c.save_command.clone())) {
            if servers::run_console(state, s, t, &cmd).await.is_ok() {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
    let root = server_dir(state, &s.id);
    if !root.exists() {
        return Err(AppError::NotFound);
    }
    let dir = backup_dir(state, &s.id);
    tokio::fs::create_dir_all(&dir).await?;
    let name = format!("{}_{reason}.zip", Utc::now().format("%Y-%m-%d_%H-%M-%S"));
    let partial = dir.join(format!("{name}.partial"));
    let (include, exclude) = scope(&root, t);
    let out = partial.clone();
    let result = tokio::task::spawn_blocking(move || write_zip(&root, &include, &exclude, &out)).await?;
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(AppError::Internal(e.context("writing backup")));
    }
    tokio::fs::rename(&partial, dir.join(&name)).await?;
    info(&dir.join(&name)).ok_or(AppError::NotFound)
}

fn info(path: &Path) -> Option<BackupInfo> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let meta = std::fs::metadata(path).ok()?;
    let created: DateTime<Utc> = meta.modified().ok()?.into();
    let reason = name.trim_end_matches(".zip").split('_').nth(2).unwrap_or("manual").to_string();
    Some(BackupInfo { name, size: meta.len(), created_at: created.to_rfc3339(), reason })
}

fn list_dir(dir: &Path) -> Vec<BackupInfo> {
    let mut out: Vec<BackupInfo> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".zip"))
        .filter_map(|e| info(&e.path()))
        .collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.name.cmp(&a.name)));
    out
}

/// Only plain backup file names, so nobody can reach other files.
fn check_name(name: &str) -> AppResult<()> {
    let ok = name.ends_with(".zip") && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) && !name.contains("..");
    if ok { Ok(()) } else { Err(AppError::BadRequest("Bad backup name".into())) }
}

// ------------------------------------------------------------- handlers

/// GET /api/servers/{id}/backups
pub async fn list(State(state): State<AppState>, user: CurrentUser, UrlPath(id): UrlPath<String>) -> AppResult<Json<Vec<BackupInfo>>> {
    servers::require(&state, &user, &id, "backups", false).await?;
    Ok(Json(list_dir(&backup_dir(&state, &id))))
}

/// POST /api/servers/{id}/backups: back up now.
pub async fn create_now(State(state): State<AppState>, user: CurrentUser, UrlPath(id): UrlPath<String>) -> AppResult<Json<BackupInfo>> {
    let s = servers::require(&state, &user, &id, "backups", true).await?;
    let t = servers::template_for(&state, &s).await.ok();
    let b = create(&state, &s, t.as_ref(), "manual").await?;
    audit::log(&state, Some(&user.id), Some(&id), "backup.create", &b.name).await;
    Ok(Json(b))
}

/// DELETE /api/servers/{id}/backups/{name}
pub async fn delete(State(state): State<AppState>, user: CurrentUser, UrlPath((id, name)): UrlPath<(String, String)>) -> AppResult<()> {
    servers::require(&state, &user, &id, "backups", false).await?;
    check_name(&name)?;
    tokio::fs::remove_file(backup_dir(&state, &id).join(&name)).await.map_err(|_| AppError::NotFound)?;
    audit::log(&state, Some(&user.id), Some(&id), "backup.delete", &name).await;
    Ok(())
}

/// GET /api/servers/{id}/backups/{name}: download the zip.
pub async fn download(State(state): State<AppState>, user: CurrentUser, UrlPath((id, name)): UrlPath<(String, String)>) -> AppResult<Response> {
    servers::require(&state, &user, &id, "backups", false).await?;
    check_name(&name)?;
    let path = backup_dir(&state, &id).join(&name);
    let file = tokio::fs::File::open(&path).await.map_err(|_| AppError::NotFound)?;
    let len = file.metadata().await?.len();
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_LENGTH, len.to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        Body::from_stream(tokio_util::io::ReaderStream::new(file)),
    )
        .into_response())
}

/// POST /api/servers/{id}/backups/{name}/restore
///
/// Stops the server, makes a safety backup of what's there now, replaces the
/// files covered by backups with the ones in the zip, and starts it again if
/// it was running.
pub async fn restore(State(state): State<AppState>, user: CurrentUser, UrlPath((id, name)): UrlPath<(String, String)>) -> AppResult<()> {
    let s = servers::require(&state, &user, &id, "backups", true).await?;
    check_name(&name)?;
    let zip_path = backup_dir(&state, &id).join(&name);
    if !zip_path.is_file() {
        return Err(AppError::NotFound);
    }
    let t = servers::template_for(&state, &s).await.ok();
    let was_running = docker::status(&state.docker, &s.container_name).await == "running";
    if was_running {
        servers::graceful_stop(&state, &s).await?;
    }
    create(&state, &s, t.as_ref(), "before-restore").await?;

    let _guard = BusyGuard::take(&s.id)?;
    let root = server_dir(&state, &id);
    let (include, exclude) = scope(&root, t.as_ref());
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        // Clear what the backup covers, keeping excluded game files.
        for rel in &include {
            let target = root.join(rel);
            if rel.as_os_str().is_empty() {
                for entry in std::fs::read_dir(&root)? {
                    let entry = entry?;
                    let n = entry.file_name().to_string_lossy().into_owned();
                    if exclude.iter().any(|e| e == &n || e.starts_with(&format!("{n}/"))) {
                        continue;
                    }
                    let p = entry.path();
                    if entry.file_type()?.is_dir() { std::fs::remove_dir_all(p)? } else { std::fs::remove_file(p)? }
                }
            } else if target.is_dir() {
                std::fs::remove_dir_all(&target)?;
            } else if target.exists() {
                std::fs::remove_file(&target)?;
            }
        }
        // `extract` refuses entries that would land outside `root`.
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
        archive.extract(&root)?;
        Ok(())
    })
    .await?
    .map_err(|e| AppError::Internal(e.context("restoring backup")))?;

    if was_running {
        docker::start(&state.docker, &s.container_name).await?;
    }
    audit::log(&state, Some(&user.id), Some(&id), "backup.restore", &name).await;
    Ok(())
}

// ------------------------------------------------------------ schedule

fn older_than(path: &Path, age: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d > age)
}

/// "Name-abcd1234-20261216-101500" -> when it was deleted.
fn deleted_at(name: &str) -> Option<DateTime<Utc>> {
    let stamp = name.get(name.len().checked_sub(15)?..)?;
    chrono::NaiveDateTime::parse_from_str(stamp, "%Y%m%d-%H%M%S").ok().map(|t| t.and_utc())
}

/// Runs forever: automatic backups, then clean-up, every 10 minutes.
pub async fn run(state: AppState) {
    // First pass 2 minutes after start, so a restart isn't slowed by backups.
    let first = tokio::time::Instant::now() + Duration::from_secs(120);
    let mut ticker = tokio::time::interval_at(first, Duration::from_secs(600));
    loop {
        ticker.tick().await;
        let cfg = settings(&state).await;
        let rows: Vec<ServerRow> = match sqlx::query_as("SELECT * FROM servers WHERE state = 'ready'").fetch_all(&state.db).await {
            Ok(r) => r,
            Err(_) => continue,
        };
        for s in &rows {
            let dir = backup_dir(&state, &s.id);
            let backups = list_dir(&dir);
            if cfg.interval_hours > 0 {
                let last_auto = backups.iter().find(|b| b.reason == "auto");
                let due = last_auto.is_none_or(|b| older_than(&dir.join(&b.name), Duration::from_secs(cfg.interval_hours as u64 * 3600 - 300)));
                // A server with no files yet has nothing to back up.
                if due && server_dir(&state, &s.id).exists() {
                    let t = servers::template_for(&state, s).await.ok();
                    match create(&state, s, t.as_ref(), "auto").await {
                        Ok(b) => tracing::info!("backed up {} ({})", s.name, b.name),
                        Err(e) => tracing::warn!("automatic backup of {} failed: {e:?}", s.name),
                    }
                }
            }
            // Keep the newest `keep` automatic ones; manual backups stay.
            for old in list_dir(&dir).iter().filter(|b| b.reason != "manual").skip(cfg.keep.max(1) as usize) {
                let _ = tokio::fs::remove_file(dir.join(&old.name)).await;
            }
        }

        // Deleted servers: their moved files and their backups. 0 days = keep forever.
        if cfg.deleted_keep_days == 0 {
            continue;
        }
        let age = Duration::from_secs(cfg.deleted_keep_days.max(0) as u64 * 86400);
        let live: HashSet<String> = match sqlx::query_as::<_, (String,)>("SELECT id FROM servers").fetch_all(&state.db).await {
            Ok(r) => r.into_iter().map(|(id,)| id).collect(),
            Err(_) => continue,
        };
        for (folder, is_orphan) in [
            ("deleted", Box::new(|_: &str| true) as Box<dyn Fn(&str) -> bool + Send>),
            ("backups", Box::new(move |id: &str| !live.contains(id))),
        ] {
            let base = state.cfg.data_dir.join(folder);
            for entry in std::fs::read_dir(&base).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let old = match deleted_at(&name).filter(|_| folder == "deleted") {
                    // Deleted folders end in the time they were deleted.
                    Some(at) => (Utc::now() - at).to_std().is_ok_and(|d| d > age),
                    None => older_than(&entry.path(), age),
                };
                if is_orphan(&name) && old {
                    tracing::info!("removing old {folder}/{name}");
                    let _ = tokio::fs::remove_dir_all(entry.path()).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleted_stamp() {
        let t = deleted_at("My World-abcd1234-20261216-101500").unwrap();
        assert_eq!(t.to_rfc3339(), "2026-12-16T10:15:00+00:00");
        assert!(deleted_at("abc").is_none());
    }

    #[test]
    fn zip_respects_scope() {
        let dir = std::env::temp_dir().join(format!("sc-bk-{}", uuid::Uuid::new_v4()));
        let root = dir.join("root");
        std::fs::create_dir_all(root.join("server/bin")).unwrap();
        std::fs::create_dir_all(root.join("saves/world")).unwrap();
        std::fs::write(root.join("server/bin/game"), b"big").unwrap();
        std::fs::write(root.join("saves/world/level.dat"), b"world").unwrap();
        std::fs::write(root.join("config.txt"), b"cfg").unwrap();
        let out = dir.join("b.zip");
        write_zip(&root, &[PathBuf::new()], &["server".into()], &out).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
        names.sort();
        assert_eq!(names, vec!["config.txt", "saves/", "saves/world/", "saves/world/level.dat"]);
        assert!(check_name("2026-01-01_00-00-00_manual.zip").is_ok());
        assert!(check_name("../x.zip").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
