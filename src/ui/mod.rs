pub mod about_dialog;
pub mod app;
pub mod left_drawer;
pub mod locations_dialog;
pub mod object_table;
pub mod objects_drawer;
pub mod options_dialog;
pub mod sky_chart;

use chrono::{DateTime, FixedOffset, Timelike, Utc};

/// Format a UTC timestamp in the chosen fixed timezone offset using 24h or 12h style.
pub fn format_time(utc: DateTime<Utc>, tz_offset_secs: i32, use_24h: bool) -> String {
    let tz = FixedOffset::east_opt(tz_offset_secs)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let local = utc.with_timezone(&tz);
    if use_24h {
        format!("{:02}:{:02}", local.hour(), local.minute())
    } else {
        let (is_pm, h12) = local.hour12();
        let suffix = if is_pm { "PM" } else { "AM" };
        format!("{}:{:02} {}", h12, local.minute(), suffix)
    }
}

/// Short hour label for tick marks along sky tracks (e.g. "22h" or "10p").
pub fn format_hour_tick(utc: DateTime<Utc>, tz_offset_secs: i32, use_24h: bool) -> String {
    let tz = FixedOffset::east_opt(tz_offset_secs)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let local = utc.with_timezone(&tz);
    if use_24h {
        format!("{:02}h", local.hour())
    } else {
        let (is_pm, h12) = local.hour12();
        format!("{}{}", h12, if is_pm { "p" } else { "a" })
    }
}

/// Compass sector label (N, NNE, NE, ...) for an azimuth in degrees.
pub fn compass_dir(az_deg: f64) -> &'static str {
    const DIRS: &[&str] = &[
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    let idx = (((az_deg.rem_euclid(360.0) + 11.25) / 22.5).floor() as usize) % 16;
    DIRS[idx]
}
