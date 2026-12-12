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

/// Format a token count compactly (e.g. 1_500 -> "2K", 2_340_000 -> "2.3M").
///
/// Parameters: n - token count.
/// Returns: compact human-readable string.
pub fn fmt_tokens(n: u64) -> String {
    println!("fmt_tokens parameters n={n}");
    let result = if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1_000_000_000.0)
    } else if n >= 100_000_000 {
        format!("{:.0}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.0}K", n as f64 / 1_000.0)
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
    let result = truncate_field(s, MAX_FIELD_LEN);
    println!("clamp_field return={result:?}");
    result
}

/// Truncate text within a byte budget without splitting a UTF-8 character.
///
/// Parameters: text - owned field text; max_bytes - field byte budget.
/// Returns: text within the byte budget.
fn truncate_field(mut text: String, max_bytes: usize) -> String {
    println!("truncate_field parameters text={text:?} max_bytes={max_bytes}");
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    println!("truncate_field return={text:?}");
    text
}

/// Build the redacted activity or clear it if the tracker is idle.
///
/// Parameters: stats - aggregate window statistics; now - current epoch seconds.
/// Returns: Discord activity JSON for tracked work or standalone Codex usage, or null when idle.
pub fn build_activity(stats: &Stats, now: i64) -> Value {
    println!("build_activity parameters stats={stats:?} now={now}");
    if !stats.agent_count_known && stats.agents_running == 0 && stats.tokens_24h > 0 {
        let activity = json!({
            "details": format!("{} tokens in the past 24 hours", fmt_tokens(stats.tokens_24h)),
            "assets": { "large_image": LARGE_IMAGE, "large_text": LARGE_TEXT },
            "instance": false
        });
        println!("build_activity return={activity}");
        return activity;
    }
    if stats.agents_running == 0 {
        println!("build_activity return=null");
        return Value::Null;
    }
    let details = format!("Agents running: {}", stats.agents_running);
    let summary = format!(
        "{} commits | {} tokens | {} total runtime | ",
        stats.commits_24h,
        fmt_tokens(stats.tokens_24h),
        fmt_duration(stats.runtime_24h_secs)
    );
    let (name, effort) = match &stats.favorite_model {
        Some(model) => (
            model.name.as_str(),
            model
                .effort
                .as_deref()
                .map_or_else(String::new, |effort| format!(" ({effort})")),
        ),
        None => ("Unavailable", String::new()),
    };
    let suffix = " as favourite model - in the past 24 hours";
    let name = truncate_field(
        name.to_owned(),
        MAX_FIELD_LEN.saturating_sub(summary.len() + effort.len() + suffix.len()),
    );
    let state = clamp_field(format!("{summary}{name}{effort}{suffix}"));
    let activity = json!({
        "details": details,
        "state": state,
        "assets": { "large_image": LARGE_IMAGE, "large_text": LARGE_TEXT },
        "instance": false
    });
    println!("build_activity return={activity}");
    activity
}

/// Wrap an activity object in a SET_ACTIVITY command frame payload.
///
/// Parameters: pid - process id; activity - activity JSON or null; nonce - unique nonce string.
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
        assert_eq!(fmt_tokens(1500), "2K");
        assert_eq!(fmt_tokens(2_340_000), "2.3M");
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
            agent_count_known: true,
            agents_running: 2,
            favorite_model: Some(crate::acc_stats::FavoriteModel {
                name: "GPT-6.2 Sol".to_owned(),
                effort: None,
            }),
        };
        let now = 1_800_000_000;
        let activity = build_activity(&stats, now);
        assert_eq!(activity["details"], "Agents running: 2");
        assert_eq!(
            activity["state"],
            "5 commits | 2K tokens | 50m total runtime | GPT-6.2 Sol as favourite model - in the past 24 hours"
        );
        assert!(activity.get("timestamps").is_none());
        assert!(activity["details"].as_str().unwrap().chars().count() <= MAX_FIELD_LEN);
        assert!(activity["state"].as_str().unwrap().chars().count() <= MAX_FIELD_LEN);
        println!("activity_without_known_effort return=None");
    }

    /// Verify a long model label preserves the effort and byte limit.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn long_model_preserves_effort() {
        println!("long_model_preserves_effort parameters=none");
        let stats = Stats {
            tokens_24h: 700_000_000,
            runtime_24h_secs: 86_400.0,
            commits_24h: 687,
            agent_count_known: true,
            agents_running: 1,
            favorite_model: Some(crate::acc_stats::FavoriteModel {
                name: "é".repeat(24),
                effort: Some("high".to_owned()),
            }),
        };
        let activity = build_activity(&stats, 1_800_000_000);
        let state = activity["state"].as_str().unwrap();
        assert_eq!(activity["details"], "Agents running: 1");
        assert_eq!(state.split(" | ").count(), 4);
        assert!(state.len() <= MAX_FIELD_LEN);
        assert!(state.contains(" (high)"));
        println!("long_model_preserves_effort return=None");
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
