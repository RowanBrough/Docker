//! Your own profile: display name, picture and password.

use axum::extract::{Multipart, State};
use axum::Json;
use serde::Deserialize;

use crate::auth::{self, CurrentUser};
use crate::error::{AppError, AppResult};
use crate::{audit, AppState};

/// Pictures bigger than this are refused. Plenty for a profile photo.
const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
pub struct ProfileUpdate {
    display_name: String,
}

/// PUT /api/me/profile
pub async fn update(State(state): State<AppState>, user: CurrentUser, Json(body): Json<ProfileUpdate>) -> AppResult<Json<CurrentUser>> {
    let name = body.display_name.trim();
    if name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(AppError::BadRequest("Display names are up to 40 characters".into()));
    }
    // Empty means "just use my username".
    let value = (!name.is_empty()).then_some(name);
    sqlx::query("UPDATE users SET display_name = ? WHERE id = ?")
        .bind(value)
        .bind(&user.id)
        .execute(&state.db)
        .await?;
    Ok(Json(auth::load_user(&state, &user.id).await?))
}

/// Works out the picture type from its first bytes, not its name, so a
/// renamed web page can't pose as a picture. Returns the file extension.
fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

fn avatar_dir(state: &AppState) -> std::path::PathBuf {
    state.cfg.data_dir.join("avatars")
}

async fn current_file(state: &AppState, user_id: &str) -> AppResult<Option<String>> {
    let (file,): (Option<String>,) = sqlx::query_as("SELECT avatar FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;
    Ok(file)
}

/// POST /api/me/avatar (multipart, one file)
pub async fn upload_avatar(State(state): State<AppState>, user: CurrentUser, mut form: Multipart) -> AppResult<Json<CurrentUser>> {
    let mut data = Vec::new();
    if let Some(mut field) = form.next_field().await.map_err(|e| AppError::BadRequest(e.to_string()))? {
        while let Some(chunk) = field.chunk().await.map_err(|e| AppError::BadRequest(e.to_string()))? {
            data.extend_from_slice(&chunk);
            if data.len() > MAX_AVATAR_BYTES {
                return Err(AppError::BadRequest("Pictures can be up to 2 MB".into()));
            }
        }
    }
    let ext = image_kind(&data).ok_or_else(|| AppError::BadRequest("Use a PNG, JPG, GIF or WebP picture".into()))?;

    let dir = avatar_dir(&state);
    tokio::fs::create_dir_all(&dir).await?;
    // A new random name each time, so browsers don't show an old cached copy.
    let file = format!("{}.{ext}", auth::random_token());
    tokio::fs::write(dir.join(&file), &data).await?;

    let old = current_file(&state, &user.id).await?;
    sqlx::query("UPDATE users SET avatar = ? WHERE id = ?").bind(&file).bind(&user.id).execute(&state.db).await?;
    if let Some(old) = old {
        let _ = tokio::fs::remove_file(dir.join(old)).await;
    }
    Ok(Json(auth::load_user(&state, &user.id).await?))
}

/// DELETE /api/me/avatar
pub async fn remove_avatar(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<CurrentUser>> {
    if let Some(old) = current_file(&state, &user.id).await? {
        let _ = tokio::fs::remove_file(avatar_dir(&state).join(old)).await;
    }
    sqlx::query("UPDATE users SET avatar = NULL WHERE id = ?").bind(&user.id).execute(&state.db).await?;
    Ok(Json(auth::load_user(&state, &user.id).await?))
}

#[derive(Deserialize)]
pub struct PasswordChange {
    current: String,
    new: String,
}

/// PUT /api/me/password
pub async fn change_password(State(state): State<AppState>, user: CurrentUser, Json(body): Json<PasswordChange>) -> AppResult<()> {
    let (hash,): (String,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = ?")
        .bind(&user.id)
        .fetch_one(&state.db)
        .await?;
    if !auth::verify_password(&body.current, &hash) {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        return Err(AppError::BadRequest("Your current password is wrong".into()));
    }
    if body.new.len() < 8 {
        return Err(AppError::BadRequest("Passwords need at least 8 characters".into()));
    }
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(auth::hash_password(&body.new)?)
        .bind(&user.id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), None, "user.password", "").await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::image_kind;

    #[test]
    fn recognises_pictures_by_content() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(image_kind(b"\xFF\xD8\xFF\xE0...."), Some("jpg"));
        assert_eq!(image_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_kind(b"<svg onload=alert(1)>"), None);
        assert_eq!(image_kind(b""), None);
    }
}
