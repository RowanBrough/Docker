//! File manager for a server's data folder: list, read, write, upload,
//! download, make folders, rename, delete and unzip.
//!
//! Every path from the browser is *relative* to the server's folder
//! (data/servers/<id>). `resolve` makes sure no path can escape it, which is
//! the most important security check in this file.

use std::path::{Component, Path, PathBuf};

use axum::body::Body;
use axum::extract::{Multipart, Path as UrlPath, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::{audit, servers, AppState};

/// Text files larger than this open as download-only.
const MAX_EDIT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    path: String,
}

/// Checks the user may manage the server and returns its folder.
async fn server_root(state: &AppState, user: &CurrentUser, id: &str) -> AppResult<PathBuf> {
    let s = servers::require(state, user, id, "files", false).await?;
    let root = state.cfg.data_dir.join("servers").join(&s.id);
    std::fs::create_dir_all(&root)?;
    Ok(root.canonicalize()?)
}

/// Joins a relative path onto `root`, refusing anything that could leave it:
/// "..", absolute paths, drive letters, and symlinks that point outside.
fn resolve(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let rel = rel.replace('\\', "/");
    let mut out = root.to_path_buf();
    for part in Path::new(rel.trim_start_matches('/')).components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return Err(AppError::BadRequest("Invalid path".into())),
        }
    }
    // If the path (or its parent, for new files) exists, follow any symlinks
    // and check we're still inside the server's folder.
    let existing = if out.exists() { Some(out.clone()) } else { out.parent().map(Path::to_path_buf) };
    if let Some(p) = existing.filter(|p| p.exists()) {
        if !p.canonicalize()?.starts_with(root) {
            return Err(AppError::BadRequest("Invalid path".into()));
        }
    }
    Ok(out)
}

fn not_root(root: &Path, p: &Path) -> AppResult<()> {
    if p == root { Err(AppError::BadRequest("That's the server's top folder".into())) } else { Ok(()) }
}

// ------------------------------------------------------------------- list

#[derive(Serialize)]
pub struct Entry {
    name: String,
    is_dir: bool,
    size: u64,
    /// Seconds since 1970.
    modified: u64,
}

pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
) -> AppResult<Json<Vec<Entry>>> {
    let root = server_root(&state, &user, &id).await?;
    let dir = resolve(&root, &q.path)?;
    if !dir.is_dir() {
        return Err(AppError::NotFound);
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let Ok(meta) = e.metadata() else { continue };
        out.push(Entry {
            name: e.file_name().to_string_lossy().into_owned(),
            is_dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0),
        });
    }
    // Folders first, then by name.
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(Json(out))
}

// ------------------------------------------------------------ read / write

#[derive(Serialize, Deserialize)]
pub struct TextFile {
    content: String,
}

pub async fn read_text(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
) -> AppResult<Json<TextFile>> {
    let root = server_root(&state, &user, &id).await?;
    let path = resolve(&root, &q.path)?;
    let meta = std::fs::metadata(&path).map_err(|_| AppError::NotFound)?;
    if meta.is_dir() {
        return Err(AppError::BadRequest("That's a folder".into()));
    }
    if meta.len() > MAX_EDIT_BYTES {
        return Err(AppError::BadRequest("This file is too big to edit here. Download it instead.".into()));
    }
    let bytes = tokio::fs::read(&path).await?;
    // A zero byte almost always means a binary file (images, jars, saves).
    if bytes.contains(&0) {
        return Err(AppError::BadRequest("This looks like a binary file. Download it instead.".into()));
    }
    let content = String::from_utf8(bytes)
        .map_err(|_| AppError::BadRequest("This file isn't plain text. Download it instead.".into()))?;
    Ok(Json(TextFile { content }))
}

pub async fn write_text(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
    Json(body): Json<TextFile>,
) -> AppResult<()> {
    let root = server_root(&state, &user, &id).await?;
    let path = resolve(&root, &q.path)?;
    not_root(&root, &path)?;
    if path.is_dir() {
        return Err(AppError::BadRequest("That's a folder".into()));
    }
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&path, body.content).await?;
    audit::log(&state, Some(&user.id), Some(&id), "file.write", &q.path).await;
    Ok(())
}

// --------------------------------------------------------- upload/download

/// Saves every file in a multipart form into the folder `?path=`. Files are
/// streamed to disk in chunks, so big mod packs don't fill the memory.
pub async fn upload(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
    mut form: Multipart,
) -> AppResult<Json<Vec<String>>> {
    let root = server_root(&state, &user, &id).await?;
    let dir = resolve(&root, &q.path)?;
    tokio::fs::create_dir_all(&dir).await?;
    let mut saved = Vec::new();
    while let Some(mut field) = form.next_field().await.map_err(|e| AppError::BadRequest(e.to_string()))? {
        let Some(name) = field.file_name().map(str::to_string) else { continue };
        // Only the file's own name, never a path the browser sends.
        let name = Path::new(&name.replace('\\', "/"))
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| AppError::BadRequest("Bad file name".into()))?;
        let target = resolve(&root, &format!("{}/{}", q.path, name))?;
        let mut file = tokio::fs::File::create(&target).await?;
        while let Some(chunk) = field.chunk().await.map_err(|e| AppError::BadRequest(e.to_string()))? {
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        saved.push(name);
    }
    audit::log(&state, Some(&user.id), Some(&id), "file.upload", &format!("{}: {}", q.path, saved.join(", "))).await;
    Ok(Json(saved))
}

pub async fn download(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
) -> AppResult<Response> {
    let root = server_root(&state, &user, &id).await?;
    let path = resolve(&root, &q.path)?;
    if !path.is_file() {
        return Err(AppError::NotFound);
    }
    let file = tokio::fs::File::open(&path).await?;
    let len = file.metadata().await?.len();
    let name = path.file_name().map(|n| n.to_string_lossy().replace('"', "")).unwrap_or_default();
    let body = Body::from_stream(tokio_util::io::ReaderStream::new(file));
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_LENGTH, len.to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
        ],
        body,
    )
        .into_response())
}

// ------------------------------------------------------ folders and moves

#[derive(Deserialize)]
pub struct PathBody {
    path: String,
}

pub async fn mkdir(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<PathBody>,
) -> AppResult<()> {
    let root = server_root(&state, &user, &id).await?;
    let path = resolve(&root, &body.path)?;
    tokio::fs::create_dir_all(path).await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Rename {
    from: String,
    to: String,
}

pub async fn rename(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<Rename>,
) -> AppResult<()> {
    let root = server_root(&state, &user, &id).await?;
    let from = resolve(&root, &body.from)?;
    let to = resolve(&root, &body.to)?;
    not_root(&root, &from)?;
    not_root(&root, &to)?;
    if to.exists() {
        return Err(AppError::Conflict("Something with that name already exists".into()));
    }
    tokio::fs::rename(&from, &to).await?;
    audit::log(&state, Some(&user.id), Some(&id), "file.rename", &format!("{} -> {}", body.from, body.to)).await;
    Ok(())
}

pub async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<PathQuery>,
) -> AppResult<()> {
    let root = server_root(&state, &user, &id).await?;
    let path = resolve(&root, &q.path)?;
    not_root(&root, &path)?;
    // symlink_metadata: delete a link itself, never what it points to.
    let meta = tokio::fs::symlink_metadata(&path).await.map_err(|_| AppError::NotFound)?;
    if meta.is_dir() {
        tokio::fs::remove_dir_all(&path).await?;
    } else {
        tokio::fs::remove_file(&path).await?;
    }
    audit::log(&state, Some(&user.id), Some(&id), "file.delete", &q.path).await;
    Ok(())
}

/// Unpacks a .zip next to itself, into a folder named after it.
pub async fn unzip(
    State(state): State<AppState>,
    user: CurrentUser,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<PathBody>,
) -> AppResult<Json<String>> {
    let root = server_root(&state, &user, &id).await?;
    let zip_path = resolve(&root, &body.path)?;
    if !zip_path.is_file() {
        return Err(AppError::NotFound);
    }
    let stem = zip_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "unzipped".into());
    let target = zip_path.with_file_name(&stem);
    let target_for_task = target.clone();
    // Unzipping is slow, blocking work, so run it off the async threads.
    // `extract` skips entries whose names would escape the target folder.
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let file = std::fs::File::open(&zip_path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        std::fs::create_dir_all(&target_for_task)?;
        archive.extract(&target_for_task)?;
        Ok(())
    })
    .await?
    .map_err(|e| AppError::BadRequest(format!("Couldn't unzip: {e}")))?;
    let rel = target.strip_prefix(&root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(stem);
    audit::log(&state, Some(&user.id), Some(&id), "file.unzip", &body.path).await;
    Ok(Json(rel))
}
