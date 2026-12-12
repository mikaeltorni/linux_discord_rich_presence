//! CLI tests for the `setup` subcommand: the client id is saved only to the
//! user config with mode 0600, output is masked, bad ids are rejected, and
//! `--test` fails cleanly without a Discord socket.

use linux_discord_rich_presence::ipc::{read_frame, write_frame, OP_FRAME, OP_HANDSHAKE};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Build a command for the compiled binary.
///
/// Parameters: none.
/// Returns: Command preconfigured with the binary path.
fn bin() -> Command {
    println!("bin parameters=none");
    let command = Command::new(env!("CARGO_BIN_EXE_linux-discord-rich-presence"));
    println!("bin return={command:?}");
    command
}

/// Point a CLI invocation at local, side-effect-free service-manager doubles.
///
/// Parameters: root - isolated config, runtime and command directory.
/// Returns: setup command configured to record systemctl and loginctl calls.
fn isolated_setup(root: &Path) -> Command {
    println!("isolated_setup parameters root={root:?}");
    let commands = root.join("commands");
    fs::create_dir_all(&commands).unwrap();
    for tool in ["systemctl", "loginctl"] {
        let path = commands.join(tool);
        fs::write(
            &path,
            r#"#!/bin/sh
tool="${0##*/}"
printf '%s %s
' "$tool" "$*" >> "$SERVICE_CALLS"
[ -s "$XDG_CONFIG_HOME/linux-discord-rich-presence/client_id" ] && [ "$tool" != "$FAIL_STARTUP" ]
"#,
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let mut command = bin();
    command
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_RUNTIME_DIR", root.join("runtime"))
        .env("PATH", commands)
        .env("SERVICE_CALLS", root.join("service-calls"))
        .env_remove("FAIL_STARTUP");
    println!("isolated_setup return={command:?}");
    command
}

/// Verify setup saves a private ID and enables the service across logins.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn setup_saves_id_with_0600_and_masks_output() {
    println!("setup_saves_id_with_0600_and_masks_output parameters=none");
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-setupcli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let config = root.join("config");
    let runtime = root.join("runtime");
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&runtime).unwrap();
    let id = "123456789012345678";

    let out = isolated_setup(&root).args(["setup", id]).output().unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains(id),
        "stdout must not contain the raw id: {stdout}"
    );
    assert!(
        stdout.contains("…5678"),
        "stdout should show masked id: {stdout}"
    );

    let file = config.join("linux-discord-rich-presence/client_id");
    assert_eq!(fs::read_to_string(&file).unwrap().trim(), id);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(config.join("linux-discord-rich-presence"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::read_to_string(root.join("service-calls")).expect("setup should configure startup"),
        "systemctl --user enable --now linux-discord-rich-presence.service\nloginctl enable-linger\n"
    );
    // Nothing was written into the repository checkout.
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(!repo.join("client_id").exists());
    let _ = fs::remove_dir_all(&root);
    println!("setup_saves_id_with_0600_and_masks_output return=None");
}

/// Verify invalid IDs, including pasted Unicode, leave the configuration untouched.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn setup_rejects_bad_id_and_writes_nothing() {
    println!("setup_rejects_bad_id_and_writes_nothing parameters=none");
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-setupbad-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let config = root.join("config");
    fs::create_dir_all(&config).unwrap();

    for id in ["not-an-id", "𝟙𝟚a"] {
        let out = isolated_setup(&root).args(["setup", id]).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "{id}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("invalid client id"));
        assert!(!config
            .join("linux-discord-rich-presence/client_id")
            .exists());
        assert!(!root.join("service-calls").exists());
    }
    let _ = fs::remove_dir_all(&root);
    println!("setup_rejects_bad_id_and_writes_nothing return=None");
}

#[test]
fn setup_with_directory_at_target_gives_actionable_error() {
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-setupdir-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let config = root.join("config");
    let target = config.join("linux-discord-rich-presence/client_id");
    fs::create_dir_all(&target).unwrap(); // the mistaken manual `mkdir client_id`

    let out = bin()
        .args(["setup", "123456789012345678"])
        .env("XDG_CONFIG_HOME", &config)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("exists as a directory"), "stderr: {stderr}");
    assert!(
        stderr.contains("rmdir"),
        "stderr should name the fix: {stderr}"
    );
    assert!(target.is_dir(), "the directory must be left untouched");
    let _ = fs::remove_dir_all(&root);
}

/// Verify an unavailable Discord client leaves successful startup configured.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn setup_test_without_discord_socket_fails_with_clear_error() {
    println!("setup_test_without_discord_socket_fails_with_clear_error parameters=none");
    let root: PathBuf = std::env::temp_dir().join(format!("ldrp-setuptest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let config = root.join("config");
    let runtime = root.join("runtime");
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&runtime).unwrap(); // empty: no discord-ipc-* here

    let out = isolated_setup(&root)
        .args(["setup", "123456789012345678", "--test"])
        .output()
        .unwrap();
    // The id is saved, but the test update cannot connect without a socket
    // (or Discord rejects the synthetic id); either way it must be nonzero
    // and explain why.
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("no Discord IPC socket")
            || stderr.contains("Invalid Client ID")
            || stderr.contains("discord"),
        "stderr: {stderr}"
    );
    assert!(config
        .join("linux-discord-rich-presence/client_id")
        .is_file());
    assert!(fs::read_to_string(root.join("service-calls"))
        .unwrap()
        .contains("loginctl enable-linger"));
    let _ = fs::remove_dir_all(&root);
    println!("setup_test_without_discord_socket_fails_with_clear_error return=None");
}

/// Verify a failed user-manager action leaves the saved ID available for retry.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn setup_reports_partial_startup_failure() {
    println!("setup_reports_partial_startup_failure parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-setup-startup-{}", std::process::id()));
    for (tool, message) in [
        ("systemctl", "could not enable the user service"),
        ("loginctl", "could not enable boot startup"),
    ] {
        let config = root.join(tool);
        let id = "123456789012345678";
        let out = isolated_setup(&config)
            .args(["setup", id])
            .env("FAIL_STARTUP", tool)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{tool}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{tool}"
        );
        let saved = config.join("config/linux-discord-rich-presence/client_id");
        assert_eq!(fs::read_to_string(saved).unwrap().trim(), id);
    }
    fs::remove_dir_all(&root).unwrap();
    println!("setup_reports_partial_startup_failure return=None");
}

/// Verify an idle setup test and one-shot update send a clear without showing a card.
///
/// Parameters: none.
/// Returns: None.
#[test]
fn setup_test_and_once_clear_presence_when_idle() {
    println!("setup_test_and_once_clear_presence_when_idle parameters=none");
    let root = std::env::temp_dir().join(format!("ldrp-setup-idle-{}", std::process::id()));
    let runtime = root.join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    let socket = runtime.join("discord-ipc-0");
    let listener = UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();

    let server = std::thread::spawn(move || {
        let mut updates = Vec::new();
        for _ in 0..2 {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut stream = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("mock Discord accept failed: {error}"),
                }
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            assert_eq!(read_frame(&mut stream).unwrap().0, OP_HANDSHAKE);
            write_frame(&mut stream, OP_FRAME, r#"{"cmd":"DISPATCH","evt":"READY"}"#).unwrap();
            let (opcode, body) = read_frame(&mut stream).unwrap();
            assert_eq!(opcode, OP_FRAME);
            let update: Value = serde_json::from_str(&body).unwrap();
            assert_eq!(update["cmd"], "SET_ACTIVITY");
            updates.push(update["args"].get("activity").unwrap().clone());
            let ack = json!({"cmd":"SET_ACTIVITY","evt":null,"nonce":update["nonce"],"data":null});
            write_frame(&mut stream, OP_FRAME, &ack.to_string()).unwrap();
        }
        updates
    });

    let config = root.join("config");
    let id = "123456789012345678";
    let setup = isolated_setup(&root)
        .env("ACC_TRACKER_STATE_DIR", &root)
        .args(["setup", id, "--test"])
        .output()
        .unwrap();
    let once = bin()
        .env("HOME", &root)
        .env("XDG_CONFIG_HOME", config)
        .env_remove("DISCORD_RICH_PRESENCE_CLIENT_ID")
        .args(["--once", "--state-dir"])
        .arg(&root)
        .arg("--socket")
        .arg(&socket)
        .output()
        .unwrap();
    let updates = server.join().unwrap();
    fs::remove_dir_all(&root).unwrap();

    assert!(
        setup.status.success(),
        "setup stderr: {}",
        String::from_utf8_lossy(&setup.stderr)
    );
    assert!(
        once.status.success(),
        "--once stderr: {}",
        String::from_utf8_lossy(&once.stderr)
    );
    assert_eq!(updates, vec![Value::Null, Value::Null]);
    println!("setup_test_and_once_clear_presence_when_idle return=None");
}
