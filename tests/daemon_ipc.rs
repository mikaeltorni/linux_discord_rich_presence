//! Exercise the real daemon against a temporary Discord socket.

use linux_discord_rich_presence::ipc::{read_frame, write_frame, OP_FRAME, OP_HANDSHAKE};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Accept a mock Discord connection with a bounded wait.
///
/// Parameters: listener - nonblocking Discord socket listener.
/// Returns: accepted stream, or the listener error or timeout.
fn accept(listener: &UnixListener) -> io::Result<UnixStream> {
    println!("accept parameters listener={listener:?}");
    let deadline = Instant::now() + Duration::from_secs(4);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error),
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(4)))?;
    println!("accept return={stream:?}");
    Ok(stream)
}

/// Acknowledge the Discord handshake on an accepted connection.
///
/// Parameters: stream - accepted mock Discord connection.
/// Returns: handshake result.
fn handshake(stream: &mut UnixStream) -> io::Result<()> {
    println!("handshake parameters stream={stream:?}");
    let (op, _) = read_frame(stream)?;
    assert_eq!(op, OP_HANDSHAKE);
    write_frame(stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY"}"#)?;
    println!("handshake return=Ok(())");
    Ok(())
}

/// Capture and acknowledge one Discord activity update.
///
/// Parameters: stream - handshaken mock Discord connection.
/// Returns: the activity object or explicit null sent by the daemon.
fn acknowledge(stream: &mut UnixStream) -> io::Result<Value> {
    println!("acknowledge parameters stream={stream:?}");
    let (op, body) = read_frame(stream)?;
    assert_eq!(op, OP_FRAME);
    let request: Value = serde_json::from_str(&body)?;
    assert_eq!(request["cmd"], "SET_ACTIVITY");
    let activity = request["args"]
        .get("activity")
        .expect("explicit activity")
        .clone();
    let ack = json!({"cmd":"SET_ACTIVITY","evt":null,"nonce":request["nonce"]});
    write_frame(stream, OP_FRAME, &ack.to_string())?;
    println!("acknowledge return={activity}");
    Ok(activity)
}

/// Replace the fixture's live agent snapshot as ACC would.
///
/// Parameters: root - isolated ACC state directory; running - whether an agent is active.
/// Returns: result of writing and atomically replacing the snapshot.
fn set_running(root: &Path, running: bool) -> io::Result<()> {
    println!("set_running parameters root={root:?} running={running}");
    let snapshot = if running {
        json!({"by_note_id":{"agent":{"phase":"RUNNING","active_turn":true,
            "task_time_estimate":{"status":"learning","remaining_seconds":null}}}})
    } else {
        json!({"by_note_id":{"agent":{"phase":"RATE","active_turn":true,"run_active":true}}})
    };
    let staged = root.join("status.tmp");
    fs::write(&staged, snapshot.to_string())?;
    let result = fs::rename(staged, root.join("agent_status_snapshot.json"));
    println!("set_running return={result:?}");
    result
}

/// Verify idle clears, active updates, and reconnects on the real daemon CLI.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn daemon_reuses_the_connection_then_reconnects() {
    println!("daemon_reuses_the_connection_then_reconnects parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-daemon-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let socket = root.join("discord-ipc-0");
    fs::write(root.join("model_status_bar.json"), r#"{"total_running":2}"#).unwrap();
    set_running(&root, false).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let id = "123456789012345678";

    let stdout = root.join("stdout");
    let stderr = root.join("stderr");
    let mut child = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .env("HOME", &root)
        .args(["--interval", "1", "--client-id", id, "--socket"])
        .arg(&socket)
        .arg("--state-dir")
        .arg(&root)
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();

    let received = (|| -> io::Result<Vec<Value>> {
        let mut connection = accept(&listener)?;
        handshake(&mut connection)?;
        let idle = acknowledge(&mut connection)?;
        // Direct launches can be absent from the note index.
        let unlinked = json!({"by_note_id":{}, "entries":[
            {"phase":"RUNNING","active_turn":true,"kind":"vibe","note_id":""},
            {"phase":"RATE","run_active":true}
        ]});
        fs::write(root.join("agent_status_snapshot.json"), unlinked.to_string())?;
        let active = acknowledge(&mut connection)?;
        set_running(&root, false)?;
        let cleared = acknowledge(&mut connection)?;
        drop(connection);

        let mut connection = accept(&listener)?;
        handshake(&mut connection)?;
        let reconnected_idle = acknowledge(&mut connection)?;
        set_running(&root, true)?;
        let reactivated = acknowledge(&mut connection)?;
        Ok(vec![idle, active, cleared, reconnected_idle, reactivated])
    })();

    let _ = child.kill();
    child.wait().unwrap();
    let output = fs::read_to_string(stdout).unwrap() + &fs::read_to_string(stderr).unwrap();
    fs::remove_dir_all(&root).unwrap();
    let updates = received.unwrap();
    for index in [0, 2, 3] {
        assert!(
            updates[index].is_null(),
            "idle update {index}: {}",
            updates[index]
        );
    }
    for index in [1, 4] {
        assert_eq!(updates[index]["details"], "1 running | 0 commits | 0 tokens | 0s total runtime | Unavailable as favourite model");
    }
    assert!(!output.contains(id));
    println!("daemon_reuses_the_connection_then_reconnects return=None");
}
