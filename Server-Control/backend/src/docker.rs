//! Everything that talks to Docker goes through this file.

use std::collections::HashMap;

use anyhow::Context;
use bollard::models::{ContainerCreateBody, HostConfig, NetworkCreateRequest, PortBinding, RestartPolicy, RestartPolicyNameEnum};
use bollard::query_parameters::{
    CreateContainerOptions, CreateImageOptions, InspectContainerOptions, LogsOptions, RemoveContainerOptions,
    StopContainerOptions,
};
use bollard::Docker;
use futures_util::{Stream, StreamExt};
use serde_json::Value;

use crate::config::Config;
use crate::templates::Template;

/// A template port after host ports have been assigned.
pub struct MappedPort {
    pub name: String,
    pub protocol: String,
    pub container: u16,
    /// None for private ports.
    pub host: Option<u16>,
}

/// Works out which host port each public template port gets. Ports keep
/// their spacing: if the game uses 26900-26902, the server gets base..base+2.
pub fn map_ports(t: &Template, port_base: u16) -> Vec<MappedPort> {
    let (lo, _) = t.port_span();
    t.ports
        .iter()
        .map(|p| {
            let host = p.public.then(|| port_base + (p.container - lo));
            let container = match (t.match_host_ports, host) {
                (true, Some(h)) => h,
                _ => p.container,
            };
            MappedPort { name: p.name.clone(), protocol: p.protocol.clone(), container, host }
        })
        .collect()
}

/// "6G" -> bytes. Accepts K, M, G suffixes (powers of 1024).
fn parse_memory(s: &str) -> Option<i64> {
    let s = s.trim().to_uppercase();
    let (num, mult) = match s.chars().last()? {
        'K' => (&s[..s.len() - 1], 1i64 << 10),
        'M' => (&s[..s.len() - 1], 1 << 20),
        'G' => (&s[..s.len() - 1], 1 << 30),
        _ => (&s[..], 1),
    };
    num.parse::<f64>().ok().map(|n| (n * mult as f64) as i64)
}

/// Turns a setting value from the form into an environment variable value.
fn env_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items.iter().map(env_value).collect::<Vec<_>>().join(","),
        Value::Null => String::new(),
        other => other.to_string(), // numbers and booleans
    }
}

pub async fn ensure_network(docker: &Docker, name: &str) -> anyhow::Result<()> {
    if docker.inspect_network(name, None).await.is_ok() {
        return Ok(());
    }
    docker
        .create_network(NetworkCreateRequest { name: name.to_string(), driver: Some("bridge".into()), ..Default::default() })
        .await
        .with_context(|| format!("creating Docker network {name}"))?;
    Ok(())
}

/// Downloads an image, calling `progress` with short status lines.
pub async fn pull_image(docker: &Docker, image: &str, mut progress: impl FnMut(String)) -> anyhow::Result<()> {
    let (repo, tag) = match image.rsplit_once(':') {
        // A colon after the last slash is a tag; one before it is a registry port.
        Some((r, t)) if !t.contains('/') => (r, t),
        _ => (image, "latest"),
    };
    let opts = CreateImageOptions { from_image: Some(repo.to_string()), tag: Some(tag.to_string()), ..Default::default() };
    let mut stream = docker.create_image(Some(opts), None, None);
    while let Some(item) = stream.next().await {
        let info = item.with_context(|| format!("pulling {image}"))?;
        if let Some(status) = info.status {
            progress(status);
        }
    }
    Ok(())
}

pub struct ContainerSpec<'a> {
    pub container_name: &'a str,
    pub server_id: &'a str,
    pub server_name: &'a str,
    pub port_base: u16,
    pub settings: &'a serde_json::Map<String, Value>,
    pub console_password: &'a str,
}

/// Creates (but does not start) the container for a server.
pub async fn create_container(docker: &Docker, cfg: &Config, t: &Template, spec: ContainerSpec<'_>) -> anyhow::Result<()> {
    let ports = map_ports(t, spec.port_base);

    // Environment: fixed template values, then the user's settings, then
    // values the dashboard itself provides.
    //
    // Template env values may use placeholders, filled in here:
    //   {{server_name}}, {{console_password}}, {{port:NAME}} (the port the
    //   game listens on inside the container for the template port NAME),
    //   {{setting:KEY}} (the value of one of the template's settings).
    let fill = |value: &str| -> String {
        let mut out = value
            .replace("{{server_name}}", spec.server_name)
            .replace("{{console_password}}", spec.console_password);
        for p in &ports {
            out = out.replace(&format!("{{{{port:{}}}}}", p.name), &p.container.to_string());
        }
        for s in &t.settings {
            let tag = format!("{{{{setting:{}}}}}", s.key);
            if out.contains(&tag) {
                let v = spec.settings.get(&s.key).cloned().or_else(|| s.default.clone()).map(|v| env_value(&v)).unwrap_or_default();
                out = out.replace(&tag, &v);
            }
        }
        out
    };
    let mut env: HashMap<String, String> = t.env.iter().map(|(k, v)| (k.clone(), fill(v))).collect();
    for (k, v) in spec.settings {
        env.insert(k.clone(), env_value(v));
    }
    env.insert("SERVER_NAME".into(), spec.server_name.to_string());
    env.insert("CONSOLE_PASSWORD".into(), spec.console_password.to_string());
    if let Some(var) = t.control.as_ref().and_then(|c| c.password_env.as_ref()) {
        env.insert(var.clone(), spec.console_password.to_string());
    }
    for p in &ports {
        env.insert(format!("SC_PORT_{}", p.name.to_uppercase()), p.container.to_string());
    }

    let mut exposed = Vec::new();
    let mut bindings: HashMap<String, Option<Vec<PortBinding>>> = HashMap::new();
    for p in &ports {
        let key = format!("{}/{}", p.container, p.protocol);
        exposed.push(key.clone());
        if let Some(h) = p.host {
            bindings.insert(key, Some(vec![PortBinding { host_ip: None, host_port: Some(h.to_string()) }]));
        }
    }

    // Server files live in data/servers/<id> on the host, so the dashboard
    // can browse them and they survive the container being recreated.
    let server_dir = cfg.data_dir.join("servers").join(spec.server_id);
    std::fs::create_dir_all(&server_dir)?;
    for f in &t.write_files {
        let path = server_dir.join(&f.path);
        if f.if_missing && path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, fill(&f.content))?;
    }
    let host_dir = format!("{}/servers/{}", cfg.host_data_dir, spec.server_id);
    let binds: Vec<String> = if t.volumes.is_empty() {
        vec![format!("{host_dir}:{}", t.data_path)]
    } else {
        t.volumes
            .iter()
            .map(|v| {
                std::fs::create_dir_all(server_dir.join(&v.name))?;
                Ok(format!("{host_dir}/{}:{}", v.name, v.path))
            })
            .collect::<std::io::Result<_>>()?
    };

    let host_config = HostConfig {
        binds: Some(binds),
        port_bindings: Some(bindings),
        network_mode: Some(cfg.network.clone()),
        memory: t.limits.memory.as_deref().and_then(parse_memory),
        nano_cpus: t.limits.cpus.map(|c| (c * 1e9) as i64),
        restart_policy: Some(RestartPolicy { name: Some(RestartPolicyNameEnum::UNLESS_STOPPED), maximum_retry_count: None }),
        ..Default::default()
    };

    // SteamCMD games: install/update with SteamCMD, then run the start script.
    let (entrypoint, cmd, working_dir) = match &t.source.steamcmd {
        Some(s) => {
            let install = format!("{}/server", t.data_path);
            let script = format!(
                "set -e\nmkdir -p {install}\n{steamcmd} +force_install_dir {install} +login anonymous +app_update {app}{beta}{validate} +quit\ncd {install}\n{start}",
                steamcmd = s.steamcmd_path,
                app = s.app_id,
                beta = s.beta.as_deref().map(|b| format!(" -beta {b}")).unwrap_or_default(),
                validate = if s.validate { " validate" } else { "" },
                start = s.start,
            );
            (Some(vec!["bash".to_string(), "-c".to_string()]), Some(vec![script]), Some(t.data_path.clone()))
        }
        None => (None, None, None),
    };

    let labels = HashMap::from([
        ("sc.managed".to_string(), "true".to_string()),
        ("sc.server_id".to_string(), spec.server_id.to_string()),
        ("sc.template".to_string(), t.id.clone()),
    ]);

    let body = ContainerCreateBody {
        image: Some(t.image().to_string()),
        env: Some(env.into_iter().map(|(k, v)| format!("{k}={v}")).collect()),
        exposed_ports: Some(exposed),
        host_config: Some(host_config),
        labels: Some(labels),
        entrypoint,
        cmd,
        working_dir,
        open_stdin: Some(true),
        ..Default::default()
    };
    let opts = CreateContainerOptions { name: Some(spec.container_name.to_string()), ..Default::default() };
    docker.create_container(Some(opts), body).await.context("creating container")?;
    Ok(())
}

/// "running", "exited", "restarting"... or "missing" if there's no container.
pub async fn status(docker: &Docker, name: &str) -> String {
    match docker.inspect_container(name, None::<InspectContainerOptions>).await {
        Ok(info) => info
            .state
            .and_then(|s| s.status)
            .map(|s| s.to_string())
            .unwrap_or_else(|| "unknown".into()),
        Err(_) => "missing".into(),
    }
}

pub async fn start(docker: &Docker, name: &str) -> anyhow::Result<()> {
    docker.start_container(name, None).await.context("starting container")?;
    Ok(())
}

/// Asks the container to stop, waiting up to `grace_secs` for the game to
/// save and exit before Docker forces it.
pub async fn stop(docker: &Docker, name: &str, grace_secs: i32) -> anyhow::Result<()> {
    let opts = StopContainerOptions { t: Some(grace_secs), ..Default::default() };
    match docker.stop_container(name, Some(opts)).await {
        Ok(_) => Ok(()),
        // 304 = already stopped, which is fine.
        Err(bollard::errors::Error::DockerResponseServerError { status_code: 304, .. }) => Ok(()),
        Err(e) => Err(e).context("stopping container"),
    }
}

pub async fn remove(docker: &Docker, name: &str) -> anyhow::Result<()> {
    let opts = RemoveContainerOptions { force: true, v: false, ..Default::default() };
    match docker.remove_container(name, Some(opts)).await {
        Ok(_) => Ok(()),
        Err(bollard::errors::Error::DockerResponseServerError { status_code: 404, .. }) => Ok(()),
        Err(e) => Err(e).context("removing container"),
    }
}

/// Live log lines: the last `tail` lines, then new ones as they arrive.
pub fn logs(docker: &Docker, name: &str, tail: u32) -> impl Stream<Item = String> + use<> {
    let opts = LogsOptions { follow: true, stdout: true, stderr: true, tail: tail.to_string(), ..Default::default() };
    docker
        .logs(name, Some(opts))
        .take_while(|r| futures_util::future::ready(r.is_ok()))
        .filter_map(|r| futures_util::future::ready(r.ok().map(|line| line.to_string())))
}

/// Runs a shell command inside a running container and returns its output.
/// `command` is passed in the SC_CMD variable, never pasted into the shell
/// text, so a command can't break out of the template's script.
pub async fn exec(docker: &Docker, name: &str, script: &str, command: &str) -> anyhow::Result<String> {
    use bollard::exec::StartExecResults;
    use bollard::models::ExecConfig;

    let config = ExecConfig {
        cmd: Some(vec!["sh".into(), "-c".into(), script.to_string()]),
        env: Some(vec![format!("SC_CMD={command}")]),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        ..Default::default()
    };
    let created = docker.create_exec(name, config).await.context("creating exec")?;
    let mut text = String::new();
    if let StartExecResults::Attached { mut output, .. } = docker.start_exec(&created.id, None).await? {
        while let Some(Ok(chunk)) = output.next().await {
            text.push_str(&chunk.to_string());
        }
    }
    Ok(text.trim().to_string())
}
