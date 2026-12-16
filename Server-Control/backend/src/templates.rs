//! Game templates: one YAML file per game in the templates folder.
//!
//! The structs below mirror the YAML. `#[serde(default)]` means a field may be
//! left out of the file, and serde fills in the default value.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use axum::extract::{Path, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Picture shown in the game picker: a web address, or a file name in
    /// templates/art/ (e.g. "art/minecraft.png").
    #[serde(default)]
    pub picture: Option<String>,
    pub source: Source,
    #[serde(default)]
    pub ports: Vec<PortDef>,
    /// Where the game keeps its files inside the container.
    #[serde(default = "default_data_path")]
    pub data_path: String,
    /// For images that want several folders. Each gets its own subfolder of
    /// the server's data folder. When set, `data_path` is not used.
    #[serde(default)]
    pub volumes: Vec<VolumeDef>,
    /// A file (relative to the server's data folder) whose text players need
    /// to join, e.g. Core Keeper's Game ID. Shown on the server page.
    #[serde(default)]
    pub connect_info_file: Option<String>,
    /// When `connect_info_file` is JSON, the JSON pointer of the value to
    /// show, e.g. "/ServerDescription_Persistent/InviteCode".
    #[serde(default)]
    pub connect_info_json: Option<String>,
    /// Files written into the server's data folder before first start, e.g.
    /// a password file. Placeholders work as in `env`.
    #[serde(default)]
    pub write_files: Vec<WriteFile>,
    /// Seconds a game gets to save and exit before Docker forces it.
    #[serde(default = "default_stop_timeout")]
    pub stop_timeout: i32,
    /// Fixed environment variables, e.g. EULA=TRUE.
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Fields shown on the create form. Each becomes an environment variable.
    #[serde(default)]
    pub settings: Vec<SettingDef>,
    #[serde(default)]
    pub config_files: Vec<String>,
    #[serde(default)]
    pub control: Option<Control>,
    #[serde(default)]
    pub limits: Limits,
    /// How to find out how many people are playing. Optional.
    #[serde(default)]
    pub players: Option<PlayersDef>,
    /// Folders (inside the server's folder) to put in backups. Empty means
    /// everything except `backup_exclude`. Use it to skip big game installs
    /// that can be downloaded again.
    #[serde(default)]
    pub backup_paths: Vec<String>,
    #[serde(default)]
    pub backup_exclude: Vec<String>,
    /// When true, the container listens on the same port numbers as the host.
    /// Needed by games that tell clients which port to use (7 Days to Die).
    #[serde(default)]
    pub match_host_ports: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumeDef {
    /// Subfolder name on the host, e.g. "files".
    pub name: String,
    /// Path inside the container.
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteFile {
    /// Relative to the server's data folder.
    pub path: String,
    pub content: String,
    /// Only write it when the file isn't there yet, so later edits made in
    /// the Files tab are kept. Otherwise it is rewritten on every rebuild.
    #[serde(default)]
    pub if_missing: bool,
}

fn default_stop_timeout() -> i32 {
    60
}

fn default_data_path() -> String {
    "/data".into()
}

/// Exactly one of `image` or `steamcmd` must be set.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub image: Option<String>,
    pub steamcmd: Option<SteamCmd>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamCmd {
    pub app_id: u32,
    /// Shell commands run inside the install folder after SteamCMD finishes.
    pub start: String,
    #[serde(default = "default_steam_image")]
    pub image: String,
    #[serde(default = "default_steamcmd_path")]
    pub steamcmd_path: String,
    /// Re-check every file on each start. Slower, but repairs broken installs.
    #[serde(default)]
    pub validate: bool,
    /// A Steam beta branch to install, e.g. "x86-64".
    #[serde(default)]
    pub beta: Option<String>,
}

fn default_steam_image() -> String {
    "cm2network/steamcmd:root".into()
}
fn default_steamcmd_path() -> String {
    "/home/steam/steamcmd/steamcmd.sh".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortDef {
    pub name: String,
    pub container: u16,
    #[serde(default = "default_protocol")]
    pub protocol: String,
    /// Private ports (RCON, Telnet) are never published to the host.
    #[serde(default = "default_true")]
    pub public: bool,
}

fn default_protocol() -> String {
    "tcp".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingDef {
    pub key: String,
    pub label: String,
    /// string, number, boolean, select or list
    #[serde(rename = "type", default = "default_setting_type")]
    pub kind: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// Name of a live option list, e.g. "minecraft-versions".
    #[serde(default)]
    pub options_from: Option<String>,
    /// Only show this field when another setting has one of these values.
    #[serde(default)]
    pub show_if: Option<HashMap<String, Vec<String>>>,
    #[serde(default)]
    pub required: bool,
}

fn default_setting_type() -> String {
    "string".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Control {
    /// rcon, telnet or exec
    #[serde(rename = "type")]
    pub kind: String,
    /// rcon/telnet: name of one of the template's ports.
    #[serde(default)]
    pub port: Option<String>,
    /// exec: a shell command run inside the container. The game command is
    /// in the $SC_CMD variable, e.g. `echo "$SC_CMD" > /tmp/game-stdin`.
    #[serde(default)]
    pub exec: Option<String>,
    /// If set, the generated console password is passed in this variable.
    #[serde(default)]
    pub password_env: Option<String>,
    #[serde(default)]
    pub save_command: Option<String>,
    #[serde(default)]
    pub stop_command: Option<String>,
}

/// Player count lookup. One of:
///   { type: minecraft, port: game }              Minecraft's server list ping
///   { type: a2s, port: query }                   Steam server query (most Steam games)
///   { type: console, command: lp, count_regex: 'Total of (\d+)', max_setting: MAX_PLAYERS }
///   { type: console, command: ShowPlayers, count_lines_after: 1 }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayersDef {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub port: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    /// First capture group is the number of players online.
    #[serde(default)]
    pub count_regex: Option<String>,
    /// Count the non-empty lines of the reply, skipping this many header lines.
    #[serde(default)]
    pub count_lines_after: Option<usize>,
    /// Setting that holds the player limit, when the query doesn't say.
    #[serde(default)]
    pub max_setting: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Limits {
    pub cpus: Option<f64>,
    /// e.g. "6G" or "512M"
    pub memory: Option<String>,
}

impl Template {
    fn validate(&self) -> anyhow::Result<()> {
        match (&self.source.image, &self.source.steamcmd) {
            (Some(_), None) | (None, Some(_)) => {}
            _ => anyhow::bail!("source needs exactly one of `image` or `steamcmd`"),
        }
        if let Some(c) = &self.control {
            match c.kind.as_str() {
                "rcon" | "telnet" => {
                    let port = c.port.as_deref().unwrap_or_default();
                    anyhow::ensure!(self.ports.iter().any(|p| p.name == port), "control.port `{port}` is not a port name");
                }
                "exec" => anyhow::ensure!(c.exec.is_some(), "control.exec is required for type exec"),
                other => anyhow::bail!("control.type must be rcon, telnet or exec, not {other}"),
            }
        }
        for f in &self.write_files {
            let p = std::path::Path::new(&f.path);
            anyhow::ensure!(
                p.is_relative() && !p.components().any(|c| matches!(c, std::path::Component::ParentDir)),
                "write_files path {} must stay inside the data folder", f.path
            );
        }
        for s in &self.settings {
            anyhow::ensure!(
                ["string", "number", "boolean", "select", "list"].contains(&s.kind.as_str()),
                "setting {} has unknown type {}", s.key, s.kind
            );
        }
        Ok(())
    }

    pub fn image(&self) -> &str {
        match (&self.source.image, &self.source.steamcmd) {
            (Some(i), _) => i,
            (_, Some(s)) => &s.image,
            _ => unreachable!("validated on load"),
        }
    }

    /// Public ports sorted by container port. Host ports are given out as one
    /// block so the gaps between ports stay the same (26900, 26901, 26902...).
    pub fn port_span(&self) -> (u16, u16) {
        let public: Vec<u16> = self.ports.iter().filter(|p| p.public).map(|p| p.container).collect();
        match (public.iter().min(), public.iter().max()) {
            (Some(&lo), Some(&hi)) => (lo, hi - lo + 1),
            _ => (0, 0),
        }
    }
}

/// Reads every *.yaml / *.yml file in the folder. A broken file is skipped
/// with a warning so one typo doesn't take every game offline.
pub fn load_all(dir: &std::path::Path) -> HashMap<String, Template> {
    let mut out = HashMap::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("cannot read templates folder {}: {e}", dir.display());
            return out;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_yaml = matches!(path.extension().and_then(|e| e.to_str()), Some("yaml" | "yml"));
        if !is_yaml {
            continue;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(anyhow::Error::from)
            .and_then(|text| Ok(serde_yaml::from_str::<Template>(&text)?))
            .and_then(|t| t.validate().map(|_| t));
        match parsed {
            Ok(t) => {
                tracing::info!("loaded template {} from {}", t.id, path.display());
                out.insert(t.id.clone(), t);
            }
            Err(e) => tracing::warn!("skipping template {}: {e:#}", path.display()),
        }
    }
    out
}

// ---------------------------------------------------------------- handlers

pub async fn list(State(state): State<AppState>, _user: CurrentUser) -> Json<Vec<Template>> {
    let mut all: Vec<Template> = state.templates.read().await.values().cloned().collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Json(all)
}

pub async fn reload(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<usize>> {
    user.require_owner()?;
    let fresh = load_all(&state.cfg.templates_dir);
    let count = fresh.len();
    *state.templates.write().await = fresh;
    Ok(Json(count))
}

/// Live dropdown options, cached for an hour.
pub async fn options(
    State(state): State<AppState>,
    _user: CurrentUser,
    Path(source): Path<String>,
) -> AppResult<Json<Vec<String>>> {
    {
        let cache = state.option_cache.lock().await;
        if let Some((fetched, values)) = cache.get(&source) {
            if fetched.elapsed() < Duration::from_secs(3600) {
                return Ok(Json(values.clone()));
            }
        }
    }
    let values = match source.as_str() {
        "minecraft-versions" => minecraft_versions(&state.http).await?,
        _ => return Err(AppError::NotFound),
    };
    state.option_cache.lock().await.insert(source, (Instant::now(), values.clone()));
    Ok(Json(values))
}

/// Official Minecraft release versions, newest first, with "LATEST" on top.
async fn minecraft_versions(http: &reqwest::Client) -> anyhow::Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Manifest {
        versions: Vec<Version>,
    }
    #[derive(Deserialize)]
    struct Version {
        id: String,
        #[serde(rename = "type")]
        kind: String,
    }
    let manifest: Manifest = http
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut out = vec!["LATEST".to_string()];
    out.extend(manifest.versions.into_iter().filter(|v| v.kind == "release").map(|v| v.id));
    Ok(out)
}
