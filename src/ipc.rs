//! Minimal Discord IPC client over a Unix domain socket (std-only).
//!
//! Protocol: each message is an 8-byte little-endian header (u32 opcode,
//! u32 payload length) followed by a UTF-8 JSON payload. Opcode 0 is the
//! handshake (`{"v":1,"client_id":...}`); opcode 1 carries commands such as
//! SET_ACTIVITY. Sockets are discovered as `discord-ipc-0..9` in
//! `$XDG_RUNTIME_DIR`, its `snap.*` subdirectories (snap Discord keeps its
//! socket in `$XDG_RUNTIME_DIR/snap.discord/`), and `/tmp`.

use crate::acc_stats;
use crate::presence;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// IPC opcode for the initial handshake.
pub const OP_HANDSHAKE: u32 = 0;
/// IPC opcode for command/data frames.
pub const OP_FRAME: u32 = 1;
/// IPC opcode for connection close frames.
pub const OP_CLOSE: u32 = 2;

/// Inspect a server frame, returning Err when Discord closed the connection
/// (opcode 2) or reported an ERROR event, with the server's code/message.
///
/// Parameters: op - frame opcode; body - frame JSON text.
/// Returns: Ok(()) for normal frames, Err with the server reason otherwise.
pub fn check_server_frame(op: u32, body: &str) -> std::io::Result<()> {
    println!("check_server_frame parameters op={op} body={body}");
    if op == OP_CLOSE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::ConnectionAborted,
            format!("discord closed connection: {body}"),
        ));
    }
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if v.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
            let detail = v
                .get("data")
                .map(|d| d.to_string())
                .unwrap_or_else(|| body.to_string());
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("discord error: {detail}"),
            ));
        }
    }
    Ok(())
}

/// Resolve the runtime directory: $XDG_RUNTIME_DIR when set, else
/// /run/user/<uid> derived from /proc/self/status (systemd user services do
/// not always inherit the variable), else /tmp.
///
/// Parameters: none.
/// Returns: runtime directory path.
pub fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(first) = rest.split_whitespace().next() {
                    if let Ok(uid) = first.parse::<u32>() {
                        return PathBuf::from(format!("/run/user/{uid}"));
                    }
                }
            }
        }
    }
    PathBuf::from("/tmp")
}

/// Find the first existing Discord IPC socket below a runtime directory,
/// scanning the directory itself and its snap.* subdirectories, then /tmp.
///
/// Parameters: runtime - runtime directory to scan (e.g. from runtime_dir()).
/// Returns: Some(socket path) when Discord is running, else None.
pub fn find_discord_socket_in(runtime: &Path) -> Option<PathBuf> {
    println!("find_discord_socket_in parameters runtime={runtime:?}");
    let mut bases = vec![runtime.to_path_buf(), PathBuf::from("/tmp")];
    if let Ok(entries) = std::fs::read_dir(runtime) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("snap.") && entry.path().is_dir() {
                bases.push(entry.path());
            }
        }
    }
    for base in bases {
        for i in 0..10 {
            let candidate = base.join(format!("discord-ipc-{i}"));
            if candidate.exists() {
                println!("find_discord_socket_in return={candidate:?}");
                return Some(candidate);
            }
        }
    }
    println!("find_discord_socket_in return=None");
    None
}

/// Find the first existing Discord IPC socket on this machine.
///
/// Parameters: none (uses runtime_dir()).
/// Returns: Some(socket path) when Discord is running, else None.
pub fn find_discord_socket() -> Option<PathBuf> {
    find_discord_socket_in(&runtime_dir())
}

/// Write one framed IPC message.
///
/// Parameters: stream - connected socket; op - opcode; payload - JSON text.
/// Returns: io::Result of the write.
pub fn write_frame(stream: &mut UnixStream, op: u32, payload: &str) -> std::io::Result<()> {
    println!("write_frame parameters op={op} payload_len={}", payload.len());
    stream.write_all(&op.to_le_bytes())?;
    stream.write_all(&(payload.len() as u32).to_le_bytes())?;
    stream.write_all(payload.as_bytes())?;
    stream.flush()
}

/// Read one framed IPC message.
///
/// Parameters: stream - connected socket.
/// Returns: io::Result of (opcode, JSON payload text).
pub fn read_frame(stream: &mut UnixStream) -> std::io::Result<(u32, String)> {
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let op = u32::from_le_bytes(header[0..4].try_into().unwrap_or([0; 4]));
    let len = u32::from_le_bytes(header[4..8].try_into().unwrap_or([0; 4])) as usize;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf)?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    println!("read_frame return op={op} payload_len={}", text.len());
    Ok((op, text))
}

/// Connect to the socket and perform the IPC handshake.
///
/// Parameters: socket - IPC socket path; client_id - Discord application id.
/// Returns: io::Result of the handshaken stream (READY received).
pub fn connect_and_handshake(socket: &Path, client_id: &str) -> std::io::Result<UnixStream> {
    println!("connect_and_handshake parameters socket={socket:?} client_id={client_id}");
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let hello = json!({ "v": 1, "client_id": client_id }).to_string();
    write_frame(&mut stream, OP_HANDSHAKE, &hello)?;
    let (op, body) = read_frame(&mut stream)?;
    println!("connect_and_handshake response op={op} body={body}");
    check_server_frame(op, &body)?;
    if op != OP_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("unexpected handshake opcode {op}: {body}"),
        ));
    }
    Ok(stream)
}

/// Send one SET_ACTIVITY command frame.
///
/// Parameters: stream - handshaken socket; payload - SET_ACTIVITY JSON.
/// Returns: io::Result of the write.
pub fn send_activity(stream: &mut UnixStream, payload: &Value) -> std::io::Result<()> {
    println!("send_activity parameters payload={payload}");
    write_frame(stream, OP_FRAME, &payload.to_string())
}

/// Connect, handshake, compute stats, send one redacted SET_ACTIVITY frame.
///
/// Parameters: state_dir - ACC tracker state dir; socket - IPC socket path;
/// client_id - Discord application id; now - current epoch seconds.
/// Returns: Ok(sent payload) on success, Err(message) otherwise.
pub fn run_once(state_dir: &Path, socket: &Path, client_id: &str, now: i64) -> Result<Value, String> {
    println!("run_once parameters state_dir={state_dir:?} socket={socket:?} now={now}");
    let stats = acc_stats::load_stats(state_dir, now);
    let activity = presence::build_activity(&stats, now);
    let payload = presence::build_set_activity(std::process::id(), &activity, &format!("ldrp-{now}"));
    let mut stream = connect_and_handshake(socket, client_id).map_err(|e| e.to_string())?;
    send_activity(&mut stream, &payload).map_err(|e| e.to_string())?;
    // Read the ack and surface any close/error frame from Discord.
    let (op, body) = read_frame(&mut stream).map_err(|e| e.to_string())?;
    println!("run_once ack op={op} body={body}");
    check_server_frame(op, &body).map_err(|e| e.to_string())?;
    println!("run_once return=Ok(payload)");
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn discovers_socket_in_snap_subdirectory() {
        let dir = std::env::temp_dir().join(format!("ldrp-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let snap = dir.join("snap.discord");
        std::fs::create_dir_all(&snap).unwrap();
        std::fs::write(snap.join("discord-ipc-0"), b"").unwrap();
        assert_eq!(
            find_discord_socket_in(&dir),
            Some(snap.join("discord-ipc-0"))
        );
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        // /tmp fallback may or may not have a socket; only assert the snap hit above.
        let _ = empty;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_frame_on_handshake_is_surfaced() {
        let dir = std::env::temp_dir().join(format!("ldrp-close-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_frame(&mut stream).unwrap();
            write_frame(&mut stream, OP_CLOSE, r#"{"code":4000,"message":"Invalid Client ID"}"#).unwrap();
        });
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let err = run_once(&state, &socket, "000000000000000000", 1_800_000_000).unwrap_err();
        server.join().unwrap();
        assert!(err.contains("Invalid Client ID"), "err: {err}");
        assert!(err.contains("4000"), "err: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn error_event_on_ack_is_surfaced() {
        let dir = std::env::temp_dir().join(format!("ldrp-err-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_frame(&mut stream).unwrap();
            write_frame(&mut stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#).unwrap();
            let _ = read_frame(&mut stream).unwrap();
            write_frame(
                &mut stream,
                OP_FRAME,
                r#"{"cmd":"SET_ACTIVITY","evt":"ERROR","data":{"code":4009,"message":"Invalid asset"}}"#,
            )
            .unwrap();
        });
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let err = run_once(&state, &socket, "123456789", 1_800_000_000).unwrap_err();
        server.join().unwrap();
        assert!(err.contains("Invalid asset"), "err: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frame_roundtrip_over_unix_socket() {
        let dir = std::env::temp_dir().join(format!("ldrp-ipc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("discord-ipc-0");
        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (op, hello) = read_frame(&mut stream).unwrap();
            assert_eq!(op, OP_HANDSHAKE);
            assert!(hello.contains("client_id"));
            write_frame(&mut stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#).unwrap();
            let (op2, payload) = read_frame(&mut stream).unwrap();
            assert_eq!(op2, OP_FRAME);
            write_frame(&mut stream, OP_FRAME, r#"{"cmd":"SET_ACTIVITY","evt":null,"data":{}}"#).unwrap();
            payload
        });
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let payload = run_once(&state, &socket, "123456789", 1_800_000_000).unwrap();
        let received = server.join().unwrap();
        assert_eq!(payload.to_string(), received);
        assert!(payload.to_string().contains("SET_ACTIVITY"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
