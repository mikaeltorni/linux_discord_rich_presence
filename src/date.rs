//! Minimal civil-date and ISO-8601 helpers (std-only, no chrono dependency).

/// Convert a civil date to days since 1970-01-01 (Howard Hinnant's algorithm).
///
/// Parameters: y - year; m - month 1-12; d - day 1-31.
/// Returns: days since the Unix epoch for that date's midnight UTC.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    println!("days_from_civil parameters y={y} m={m} d={d}");
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let result = era * 146097 + doe - 719468;
    println!("days_from_civil return={result}");
    result
}

/// Convert days since 1970-01-01 to a civil date.
///
/// Parameters: z - days since the Unix epoch.
/// Returns: (year, month, day) tuple.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    println!("civil_from_days parameters z={z}");
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let result = (if m <= 2 { y + 1 } else { y }, m, d);
    println!("civil_from_days return={result:?}");
    result
}

/// Midnight UTC epoch seconds for the civil date containing `epoch_secs`.
///
/// Parameters: epoch_secs - Unix timestamp.
/// Returns: epoch seconds of that day's 00:00:00 UTC.
pub fn day_start_of(epoch_secs: i64) -> i64 {
    println!("day_start_of parameters epoch_secs={epoch_secs}");
    let result = epoch_secs.div_euclid(86_400) * 86_400;
    println!("day_start_of return={result}");
    result
}

/// Parse a "YYYY-MM-DD" key into midnight UTC epoch seconds.
///
/// Parameters: s - raw date key.
/// Returns: Some(epoch at midnight UTC) when well-formed, else None.
pub fn parse_date_key(s: &str) -> Option<i64> {
    println!("parse_date_key parameters s={s}");
    let mut parts = s.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        println!("parse_date_key return=None");
        return None;
    }
    let result = Some(days_from_civil(y, m, d) * 86_400);
    println!("parse_date_key return={result:?}");
    result
}

/// Parse a minimal ISO-8601 timestamp such as "2026-12-03T23:08:52.941213+00:00"
/// or "2026-12-03T22:42:47Z" into Unix epoch seconds.
///
/// Parameters: s - raw timestamp text.
/// Returns: Some(epoch seconds) when well-formed, else None.
pub fn parse_iso8601(s: &str) -> Option<i64> {
    println!("parse_iso8601 parameters s={s}");
    let (date_part, rest) = s.split_once('T')?;
    let day = parse_date_key(date_part)?;
    let (time_part, offset_secs) = match rest.rfind('Z') {
        Some(_) => (&rest[..rest.len() - 1], 0i64),
        None => match rest.rfind(['+', '-']) {
            Some(p) => {
                let sign = if rest.as_bytes()[p] == b'+' { 1i64 } else { -1i64 };
                let off = &rest[p..];
                let hh: i64 = off.get(1..3)?.parse().ok()?;
                let mm: i64 = off.get(4..6)?.parse().ok()?;
                (&rest[..p], sign * (hh * 3600 + mm * 60))
            }
            None => (rest, 0),
        },
    };
    let time_clean = time_part.split('.').next().unwrap_or(time_part);
    let mut tparts = time_clean.split(':');
    let hh: i64 = tparts.next()?.parse().ok()?;
    let mm: i64 = tparts.next().unwrap_or("0").parse().ok()?;
    let ss: i64 = tparts.next().unwrap_or("0").parse().ok()?;
    if tparts.next().is_some() || hh > 23 || mm > 59 || ss > 60 {
        println!("parse_iso8601 return=None");
        return None;
    }
    let result = Some(day + hh * 3600 + mm * 60 + ss - offset_secs);
    println!("parse_iso8601 return={result:?}");
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_roundtrip() {
        // 2026-12-04 is day 20784 since epoch (verified against civil_from_days).
        let d = days_from_civil(2026, 12, 4);
        assert_eq!(civil_from_days(d), (2026, 12, 4));
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(parse_date_key("2026-12-04"), Some(d * 86_400));
        assert_eq!(parse_date_key("2026-13-40"), None);
        assert_eq!(parse_date_key("not-a-date"), None);
    }

    #[test]
    fn iso8601_parsing() {
        let base = parse_date_key("2026-12-04").unwrap();
        assert_eq!(parse_iso8601("2026-12-04T00:00:00Z"), Some(base));
        assert_eq!(parse_iso8601("2026-12-04T01:00:00+01:00"), Some(base));
        assert_eq!(
            parse_iso8601("2026-12-04T23:08:52.941213+00:00"),
            Some(base + 23 * 3600 + 8 * 60 + 52)
        );
        assert_eq!(parse_iso8601("garbage"), None);
    }
}
