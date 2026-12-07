//! Exercise the real daemon against a temporary Discord socket.

use linux_discord_rich_presence::ipc::{read_frame, write_frame, OP_FRAME, OP_HANDSHAKE};
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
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

/// Respond to READY and a fixed number of updates on a single stream.
///
/// Parameters: stream - mock Discord connection; updates - number of sends to expect.
/// Returns: number of successful acknowledgments or the IPC error.
fn acknowledge(mut stream: UnixStream, updates: usize) -> io::Result<usize> {
    println!("acknowledge parameters stream={stream:?} updates={updates}");
    let (op, _) = read_frame(&mut stream)?;
    assert_eq!(op, OP_HANDSHAKE);
    write_frame(&mut stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY"}"#)?;
    for _ in 0..updates {
        let (op, body) = read_frame(&mut stream)?;
        assert_eq!(op, OP_FRAME);
        let request: Value = serde_json::from_str(&body)?;
        assert_eq!(request["cmd"], "SET_ACTIVITY");
        assert_eq!(
            request["args"]["activity"]["details"],
            "Agents running: 0\nCommits (24h): 0"
        );
        let ack = json!({"cmd":"SET_ACTIVITY","evt":null,"nonce":request["nonce"]});
        write_frame(&mut stream, OP_FRAME, &ack.to_string())?;
    }
    println!("acknowledge return={updates}");
    Ok(updates)
}

/// Verify repeated activity survives a disconnect and preserves client-ID privacy.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn daemon_reuses_the_connection_then_reconnects() {
    println!("daemon_reuses_the_connection_then_reconnects parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-daemon-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let socket = root.join("discord-ipc-0");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let id = "123456789012345678";

    let stdout = root.join("stdout");
    let stderr = root.join("stderr");
    let mut child = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .args(["--interval", "1", "--client-id", id, "--socket"])
        .arg(&socket)
        .arg("--state-dir")
        .arg(&root)
        .stdout(fs::File::create(&stdout).unwrap())
        .stderr(fs::File::create(&stderr).unwrap())
        .spawn()
        .unwrap();

    let received = accept(&listener)
        .and_then(|stream| acknowledge(stream, 2))
        .and_then(|first| {
            accept(&listener)
                .and_then(|stream| acknowledge(stream, 1))
                .map(|last| first + last)
        });

    let _ = child.kill();
    child.wait().unwrap();
    let output = fs::read_to_string(stdout).unwrap() + &fs::read_to_string(stderr).unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(received.unwrap(), 3);
    assert!(!output.contains(id));
    println!("daemon_reuses_the_connection_then_reconnects return=None");
}
