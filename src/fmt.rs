//! Formatting every monitor shares.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Hundredths of a percent as "1.50%".
pub fn pct(bps: u64) -> String {
    format!("{}.{:02}%", bps / 100, bps % 100)
}

/// "2026-12-04T10:40:00Z"
pub fn utc(secs: u64) -> String {
    // days since 0000-03-01, so a leap day is the last of its year (Howard Hinnant's civil_from_days)
    let z = secs / 86400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = era * 400 + yoe + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

/// "1d02h", "3h12m", "4m05s", "12s"
pub fn dur(secs: u64) -> String {
    match secs {
        s if s >= 86400 => format!("{}d{:02}h", s / 86400, (s % 86400) / 3600),
        s if s >= 3600 => format!("{}h{:02}m", s / 3600, (s % 3600) / 60),
        s if s >= 60 => format!("{}m{:02}s", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

/// "02a1b2c3…7e8f90". Left whole when it is already short, or not ASCII (a byte index would split a character).
pub fn short(s: &str, head: usize, tail: usize) -> String {
    if s.len() <= head + tail + 1 || !s.is_ascii() {
        return s.to_string();
    }
    format!("{}…{}", &s[..head], &s[s.len() - tail..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_utc_through_leap_days() {
        let times = [0, 951_782_400, 1_735_689_599, 1_796_380_800];

        let out = times.map(utc);

        assert_eq!(out, ["1970-01-01T00:00:00Z", "2000-02-29T00:00:00Z", "2024-12-31T23:59:59Z", "2026-12-04T10:40:00Z"]);
    }

    #[test]
    fn formats_percent_duration_and_long_hex() {
        let (bps, secs, hex) = (150, 3 * 3600 + 12 * 60, "02a1b2c3d4e5f60718293a4b5c7e8f90");

        let out = (pct(bps), dur(secs), short(hex, 8, 6));

        assert_eq!(out, ("1.50%".to_string(), "3h12m".to_string(), "02a1b2c3…7e8f90".to_string()));
    }
}
