//! One error type for every HTTP handler.
//!
//! Handlers return `Result<T, AppError>`. Thanks to the `From` impls below,
//! the `?` operator turns database, Docker and other errors into an
//! `AppError::Internal` automatically, and `IntoResponse` turns any
//! `AppError` into a JSON reply like `{"error": "..."}`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict(String),
    Internal(anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "Please sign in".into()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "You don't have permission to do that".into()),
            AppError::NotFound => (StatusCode::NOT_FOUND, "Not found".into()),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m),
            AppError::Internal(e) => {
                // Log the details, but don't leak them to the browser.
                tracing::error!("internal error: {e:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server".into())
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

// Any error type that anyhow understands can become an internal error.
impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        AppError::Internal(e.into())
    }
}
