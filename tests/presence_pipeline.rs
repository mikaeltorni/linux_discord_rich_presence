//! End-to-end pipeline test: fixture ACC state -> stats -> redacted payload
//! sent through a mock Discord IPC socket.

use linux_discord_rich_presence::date;
use linux_discord_rich_presence::ipc::{read_frame, write_frame, OP_FRAME, OP_HANDSHAKE};
use std::fs;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

/// Write a fixture ACC state dir containing secret values that must never leak.
///
/// Parameters: dir - directory to populate; now - fixed "current" epoch seconds.
/// Returns: None.
fn write_fixture_state(dir: &Path, now: i64) {
    println!("write_fixture_state parameters dir={dir:?} now={now}");
    let fmt = |offset_days: i64| -> String {
        let (y, m, d) = date::civil_from_days(now.div_euclid(86_400) + offset_days);
        format!("{y:04}-{m:02}-{d:02}")
    };
    let today = fmt(0);
    let yesterday = fmt(-1);
    let old = fmt(-10);
    fs::write(
        dir.join("daily_token_usage.json"),
        format!(
            r#"{{"daily":{{"{today}":669780000,"{yesterday}":0,"{old}":999999}}}}"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("daily_agent_runtime.json"),
        format!(
            r#"{{"coverage":[[{a},{b}],[{c},{d}]],"daily":{{}}}}"#,
            a = now - 3600,
            b = now - 600,
            c = now - 90_000,
            d = now - 89_000
        ),
    )
    .unwrap();
    let mut commits = serde_json::Map::new();
    commits.insert("2026-12-04".to_owned(), 3.into());
    commits.insert("2026-12-03".to_owned(), 2.into());
    commits.insert(old.clone(), 77.into());
    let mut stars = serde_json::Map::new();
    stars.insert(old.clone(), 5.into());
    let mut star_actors = serde_json::Map::new();
    star_actors.insert(old.clone(), serde_json::json!({ "added": ["secret_actor"] }));
    let mut daily = serde_json::Map::new();
    daily.insert("commits".to_string(), commits.into());
    daily.insert("stars".to_string(), stars.into());
    daily.insert("star_actors".to_string(), star_actors.into());
    daily.insert("tokens".to_string(), serde_json::Map::new().into());
    daily.insert("runtime".to_owned(), serde_json::json!({
        today: {"seconds": 9000}, yesterday: {"seconds": 0}, old: {"seconds": 80000}
    }));
    let mut doc = serde_json::Map::new();
    doc.insert("daily".to_string(), daily.into());
    doc.insert(
        "aliases".to_string(),
        serde_json::json!({ "/home/mk/projects/secret_project": {} }),
    );
    fs::write(dir.join("daily_activity.json"), serde_json::Value::Object(doc).to_string()).unwrap();
    fs::write(
        dir.join("agent_status_snapshot.json"),
        r#"{"by_note_id":{"a":{"run_active":true,"active_turn":true,"kind":"codex","project_path":"/home/mk/projects/secret_project"},"b":{"run_active":false,"active_turn":true,"kind":"vibe"},"c":{"run_active":false,"active_turn":false}}}"#,
    )
    .unwrap();
    let iso = |secs: i64| -> String {
        let (y, m, d) = date::civil_from_days(secs.div_euclid(86_400));
        let rem = secs.rem_euclid(86_400);
        format!(
            "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+00:00",
            rem / 3600,
            (rem % 3600) / 60,
            rem % 60
        )
    };
    let mut agents = Vec::new();
    for (model, effort, offset) in [
        ("GPT-6.2 Sol", "high", -60),
        ("GPT-6.2 Sol", "high", -120),
        ("GPT-6.2 Sol", "medium", -180),
        ("Mistral Large 4", "medium", -30),
        ("Mistral Large 4", "medium", -90),
        ("Mistral Large 4", "medium", -90_000),
        ("Mistral Large 4", "medium", 30),
    ] {
        agents.push(serde_json::json!({
            "model": model,
            "reasoning_effort": effort,
            "last_activity_at": iso(now + offset),
            "project": "secret_project",
            "kind": "codex",
        }));
    }
    fs::write(
        dir.join("model_status_bar.json"),
        serde_json::json!({ "providers": [{ "agents": agents }] }).to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("state.json"),
        format!(
            r#"{{"agents":{{"a":{{"model_name":"Secret Model X","last_activity_at":"{}"}},"b":{{"model_name":"Secret Model X","last_activity_at":"{}"}}}}}}"#,
            iso(now - 60),
            iso(now - 120)
        ),
    )
    .unwrap();
    println!("write_fixture_state return=None");
}

/// Mock Discord IPC server: answer the handshake, capture the SET_ACTIVITY frame.
///
/// Parameters: socket - path to bind; tx - channel for the captured payload.
/// Returns: JoinHandle of the server thread.
fn mock_discord(socket: &Path, tx: mpsc::Sender<String>) -> thread::JoinHandle<()> {
    println!("mock_discord parameters socket={socket:?} tx={tx:?}");
    let listener = UnixListener::bind(socket).unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let (op, _hello) = read_frame(&mut stream).unwrap();
        assert_eq!(op, OP_HANDSHAKE);
        write_frame(&mut stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#).unwrap();
        let (op, payload) = read_frame(&mut stream).unwrap();
        assert_eq!(op, OP_FRAME);
        let request: serde_json::Value = serde_json::from_str(&payload).unwrap();
        let reply = serde_json::json!({"cmd":"SET_ACTIVITY","evt":null,"nonce":request["nonce"]});
        write_frame(&mut stream, OP_FRAME, &reply.to_string()).unwrap();
        tx.send(payload).unwrap();
        let _: Option<UnixStream> = None;
    });
    println!("mock_discord return={server:?}");
    server
}

/// Verify the content sent through the public IPC entrypoint.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn end_to_end_payload_is_redacted_and_correct() {
    println!("end_to_end_payload_is_redacted_and_correct parameters=none");
    let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 4, 12, 0, 0)
        .unwrap()
        .timestamp();
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let state_dir = root.join("state");
    let socket = root.join("discord-ipc-0");
    fs::create_dir_all(&state_dir).unwrap();
    write_fixture_state(&state_dir, now);

    let (tx, rx) = mpsc::channel();
    let server = mock_discord(&socket, tx);

    let sent = linux_discord_rich_presence::ipc::run_once(&state_dir, &socket, "123456789", now).unwrap();
    let received = rx.recv().unwrap();
    server.join().unwrap();

    assert_eq!(sent.to_string(), received, "server must receive exactly what was sent");
    let text = received;
    let payload: serde_json::Value = serde_json::from_str(&text).unwrap();
    let activity = &payload["args"]["activity"];
    assert_eq!(
        activity["details"],
        "2 running | 4 commits | 670M tokens | 2h30m total runtime | GPT-6.2 Sol (high) as favourite model"
    );
    assert!(activity.get("timestamps").is_none());
    assert!(activity.get("state").is_none());
    // Confidential values from the fixture must never appear.
    for secret in [
        "Secret Model X",
        "secret_project",
        "secret_actor",
        "codex",
        "vibe",
        "/home/mk",
        "999999",
        "stars",
    ] {
        assert!(!text.contains(secret), "payload leaks {secret:?}: {text}");
    }
    let _ = fs::remove_dir_all(&root);
    println!("end_to_end_payload_is_redacted_and_correct return=None");
}
