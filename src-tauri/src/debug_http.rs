//! Opt-in read-only localhost HTTP diagnostics listener (`#[cfg(debug_assertions)]` only).
//!
//! Binds strictly to loopback addresses configured via `KIVI_DEBUG_HTTP_ADDR` and
//! exposes read-only `/health` JSON metrics (process RSS, threads, revisions).

use crate::commands::AppState;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use tauri::{AppHandle, Manager};

/// Validate that a debug bind address resolves strictly to a loopback IP (`127.0.0.1` / `::1`).
pub fn parse_loopback_bind_addr(raw: &str) -> Result<SocketAddr, String> {
    let trimmed = raw.trim();
    let addr: SocketAddr = trimmed
        .parse()
        .map_err(|e| format!("Invalid KIVI_DEBUG_HTTP_ADDR '{trimmed}': {e}"))?;
    if !addr.ip().is_loopback() {
        return Err(format!(
            "Refusing non-loopback debug HTTP bind address '{addr}' (loopback only)"
        ));
    }
    Ok(addr)
}

fn handle_client(mut stream: TcpStream, app: &AppHandle) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
    let mut buf = [0u8; 1024];
    let n = stream.read(&mut buf).unwrap_or(0);
    let req_line = std::str::from_utf8(&buf[..n])
        .unwrap_or("")
        .lines()
        .next()
        .unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let (status, body) = if method == "GET" && path == "/health" {
        let state = app.state::<AppState>();
        let health = crate::procwatch::capture_process_memory_snapshot();
        let revisions = state.revisions();
        let payload = serde_json::json!({
            "ok": true,
            "revisions": revisions,
            "process_health": health,
        });
        ("200 OK", payload.to_string())
    } else if method != "GET" {
        ("405 Method Not Allowed", r#"{"error":"read-only debug endpoint"}"#.to_string())
    } else {
        ("404 Not Found", r#"{"error":"not found"}"#.to_string())
    };

    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
}

/// Start the opt-in read-only localhost HTTP listener if `KIVI_DEBUG_HTTP_ADDR` is set.
pub fn maybe_spawn_loopback_inspector(app: AppHandle) {
    let Ok(raw_addr) = std::env::var("KIVI_DEBUG_HTTP_ADDR") else {
        return;
    };
    let addr = match parse_loopback_bind_addr(&raw_addr) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("[kiviTuner debug_http] {msg}");
            return;
        }
    };
    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[kiviTuner debug_http] Failed to bind {addr}: {e}");
            return;
        }
    };
    let _ = std::thread::Builder::new()
        .name("kivi-debug-http".to_string())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                handle_client(stream, &app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_loopback_bind_addresses_and_accepts_localhost() {
        assert!(parse_loopback_bind_addr("127.0.0.1:17420").is_ok());
        assert!(parse_loopback_bind_addr("[::1]:17420").is_ok());
        assert!(parse_loopback_bind_addr("0.0.0.0:17420").is_err());
        assert!(parse_loopback_bind_addr("192.168.1.50:17420").is_err());
    }
}
