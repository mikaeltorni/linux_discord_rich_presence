//! Build the redacted Discord rich-presence payload.
//!
//! The activity contains aggregate counts and the favorite model/effort.
//! Project and agent identities, star activity and credentials stay private.

use crate::acc_stats::Stats;
use serde_json::{json, Value};

/// Asset key for the large image (uploaded in the Discord application).
pub const LARGE_IMAGE: &str = "logo";
/// Hover text for the large image; deliberately generic.
pub const LARGE_TEXT: &str = "agent activity";
/// Maximum size of a Discord details/state field in UTF-8 bytes.
pub const MAX_FIELD_LEN: usize = 128;

/// Format a token count compactly (e.g. 1_500 -> "1.5k", 2_340_000 -> "2.34M").
///
/// Parameters: n - token count.
/// Returns: compact human-readable string.
pub fn fmt_tokens(n: u64) -> String {
    println!("fmt_tokens parameters n={n}");
    let result = if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        format!("{n}")
    };
    println!("fmt_tokens return={result}");
    result
}

/// Format a duration in seconds as e.g. "3h05m", "45m" or "30s".
///
/// Parameters: secs - duration in seconds.
/// Returns: compact human-readable duration string.
pub fn fmt_duration(secs: f64) -> String {
    println!("fmt_duration parameters secs={secs}");
    let total = secs.max(0.0).round() as u64;
    let result = if total >= 3600 {
        format!("{}h{:02}m", total / 3600, (total % 3600) / 60)
    } else if total >= 60 {
        format!("{}m", total / 60)
    } else {
        format!("{total}s")
    };
    println!("fmt_duration return={result}");
    result
}

/// Truncate a presence field to Discord's 128-byte limit.
///
/// Parameters: s - raw field text.
/// Returns: field text shortened to at most MAX_FIELD_LEN bytes.
pub fn clamp_field(s: String) -> String {
    println!("clamp_field parameters s={s:?}");
    let mut result = s;
    let mut end = result.len().min(MAX_FIELD_LEN);
    while !result.is_char_boundary(end) {
        end -= 1;
    }
    result.truncate(end);
    println!("clamp_field return={result:?}");
    result
}

/// Build the redacted `activity` object for SET_ACTIVITY.
///
/// Parameters: stats - aggregate window statistics; now - current epoch seconds.
/// Returns: Discord activity JSON with details/state/timestamps/assets only.
pub fn build_activity(stats: &Stats, now: i64) -> Value {
    println!("build_activity parameters stats={stats:?} now={now}");
    let details = clamp_field(format!(
        "Agents running: {}\nCommits (24h): {}",
        stats.agents_running, stats.commits_24h
    ));
    let favorite = match &stats.favorite_model {
        Some(model) => match &model.effort {
            Some(effort) => format!("{} ({effort})", model.name),
            None => model.name.clone(),
        },
        None => "Unavailable".to_owned(),
    };
    let state = clamp_field(format!(
        "Tokens (24h): {}\nRuntime (24h): {}\nFavorite: {favorite}",
        fmt_tokens(stats.tokens_24h),
        fmt_duration(stats.runtime_24h_secs)
    ));
    let start = now - stats.runtime_24h_secs.max(0.0) as i64;
    let activity = json!({
        "details": details,
        "state": state,
        "timestamps": { "start": start },
        "assets": { "large_image": LARGE_IMAGE, "large_text": LARGE_TEXT },
        "instance": false
    });
    println!("build_activity return={activity}");
    activity
}

/// Wrap an activity object in a SET_ACTIVITY command frame payload.
///
/// Parameters: pid - process id; activity - activity JSON; nonce - unique nonce string.
/// Returns: full IPC payload ready to send as an opcode-1 frame.
pub fn build_set_activity(pid: u32, activity: &Value, nonce: &str) -> Value {
    println!("build_set_activity parameters pid={pid} activity={activity} nonce={nonce}");
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": nonce
    });
    println!("build_set_activity return={payload}");
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify compact token and runtime formatting.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn formatting() {
        println!("formatting parameters=none");
        assert_eq!(fmt_tokens(999), "999");
        assert_eq!(fmt_tokens(1500), "1.5k");
        assert_eq!(fmt_tokens(2_340_000), "2.34M");
        assert_eq!(fmt_duration(30.0), "30s");
        assert_eq!(fmt_duration(3000.0), "50m");
        assert_eq!(fmt_duration(11_100.0), "3h05m");
        println!("formatting return=None");
    }

    /// Verify a known model whose effort is missing.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn activity_without_known_effort() {
        println!("activity_without_known_effort parameters=none");
        let stats = Stats {
            tokens_24h: 1500,
            runtime_24h_secs: 3000.0,
            commits_24h: 5,
            agents_running: 2,
            favorite_model: Some(crate::acc_stats::FavoriteModel {
                name: "GPT-6.2 Sol".to_owned(),
                effort: None,
            }),
        };
        let now = 1_800_000_000;
        let activity = build_activity(&stats, now);
        assert_eq!(activity["details"], "Agents running: 2\nCommits (24h): 5");
        assert_eq!(activity["state"], "Tokens (24h): 1.5k\nRuntime (24h): 50m\nFavorite: GPT-6.2 Sol");
        assert_eq!(activity["timestamps"]["start"], now - 3000);
        assert!(activity["details"].as_str().unwrap().chars().count() <= MAX_FIELD_LEN);
        assert!(activity["state"].as_str().unwrap().chars().count() <= MAX_FIELD_LEN);
        println!("activity_without_known_effort return=None");
    }

    /// Verify the Discord text field limit.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn clamp_truncates_long_fields() {
        println!("clamp_truncates_long_fields parameters=none");
        let long = format!("{}é", "x".repeat(MAX_FIELD_LEN - 1));
        assert_eq!(clamp_field(long), "x".repeat(MAX_FIELD_LEN - 1));
        println!("clamp_truncates_long_fields return=None");
    }
}
