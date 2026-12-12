//! CLI test: --dry-run prints a redacted payload without any socket.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Verify dry-run output and invalid command handling.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn dry_run_prints_redacted_payload_and_makes_no_connections() {
    println!("dry_run_prints_redacted_payload_and_makes_no_connections parameters=none");
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let state_dir = root.join("state");
    fs::create_dir_all(&state_dir).unwrap();
    let now = linux_discord_rich_presence::acc_stats::now_epoch();
    let (y, m, d) = linux_discord_rich_presence::date::civil_from_days(now.div_euclid(86_400));
    let today = format!("{y:04}-{m:02}-{d:02}");
    let tokens = serde_json::json!({ "daily": { today.as_str(): 42000 } });
    fs::write(state_dir.join("daily_token_usage.json"), tokens.to_string()).unwrap();
    let state = serde_json::json!({
        "agents": { "a": { "model_name": "Secret Model Y", "last_activity_at": format!("{today}T10:00:00+00:00") } }
    });
    fs::write(state_dir.join("state.json"), state.to_string()).unwrap();

    let status_path = state_dir.join("agent_status_snapshot.json");
    fs::write(&status_path, r#"{"by_note_id":{"a":{"run_active":true}}}"#).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .env("HOME", &root)
        .args(["--state-dir", state_dir.to_str().unwrap(), "--dry-run"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("42K tokens"), "stdout: {stdout}");
    assert!(stdout.contains("Unavailable as favourite model"), "stdout: {stdout}");
    assert!(
        !stdout.contains("Secret Model Y"),
        "stdout leaks model name: {stdout}"
    );

    fs::write(status_path, r#"{"by_note_id":{}}"#).unwrap();
    let idle = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .env("HOME", &root)
        .args(["--state-dir", state_dir.to_str().unwrap(), "--dry-run"])
        .output()
        .unwrap();
    assert!(idle.status.success());
    let stdout = String::from_utf8_lossy(&idle.stdout);
    assert!(stdout.contains(r#""activity": null"#), "stdout: {stdout}");
    assert!(!stdout.contains("Agents running: 0"), "stdout: {stdout}");

    let bad = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .args(["--bogus-flag"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2), "unknown args must exit 2");
    let _ = fs::remove_dir_all(&root);
    println!("dry_run_prints_redacted_payload_and_makes_no_connections return=None");
}

/// Publish real aggregated Codex usage with an absent ACC state directory.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn dry_run_reads_multiple_codex_homes_without_acc() {
    println!("dry_run_reads_multiple_codex_homes_without_acc parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-standalone-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let collector = std::env::var_os("CODEX_TOKEN_COUNTER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/bin"))
        .join("linux_codex_token_counter.py");
    let installed = bin.join("linux_codex_token_counter.py");
    fs::copy(collector, &installed).unwrap();
    let now = linux_discord_rich_presence::acc_stats::now_epoch();
    let homes = [root.join("first"), root.join("second")];
    for (home, tokens) in homes.iter().zip([13000, 29000]) {
        let sessions = home.join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let event = serde_json::json!({
            "timestamp": now - 60,
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "info": {"total_token_usage": {"total_tokens": tokens}}
            }
        });
        fs::write(sessions.join("standalone.jsonl"), event.to_string()).unwrap();
    }
    let absent_state = root.join(".local/state/codex-agent-tracker");
    let output = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
        .env("HOME", &root)
        .env("DISCORD_CODEX_HOMES", std::env::join_paths(&homes).unwrap())
        .env_remove("ACC_TRACKER_STATE_DIR")
        .arg("--dry-run")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("42K tokens"), "stdout: {stdout}");
    assert!(!stdout.contains("Agents running:"), "stdout: {stdout}");
    assert!(!absent_state.exists());
    fs::remove_dir_all(root).unwrap();
    println!("dry_run_reads_multiple_codex_homes_without_acc return=None");
}
