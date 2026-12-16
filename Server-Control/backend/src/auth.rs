//! Accounts, sign-in sessions, invites and roles.

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::Json;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::{audit, AppState};

pub const SESSION_COOKIE: &str = "sc_session";
const SESSION_DAYS: i64 = 14;
const INVITE_DAYS: i64 = 7;

/// The three roles from the spec. Stored in the database as lowercase text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Creator,
    Player,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Creator => "creator",
            Role::Player => "player",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "owner" => Some(Role::Owner),
            "creator" => Some(Role::Creator),
            "player" => Some(Role::Player),
            _ => None,
        }
    }
}

/// The signed-in user. Add `user: CurrentUser` to a handler's arguments and
/// axum will run `from_request_parts` below first; if nobody is signed in the
/// handler never runs and the browser gets a 401.
#[derive(Debug, Clone, Serialize)]
pub struct CurrentUser {
    pub id: String,
    pub username: String,
    pub role: Role,
    /// What to call them on screen; falls back to the username.
    pub display_name: Option<String>,
    /// e.g. "/avatars/abc.png", or None for the initials circle.
    pub avatar_url: Option<String>,
    /// Features the owner switched off for this person (creators only).
    pub disabled_features: Vec<String>,
}

/// Creator features the owner can switch off per person.
pub const FEATURES: [&str; 6] = ["files", "console", "edit", "delete", "backups", "invites"];

impl CurrentUser {
    /// False if the owner switched this feature off for them.
    pub fn has_feature(&self, feature: &str) -> bool {
        self.role == Role::Owner || !self.disabled_features.iter().any(|f| f == feature)
    }
}

/// Features switched off for every creator who follows the default.
pub async fn default_disabled(state: &AppState) -> AppResult<String> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM settings WHERE key = 'default_disabled_features'")
        .fetch_optional(&state.db)
        .await?;
    Ok(row.map(|(v,)| v).unwrap_or_default())
}

/// Checks a list of feature names against FEATURES.
pub fn check_features(list: &[String]) -> AppResult<()> {
    match list.iter().find(|f| !FEATURES.contains(&f.as_str())) {
        Some(bad) => Err(AppError::BadRequest(format!("Unknown feature {bad}"))),
        None => Ok(()),
    }
}

/// "/avatars/<file>" for a stored picture name.
pub fn avatar_url(file: Option<String>) -> Option<String> {
    file.map(|f| format!("/avatars/{f}"))
}

/// Loads a user by id in the shape the web page uses.
pub async fn load_user(state: &AppState, id: &str) -> AppResult<CurrentUser> {
    #[allow(clippy::type_complexity)]
    let (id, username, role, display_name, avatar, disabled, suspended, own_features): (
        String, String, String, Option<String>, Option<String>, String, bool, bool,
    ) = sqlx::query_as(
        "SELECT id, username, role, display_name, avatar, disabled_features, suspended, features_override FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::Unauthorized)?;
    if suspended {
        return Err(AppError::Unauthorized);
    }
    let role = Role::parse(&role).ok_or(AppError::Unauthorized)?;
    let disabled = if own_features { disabled } else { default_disabled(state).await? };
    let disabled_features = split_list(&disabled);
    Ok(CurrentUser { id, username, role, display_name, avatar_url: avatar_url(avatar), disabled_features })
}

/// "a,b" -> ["a", "b"]
pub fn split_list(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}


impl CurrentUser {
    pub fn require_owner(&self) -> AppResult<()> {
        if self.role == Role::Owner { Ok(()) } else { Err(AppError::Forbidden) }
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar.get(SESSION_COOKIE).ok_or(AppError::Unauthorized)?.value().to_string();

        let row: Option<(String,)> =
            sqlx::query_as("SELECT user_id FROM sessions WHERE token = ? AND expires_at > ?")
                .bind(&token)
                .bind(Utc::now().to_rfc3339())
                .fetch_optional(&state.db)
                .await?;
        let (user_id,) = row.ok_or(AppError::Unauthorized)?;
        load_user(state, &user_id).await
    }
}

/// A long random token. Two v4 UUIDs give 244 random bits from the OS.
pub fn random_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|e| anyhow::anyhow!("hashing failed: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    Argon2::default().verify_password(password.as_bytes(), hash).is_ok()
}

fn validate_credentials(username: &str, password: &str) -> AppResult<()> {
    let ok_name = (3..=32).contains(&username.len())
        && username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !ok_name {
        return Err(AppError::BadRequest(
            "Usernames are 3 to 32 letters, numbers, dashes or underscores".into(),
        ));
    }
    if password.len() < 8 {
        return Err(AppError::BadRequest("Passwords need at least 8 characters".into()));
    }
    Ok(())
}

async fn create_user(state: &AppState, username: &str, password: &str, role: Role) -> AppResult<String> {
    validate_credentials(username, password)?;
    let id = uuid::Uuid::new_v4().to_string();
    let result = sqlx::query("INSERT INTO users (id, username, password_hash, role, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(username)
        .bind(hash_password(password)?)
        .bind(role.as_str())
        .bind(Utc::now().to_rfc3339())
        .execute(&state.db)
        .await;
    match result {
        Ok(_) => Ok(id),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            Err(AppError::Conflict("That username is taken".into()))
        }
        Err(e) => Err(e.into()),
    }
}

/// Creates a session row and returns a cookie jar holding its token.
async fn start_session(state: &AppState, jar: CookieJar, user_id: &str) -> AppResult<CookieJar> {
    let token = random_token();
    sqlx::query("INSERT INTO sessions (token, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(&token)
        .bind(user_id)
        .bind((Utc::now() + Duration::days(SESSION_DAYS)).to_rfc3339())
        .execute(&state.db)
        .await?;

    let cookie = Cookie::build((SESSION_COOKIE, token))
        .path("/")
        .http_only(true) // JavaScript can't read it, which blunts XSS
        .same_site(SameSite::Strict)
        .secure(state.cfg.secure_cookies)
        .max_age(time::Duration::days(SESSION_DAYS))
        .build();
    Ok(jar.add(cookie))
}

// ---------------------------------------------------------------- handlers

#[derive(Serialize)]
pub struct StatusResponse {
    needs_setup: bool,
}

/// Public. Tells the web page whether to show the first-run setup screen.
pub async fn status(State(state): State<AppState>) -> AppResult<Json<StatusResponse>> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users").fetch_one(&state.db).await?;
    Ok(Json(StatusResponse { needs_setup: count == 0 }))
}

#[derive(Deserialize)]
pub struct Credentials {
    username: String,
    password: String,
}

/// First run only: creates the owner account and signs it in.
pub async fn setup(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<Credentials>,
) -> AppResult<(CookieJar, Json<CurrentUser>)> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users").fetch_one(&state.db).await?;
    if count > 0 {
        return Err(AppError::Conflict("Setup has already been done".into()));
    }
    let id = create_user(&state, &body.username, &body.password, Role::Owner).await?;
    audit::log(&state, Some(&id), None, "setup", "created owner account").await;
    let jar = start_session(&state, jar, &id).await?;
    Ok((jar, Json(load_user(&state, &id).await?)))
}

pub async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<Credentials>,
) -> AppResult<(CookieJar, Json<CurrentUser>)> {
    let row: Option<(String, String, String, String)> =
        sqlx::query_as("SELECT id, username, password_hash, role FROM users WHERE username = ?")
            .bind(&body.username)
            .fetch_optional(&state.db)
            .await?;

    // Same message whether the user exists or not, so names can't be probed.
    let bad = || AppError::BadRequest("Wrong username or password".into());
    let (id, _username, hash, role) = row.ok_or_else(bad)?;
    if !verify_password(&body.password, &hash) {
        // A small delay makes password guessing slower.
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        return Err(bad());
    }
    Role::parse(&role).ok_or_else(bad)?;
    let (suspended,): (bool,) = sqlx::query_as("SELECT suspended FROM users WHERE id = ?").bind(&id).fetch_one(&state.db).await?;
    if suspended {
        return Err(AppError::BadRequest("This account is suspended. Ask the owner to turn it back on.".into()));
    }
    let jar = start_session(&state, jar, &id).await?;
    Ok((jar, Json(load_user(&state, &id).await?)))
}

pub async fn logout(State(state): State<AppState>, jar: CookieJar) -> AppResult<CookieJar> {
    if let Some(c) = jar.get(SESSION_COOKIE) {
        sqlx::query("DELETE FROM sessions WHERE token = ?").bind(c.value()).execute(&state.db).await?;
    }
    Ok(jar.remove(Cookie::build(SESSION_COOKIE).path("/").build()))
}

pub async fn me(user: CurrentUser) -> Json<CurrentUser> {
    Json(user)
}

// ----------------------------------------------------------------- invites

#[derive(Deserialize)]
pub struct NewInvite {
    role: Role,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Invite {
    token: String,
    role: String,
    expires_at: String,
}

/// An invite in the Users list, with who made it.
#[derive(Serialize, sqlx::FromRow)]
pub struct InviteRow {
    token: String,
    role: String,
    expires_at: String,
    created_by: String,
    created_by_name: Option<String>,
}

impl CurrentUser {
    /// Owners and creators can invite people and look after them.
    pub fn require_inviter(&self) -> AppResult<()> {
        if matches!(self.role, Role::Owner | Role::Creator) { Ok(()) } else { Err(AppError::Forbidden) }
    }
}

/// The owner can manage anyone else. A creator can manage the people they
/// invited, as long as those people aren't the owner.
async fn require_manager_of(state: &AppState, user: &CurrentUser, target: &str) -> AppResult<()> {
    if user.role == Role::Owner {
        return Ok(());
    }
    user.require_inviter()?;
    let row: Option<(String, Option<String>)> = sqlx::query_as("SELECT role, invited_by FROM users WHERE id = ?")
        .bind(target)
        .fetch_optional(&state.db)
        .await?;
    match row {
        Some((role, Some(by))) if by == user.id && role != Role::Owner.as_str() => Ok(()),
        Some(_) => Err(AppError::Forbidden),
        None => Err(AppError::NotFound),
    }
}

pub async fn create_invite(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<NewInvite>,
) -> AppResult<Json<Invite>> {
    user.require_inviter()?;
    if !user.has_feature("invites") {
        return Err(AppError::BadRequest("The owner has turned off invites for your account".into()));
    }
    if body.role == Role::Owner {
        return Err(AppError::BadRequest("There can only be one owner".into()));
    }
    let invite = Invite {
        token: random_token(),
        role: body.role.as_str().into(),
        expires_at: (Utc::now() + Duration::days(INVITE_DAYS)).to_rfc3339(),
    };
    sqlx::query("INSERT INTO invites (token, role, created_by, expires_at) VALUES (?, ?, ?, ?)")
        .bind(&invite.token)
        .bind(&invite.role)
        .bind(&user.id)
        .bind(&invite.expires_at)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), None, "invite.create", &invite.role).await;
    Ok(Json(invite))
}

/// Unused, unexpired invites: all of them for the owner, their own for a creator.
pub async fn list_invites(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<Vec<InviteRow>>> {
    user.require_inviter()?;
    let mine_only = if user.role == Role::Owner { None } else { Some(user.id.clone()) };
    let rows = sqlx::query_as(
        "SELECT i.token, i.role, i.expires_at, i.created_by, COALESCE(NULLIF(u.display_name, ''), u.username) AS created_by_name
         FROM invites i LEFT JOIN users u ON u.id = i.created_by
         WHERE i.used_by IS NULL AND i.expires_at > ?1 AND (?2 IS NULL OR i.created_by = ?2)
         ORDER BY i.expires_at DESC",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(mine_only)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

pub async fn delete_invite(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(token): Path<String>,
) -> AppResult<()> {
    user.require_inviter()?;
    // Creators can only take back their own links.
    let mine_only = if user.role == Role::Owner { None } else { Some(user.id.clone()) };
    sqlx::query("DELETE FROM invites WHERE token = ?1 AND (?2 IS NULL OR created_by = ?2)")
        .bind(token)
        .bind(mine_only)
        .execute(&state.db)
        .await?;
    Ok(())
}

/// Public. Lets the sign-up page check an invite link before showing the form.
pub async fn check_invite(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Json<Invite>> {
    let invite: Option<Invite> = sqlx::query_as(
        "SELECT token, role, expires_at FROM invites WHERE token = ? AND used_by IS NULL AND expires_at > ?",
    )
    .bind(token)
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&state.db)
    .await?;
    invite.map(Json).ok_or(AppError::NotFound)
}

#[derive(Deserialize)]
pub struct Register {
    token: String,
    username: String,
    password: String,
}

/// Public. Creates an account from an invite link and signs it in.
pub async fn register(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<Register>,
) -> AppResult<(CookieJar, Json<CurrentUser>)> {
    let Json(invite) = check_invite(State(state.clone()), Path(body.token.clone())).await
        .map_err(|_| AppError::BadRequest("This invite link is invalid or has expired".into()))?;
    let role = Role::parse(&invite.role).ok_or(AppError::NotFound)?;
    let id = create_user(&state, &body.username, &body.password, role).await?;
    sqlx::query("UPDATE invites SET used_by = ? WHERE token = ?")
        .bind(&id)
        .bind(&body.token)
        .execute(&state.db)
        .await?;
    sqlx::query("UPDATE users SET invited_by = (SELECT created_by FROM invites WHERE token = ?) WHERE id = ?")
        .bind(&body.token)
        .bind(&id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&id), None, "register", role.as_str()).await;
    let jar = start_session(&state, jar, &id).await?;
    Ok((jar, Json(load_user(&state, &id).await?)))
}

// ------------------------------------------------------------------- users

#[derive(Serialize, sqlx::FromRow)]
pub struct UserRow {
    id: String,
    username: String,
    role: String,
    created_at: String,
    display_name: Option<String>,
    avatar: Option<String>,
    /// Personal overrides (null = use the default for creators).
    max_servers: Option<i64>,
    max_running: Option<i64>,
    /// How many servers they own.
    server_count: i64,
    /// What's switched off for them now (their own setting or the default).
    disabled_features: String,
    /// True when they have their own switches instead of the default.
    features_override: bool,
    suspended: bool,
    /// Browsers currently signed in.
    sessions: i64,
    invited_by: Option<String>,
    invited_by_name: Option<String>,
    /// Whether the person asking may change this account.
    #[sqlx(default)]
    can_manage: bool,
}

/// Everyone can list users (creators need it to add players to servers).
/// The owner can change anyone; a creator only the people they invited.
/// Account details are left out for people the asker can't manage.
pub async fn list_users(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<Vec<UserRow>>> {
    let mut rows: Vec<UserRow> = sqlx::query_as(
        "SELECT u.id, u.username, u.role, u.created_at, u.display_name, '/avatars/' || u.avatar AS avatar, u.max_servers, u.max_running,
                (SELECT COUNT(*) FROM servers s WHERE s.owner_id = u.id) AS server_count,
                CASE WHEN u.features_override THEN u.disabled_features
                     ELSE COALESCE((SELECT value FROM settings WHERE key = 'default_disabled_features'), '') END AS disabled_features,
                u.features_override, u.suspended,
                (SELECT COUNT(*) FROM sessions x WHERE x.user_id = u.id AND x.expires_at > datetime('now')) AS sessions,
                u.invited_by, COALESCE(NULLIF(b.display_name, ''), b.username) AS invited_by_name
         FROM users u LEFT JOIN users b ON b.id = u.invited_by ORDER BY u.username",
    )
        .fetch_all(&state.db)
        .await?;
    for r in &mut rows {
        r.can_manage = r.id != user.id
            && r.role != Role::Owner.as_str()
            && (user.role == Role::Owner || (user.role == Role::Creator && r.invited_by.as_deref() == Some(user.id.as_str())));
        if !r.can_manage && user.role != Role::Owner && r.id != user.id {
            r.sessions = 0;
            r.suspended = false;
            r.disabled_features = String::new();
            r.max_servers = None;
            r.max_running = None;
        }
    }
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct RoleChange {
    role: Role,
}

pub async fn change_role(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Json(body): Json<RoleChange>,
) -> AppResult<()> {
    require_manager_of(&state, &user, &id).await?;
    if id == user.id || body.role == Role::Owner {
        return Err(AppError::BadRequest("The owner role can't be moved or removed".into()));
    }
    sqlx::query("UPDATE users SET role = ? WHERE id = ?")
        .bind(body.role.as_str())
        .bind(&id)
        .execute(&state.db)
        .await?;
    audit::log(&state, Some(&user.id), None, "user.role", &format!("{} -> {}", audit::who(&state, &id).await, body.role.as_str())).await;
    Ok(())
}

pub async fn delete_user(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    require_manager_of(&state, &user, &id).await?;
    if id == user.id {
        return Err(AppError::BadRequest("You can't delete the owner account".into()));
    }
    let (owned,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM servers WHERE owner_id = ?")
        .bind(&id)
        .fetch_one(&state.db)
        .await?;
    if owned > 0 {
        return Err(AppError::Conflict("Delete or hand over this user's servers first".into()));
    }
    let name = audit::who(&state, &id).await;
    sqlx::query("DELETE FROM users WHERE id = ?").bind(&id).execute(&state.db).await?;
    audit::log(&state, Some(&user.id), None, "user.delete", &name).await;
    Ok(())
}

// ------------------------------------------------------- account controls

async fn end_sessions(state: &AppState, user_id: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = ?").bind(user_id).execute(&state.db).await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Suspend {
    suspended: bool,
}

/// PUT /api/users/{id}/suspend: the owner, or the creator who invited them.
/// Also signs them out everywhere.
pub async fn suspend(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>, Json(body): Json<Suspend>) -> AppResult<()> {
    require_manager_of(&state, &user, &id).await?;
    if id == user.id {
        return Err(AppError::BadRequest("You can't suspend your own account".into()));
    }
    sqlx::query("UPDATE users SET suspended = ? WHERE id = ?").bind(body.suspended).bind(&id).execute(&state.db).await?;
    if body.suspended {
        end_sessions(&state, &id).await?;
    }
    audit::log(&state, Some(&user.id), None, if body.suspended { "user.suspend" } else { "user.unsuspend" }, &audit::who(&state, &id).await).await;
    Ok(())
}

/// POST /api/users/{id}/signout: the owner, or the creator who invited them.
pub async fn force_signout(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<()> {
    require_manager_of(&state, &user, &id).await?;
    end_sessions(&state, &id).await?;
    audit::log(&state, Some(&user.id), None, "user.signout", &audit::who(&state, &id).await).await;
    Ok(())
}

#[derive(Deserialize)]
pub struct Features {
    /// null = follow the default for creators.
    disabled: Option<Vec<String>>,
}

/// PUT /api/users/{id}/features: owner only.
pub async fn set_features(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>, Json(body): Json<Features>) -> AppResult<()> {
    user.require_owner()?;
    let (own, value) = match &body.disabled {
        Some(list) => {
            check_features(list)?;
            (true, list.join(","))
        }
        None => (false, String::new()),
    };
    sqlx::query("UPDATE users SET disabled_features = ?, features_override = ? WHERE id = ?")
        .bind(&value)
        .bind(own)
        .bind(&id)
        .execute(&state.db)
        .await?;
    let effective = if own { value.clone() } else { default_disabled(&state).await? };
    // Switching invites off also cancels the links they already sent.
    if split_list(&effective).iter().any(|f| f == "invites") {
        sqlx::query("DELETE FROM invites WHERE created_by = ? AND used_by IS NULL").bind(&id).execute(&state.db).await?;
    }
    audit::log(&state, Some(&user.id), None, "user.features", &format!("{}: {}", audit::who(&state, &id).await, if own { format!("off={value}") } else { "default".into() })).await;
    Ok(())
}

#[derive(Serialize)]
pub struct ResetLink {
    token: String,
    expires_at: String,
}

/// POST /api/users/{id}/reset: the owner, or the creator who invited them.
/// Makes a one-time link, valid for a day, that lets the person pick a new
/// password. Signs them out too.
pub async fn create_reset(State(state): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> AppResult<Json<ResetLink>> {
    require_manager_of(&state, &user, &id).await?;
    let token = random_token();
    let expires_at = (Utc::now() + Duration::hours(24)).to_rfc3339();
    sqlx::query("INSERT INTO password_resets (token, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(&token)
        .bind(&id)
        .bind(&expires_at)
        .execute(&state.db)
        .await?;
    end_sessions(&state, &id).await?;
    audit::log(&state, Some(&user.id), None, "user.reset_link", &audit::who(&state, &id).await).await;
    Ok(Json(ResetLink { token, expires_at }))
}

async fn reset_user(state: &AppState, token: &str) -> AppResult<(String, String)> {
    sqlx::query_as(
        "SELECT u.id, u.username FROM password_resets r JOIN users u ON u.id = r.user_id
         WHERE r.token = ? AND r.used = 0 AND r.expires_at > ?",
    )
    .bind(token)
    .bind(Utc::now().to_rfc3339())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::BadRequest("This reset link is invalid, used or expired".into()))
}

#[derive(Serialize)]
pub struct ResetCheck {
    username: String,
}

/// GET /api/reset/{token}: public. Says whose password the link resets.
pub async fn check_reset(State(state): State<AppState>, Path(token): Path<String>) -> AppResult<Json<ResetCheck>> {
    let (_, username) = reset_user(&state, &token).await?;
    Ok(Json(ResetCheck { username }))
}

#[derive(Deserialize)]
pub struct DoReset {
    token: String,
    password: String,
}

/// POST /api/reset: public. Sets the new password and signs them in.
pub async fn do_reset(State(state): State<AppState>, jar: CookieJar, Json(body): Json<DoReset>) -> AppResult<(CookieJar, Json<CurrentUser>)> {
    let (id, username) = reset_user(&state, &body.token).await?;
    validate_credentials(&username, &body.password)?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(hash_password(&body.password)?)
        .bind(&id)
        .execute(&state.db)
        .await?;
    sqlx::query("UPDATE password_resets SET used = 1 WHERE token = ?").bind(&body.token).execute(&state.db).await?;
    end_sessions(&state, &id).await?;
    audit::log(&state, Some(&id), None, "user.password_reset", "").await;
    let jar = start_session(&state, jar, &id).await?;
    Ok((jar, Json(load_user(&state, &id).await?)))
}
