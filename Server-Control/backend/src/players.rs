//! "How many people are on?" for each running server.
//!
//! Three ways, picked by the template's `players:` section:
//! - minecraft: the Server List Ping every Minecraft client uses
//! - a2s: Valve's A2S_INFO query, answered by most Steam game servers
//! - console: send a command (RCON/Telnet) and read the number from the reply
//!
//! The dashboard reaches games over the private Docker network by container
//! name, so this works without any extra ports being opened.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};

use crate::servers::{self, ServerRow};
use crate::templates::{PlayersDef, Template};
use crate::{docker, AppState};

const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct PlayerCount {
    pub online: u32,
    pub max: Option<u32>,
}

/// Looks up the player count, or None if the game doesn't say (or isn't up yet).
pub async fn query(state: &AppState, s: &ServerRow, t: &Template) -> Option<PlayerCount> {
    let def = t.players.as_ref()?;
    let result = tokio::time::timeout(TIMEOUT, ask(state, s, t, def)).await.ok()?;
    let mut count = match result {
        Ok(c) => c,
        Err(e) => {
            tracing::debug!("player count for {}: {e:#}", s.id);
            return None;
        }
    };
    // Fill in the limit from the server's settings if the game didn't say.
    if count.max.is_none() {
        if let Some(key) = &def.max_setting {
            let settings: Value = serde_json::from_str(&s.settings).unwrap_or(Value::Null);
            count.max = match &settings[key] {
                Value::Number(n) => n.as_u64().map(|n| n as u32),
                Value::String(v) => v.trim().parse().ok(),
                _ => None,
            };
        }
    }
    Some(count)
}

async fn ask(state: &AppState, s: &ServerRow, t: &Template, def: &PlayersDef) -> anyhow::Result<PlayerCount> {
    let port = || -> anyhow::Result<u16> {
        let name = def.port.as_deref().ok_or_else(|| anyhow::anyhow!("players.port missing"))?;
        docker::map_ports(t, s.port_base as u16)
            .into_iter()
            .find(|p| p.name == name)
            .map(|p| p.container)
            .ok_or_else(|| anyhow::anyhow!("no port named {name}"))
    };
    match def.kind.as_str() {
        "minecraft" => minecraft_ping(&s.container_name, port()?).await,
        "a2s" => a2s_info(&s.container_name, port()?).await,
        "console" => {
            let command = def.command.as_deref().ok_or_else(|| anyhow::anyhow!("players.command missing"))?;
            let reply = servers::run_console(state, s, t, command).await?;
            parse_console(&reply, def)
        }
        other => anyhow::bail!("unknown players type {other}"),
    }
}

/// Reads the count out of a console reply.
pub fn parse_console(reply: &str, def: &PlayersDef) -> anyhow::Result<PlayerCount> {
    if let Some(pattern) = &def.count_regex {
        let re = regex::Regex::new(pattern)?;
        let caps = re.captures(reply).ok_or_else(|| anyhow::anyhow!("no match in reply"))?;
        let online = caps.get(1).ok_or_else(|| anyhow::anyhow!("regex needs a group"))?.as_str().parse()?;
        let max = caps.get(2).and_then(|m| m.as_str().parse().ok());
        return Ok(PlayerCount { online, max });
    }
    let skip = def.count_lines_after.unwrap_or(0);
    let online = reply.lines().filter(|l| !l.trim().is_empty()).skip(skip).count() as u32;
    Ok(PlayerCount { online, max: None })
}

// ------------------------------------------------------------- Minecraft

fn write_varint(buf: &mut Vec<u8>, mut v: u32) {
    loop {
        let mut byte = (v & 0x7F) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if v == 0 {
            break;
        }
    }
}

async fn read_varint(s: &mut TcpStream) -> anyhow::Result<u32> {
    let mut value = 0u32;
    for i in 0..5 {
        let byte = s.read_u8().await?;
        value |= ((byte & 0x7F) as u32) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    anyhow::bail!("varint too long")
}

/// Minecraft "Server List Ping": a handshake asking for status, then a
/// status request; the server answers with JSON including players.online/max.
pub async fn minecraft_ping(host: &str, port: u16) -> anyhow::Result<PlayerCount> {
    let mut s = TcpStream::connect((host, port)).await?;

    let mut body = Vec::new();
    write_varint(&mut body, 0); // packet id: handshake
    write_varint(&mut body, 767); // protocol version (any works for status)
    write_varint(&mut body, host.len() as u32);
    body.extend_from_slice(host.as_bytes());
    body.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut body, 1); // next state: status
    let mut packet = Vec::new();
    write_varint(&mut packet, body.len() as u32);
    packet.extend(body);
    packet.extend([1, 0]); // status request: length 1, id 0
    s.write_all(&packet).await?;

    let _len = read_varint(&mut s).await?;
    let _id = read_varint(&mut s).await?;
    let json_len = read_varint(&mut s).await? as usize;
    anyhow::ensure!(json_len < 1 << 20, "status reply too big");
    let mut json = vec![0; json_len];
    s.read_exact(&mut json).await?;
    let v: Value = serde_json::from_slice(&json)?;
    let online = v["players"]["online"].as_u64().ok_or_else(|| anyhow::anyhow!("no player count"))? as u32;
    let max = v["players"]["max"].as_u64().map(|m| m as u32);
    Ok(PlayerCount { online, max })
}

// ------------------------------------------------------------------- A2S

/// Valve's A2S_INFO over UDP. Newer servers first reply with a challenge
/// number that we must send back.
pub async fn a2s_info(host: &str, port: u16) -> anyhow::Result<PlayerCount> {
    let sock = UdpSocket::bind("0.0.0.0:0").await?;
    sock.connect((host, port)).await?;
    let mut request = b"\xFF\xFF\xFF\xFFTSource Engine Query\0".to_vec();
    let mut buf = vec![0u8; 1400];
    for _ in 0..3 {
        sock.send(&request).await?;
        let n = sock.recv(&mut buf).await?;
        let reply = &buf[..n];
        anyhow::ensure!(n >= 5 && reply[..4] == [0xFF; 4], "not an A2S reply");
        match reply[4] {
            // Challenge: resend the request with these 4 bytes on the end.
            0x41 if n >= 9 => {
                request.truncate(25);
                request.extend_from_slice(&reply[5..9]);
            }
            0x49 => return parse_a2s_info(&reply[5..]),
            other => anyhow::bail!("unexpected A2S reply type {other:#x}"),
        }
    }
    anyhow::bail!("server kept sending challenges")
}

fn parse_a2s_info(b: &[u8]) -> anyhow::Result<PlayerCount> {
    // protocol byte, then four NUL-terminated strings (name, map, folder, game),
    // a 2-byte app id, then players and max players.
    let mut i = 1;
    for _ in 0..4 {
        let end = b[i..].iter().position(|&c| c == 0).ok_or_else(|| anyhow::anyhow!("short reply"))?;
        i += end + 1;
    }
    anyhow::ensure!(b.len() >= i + 4, "short reply");
    Ok(PlayerCount { online: b[i + 2] as u32, max: Some(b[i + 3] as u32) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn minecraft_ping_reads_players() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut junk = [0u8; 64];
            let _ = s.read(&mut junk).await;
            let json = br#"{"version":{"name":"1.21"},"players":{"max":20,"online":3}}"#;
            let mut body = Vec::new();
            write_varint(&mut body, 0);
            write_varint(&mut body, json.len() as u32);
            body.extend_from_slice(json);
            let mut out = Vec::new();
            write_varint(&mut out, body.len() as u32);
            out.extend(body);
            s.write_all(&out).await.unwrap();
        });
        let c = minecraft_ping("127.0.0.1", port).await.unwrap();
        assert_eq!(c, PlayerCount { online: 3, max: Some(20) });
    }

    #[tokio::test]
    async fn a2s_handles_challenge() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut buf = [0u8; 1400];
            // First request: answer with a challenge.
            let (_, from) = server.recv_from(&mut buf).await.unwrap();
            server.send_to(b"\xFF\xFF\xFF\xFFA\x01\x02\x03\x04", from).await.unwrap();
            // Second must carry the challenge.
            let (n, from) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!(&buf[n - 4..n], &[1, 2, 3, 4]);
            let mut reply = b"\xFF\xFF\xFF\xFFI\x11My Server\0map\0folder\0Game\0".to_vec();
            reply.extend([0x10, 0x00, 5, 16]); // app id, players, max
            server.send_to(&reply, from).await.unwrap();
        });
        let c = a2s_info("127.0.0.1", port).await.unwrap();
        assert_eq!(c, PlayerCount { online: 5, max: Some(16) });
    }

    #[test]
    fn console_replies() {
        let def = |regex: Option<&str>, skip: Option<usize>| PlayersDef {
            kind: "console".into(), port: None, command: None,
            count_regex: regex.map(String::from), count_lines_after: skip, max_setting: None,
        };
        let fac = parse_console("Online players (2):\n  alice (online)\n  bob (online)", &def(Some(r"Online players \((\d+)\)"), None)).unwrap();
        assert_eq!(fac.online, 2);
        let pal = parse_console("name,playeruid,steamid\nA,1,2\nB,3,4\n", &def(None, Some(1))).unwrap();
        assert_eq!(pal.online, 2);
        let empty = parse_console("name,playeruid,steamid\n", &def(None, Some(1))).unwrap();
        assert_eq!(empty.online, 0);
    }
}
