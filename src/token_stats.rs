//! Query the shared Codex dependency for local aggregate usage.

use std::{env, path::PathBuf, process::{Command, Stdio}};

use serde_json::Value;

/// Query the installed collector for the trailing 24 hours.
/// Parameters: now - right bound in epoch seconds.
/// Returns: processed token count, or None if the collector is unavailable.
pub fn read_codex_tokens(now: i64) -> Option<u64> {
    println!("read_codex_tokens parameters now={now}");
    let result = env::var_os("HOME").and_then(|home| {
        let collector = PathBuf::from(home).join(".local/bin/linux_codex_token_counter.py");
        let mut command = Command::new(collector);
        command.arg("--now").arg(now.to_string()).stderr(Stdio::null());
        if let Some(paths) = env::var_os("DISCORD_CODEX_HOMES") {
            for path in env::split_paths(&paths).filter(|path| !path.as_os_str().is_empty()) {
                command.arg("--codex-home").arg(path);
            }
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
