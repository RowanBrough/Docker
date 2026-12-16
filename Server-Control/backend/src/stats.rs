//! Resource usage: the machine as a whole, and each game server.
//!
//! A background task samples everything every few seconds and keeps the
//! results (plus a few minutes of history) in memory. The web page just asks
//! for the latest numbers, so lots of open browser tabs don't each make
//! Docker work harder.
//!
//! Note for Docker Desktop on Windows: the dashboard runs inside Docker's
//! Linux VM, so "the machine" CPU and memory are what that VM is allowed to
//! use. That is also exactly what the game servers can use, so it's the
//! useful number. Disk is the drive that holds the data folder.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::Json;
use bollard::query_parameters::StatsOptions;
use futures_util::StreamExt;
use serde::Serialize;

use crate::auth::{CurrentUser, Role};
use crate::error::AppResult;
use crate::servers::{self, ServerRow};
use crate::{docker, AppState};

/// How often to sample.
const INTERVAL: Duration = Duration::from_secs(5);
/// How often to add up folder sizes (walking big game folders is slow).
const DISK_INTERVAL: Duration = Duration::from_secs(120);
/// Samples of history kept: 60 × 5s = 5 minutes.
const HISTORY: usize = 60;

#[derive(Clone, Serialize, Default)]
pub struct SystemStats {
    pub cpus: u32,
    /// 0–100, across all cores.
    pub cpu_percent: f64,
    pub memory_total: u64,
    pub memory_used: u64,
    pub disk_total: u64,
    pub disk_used: u64,
    /// Space taken by all game server folders together.
    pub servers_disk: u64,
    /// e.g. "Docker Desktop" and "29.1.2".
    pub host_os: String,
    pub docker_version: String,
    /// Oldest first: [cpu_percent, memory_used] pairs.
    pub history: VecDeque<(f64, u64)>,
}

#[derive(Clone, Serialize, Default)]
pub struct ServerStats {
    pub running: bool,
    /// 0–100 of the whole machine (not per core), so it lines up with the
    /// machine's own CPU bar.
    pub cpu_percent: f64,
    pub memory_used: u64,
    /// Only set when the server has its own memory limit.
    pub memory_limit: Option<u64>,
    pub disk_used: u64,
    /// Players online, for games that can tell us.
    pub players: Option<crate::players::PlayerCount>,
    pub history: VecDeque<(f64, u64)>,
}

#[derive(Default)]
pub struct StatsCache {
    system: SystemStats,
    servers: HashMap<String, ServerStats>,
}

fn push_history(h: &mut VecDeque<(f64, u64)>, sample: (f64, u64)) {
    h.push_back(sample);
    while h.len() > HISTORY {
        h.pop_front();
    }
}

/// Runs forever, refreshing the cache.
pub async fn run(state: AppState) {
    let mut prev_cpu = read_cpu_times();
    let mut last_disk: Option<Instant> = None;
    let mut disk_sizes: HashMap<String, u64> = HashMap::new();
    let mut ticker = tokio::time::interval(INTERVAL);
    let mut tick: u64 = 0;
    loop {
        ticker.tick().await;
        // Player counts every 30 seconds, so console-based games don't fill
        // their logs with our questions.
        let ask_players = tick % 6 == 0;
        tick += 1;

        let rows: Vec<ServerRow> = match sqlx::query_as("SELECT * FROM servers").fetch_all(&state.db).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("stats: {e}");
                continue;
            }
        };

        // Folder sizes every couple of minutes, off the async threads.
        let new_server = rows.iter().any(|r| !disk_sizes.contains_key(&r.id));
        if new_server || last_disk.is_none_or(|t| t.elapsed() >= DISK_INTERVAL) {
            let base = state.cfg.data_dir.join("servers");
            let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            if let Ok(sizes) = tokio::task::spawn_blocking(move || {
                ids.into_iter().map(|id| {
                    let size = dir_size(&base.join(&id));
                    (id, size)
                }).collect::<HashMap<_, _>>()
            })
            .await
            {
                disk_sizes = sizes;
            }
            last_disk = Some(Instant::now());
        }

        // The machine.
        let cpu_now = read_cpu_times();
        let cpu_percent = match (prev_cpu, cpu_now) {
            (Some((idle0, total0)), Some((idle1, total1))) if total1 > total0 => {
                100.0 * (1.0 - (idle1 - idle0) as f64 / (total1 - total0) as f64)
            }
            _ => 0.0,
        };
        prev_cpu = cpu_now;
        let (memory_total, memory_used) = read_memory().unwrap_or((0, 0));
        let (disk_total, disk_used) = disk_space(&state.cfg.data_dir).unwrap_or((0, 0));

        // Each game server, all at once (Docker takes about a second per
        // container to measure CPU).
        let templates = state.templates.read().await.clone();
        let measured = futures_util::future::join_all(rows.iter().map(|r| {
            let template = templates.get(&r.template_id);
            let state = &state;
            async move {
                let running = r.state == "ready" && docker::status(&state.docker, &r.container_name).await == "running";
                if !running {
                    return (r.id.clone(), false, None, None);
                }
                let (sample, players) = tokio::join!(
                    container_stats(&state.docker, &r.container_name, memory_total),
                    async {
                        match template {
                            Some(t) if ask_players => crate::players::query(state, r, t).await,
                            _ => None,
                        }
                    }
                );
                (r.id.clone(), true, sample, players)
            }
        }))
        .await;

        // Docker's name and version only need fetching once.
        let need_info = state.stats.read().await.system.docker_version.is_empty();
        let host_info = if need_info {
            state.docker.info().await.ok().map(|i| {
                (i.operating_system.unwrap_or_default(), i.server_version.unwrap_or_default())
            })
        } else {
            None
        };

        let mut cache = state.stats.write().await;
        let sys = &mut cache.system;
        sys.cpus = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
        sys.cpu_percent = cpu_percent;
        sys.memory_total = memory_total;
        sys.memory_used = memory_used;
        sys.disk_total = disk_total;
        sys.disk_used = disk_used;
        sys.servers_disk = disk_sizes.values().sum();
        if let Some((os, version)) = host_info {
            sys.host_os = os;
            sys.docker_version = version;
        }
        push_history(&mut sys.history, (cpu_percent, memory_used));

        // Forget servers that were deleted.
        cache.servers.retain(|id, _| rows.iter().any(|r| &r.id == id));
        for (id, running, sample, players) in measured {
            let entry = cache.servers.entry(id.clone()).or_default();
            entry.running = running;
            if !running {
                entry.players = None;
            } else if ask_players {
                entry.players = players;
            }
            entry.disk_used = disk_sizes.get(&id).copied().unwrap_or(0);
            let (cpu, mem, limit) = sample.unwrap_or((0.0, 0, None));
            entry.cpu_percent = cpu;
            entry.memory_used = mem;
            entry.memory_limit = limit;
            push_history(&mut entry.history, (cpu, mem));
        }
    }
}

/// CPU %, memory used and memory limit for one running container.
async fn container_stats(docker: &bollard::Docker, name: &str, host_memory: u64) -> Option<(f64, u64, Option<u64>)> {
    // stream=false makes Docker take two readings a second apart, so the
    // CPU numbers have something to compare against.
    let opts = StatsOptions { stream: false, one_shot: false };
    let s = docker.stats(name, Some(opts)).next().await?.ok()?;

    let cpu = s.cpu_stats.as_ref()?;
    let pre = s.precpu_stats.as_ref()?;
    let used = |c: &bollard::models::ContainerCpuStats| c.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
    let cpu_delta = used(cpu).saturating_sub(used(pre)) as f64;
    let sys_delta = cpu.system_cpu_usage.unwrap_or(0).saturating_sub(pre.system_cpu_usage.unwrap_or(0)) as f64;
    // system_cpu_usage counts every core, so this is already "% of the
    // whole machine". (docker stats multiplies by the core count instead.)
    let cpu_percent = if sys_delta > 0.0 { (cpu_delta / sys_delta * 100.0).min(100.0) } else { 0.0 };

    let mem = s.memory_stats.as_ref()?;
    // Same as `docker stats`: leave out file cache the kernel can drop.
    let cache = mem
        .stats
        .as_ref()
        .and_then(|m| m.get("inactive_file").or_else(|| m.get("total_inactive_file")).copied())
        .unwrap_or(0);
    let memory_used = mem.usage.unwrap_or(0).saturating_sub(cache);
    // Without a limit Docker reports the machine's memory; hide that.
    let limit = mem.limit.filter(|&l| host_memory == 0 || l < host_memory);
    Some((cpu_percent, memory_used, limit))
}

/// (idle, total) jiffies from the first line of /proc/stat.
fn read_cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    let nums: Vec<u64> = line.split_whitespace().skip(1).filter_map(|n| n.parse().ok()).collect();
    // user nice system idle iowait irq softirq steal
    if nums.len() < 8 {
        return None;
    }
    let idle = nums[3] + nums[4];
    let total = nums[..8].iter().sum();
    Some((idle, total))
}

/// (total, used) bytes from /proc/meminfo.
fn read_memory() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let field = |name: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    };
    let total = field("MemTotal:")?;
    let available = field("MemAvailable:")?;
    Some((total, total.saturating_sub(available)))
}

/// (total, used) bytes of the drive holding `path`.
fn disk_space(path: &Path) -> Option<(u64, u64)> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs only writes into the struct we hand it, and c_path is
    // a valid NUL-terminated string for the whole call.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let block = st.f_frsize as u64;
    let total = st.f_blocks as u64 * block;
    let free = st.f_bfree as u64 * block;
    Some((total, total.saturating_sub(free)))
}

/// Adds up file sizes under a folder. Doesn't follow symlinks.
fn dir_size(path: &PathBuf) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

#[derive(Serialize)]
pub struct StatsResponse {
    /// Left out for players.
    system: Option<SystemStats>,
    servers: HashMap<String, ServerStats>,
}

/// GET /api/stats: the latest numbers for everything this user can see.
pub async fn get(State(state): State<AppState>, user: CurrentUser) -> AppResult<Json<StatsResponse>> {
    let rows: Vec<ServerRow> = sqlx::query_as("SELECT * FROM servers").fetch_all(&state.db).await?;
    let mut visible = Vec::new();
    for r in rows {
        if servers::can_view(&state, &user, &r).await? {
            visible.push(r.id);
        }
    }
    let cache = state.stats.read().await;
    let servers = visible
        .into_iter()
        .filter_map(|id| cache.servers.get(&id).cloned().map(|s| (id, s)))
        .collect();
    let system = (user.role != Role::Player).then(|| cache.system.clone());
    Ok(Json(StatsResponse { system, servers }))
}
