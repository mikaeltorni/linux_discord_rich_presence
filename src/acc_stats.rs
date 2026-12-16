//! Load aggregate 24-hour activity statistics from the ACC tracker state dir.
//!
//! Sources (all under the ACC state directory, e.g.
//! `~/.local/state/codex-agent-tracker`):
//! - `daily_token_usage.json` — processed tokens per calendar day.
//! - `daily_agent_runtime.json` — agent runtime coverage intervals (epoch
//!   seconds) plus per-day seconds per harness.
//! - `daily_activity.json` — shared rolling commits, local roots and daily fallback counts.
//! - `agent_status_snapshot.json` — per-agent run/turn flags and task
//!   estimates; only non-waiting running agents are counted.
//! - `model_status_bar.json` — fallback running totals and recent model/effort pairs.

use crate::date;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Length of the rolling activity window in seconds (24 hours).
pub const WINDOW_SECS: i64 = 86_400;

/// Aggregate redacted statistics for the trailing 24-hour window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    /// Processed tokens in the last 24 hours.
    pub tokens_24h: u64,
    /// Agent runtime seconds inside the last 24 hours.
    pub runtime_24h_secs: f64,
    /// Commits in the last 24 hours.
    pub commits_24h: u64,
    /// Number of agents currently running (no identity, no type).
    pub agents_running: u64,
    /// Whether a tracker published a running count.
    pub agent_count_known: bool,
    /// Model seen on the most recent-window agents and its common effort.
    pub favorite_model: Option<FavoriteModel>,
}

/// The most commonly used model and its most commonly observed effort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoriteModel {
    pub name: String,
    pub effort: Option<String>,
}

/// Current Unix epoch seconds.
///
/// Parameters: none.
/// Returns: seconds since the Unix epoch, or 0 if the clock is unavailable.
pub fn now_epoch() -> i64 {
    let result = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    println!("now_epoch return={result}");
    result
}

/// Inclusive range of midnight-UTC day starts that intersect the window
/// `[now - WINDOW_SECS, now]`. With daily keys this is yesterday and today.
///
/// Parameters: now - current epoch seconds.
/// Returns: (lowest, highest) midnight epoch seconds to include.
pub fn window_day_starts(now: i64) -> (i64, i64) {
    println!("window_day_starts parameters now={now}");
    let lo = date::day_start_of(now - WINDOW_SECS);
    let hi = date::day_start_of(now);
    println!("window_day_starts return=({lo}, {hi})");
    (lo, hi)
}

/// Whether a "YYYY-MM-DD" key falls inside the 24-hour window.
///
/// Parameters: key - raw date key; now - current epoch seconds.
/// Returns: true when the key's day intersects the window.
pub fn date_key_in_window(key: &str, now: i64) -> bool {
    let (lo, hi) = window_day_starts(now);
    match date::parse_date_key(key) {
        Some(day) => day >= lo && day <= hi,
        None => false,
    }
}

/// Read and parse a JSON file, returning None when missing or invalid.
///
/// Parameters: path - file path to read.
/// Returns: Some(parsed JSON value) or None.
fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Sum a per-day integer map over the dates inside the window.
///
/// Parameters: obj - JSON object whose keys are dates and values are numbers;
/// now - current epoch seconds.
/// Returns: sum of in-window values.
fn sum_daily_map(obj: Option<&Value>, now: i64) -> u64 {
    let mut total = 0u64;
    if let Some(map) = obj.and_then(|v| v.as_object()) {
        for (key, value) in map {
            if date_key_in_window(key, now) {
                if let Some(n) = value.as_u64() {
                    total += n;
                }
            }
        }
    }
    total
}

/// Tokens processed in the last 24 hours.
///
/// Parameters: state_dir - ACC tracker state directory; now - epoch seconds.
/// Returns: token total for in-window days.
fn read_tokens(state_dir: &Path, now: i64) -> u64 {
    println!("read_tokens parameters state_dir={state_dir:?} now={now}");
    let primary = read_json(&state_dir.join("daily_token_usage.json"));
    let from_primary = sum_daily_map(primary.as_ref().and_then(|v| v.get("daily")), now);
    if from_primary > 0 {
        return from_primary;
    }
    let fallback = read_json(&state_dir.join("daily_activity.json"));
    sum_daily_map(
        fallback
            .as_ref()
            .and_then(|v| v.get("daily"))
            .and_then(|d| d.get("tokens")),
        now,
    )
}

/// Estimate rolling agent time from the local-day totals used by ACC.
///
/// Parameters: state_dir - ACC tracker directory; now - epoch seconds.
/// Returns: all-agent seconds, prorated for partially overlapping completed days.
fn read_runtime(state_dir: &Path, now: i64) -> f64 {
    println!("read_runtime parameters state_dir={state_dir:?} now={now}");
    let afk = read_json(&state_dir.join("daily_activity.json"));
    let sampled = read_json(&state_dir.join("daily_agent_runtime.json"));
    let cells = afk.as_ref().and_then(|doc| doc["daily"]["runtime"].as_object());
    let samples = sampled.as_ref().and_then(|doc| doc["daily"].as_object());
    let total = cells
        .into_iter()
        .flatten()
        .map(|(day, cell)| (day, cell["seconds"].as_f64()))
        .chain(samples.into_iter().flatten().filter_map(|(day, kinds)| {
            if cells.and_then(|rows| rows.get(day)).and_then(|cell| cell["seconds"].as_f64()).is_some() {
                return None;
            }
            let seconds = kinds.as_object()?.values().filter_map(Value::as_f64).sum();
            Some((day, Some(seconds)))
        }))
        .filter_map(|(day, seconds)| Some(seconds?.max(0.0) * activity_day_weight(day, now)))
        .sum();
    println!("read_runtime return={total}");
    total
}

/// Find the share of a local day's recorded activity eligible for the window.
///
/// Parameters: day - ACC local calendar date; now - current epoch seconds.
/// Returns: a fraction from zero to one. Today's totals are already elapsed.
fn activity_day_weight(day: &str, now: i64) -> f64 {
    println!("activity_day_weight parameters day={day} now={now}");
    use chrono::{Local, NaiveDate, TimeZone};
    let bounds = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok().and_then(|date| {
        let start = Local.from_local_datetime(&date.and_hms_opt(0, 0, 0)?).earliest()?;
        let end = Local.from_local_datetime(&date.succ_opt()?.and_hms_opt(0, 0, 0)?).earliest()?;
        Some((start.timestamp(), end.timestamp()))
    });
    let weight = bounds.map_or(0.0, |(start, end)| {
        let recorded_end = end.min(now);
        let recorded_length = recorded_end - start;
        if recorded_length <= 0 {
            return 0.0;
        }
        let overlap = (recorded_end - start.max(now - WINDOW_SECS)).max(0);
        overlap as f64 / recorded_length as f64
    });
    println!("activity_day_weight return={weight}");
    weight
}

/// Accept the AFK count for one five-minute publication cycle plus scan time.
/// Parameters: observed - snapshot epoch seconds; now - query epoch seconds.
/// Returns: true for a current snapshot, including the publication second.
fn current_activity(observed: i64, now: i64) -> bool {
    println!("current_activity parameters observed={observed} now={now}");
    let result = (0..=360).contains(&now.saturating_sub(observed));
    println!("current_activity return={result}");
    result
}

/// Prefer the shared AFK snapshot, then query Git or estimate from legacy day totals.
///
/// Parameters: state_dir - ACC tracker state directory; now - epoch seconds.
/// Returns: distinct commits or the prorated daily estimate.
fn read_commits(state_dir: &Path, now: i64) -> u64 {
    println!("read_commits parameters state_dir={state_dir:?} now={now}");
    let path = state_dir.join("daily_activity.json");
    let doc = read_json(&path).unwrap_or_default();
    let shared = doc["updated_at"]
        .as_str()
        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
        .filter(|stamp| current_activity(stamp.timestamp(), now))
        .and_then(|_| doc["commits_24h"].as_u64());
    let exact = shared.or_else(|| {
        doc["projects"]
            .as_object()
            .and_then(|_| crate::token_stats::read_counter(now, Some(&path)))
    });
    let result = exact.unwrap_or_else(|| {
        doc["daily"]["commits"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(day, count)| Some(count.as_u64()? as f64 * activity_day_weight(day, now)))
            .sum::<f64>()
            .round() as u64
    });
    println!("read_commits return={result}");
    result
}

/// Recognize a usable estimate when active flags are unavailable.
///
/// Parameters: estimate - task time estimate from a RUNNING snapshot row.
/// Returns: true for a finite nonnegative estimate.
fn has_estimate(estimate: &Value) -> bool {
    println!("has_estimate parameters estimate={estimate}");
    let result = estimate["status"].as_str() == Some("estimated")
        && estimate["remaining_seconds"]
            .as_f64()
            .is_some_and(|seconds| seconds.is_finite() && seconds >= 0.0);
    println!("has_estimate return={result}");
    result
}

/// Count RUNNING rows with active work or an estimate, including an explicit zero.
/// Prefer the full session list. The note index can omit unlinked sessions
/// and collapse multiple sessions on the same note.
/// Older snapshot rows without a phase use the active flags.
/// When the primary snapshot is unavailable, fall back to the status-bar count.
///
/// Parameters: state_dir - ACC tracker state directory.
/// Returns: published count of running agents, if available.
fn read_agents_running(state_dir: &Path) -> Option<u64> {
    println!("read_agents_running parameters state_dir={state_dir:?}");
    let snapshot = read_json(&state_dir.join("agent_status_snapshot.json"));
    let running = |agent: &&Value| {
        let active = agent["run_active"] == true || agent["active_turn"] == true;
        match agent["phase"].as_str() {
            Some("RUNNING") => active || has_estimate(&agent["task_time_estimate"]),
            Some(_) => false,
            None => active,
        }
    };
    let count = snapshot.as_ref().and_then(|value| {
        if let Some(entries) = value["entries"].as_array() {
            Some(entries.iter().filter(running).count() as u64)
        } else {
            value["by_note_id"].as_object()
                .map(|rows| rows.values().filter(running).count() as u64)
        }
    }).or_else(|| {
        read_json(&state_dir.join("model_status_bar.json"))
            .and_then(|value| value["total_running"].as_u64())
    });
    println!("read_agents_running return={count:?}");
    count
}

/// Remove a "(free)" parenthetical marker, leaving other parentheses intact.
///
/// Parameters: text - raw model label.
/// Returns: the label with free-only "(free)" markers replaced by a space.
fn remove_free_paren_markers(text: &str) -> String {
    println!("remove_free_paren_markers parameters text={text:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find(')') {
            Some(close) => {
                if after[..close].trim().eq_ignore_ascii_case("free") {
                    out.push(' ');
                } else {
                    out.push('(');
                    out.push_str(&after[..close]);
                    out.push(')');
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    println!("remove_free_paren_markers return={out:?}");
    out
}

/// Split text into alphanumeric and separator runs.
///
/// Parameters: text - input string.
/// Returns: (run, is_alphanumeric) pairs in order.
fn split_runs(text: &str) -> Vec<(String, bool)> {
    println!("split_runs parameters text={text:?}");
    let mut runs: Vec<(String, bool)> = Vec::new();
    let mut current = String::new();
    let mut current_alnum: Option<bool> = None;
    for ch in text.chars() {
        let alnum = ch.is_alphanumeric();
        match current_alnum {
            Some(existing) if existing == alnum => current.push(ch),
            _ => {
                if let Some(flag) = current_alnum {
                    runs.push((std::mem::take(&mut current), flag));
                }
                current.push(ch);
                current_alnum = Some(alnum);
            }
        }
    }
    if let Some(flag) = current_alnum {
        runs.push((current, flag));
    }
    println!("split_runs return={runs:?}");
    runs
}

/// Drop the free-tier word from a model label so presence stats never show it.
///
/// Parameters: name - raw model id or display label from the tracker snapshot.
/// Returns: the label without any standalone "free" token, ":free"/"-free" suffix or "(free)" marker.
pub fn strip_free_marker(name: &str) -> String {
    println!("strip_free_marker parameters name={name:?}");
    let text = remove_free_paren_markers(name.trim());
    let mut out = String::new();
    for (run, is_alnum) in split_runs(&text) {
        if is_alnum && run.eq_ignore_ascii_case("free") {
            continue;
        }
        out.push_str(&run);
    }
    let result = out
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_owned();
    println!("strip_free_marker return={result:?}");
    result
}

/// Select the most common model among agents active in the trailing window.
/// Effort is counted only among agents using that model. Equal counts use
/// the alphabetically last label so output is stable across snapshot order.
/// The free-tier word is stripped from the reported label.
///
/// Parameters: state_dir - ACC tracker state directory; now - epoch seconds.
/// Returns: favorite model and its observed effort, when available.
fn read_favorite_model(state_dir: &Path, now: i64) -> Option<FavoriteModel> {
    println!("read_favorite_model parameters state_dir={state_dir:?} now={now}");
    let snapshot = read_json(&state_dir.join("model_status_bar.json"));
    let providers = snapshot
        .as_ref()
        .and_then(|value| value["providers"].as_array());
    let agents = providers
        .into_iter()
        .flatten()
        .filter_map(|provider| provider["agents"].as_array())
        .flatten();
    let mut models = BTreeMap::<String, (u64, BTreeMap<&str, u64>)>::new();

    for agent in agents {
        let Some(label) = model_label(agent) else { continue };
        let name = strip_free_marker(label);
        if name.is_empty() {
            continue;
        }
        let activity = ["last_activity_at", "last_worked_at", "run_started_at"]
            .iter()
            .filter_map(|key| agent[*key].as_str().and_then(date::parse_iso8601))
            .max();
        if !activity.is_some_and(|time| (now - WINDOW_SECS..=now).contains(&time)) {
            continue;
        }

        let (count, efforts) = models.entry(name).or_default();
        *count += 1;
        if let Some(effort) = agent["reasoning_effort"].as_str().map(str::trim) {
            if matches!(
                effort,
                "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
            ) {
                *efforts.entry(effort).or_default() += 1;
            }
        }
    }

    let result = models
        .into_iter()
        .max_by_key(|(_, (count, _))| *count)
        .map(|(name, (_, efforts))| FavoriteModel {
            name,
            effort: efforts
                .into_iter()
                .max_by_key(|(_, count)| *count)
                .map(|(effort, _)| effort.to_owned()),
        });
    println!("read_favorite_model return={result:?}");
    result
}

/// Accept short, single-line model display labels from ACC's model snapshot.
///
/// Parameters: agent - ACC model row, which can contain unrelated private fields.
/// Returns: model label if usable, otherwise None.
fn model_label(agent: &Value) -> Option<&str> {
    println!("model_label parameters model_field_present={}", agent.get("model").is_some());
    let result = agent["model"].as_str().map(str::trim).filter(|name| {
        let kind = agent["kind"].as_str().unwrap_or_default();
        !name.is_empty()
            && name.len() <= 48
            && name.chars().all(|c| c.is_alphanumeric() || " ._+-".contains(c))
            && !name.eq_ignore_ascii_case(kind)
            && !name
                .as_bytes()
                .windows(15)
                .any(|run| run.iter().all(u8::is_ascii_digit))
    });
    println!("model_label return={result:?}");
    result
}

/// Load all aggregate statistics for the trailing 24-hour window. Missing or
/// unreadable files degrade to zero values instead of failing.
///
/// Parameters: state_dir - ACC tracker state directory; now - epoch seconds.
/// Returns: populated Stats struct.
pub fn load_stats(state_dir: &Path, now: i64) -> Stats {
    println!("load_stats parameters state_dir={state_dir:?} now={now}");
    let running = read_agents_running(state_dir);
    let stats = Stats {
        tokens_24h: read_tokens(state_dir, now),
        runtime_24h_secs: read_runtime(state_dir, now),
        commits_24h: read_commits(state_dir, now),
        agents_running: running.unwrap_or(0),
        agent_count_known: running.is_some(),
        favorite_model: read_favorite_model(state_dir, now),
    };
    println!(
        "load_stats return tokens_24h={} runtime_24h_secs={} commits_24h={} agents_running={} favorite_model={:?}",
        stats.tokens_24h,
        stats.runtime_24h_secs,
        stats.commits_24h,
        stats.agents_running,
        stats.favorite_model
    );
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Write representative ACC records for an aggregate-window test.
    ///
    /// Parameters: dir - state directory; now - fixed current epoch seconds.
    /// Returns: None.
    fn fixture_state(dir: &Path, now: i64) {
        println!("fixture_state parameters dir={dir:?} now={now}");
        let (y, m, d) = date::civil_from_days(now.div_euclid(86_400));
        let fmt = |offset_days: i64| -> String {
            let (yy, mm, dd) = date::civil_from_days(now.div_euclid(86_400) + offset_days);
            format!("{yy:04}-{mm:02}-{dd:02}")
        };
        let _ = (y, m, d);
        let today = fmt(0);
        let yesterday = fmt(-1);
        let old = fmt(-10);
        fs::write(
            dir.join("daily_token_usage.json"),
            format!(
                r#"{{"updated_at":"x","token_metric":"processed","daily":{{"{today}":1000,"{yesterday}":500,"{old}":999999}}}}"#
            ),
        )
        .unwrap();
        fs::write(
            dir.join("daily_agent_runtime.json"),
            format!(
                r#"{{"first_observed_at":0,"coverage":[[{a},{b}],[{c},{d}]],"daily":{{"{today}":{{"codex":100.0}}}}}}"#,
                a = now - 3600,
                b = now - 600,
                c = now - 90_000,
                d = now - 89_000,
            ),
        )
        .unwrap();
        let mut commits = serde_json::Map::new();
        commits.insert("2026-12-04".to_owned(), 3.into());
        commits.insert("2026-12-03".to_owned(), 2.into());
        commits.insert(old.clone(), 77.into());
        let mut tokens = serde_json::Map::new();
        tokens.insert(today.clone(), 1000.into());
        let mut stars = serde_json::Map::new();
        stars.insert(old.clone(), 5.into());
        let mut star_actors = serde_json::Map::new();
        star_actors.insert(old.clone(), serde_json::json!({ "added": ["secret_actor"] }));
        let mut daily = serde_json::Map::new();
        daily.insert("commits".to_string(), commits.into());
        daily.insert("stars".to_string(), stars.into());
        daily.insert("star_actors".to_string(), star_actors.into());
        daily.insert("tokens".to_string(), tokens.into());
        let mut doc = serde_json::Map::new();
        doc.insert("updated_at".to_string(), "x".into());
        doc.insert("daily".to_string(), daily.into());
        doc.insert(
            "aliases".to_string(),
            serde_json::json!({ "/home/mk/projects/secret_project": { "commits": 3 } }),
        );
        fs::write(dir.join("daily_activity.json"), Value::Object(doc).to_string()).unwrap();
        fs::write(
            dir.join("agent_status_snapshot.json"),
            r#"{"by_note_id":{"a":{"run_active":true,"active_turn":true,"kind":"codex","project_path":"/home/mk/projects/secret_project"},"b":{"run_active":true,"active_turn":false,"kind":"vibe"},"c":{"run_active":false,"active_turn":false,"kind":"codex"}}}"#,
        )
        .unwrap();
        let day = date::day_start_of(now);
        let iso = |secs: i64| -> String {
            let (yy, mm, dd) = date::civil_from_days(secs.div_euclid(86_400));
            let rem = secs.rem_euclid(86_400);
            format!(
                "{yy:04}-{mm:02}-{dd:02}T{:02}:{:02}:{:02}+00:00",
                rem / 3600,
                (rem % 3600) / 60,
                rem % 60
            )
        };
        let _ = day;
        fs::write(
            dir.join("model_status_bar.json"),
            format!(
                r#"{{"providers":[{{"agents":[{{"model":"GPT-6.2 Sol","last_activity_at":"{}"}},{{"model":"GPT-6.2 Sol","reasoning_effort":"high","last_activity_at":"{}"}},{{"model":"Other Model","last_activity_at":"{}"}}]}}]}}"#,
                iso(now - 60),
                iso(now - 120),
                iso(now - 90_000)
            ),
        )
        .unwrap();
        println!("fixture_state return=None");
    }

    /// Verify aggregate values and the favorite model for the window.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn loads_redacted_aggregates_for_window() {
        println!("loads_redacted_aggregates_for_window parameters=none");
        let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 4, 12, 0, 0)
            .unwrap().timestamp();
        let dir = std::env::temp_dir().join(format!("ldrp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fixture_state(&dir, now);
        let stats = load_stats(&dir, now);
        assert_eq!(stats.tokens_24h, 1500); // today + yesterday, old day excluded
        assert_eq!(stats.runtime_24h_secs, 100.0); // sampled agent time
        assert_eq!(stats.commits_24h, 4); // today plus half of yesterday at local noon
        assert_eq!(stats.agents_running, 2); // counted, kinds never read into output
        assert_eq!(
            stats.favorite_model,
            Some(FavoriteModel {
                name: "GPT-6.2 Sol".to_owned(),
                effort: Some("high".to_owned()),
            })
        );
        let _ = fs::remove_dir_all(&dir);
        println!("loads_redacted_aggregates_for_window return=None");
    }

    /// Exclude unconfirmed RUNNING rows while retaining estimates and legacy flags.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn waiting_running_agents_are_not_counted() {
        println!("waiting_running_agents_are_not_counted parameters=none");
        let dir = std::env::temp_dir().join(format!("ldrp-waiting-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("agent_status_snapshot.json"),
            r#"{"by_note_id":{
                "estimated":{"phase":"RUNNING","task_time_estimate":{"status":"estimated","remaining_seconds":480}},
                "awaiting-plan":{"phase":"RUNNING"},
                "estimating":{"phase":"RUNNING","task_time_estimate":{"status":"learning","remaining_seconds":null}},
                "negative":{"phase":"RUNNING","task_time_estimate":{"status":"estimated","remaining_seconds":-5}},
                "done":{"phase":"DONE","task_time_estimate":{"status":"estimated","remaining_seconds":0}},
                "legacy":{"run_active":true,"active_turn":false}
            }}"#,
        )
        .unwrap();
        assert_eq!(read_agents_running(&dir), Some(2)); // estimated + legacy only
        let _ = fs::remove_dir_all(&dir);
        println!("waiting_running_agents_are_not_counted return=None");
    }

    #[test]
    fn missing_files_degrade_to_zero() {
        let dir = std::env::temp_dir().join(format!("ldrp-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let stats = load_stats(&dir, 1_800_000_000);
        assert_eq!(stats, Stats::default());
        let _ = fs::remove_dir_all(&dir);
    }

    /// The free-tier word must be stripped from any model id or label.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn strip_free_marker_drops_free_word() {
        println!("strip_free_marker_drops_free_word parameters=none");
        assert_eq!(
            strip_free_marker("opencode/deepseek-v4.1-flash-free"),
            "opencode/deepseek-v4.1-flash"
        );
        assert_eq!(strip_free_marker("opencode/hy3-free"), "opencode/hy3");
        assert_eq!(
            strip_free_marker("nvidia/nemotron-3-super-120b-a12b:free"),
            "nvidia/nemotron-3-super-120b-a12b"
        );
        assert_eq!(strip_free_marker("Nemotron 3 Super (free)"), "Nemotron 3 Super");
        assert_eq!(strip_free_marker("Hy3 Free"), "Hy3");
        assert_eq!(strip_free_marker("gpt-6.3-astra"), "gpt-6.3-astra");
        assert_eq!(strip_free_marker(""), "");
        println!("strip_free_marker_drops_free_word return=None");
    }

    /// The favorite-model stat must never display the free word.
    ///
    /// Parameters: none.
    /// Returns: None.
    #[test]
    fn favorite_model_strips_free_marker() {
        println!("favorite_model_strips_free_marker parameters=none");
        let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 4, 12, 0, 0)
            .unwrap()
            .timestamp();
        let dir = std::env::temp_dir().join(format!("ldrp-free-model-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let iso = |secs: i64| chrono::DateTime::from_timestamp(secs, 0).unwrap().to_rfc3339();
        fs::write(
            dir.join("model_status_bar.json"),
            format!(
                r#"{{"providers":[{{"agents":[{{"model":"DeepSeek V4.1 Flash Free","reasoning_effort":"high","last_activity_at":"{}"}},{{"model":"DeepSeek V4.1 Flash Free","last_activity_at":"{}"}},{{"model":"Hy3 Free","last_activity_at":"{}"}}]}}]}}"#,
                iso(now - 60),
                iso(now - 120),
                iso(now - 90)
            ),
        )
        .unwrap();
        let stats = load_stats(&dir, now);
        assert_eq!(
            stats.favorite_model,
            Some(FavoriteModel {
                name: "DeepSeek V4.1 Flash".to_owned(),
                effort: Some("high".to_owned()),
            })
        );
        let _ = fs::remove_dir_all(&dir);
        println!("favorite_model_strips_free_marker return=None");
    }
}
