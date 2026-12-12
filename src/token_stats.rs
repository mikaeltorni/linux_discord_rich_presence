//! Query the shared Codex dependency for local aggregate usage.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::Value;

/// Resolve the Codex homes to pass to the shared collector.
///
/// Parameters: home - current user's home directory.
/// Returns: explicit configured homes or the default home and numbered Codex accounts.
fn codex_homes(home: &Path) -> Vec<PathBuf> {
    println!("codex_homes parameters home={home:?}");
    let configured: Vec<_> = env::var_os("DISCORD_CODEX_HOMES")
        .iter()
        .flat_map(env::split_paths)
        .filter(|path| !path.as_os_str().is_empty())
        .collect();
    let result = if !configured.is_empty() {
        configured
    } else if let Some(selected) = env::var_os("CODEX_HOME").filter(|value| !value.is_empty()) {
        vec![PathBuf::from(selected)]
    } else {
        let mut homes = vec![home.join(".codex")];
        if let Ok(entries) = fs::read_dir(home) {
            homes.extend(entries.flatten().filter_map(|entry| {
                let name = entry.file_name();
                let number = name.to_str()?.strip_prefix(".codex-account-")?;
                let path = entry.path();
                (!number.is_empty()
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && path.join("sessions").is_dir())
                .then_some(path)
            }));
        }
        homes.sort();
        homes
    };
    println!("codex_homes return={result:?}");
    result
}

/// Query the installed collector for the trailing 24 hours.
/// Parameters: now - right bound in epoch seconds.
/// Returns: processed token count, or None if the collector is unavailable.
pub fn read_codex_tokens(now: i64) -> Option<u64> {
    println!("read_codex_tokens parameters now={now}");
    let result = env::var_os("HOME").and_then(|home| {
        let home = PathBuf::from(home);
        let collector = home.join(".local/bin/linux_codex_token_counter.py");
        let mut command = Command::new(collector);
        command.arg("--now").arg(now.to_string()).stderr(Stdio::null());
        for path in codex_homes(&home) {
            command.arg("--codex-home").arg(path);
        }
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        let document: Value = serde_json::from_slice(&output.stdout).ok()?;
        document["processed_tokens"].as_u64()
    });
    println!("read_codex_tokens return={result:?}");
    result
}
