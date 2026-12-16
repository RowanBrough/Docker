//! Settings read from environment variables at startup.
//!
//! Every variable starts with `SC_` and has a sensible default, so the app
//! runs with no configuration at all during development.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    /// Address the web server listens on, e.g. "0.0.0.0:8090".
    pub bind: String,
    /// Where *this program* reads and writes data (database, server files).
    pub data_dir: PathBuf,
    /// The same data folder, but as the *Docker daemon* sees it. When the
    /// dashboard itself runs in a container, these differ: inside it's
    /// "/data", on Windows it's something like "C:/Docker/Server-Control/data".
    /// Game containers are given bind mounts using this path.
    pub host_data_dir: String,
    pub templates_dir: PathBuf,
    /// Built Vue app (frontend/dist). Served at "/".
    pub static_dir: PathBuf,
    /// Host ports handed out to game servers, inclusive.
    pub port_range: (u16, u16),
    /// Docker network shared by the dashboard and all game containers, so the
    /// dashboard can reach RCON/Telnet without publishing those ports.
    pub network: String,
    /// Set to true when serving over HTTPS so cookies get the Secure flag.
    pub secure_cookies: bool,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let data_dir = PathBuf::from(env_or("SC_DATA_DIR", "./data"));
        std::fs::create_dir_all(&data_dir)?;
        // Default the host path to our own absolute data path, which is right
        // when the dashboard runs directly on the Docker host.
        let host_data_dir = match std::env::var("SC_HOST_DATA_DIR") {
            Ok(v) => v,
            Err(_) => std::fs::canonicalize(&data_dir)?.to_string_lossy().into_owned(),
        };

        let range = env_or("SC_PORT_RANGE", "27000-27100");
        let (lo, hi) = range
            .split_once('-')
            .ok_or_else(|| anyhow::anyhow!("SC_PORT_RANGE must look like 27000-27100"))?;
        let port_range = (lo.trim().parse()?, hi.trim().parse()?);

        Ok(Self {
            bind: env_or("SC_BIND", "0.0.0.0:8090"),
            data_dir,
            host_data_dir: host_data_dir.trim_end_matches(['/', '\\']).to_string(),
            templates_dir: PathBuf::from(env_or("SC_TEMPLATES_DIR", "./templates")),
            static_dir: static_dir(),
            port_range,
            network: env_or("SC_NETWORK", "sc-games"),
            secure_cookies: env_or("SC_SECURE_COOKIES", "false") == "true",
        })
    }
}

/// Where the web page files come from. A freshly built UI in SC_UI_DIR
/// (mounted from your frontend/dist folder) wins over the copy baked into
/// the image, so UI changes only need `docker compose run --rm ui`.
fn static_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SC_UI_DIR") {
        let dir = PathBuf::from(dir);
        if dir.join("index.html").is_file() {
            return dir;
        }
    }
    PathBuf::from(env_or("SC_STATIC_DIR", "./frontend/dist"))
}
