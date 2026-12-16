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
    assert!(!stdout.contains("0 running |"), "stdout: {stdout}");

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
    assert!(!stdout.contains(" running |"), "stdout: {stdout}");
    assert!(!absent_state.exists());
    fs::remove_dir_all(root).unwrap();
    println!("dry_run_reads_multiple_codex_homes_without_acc return=None");
}

/// Resolve local tracker metrics and usual Codex homes without extra configuration.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn dry_run_discovers_tracker_metrics_and_numbered_codex_homes() {
    println!("dry_run_discovers_tracker_metrics_and_numbered_codex_homes parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-discovery-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let collector = std::env::var_os("CODEX_TOKEN_COUNTER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/bin"))
        .join("linux_codex_token_counter.py");
    fs::copy(collector, bin.join("linux_codex_token_counter.py")).unwrap();
    let now = chrono::Utc::now();
    for (name, tokens) in [(".codex", 13_000), (".codex-account-2", 29_000), (".codex-account-backup", 50_000)] {
        let sessions = root.join(name).join("sessions");
        fs::create_dir_all(&sessions).unwrap();
        let event = serde_json::json!({
            "timestamp": now.timestamp() - 60,
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "info": {"total_token_usage": {"total_tokens": tokens}}
            }
        });
        fs::write(sessions.join("standalone.jsonl"), event.to_string()).unwrap();
    }
    let tracker = root.join(".local/state/codex-agent-tracker");
    fs::create_dir_all(&tracker).unwrap();
    fs::write(
        tracker.join("agent_status_snapshot.json"),
        r#"{"by_note_id":{
            "a":{"phase":"RUNNING","task_time_estimate":{"status":"estimated","remaining_seconds":480}},
            "clock":{"phase":"RUNNING","run_active":true},
            "w":{"phase":"RUNNING"}
        }}"#,
    )
    .unwrap();
    let daily = serde_json::json!({
        "daily": {
            "commits": { now.with_timezone(&chrono::Local).format("%F").to_string(): 3 },
            "runtime": { now.with_timezone(&chrono::Local).format("%F").to_string(): {"seconds": 900} }
        }
    });
    fs::write(tracker.join("daily_activity.json"), daily.to_string()).unwrap();
    let model = serde_json::json!({
        "providers": [{"agents": [{"model": "Fixture Model", "last_activity_at": now.to_rfc3339()}]}]
    });
    fs::write(tracker.join("model_status_bar.json"), model.to_string()).unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"));
    command.env("HOME", &root)
        .env_remove("XDG_STATE_HOME")
        .env_remove("ACC_TRACKER_STATE_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("DISCORD_CODEX_HOMES")
        .arg("--dry-run");
    let output = command.output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for expected in ["42K tokens", "2 running", "3 commits", "15m total runtime", "Fixture Model as favourite model"] {
        assert!(stdout.contains(expected), "missing {expected:?} in stdout: {stdout}");
    }

    let xdg = root.join("custom-state");
    fs::create_dir_all(&xdg).unwrap();
    fs::rename(&tracker, xdg.join("codex-agent-tracker")).unwrap();
    let xdg_output = command.env("XDG_STATE_HOME", &xdg).output().unwrap();
    assert!(xdg_output.status.success());
    assert!(String::from_utf8_lossy(&xdg_output.stdout).contains("2 running"));

    // The local Codex collector still has 42K, but ACC already includes Codex.
    let state = xdg.join("codex-agent-tracker");
    let today = now.format("%F").to_string();
    let usage = serde_json::json!({
        "daily": {today.clone(): 375_000_000},
        "daily_by_harness": {
            "vibe": {today.clone(): 159_000_000},
            "codex": {today.clone(): 102_000_000},
            "antigravity": {today.clone(): 114_000_000}
        }
    });
    let mut activity = daily;
    activity["daily"]["tokens"] = serde_json::json!({today: 370_000_000});
    fs::write(state.join("daily_activity.json"), activity.to_string()).unwrap();
    let primary = state.join("daily_token_usage.json");
    fs::write(&primary, usage.to_string()).unwrap();
    for expected in ["375M tokens", "370M tokens"] {
        let mixed = command.output().unwrap();
        assert!(mixed.status.success());
        let text = String::from_utf8_lossy(&mixed.stdout);
        let details = text.lines().find(|line| line.trim_start().starts_with(r#""details":"#)).unwrap();
        assert!(details.contains(expected), "expected {expected}, got {details}");
        if primary.exists() {
            fs::remove_file(&primary).unwrap();
        }
    }

    // No active flags or estimate: an unconfirmed RUNNING row stays hidden.
    fs::write(
        xdg.join("codex-agent-tracker/agent_status_snapshot.json"),
        r#"{"by_note_id":{"w":{"phase":"RUNNING"}}}"#,
    )
    .unwrap();
    let waiting_output = command.env("XDG_STATE_HOME", &xdg).output().unwrap();
    assert!(waiting_output.status.success());
    let waiting_stdout = String::from_utf8_lossy(&waiting_output.stdout);
    assert!(
        !waiting_stdout.contains("running |"),
        "waiting agent must not be counted: {waiting_stdout}"
    );

    let standalone = command
        .env("ACC_TRACKER_STATE_DIR", root.join("missing-tracker"))
        .output().unwrap();
    assert!(standalone.status.success());
    assert!(String::from_utf8_lossy(&standalone.stdout).contains("42K tokens"));
    assert!(!String::from_utf8_lossy(&standalone.stdout).contains("in the past 24 hours"));

    let single = command.env("CODEX_HOME", root.join(".codex")).output().unwrap();
    assert!(single.status.success());
    assert!(String::from_utf8_lossy(&single.stdout).contains("13K tokens"));
    assert!(!String::from_utf8_lossy(&single.stdout).contains("in the past 24 hours"));

    let explicit = command.env("DISCORD_CODEX_HOMES", root.join(".codex-account-2")).output().unwrap();
    assert!(explicit.status.success());
    assert!(String::from_utf8_lossy(&explicit.stdout).contains("29K tokens"));
    assert!(!String::from_utf8_lossy(&explicit.stdout).contains("in the past 24 hours"));
    fs::remove_dir_all(root).unwrap();
    println!("dry_run_discovers_tracker_metrics_and_numbered_codex_homes return=None");
}

/// Verify Git history overrides inflated daily totals, including exact zero.
/// Parameters: none.
/// Returns: None.
#[test]
fn dry_run_counts_rolling_project_commits() {
    println!("dry_run_counts_rolling_project_commits parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-commits-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let collector = std::env::var_os("CODEX_TOKEN_COUNTER_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/bin"))
        .join("linux_codex_token_counter.py");
    fs::copy(collector, bin.join("linux_codex_token_counter.py")).unwrap();
    let repo = root.join("private-checkout");
    assert!(Command::new("git").args(["init", "-q"]).arg(&repo).status().unwrap().success());
    let now = chrono::Utc::now();
    let today = now.format("%F").to_string();
    let yesterday = (now - chrono::Duration::days(1)).format("%F").to_string();
    let activity = serde_json::json!({
        "projects": {repo.to_str().unwrap(): {}},
        "daily": {"commits": {today: 34, yesterday: 425}}
    });
    fs::write(root.join("daily_activity.json"), activity.to_string()).unwrap();
    fs::write(
        root.join("agent_status_snapshot.json"),
        r#"{"by_note_id":{
            "a":{"phase":"RUNNING","task_time_estimate":{"status":"estimated","remaining_seconds":60}},
            "w":{"phase":"RUNNING","task_time_estimate":{"status":"learning","remaining_seconds":null}}
        }}"#,
    )
    .unwrap();
    assert!(Command::new("git")
        .current_dir(&repo)
        .args(["config", "user.email", "me@example.org"])
        .status().unwrap().success());
    for (age, expected) in [(90_000, "| 0 commits |"), (60, "| 1 commits |")] {
        let stamp = format!("@{} +0000", now.timestamp() - age);
        assert!(Command::new("git")
            .current_dir(&repo)
            .args(["commit", "--allow-empty", "-qm", "fixture"])
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_DATE", stamp)
            .status().unwrap().success());
        let output = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"))
            .env("HOME", &root)
            .env_remove("CODEX_HOME")
            .env_remove("DISCORD_CODEX_HOMES")
            .args(["--dry-run", "--state-dir"]).arg(&root)
            .output().unwrap();
        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        let details = stdout.lines().find(|line| line.trim_start().starts_with("\"details\"")).unwrap();
        assert!(details.contains(expected), "{details}");
        assert!(!stdout.contains("private-checkout"));
    }
    fs::remove_dir_all(root).unwrap();
    println!("dry_run_counts_rolling_project_commits return=None");
}

/// Keep Discord synchronized with AFK between scans and reject stale snapshots.
/// Parameters: none.
/// Returns: None.
#[test]
fn shared_local_count_survives_between_refreshes() {
    println!("shared_local_count_survives_between_refreshes parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-refresh-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 13, 12, 0, 0)
        .unwrap();
    for (age, count, expected) in [(0, 0, 0), (360, 72, 72), (361, 72, 74), (-1, 72, 74)] {
        let snapshot = serde_json::json!({
            "updated_at": (now - chrono::Duration::seconds(age)).to_rfc3339(),
            "commits_24h": count,
            "daily": {"commits": {"2026-12-13": 74}}
        });
        fs::write(root.join("daily_activity.json"), snapshot.to_string()).unwrap();
        let stats = linux_discord_rich_presence::acc_stats::load_stats(&root, now.timestamp());
        assert_eq!(stats.commits_24h, expected, "age={age}");
    }
    fs::remove_dir_all(root).unwrap();
    println!("shared_local_count_survives_between_refreshes return=None");
}
