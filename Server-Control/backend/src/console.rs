//! Sending commands to a running game: Source RCON (Minecraft and many
//! others) and the plain-text Telnet console used by 7 Days to Die.

use std::time::Duration;

use anyhow::{bail, Context};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

const TIMEOUT: Duration = Duration::from_secs(5);

/// Connects, signs in, runs one command and returns what the game printed.
pub async fn send(kind: &str, host: &str, port: u16, password: &str, command: &str) -> anyhow::Result<String> {
    let addr = format!("{host}:{port}");
    let stream = timeout(TIMEOUT, TcpStream::connect(&addr))
        .await
        .context("console connection timed out")?
        .with_context(|| format!("could not connect to console at {addr}"))?;
    match kind {
        "rcon" => rcon(stream, password, command).await,
        "telnet" => telnet(stream, password, command).await,
        other => bail!("unknown console type {other}"),
    }
}

// ------------------------------------------------------------------- RCON
//
// Each packet is: length (i32), request id (i32), type (i32), body, two zero
// bytes. All integers are little-endian. Type 3 = login, 2 = command.

async fn write_packet(s: &mut TcpStream, id: i32, kind: i32, body: &str) -> anyhow::Result<()> {
    let mut buf = Vec::with_capacity(14 + body.len());
    let len = (4 + 4 + body.len() + 2) as i32;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&kind.to_le_bytes());
    buf.extend_from_slice(body.as_bytes());
    buf.extend_from_slice(&[0, 0]);
    s.write_all(&buf).await?;
    Ok(())
}

async fn read_packet(s: &mut TcpStream) -> anyhow::Result<(i32, String)> {
    let len = timeout(TIMEOUT, s.read_i32_le()).await??;
    if !(10..=4110).contains(&len) {
        bail!("bad RCON packet length {len}");
    }
    let mut rest = vec![0u8; len as usize];
    timeout(TIMEOUT, s.read_exact(&mut rest)).await??;
    let id = i32::from_le_bytes(rest[0..4].try_into()?);
    let body = String::from_utf8_lossy(&rest[8..rest.len() - 2]).into_owned();
    Ok((id, body))
}

async fn rcon(mut s: TcpStream, password: &str, command: &str) -> anyhow::Result<String> {
    write_packet(&mut s, 1, 3, password).await?;
    // The server answers a login with id 1 on success, or -1 on failure.
    // Some servers send an empty packet first, so skip anything else.
    loop {
        let (id, _) = read_packet(&mut s).await?;
        if id == -1 {
            bail!("RCON password was rejected");
        }
        if id == 1 {
            break;
        }
    }
    write_packet(&mut s, 2, 2, command).await?;
    let (_, body) = read_packet(&mut s).await?;
    Ok(body)
}

// ----------------------------------------------------------------- Telnet

/// Reads until `needle` appears (case-insensitive) or the timeout passes.
async fn read_until(s: &mut TcpStream, needle: &str, wait: Duration) -> anyhow::Result<String> {
    let mut seen = String::new();
    let mut buf = [0u8; 1024];
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return Ok(seen);
        }
        match timeout(left, s.read(&mut buf)).await {
            Ok(Ok(0)) => return Ok(seen), // closed
            Ok(Ok(n)) => {
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
                if !needle.is_empty() && seen.to_lowercase().contains(needle) {
                    return Ok(seen);
                }
            }
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => return Ok(seen), // timed out
        }
    }
}

async fn telnet(mut s: TcpStream, password: &str, command: &str) -> anyhow::Result<String> {
    let prompt = read_until(&mut s, "password", TIMEOUT).await?;
    if prompt.to_lowercase().contains("password") {
        s.write_all(format!("{password}\r\n").as_bytes()).await?;
        let reply = read_until(&mut s, "logon successful", TIMEOUT).await?;
        if !reply.to_lowercase().contains("logon successful") {
            bail!("Telnet password was rejected");
        }
    }
    s.write_all(format!("{command}\r\n").as_bytes()).await?;
    // Telnet has no "end of reply" marker, so collect output for a moment.
    let out = read_until(&mut s, "", Duration::from_millis(1500)).await?;
    let _ = s.write_all(b"exit\r\n").await;
    Ok(out.trim().to_string())
}

#[cfg(test)]
mod tests {
    //! Run with `cargo test`. Each test starts a tiny fake game server on a
    //! random local port and checks our client talks to it correctly.
    use super::*;
    use tokio::net::TcpListener;

    /// A fake RCON server that accepts password "secret" and echoes commands.
    async fn fake_rcon() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            loop {
                let Ok((id, body)) = read_packet_with_type(&mut s).await else { return };
                match id.1 {
                    3 => {
                        let reply_id = if body == "secret" { id.0 } else { -1 };
                        write_packet(&mut s, reply_id, 2, "").await.unwrap();
                    }
                    2 => write_packet(&mut s, id.0, 0, &format!("ran {body}")).await.unwrap(),
                    _ => return,
                }
            }
        });
        port
    }

    async fn read_packet_with_type(s: &mut TcpStream) -> anyhow::Result<((i32, i32), String)> {
        let len = s.read_i32_le().await?;
        let mut rest = vec![0u8; len as usize];
        s.read_exact(&mut rest).await?;
        let id = i32::from_le_bytes(rest[0..4].try_into()?);
        let kind = i32::from_le_bytes(rest[4..8].try_into()?);
        Ok(((id, kind), String::from_utf8_lossy(&rest[8..rest.len() - 2]).into_owned()))
    }

    #[tokio::test]
    async fn rcon_runs_a_command() {
        let port = fake_rcon().await;
        let out = send("rcon", "127.0.0.1", port, "secret", "save-all").await.unwrap();
        assert_eq!(out, "ran save-all");
    }

    #[tokio::test]
    async fn rcon_rejects_wrong_password() {
        let port = fake_rcon().await;
        let err = send("rcon", "127.0.0.1", port, "wrong", "save-all").await.unwrap_err();
        assert!(err.to_string().contains("rejected"));
    }

    #[tokio::test]
    async fn telnet_logs_in_and_runs_a_command() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(b"Please enter password:\r\n").await.unwrap();
            let mut buf = [0u8; 64];
            let n = s.read(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], b"pw\r\n");
            s.write_all(b"Logon successful.\r\n").await.unwrap();
            let n = s.read(&mut buf).await.unwrap();
            let cmd = String::from_utf8_lossy(&buf[..n]).trim().to_string();
            s.write_all(format!("World saved ({cmd})\r\n").as_bytes()).await.unwrap();
        });
        let out = send("telnet", "127.0.0.1", port, "pw", "saveworld").await.unwrap();
        assert!(out.contains("World saved (saveworld)"), "got: {out}");
    }
}
