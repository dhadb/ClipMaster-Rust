use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};

pub fn parse_unix_timestamp(raw: &str) -> Option<(i64, bool)> {
    let trimmed = raw.trim();
    if trimmed.len() == 10 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let secs = trimmed.parse::<i64>().ok()?;
        if (946_684_800..=4_102_444_800).contains(&secs) {
            return Some((secs, false));
        }
    } else if trimmed.len() == 13 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let ms = trimmed.parse::<i64>().ok()?;
        if (946_684_800_000..=4_102_444_800_000).contains(&ms) {
            return Some((ms, true));
        }
    }
    None
}

pub fn format_timestamp_local(val: i64, is_ms: bool) -> Option<String> {
    let dt_utc = if is_ms {
        Utc.timestamp_millis_opt(val).single()?
    } else {
        Utc.timestamp_opt(val, 0).single()?
    };
    let local: DateTime<Local> = dt_utc.with_timezone(&Local);
    if is_ms && val % 1000 != 0 {
        Some(local.format("%Y-%m-%d %H:%M:%S%.3f").to_string())
    } else {
        Some(local.format("%Y-%m-%d %H:%M:%S").to_string())
    }
}

pub fn format_timestamp_iso(val: i64, is_ms: bool) -> Option<String> {
    let dt_utc = if is_ms {
        Utc.timestamp_millis_opt(val).single()?
    } else {
        Utc.timestamp_opt(val, 0).single()?
    };
    Some(dt_utc.to_rfc3339())
}

pub fn parse_datetime_to_unix(raw: &str) -> Option<(i64, i64)> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some((dt.timestamp(), dt.timestamp_millis()));
    }
    let formats = [
        "%Y-%m-%d %H:%M:%S",
        "%Y/%m/%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M:%S",
    ];
    for fmt in formats {
        if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            if let Some(local) = Local.from_local_datetime(&naive).single() {
                return Some((local.timestamp(), local.timestamp_millis()));
            }
        }
    }
    None
}
