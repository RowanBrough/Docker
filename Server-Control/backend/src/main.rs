//! Server Control Centre: a web dashboard for running game servers in Docker.
//!
//! This file wires everything together: it reads the config, opens the
//! database, connects to Docker, loads templates, and lists every URL.

mod audit;
mod auth;
mod config;
mod console;
mod docker;
mod error;
mod files;
mod limits;
mod backups;
mod feedback;
mod players;
mod profile;
mod site;
mod stats;
mod servers;
mod templates;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, post};
use axum::Router;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use tokio::sync::{Mutex, RwLock};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::templates::Template;

/// Shared by every request. Cloning is cheap: everything inside is a handle
/// or wrapped in `Arc`.
#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub docker: bollard::Docker,
    pub cfg: Arc<Config>,
    pub templates: Arc<RwLock<HashMap<String, Template>>>,
    pub http: reqwest::Client,
    pub option_cache: Arc<Mutex<HashMap<String, (Instant, Vec<String>)>>>,
    /// Held while picking host ports for a new server.
    pub create_lock: Arc<Mutex<()>>,
    /// Latest CPU, memory and disk numbers, refreshed in the background.
    pub stats: Arc<RwLock<stats::StatsCache>>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "server_control=info,tower_http=warn".into()),
        )
        .init();

    let cfg = Config::from_env()?;
    tracing::info!(?cfg, "starting");

    // SQLite database in the data folder, created on first run.
    let db_opts = SqliteConnectOptions::new()
        .filename(cfg.data_dir.join("server-control.db"))
        .create_if_missing(true)
        .foreign_keys(true);
    let db = SqlitePoolOptions::new().max_connections(8).connect_with(db_opts).await?;
    sqlx::migrate!("./migrations").run(&db).await?;

    // Uses /var/run/docker.sock on Linux, or the named pipe on Windows.
    let docker = bollard::Docker::connect_with_local_defaults()?;
    match docker.version().await {
        Ok(v) => tracing::info!("connected to Docker {}", v.version.unwrap_or_default()),
        Err(e) => tracing::warn!("Docker is not reachable yet: {e}"),
    }
    if let Err(e) = docker::ensure_network(&docker, &cfg.network).await {
        tracing::warn!("{e:#}");
    }

    let state = AppState {
        templates: Arc::new(RwLock::new(templates::load_all(&cfg.templates_dir))),
        db,
        docker,
        http: reqwest::Client::builder().user_agent("server-control").build()?,
        option_cache: Arc::default(),
        create_lock: Arc::default(),
        stats: Arc::default(),
        cfg: Arc::new(cfg),
    };

    let api = Router::new()
        .route("/status", get(auth::status))
        .route("/setup", post(auth::setup))
        .route("/login", post(auth::login))
        .route("/logout", post(auth::logout))
        .route("/me", get(auth::me))
        .route("/register", post(auth::register))
        .route("/invites", get(auth::list_invites).post(auth::create_invite))
        .route("/invites/{token}", get(auth::check_invite).delete(auth::delete_invite))
        .route("/users", get(auth::list_users))
        .route("/users/{id}/limits", axum::routing::put(limits::set_user))
        .route("/limits", get(limits::get_defaults).put(limits::set_defaults))
        .route("/me/limits", get(limits::mine))
        .route("/stats", get(stats::get))
        .route("/site", get(site::get).put(site::set))
        .route("/me/profile", axum::routing::put(profile::update))
        .route("/me/password", axum::routing::put(profile::change_password))
        .route("/me/avatar", post(profile::upload_avatar).delete(profile::remove_avatar))
        .route("/feedback", get(feedback::list).post(feedback::create))
        .route("/audit", get(audit::list))
        .route("/backup-settings", get(backups::get_settings).put(backups::set_settings))
        .route("/servers/{id}/backups", get(backups::list).post(backups::create_now))
        .route("/servers/{id}/backups/{name}", get(backups::download).delete(backups::delete))
        .route("/servers/{id}/backups/{name}/restore", post(backups::restore))
        .route("/servers/{id}/command", post(servers::command))
        .route("/servers/{id}/members/{user_id}/perms", axum::routing::put(servers::set_member_perms))
        .route("/users/{id}/suspend", axum::routing::put(auth::suspend))
        .route("/users/{id}/signout", post(auth::force_signout))
        .route("/users/{id}/features", axum::routing::put(auth::set_features))
        .route("/users/{id}/reset", post(auth::create_reset))
        .route("/reset", post(auth::do_reset))
        .route("/reset/{token}", get(auth::check_reset))
        .route("/feedback/{id}", get(feedback::get).patch(feedback::set_status).delete(feedback::delete))
        .route("/feedback/{id}/comments", post(feedback::comment))
        .route("/users/{id}", delete(auth::delete_user).patch(auth::change_role))
        .route("/templates", get(templates::list))
        .route("/templates/reload", post(templates::reload))
        .route("/options/{source}", get(templates::options))
        .route("/servers", get(servers::list).post(servers::create))
        .route("/servers/{id}", get(servers::get).put(servers::update).delete(servers::delete))
        .route("/servers/{id}/start", post(servers::start))
        .route("/servers/{id}/stop", post(servers::stop))
        .route("/servers/{id}/restart", post(servers::restart))
        .route("/servers/{id}/save", post(servers::save))
        .route("/servers/{id}/logs", get(servers::logs))
        .route("/servers/{id}/members", get(servers::list_members).post(servers::add_member))
        .route("/servers/{id}/members/{user_id}", delete(servers::remove_member))
        .route("/servers/{id}/files", get(files::list).delete(files::delete))
        .route("/servers/{id}/files/content", get(files::read_text).put(files::write_text))
        .route("/servers/{id}/files/download", get(files::download))
        .route(
            "/servers/{id}/files/upload",
            // Allow uploads up to 2 GB (axum's default limit is 2 MB).
            post(files::upload).layer(DefaultBodyLimit::max(2 * 1024 * 1024 * 1024)),
        )
        .route("/servers/{id}/files/mkdir", post(files::mkdir))
        .route("/servers/{id}/files/rename", post(files::rename))
        .route("/servers/{id}/files/unzip", post(files::unzip));

    // The Vue app is a single page: unknown paths get index.html so the
    // browser-side router can handle them.
    tracing::info!("serving the web page from {}", state.cfg.static_dir.display());
    let index = state.cfg.static_dir.join("index.html");
    let spa = ServeDir::new(&state.cfg.static_dir).fallback(ServeFile::new(index));

    // Your own game pictures: files in templates/art/ appear at /art/<file>.
    let art = ServeDir::new(state.cfg.templates_dir.join("art"));

    // Profile pictures people upload.
    let avatars = ServeDir::new(state.cfg.data_dir.join("avatars"));

    let app = Router::new()
        .nest("/api", api)
        .nest_service("/art", art)
        .nest_service("/avatars", avatars)
        .fallback_service(spa)
        .layer(TraceLayer::new_for_http())
        .with_state(state.clone());

    tokio::spawn(stats::run(state.clone()));
    tokio::spawn(backups::run(state.clone()));

    let listener = tokio::net::TcpListener::bind(&state.cfg.bind).await?;
    tracing::info!("listening on http://{}", state.cfg.bind);
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutting down");
}
