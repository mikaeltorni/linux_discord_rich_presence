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
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;
const MAX_FRAME_LEN: usize = 1024 * 1024;

/// Inspect a server frame, returning Err when Discord closed the connection
/// (opcode 2) or reported an ERROR event, with the server's code/message.
///
/// Parameters: op - frame opcode; body - frame JSON text.
/// Returns: Ok(()) for normal frames, Err with the server reason otherwise.
pub fn check_server_frame(op: u32, body: &str) -> std::io::Result<()> {
    println!("check_server_frame parameters op={op} body_len={}", body.len());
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
    println!("check_server_frame return=Ok(())");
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
    println!("read_frame parameters stream={stream:?}");
    let mut header = [0u8; 8];
    stream.read_exact(&mut header)?;
    let op = u32::from_le_bytes(header[0..4].try_into().unwrap_or([0; 4]));
    let len = u32::from_le_bytes(header[4..8].try_into().unwrap_or([0; 4])) as usize;
    if len > MAX_FRAME_LEN {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Discord IPC frame exceeds 1 MiB",
        ));
    }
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
    println!("connect_and_handshake parameters socket={socket:?} client_id=[redacted]");
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let hello = json!({ "v": 1, "client_id": client_id }).to_string();
    write_frame(&mut stream, OP_HANDSHAKE, &hello)?;
    let (op, body) = read_response(&mut stream, "Discord handshake")?;
    check_server_frame(op, &body).map_err(|error| {
        std::io::Error::new(
            error.kind(),
            error.to_string().replace(client_id, "[redacted]"),
        )
    })?;
    let ready = serde_json::from_str::<Value>(&body)
        .is_ok_and(|frame| frame["evt"] == "READY");
    if op != OP_FRAME || !ready {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Discord handshake did not return READY",
        ));
    }
    println!("connect_and_handshake return={stream:?}");
    Ok(stream)
}

/// Read the next response and answer any IPC ping that arrives first.
///
/// Parameters: stream - Discord connection; phase - operation name for I/O errors.
/// Returns: the next non-ping frame or an I/O error.
fn read_response(stream: &mut UnixStream, phase: &str) -> std::io::Result<(u32, String)> {
    println!("read_response parameters stream={stream:?} phase={phase}");
    loop {
        let frame = read_frame(stream)
            .map_err(|error| std::io::Error::new(error.kind(), format!("{phase}: {error}")))?;
        if frame.0 != OP_PING {
            println!("read_response return opcode={} body_len={}", frame.0, frame.1.len());
            return Ok(frame);
        }
        write_frame(stream, OP_PONG, &frame.1)?;
    }
}

/// Send one SET_ACTIVITY command frame.
///
/// Parameters: stream - handshaken socket; payload - SET_ACTIVITY JSON.
/// Returns: io::Result of the write.
pub fn send_activity(stream: &mut UnixStream, payload: &Value) -> std::io::Result<()> {
    println!("send_activity parameters payload={payload}");
    write_frame(stream, OP_FRAME, &payload.to_string())
}

/// Publish fresh ACC stats over an open Discord connection.
///
/// Parameters: stream - handshaken connection; state_dir - ACC state; now - epoch seconds.
/// Returns: sent SET_ACTIVITY payload after Discord acknowledges it, or an error.
pub fn publish_activity(
    stream: &mut UnixStream,
    state_dir: &Path,
    now: i64,
) -> Result<Value, String> {
    println!("publish_activity parameters stream={stream:?} state_dir={state_dir:?} now={now}");
    let stats = acc_stats::load_stats(state_dir, now);
    let activity = presence::build_activity(&stats, now);
    let payload = presence::build_set_activity(std::process::id(), &activity, &format!("ldrp-{now}"));
    publish_payload(stream, &payload)?;
    println!("publish_activity return={payload}");
    Ok(payload)
}

/// Send a constructed payload and require the matching Discord acknowledgment.
/// Parameters: stream - handshaken connection; payload - SET_ACTIVITY command.
/// Returns: unit after acknowledgment, or a connection or protocol error.
pub fn publish_payload(stream: &mut UnixStream, payload: &Value) -> Result<(), String> {
    println!("publish_payload parameters stream={stream:?} payload={payload}");
    send_activity(stream, payload).map_err(|error| error.to_string())?;
    let (op, body) = read_response(stream, "Discord activity acknowledgment")
        .map_err(|error| error.to_string())?;
    check_server_frame(op, &body).map_err(|error| error.to_string())?;
    let ack: Value = serde_json::from_str(&body)
        .map_err(|error| format!("invalid Discord activity acknowledgment: {error}"))?;
    if op != OP_FRAME || ack["cmd"] != "SET_ACTIVITY" || ack["nonce"] != payload["nonce"] {
        return Err("unexpected Discord activity acknowledgment".to_owned());
    }
    println!("publish_payload return=Ok(())");
    Ok(())
}

/// Connect and send a constructed payload once.
/// Parameters: socket - Discord IPC socket; client_id - application ID; payload - SET_ACTIVITY command.
/// Returns: acknowledged payload, or a redacted connection error.
pub fn send_once(socket: &Path, client_id: &str, payload: &Value) -> Result<Value, String> {
    println!("send_once parameters socket={socket:?} client_id=[redacted] payload={payload}");
    let result = connect_and_handshake(socket, client_id)
        .map_err(|error| error.to_string())
        .and_then(|mut stream| publish_payload(&mut stream, payload))
        .map(|()| payload.clone())
        .map_err(|error| error.replace(client_id, "[redacted]"));
    println!("send_once return={result:?}");
    result
}

/// Connect, handshake, and send one Discord update.
///
/// Parameters: state_dir - ACC tracker state directory; socket - IPC socket;
/// client_id - Discord application id; now - current epoch seconds.
/// Returns: sent SET_ACTIVITY payload after Discord acknowledges it, or an error.
pub fn run_once(state_dir: &Path, socket: &Path, client_id: &str, now: i64) -> Result<Value, String> {
    println!("run_once parameters state_dir={state_dir:?} socket={socket:?} client_id=[redacted] now={now}");
    let mut stream = connect_and_handshake(socket, client_id).map_err(|error| error.to_string())?;
    let payload = publish_activity(&mut stream, state_dir, now)
        .map_err(|error| error.replace(client_id, "[redacted]"))?;
    println!("run_once return={payload}");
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

    /// Verify a handshake, ping response and acknowledged activity update.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn frame_roundtrip_over_unix_socket() {
        println!("frame_roundtrip_over_unix_socket parameters=none");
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
            write_frame(&mut stream, OP_PING, r#"{"ping":true}"#).unwrap();
            assert_eq!(read_frame(&mut stream).unwrap(), (OP_PONG, r#"{"ping":true}"#.to_owned()));
            let request: Value = serde_json::from_str(&payload).unwrap();
            let reply = json!({"cmd":"SET_ACTIVITY","evt":null,"nonce":request["nonce"]});
            write_frame(&mut stream, OP_FRAME, &reply.to_string()).unwrap();
            payload
        });
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let payload = run_once(&state, &socket, "123456789", 1_800_000_000).unwrap();
        let received = server.join().unwrap();
        assert_eq!(payload.to_string(), received);
        assert!(payload.to_string().contains("SET_ACTIVITY"));
        let _ = std::fs::remove_dir_all(&dir);
        println!("frame_roundtrip_over_unix_socket return=None");
    }
}
