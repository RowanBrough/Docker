//! Site-wide settings the owner can change from the web page.
//!
//! For now that's the address players type into their game. Without it the
//! page shows whatever address the dashboard was opened on, which is wrong
//! when you open it as localhost, or when the dashboard sits behind a proxy
//! (Cloudflare's orange cloud, for example) that only carries web traffic.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::{audit, AppState};

#[derive(Serialize, Deserialize, Default)]
pub struct SiteSettings {
    /// Domain or IP players connect to, e.g. "play.example.com".
    /// Empty means "use the address the dashboard was opened on".
    pub game_host: String,
    /// Where people open the dashboard from outside, e.g.
    /// "https://panel.example.com". Used for invite and reset links.
    /// Empty means "the address the page was opened on".
    #[serde(default)]
    pub dashboard_url: String,
}

/// What PUT /api/site accepts: send only the fields you're changing.
#[derive(Deserialize)]
pub struct SiteUpdate {
    game_host: Option<String>,
    dashboard_url: Option<String>,
}

async fn get_value(state: &AppState, key: &str) -> AppResult<String> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await?;
    Ok(row.map(|(v,)| v).unwrap_or_default())
}

/// Turns things people paste ("https://play.example.com/", "play.example.com:25565")
/// into a bare host name, and refuses anything that isn't one.
fn clean_host(input: &str) -> AppResult<String> {
    let mut h = input.trim();
    for prefix in ["https://", "http://"] {
        if let Some(rest) = h.strip_prefix(prefix) {
            h = rest;
        }
    }
    let h = h.split('/').next().unwrap_or("");
    // Drop a port, but keep IPv6 addresses like [2001:db8::1] whole.
    let h = if h.starts_with('[') {
        h.split(']').next().map(|s| format!("{s}]")).unwrap_or_default()
    } else {
        h.split(':').next().unwrap_or("").to_string()
    };
    let h = h.to_ascii_lowercase();
    let ok = h.len() <= 253
        && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !ok {
        return Err(AppError::BadRequest("That doesn't look like a domain name or IP address".into()));
    }
    Ok(h)
}

/// GET /api/site: anyone signed in (players need the address too).
pub async fn get(State(state): State<AppState>, _user: CurrentUser) -> AppResult<Json<SiteSettings>> {
    Ok(Json(SiteSettings {
        game_host: get_value(&state, "game_host").await?,
        dashboard_url: get_value(&state, "dashboard_url").await?,
    }))
}

/// PUT /api/site: owner only.
pub async fn set(State(state): State<AppState>, user: CurrentUser, Json(body): Json<SiteUpdate>) -> AppResult<Json<SiteSettings>> {
    user.require_owner()?;
    if let Some(h) = body.game_host {
        let host = clean_host(&h)?;
        put_value(&state, "game_host", &host).await?;
        audit::log(&state, Some(&user.id), None, "site.game_host", &host).await;
    }
    if let Some(u) = body.dashboard_url {
        let url = clean_url(&u)?;
        put_value(&state, "dashboard_url", &url).await?;
        audit::log(&state, Some(&user.id), None, "site.dashboard_url", &url).await;
    }
    get(State(state), user).await
}

/// "panel.example.com/" -> "https://panel.example.com". Keeps a port and
/// http:// if given. Empty stays empty.
fn clean_url(input: &str) -> AppResult<String> {
    let t = input.trim();
    if t.is_empty() {
        return Ok(String::new());
    }
    let (scheme, rest) = if let Some(r) = t.strip_prefix("http://") {
        ("http", r)
    } else {
        ("https", t.strip_prefix("https://").unwrap_or(t))
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let ok = !host_port.is_empty()
        && host_port.len() <= 260
        && host_port.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    if !ok {
        return Err(AppError::BadRequest("That doesn't look like a web address, e.g. https://panel.example.com".into()));
    }
    Ok(format!("{scheme}://{host_port}"))
}

async fn put_value(state: &AppState, key: &str, value: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(value)
        .execute(&state.db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{clean_host, clean_url};

    #[test]
    fn cleans_dashboard_url() {
        assert_eq!(clean_url("panel.Example.com/").unwrap(), "https://panel.example.com");
        assert_eq!(clean_url("http://192.168.0.10:8090/users").unwrap(), "http://192.168.0.10:8090");
        assert_eq!(clean_url("  ").unwrap(), "");
        assert!(clean_url("https://bad host").is_err());
    }

    #[test]
    fn cleans_pasted_addresses() {
        assert_eq!(clean_host("https://Play.Example.com/").unwrap(), "play.example.com");
        assert_eq!(clean_host("play.example.com:25565").unwrap(), "play.example.com");
        assert_eq!(clean_host("203.0.113.7").unwrap(), "203.0.113.7");
        assert_eq!(clean_host("[2001:db8::1]:27015").unwrap(), "[2001:db8::1]");
        assert_eq!(clean_host("").unwrap(), "");
        assert!(clean_host("evil.com\"><script>").is_err());
    }
}
