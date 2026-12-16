//! The suggestion box. Anyone signed in can send a game request, bug report
//! or idea, and follow its status. The owner sees everything, sets the status
//! and replies.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::auth::{CurrentUser, Role};
use crate::error::{AppError, AppResult};
use crate::{audit, AppState};

const KINDS: [&str; 4] = ["game", "bug", "idea", "other"];
const STATUSES: [&str; 5] = ["open", "planned", "in_progress", "done", "declined"];

/// One item in a list.
#[derive(Serialize, sqlx::FromRow)]
pub struct Item {
    id: String,
    kind: String,
    title: String,
    body: String,
    status: String,
    page: String,
    created_at: String,
    updated_at: String,
    user_id: String,
    author_name: String,
    author_avatar: Option<String>,
    comment_count: i64,
    /// Whether the newest reply came from the owner (shown as "New reply").
    last_reply_by_owner: bool,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Comment {
    id: String,
    body: String,
    created_at: String,
    user_id: String,
    author_name: String,
    author_avatar: Option<String>,
    author_role: String,
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    item: Item,
    comments: Vec<Comment>,
}

// Display name if set, otherwise the username; and the picture's address.
// A macro rather than a const so concat! can glue on the WHERE parts at
// compile time: sqlx then knows the SQL is fixed text, not built from input.
macro_rules! item_select { () => { "
    SELECT f.id, f.kind, f.title, f.body, f.status, f.page, f.created_at, f.updated_at, f.user_id,
           COALESCE(u.display_name, u.username) AS author_name,
           '/avatars/' || u.avatar AS author_avatar,
           (SELECT COUNT(*) FROM feedback_comments c WHERE c.feedback_id = f.id) AS comment_count,
           COALESCE((SELECT cu.role = 'owner' FROM feedback_comments c JOIN users cu ON cu.id = c.user_id
                     WHERE c.feedback_id = f.id ORDER BY c.created_at DESC LIMIT 1), 0) AS last_reply_by_owner
    FROM feedback f JOIN users u ON u.id = f.user_id" }; }

async fn load(state: &AppState, user: &CurrentUser, id: &str) -> AppResult<Item> {
    let item: Item = sqlx::query_as(concat!(item_select!(), " WHERE f.id = ?"))
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::NotFound)?;
    // People only see their own; the owner sees all.
    if user.role != Role::Owner && item.user_id != user.id {
        return Err(AppError::NotFound);
    }
    Ok(item)
}

/// GET /api/feedback: the owner gets everything, everyone else their own.
pub async fn list(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<Vec<Item>>> {
    let rows = if user.role == Role::Owner {
        sqlx::query_as(concat!(item_select!(), " ORDER BY f.updated_at DESC")).fetch_all(&state.db).await?
    } else {
        sqlx::query_as(concat!(item_select!(), " WHERE f.user_id = ? ORDER BY f.updated_at DESC"))
            .bind(&user.id)
            .fetch_all(&state.db)
            .await?
    };
    Ok(Json(rows))
}

/// GET /api/feedback/{id}: one item with its replies.
pub async fn get(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<Json<Detail>> {
    let item = load(&state, &user, &id).await?;
    let comments = sqlx::query_as(
        "SELECT c.id, c.body, c.created_at, c.user_id,
                COALESCE(u.display_name, u.username) AS author_name,
                '/avatars/' || u.avatar AS author_avatar, u.role AS author_role
         FROM feedback_comments c JOIN users u ON u.id = c.user_id
         WHERE c.feedback_id = ? ORDER BY c.created_at",
    )
    .bind(&id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(Detail { item, comments }))
}

#[derive(Deserialize)]
pub struct NewFeedback {
    kind: String,
    title: String,
    body: String,
    #[serde(default)]
    page: String,
}

fn check_len(what: &str, text: &str, min: usize, max: usize) -> AppResult<()> {
    let n = text.trim().chars().count();
    if n < min || n > max {
        return Err(AppError::BadRequest(format!("{what} needs {min} to {max} characters")));
    }
    Ok(())
}

/// POST /api/feedback
pub async fn create(State(state): State<AppState>, user: CurrentUser, Json(body): Json<NewFeedback>) -> AppResult<Json<Item>> {
    if !KINDS.contains(&body.kind.as_str()) {
        return Err(AppError::BadRequest("Pick what kind of feedback this is".into()));
    }
    check_len("The title", &body.title, 3, 120)?;
    check_len("The description", &body.body, 0, 5000)?;
    let page: String = body.page.chars().take(200).collect();

    let id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO feedback (id, user_id, kind, title, body, status, page, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 'open', ?, ?, ?)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&body.kind)
    .bind(body.title.trim())
    .bind(body.body.trim())
    .bind(&page)
    .bind(&now)
    .bind(&now)
    .execute(&state.db)
    .await?;
    audit::log(&state, Some(&user.id), None, "feedback.create", &body.kind).await;
    Ok(Json(load(&state, &user, &id).await?))
}

#[derive(Deserialize)]
pub struct StatusChange {
    status: String,
}

/// PATCH /api/feedback/{id}: owner only.
pub async fn set_status(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<StatusChange>,
) -> AppResult<Json<Item>> {
    user.require_owner()?;
    if !STATUSES.contains(&body.status.as_str()) {
        return Err(AppError::BadRequest("Unknown status".into()));
    }
    load(&state, &user, &id).await?;
    sqlx::query("UPDATE feedback SET status = ?, updated_at = ? WHERE id = ?")
        .bind(&body.status)
        .bind(Utc::now().to_rfc3339())
        .bind(&id)
        .execute(&state.db)
        .await?;
    Ok(Json(load(&state, &user, &id).await?))
}

#[derive(Deserialize)]
pub struct NewComment {
    body: String,
}

/// POST /api/feedback/{id}/comments: the owner, or whoever sent it.
pub async fn comment(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<NewComment>,
) -> AppResult<Json<Detail>> {
    load(&state, &user, &id).await?;
    check_len("A reply", &body.body, 1, 5000)?;
    let now = Utc::now().to_rfc3339();
    sqlx::query("INSERT INTO feedback_comments (id, feedback_id, user_id, body, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(&id)
        .bind(&user.id)
        .bind(body.body.trim())
        .bind(&now)
        .execute(&state.db)
        .await?;
    // Bumps it to the top of the lists.
    sqlx::query("UPDATE feedback SET updated_at = ? WHERE id = ?").bind(&now).bind(&id).execute(&state.db).await?;
    get(State(state), user, Path(id)).await
}

/// DELETE /api/feedback/{id}: owner only.
pub async fn delete(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    user.require_owner()?;
    sqlx::query("DELETE FROM feedback WHERE id = ?").bind(&id).execute(&state.db).await?;
    audit::log(&state, Some(&user.id), None, "feedback.delete", &id).await;
    Ok(())
}
