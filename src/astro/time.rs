use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};

use super::normalize_deg;

/// Julian Date for a UTC timestamp.
/// Unix epoch (1970-01-01 00:00:00 UTC) corresponds to JD 2440587.5.
pub fn julian_date(utc: DateTime<Utc>) -> f64 {
    let secs = utc.timestamp() as f64 + (utc.timestamp_subsec_nanos() as f64) * 1e-9;
    secs / 86400.0 + 2440587.5
}

/// Convert Julian Date back to a UTC DateTime.
pub fn utc_from_jd(jd: f64) -> DateTime<Utc> {
    let secs_f = (jd - 2440587.5) * 86400.0;
    let secs = secs_f.floor() as i64;
    let nanos = ((secs_f - secs as f64) * 1e9).clamp(0.0, 999_999_999.0) as u32;
    DateTime::from_timestamp(secs, nanos).unwrap_or(DateTime::UNIX_EPOCH)
}

/// Greenwich Mean Sidereal Time in degrees `[0, 360)` (Meeus Ch. 12, Eq. 12.4).
pub fn gmst_deg(jd: f64) -> f64 {
    let d = jd - 2451545.0;
    let t = d / 36525.0;
    let gmst = 280.46061837 + 360.98564736629 * d + 0.000387933 * t * t - (t * t * t) / 38710000.0;
    normalize_deg(gmst)
}

/// Local Mean Sidereal Time in degrees `[0, 360)` (East longitude positive).
pub fn lmst_deg(jd: f64, lon_deg: f64) -> f64 {
    normalize_deg(gmst_deg(jd) + lon_deg)
}

/// Return the Nth occurrence (1-indexed) of `weekday` in `year`/`month`.
fn nth_weekday_of_month(year: i32, month: u32, weekday: Weekday, n: u32) -> NaiveDate {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid date");
    let diff = (weekday.num_days_from_sunday() as i32
        - first.weekday().num_days_from_sunday() as i32)
        .rem_euclid(7) as u32;
    let day = 1 + diff + (n - 1) * 7;
    NaiveDate::from_ymd_opt(year, month, day).expect("valid nth weekday")
}

/// True if `date` falls within US Daylight Saving Time (2nd Sunday in March to 1st Sunday in November).
pub fn is_us_dst(date: NaiveDate) -> bool {
    let y = date.year();
    let dst_start = nth_weekday_of_month(y, 3, Weekday::Sun, 2);
    let dst_end = nth_weekday_of_month(y, 11, Weekday::Sun, 1);
    date >= dst_start && date < dst_end
}

/// Format a timezone abbreviation (`EST`/`EDT`, `CST`/`CDT`, `MST`/`MDT`, `PST`/`PDT`, etc.)
/// when the offset (and optional site coordinates) matches North American time zones,
/// falling back to `UTC` or `UTC±X` otherwise.
pub fn format_tz_abbrev(
    offset_secs: i32,
    date: NaiveDate,
    site_coords: Option<(f64, f64)>,
) -> String {
    if offset_secs == 0 {
        return "UTC".to_string();
    }

    let is_whole_hour = offset_secs % 3600 == 0;
    if is_whole_hour {
        let hrs = offset_secs / 3600;
        let dst = is_us_dst(date);

        if let Some((lat, lon)) = site_coords {
            // Only apply US timezone abbreviations for North American / Hawaii sites
            if lat >= 18.0 && (-165.0..=-65.0).contains(&lon) {
                let abbrev = match hrs {
                    -4 => Some(if dst { "EDT" } else { "AST" }),
                    -5 => Some(if dst && lon < -84.5 { "CDT" } else { "EST" }),
                    -6 => Some(if dst && lon < -101.5 { "MDT" } else { "CST" }),
                    -7 => Some(if dst && lon < -114.5 { "PDT" } else { "MST" }),
                    -8 => Some(if dst && lon < -128.0 { "AKDT" } else { "PST" }),
                    -9 => Some("AKST"),
                    -10 => Some("HST"),
                    _ => None,
                };
                if let Some(a) = abbrev {
                    return a.to_string();
                }
            }
        } else {
            // Local PC timezone mode: map directly using date's DST state
            let abbrev = if dst {
                match hrs {
                    -4 => Some("EDT"),
                    -5 => Some("CDT"),
                    -6 => Some("MDT"),
                    -7 => Some("PDT"),
                    -8 => Some("AKDT"),
                    -10 => Some("HST"),
                    _ => None,
                }
            } else {
                match hrs {
                    -5 => Some("EST"),
                    -6 => Some("CST"),
                    -7 => Some("MST"),
                    -8 => Some("PST"),
                    -9 => Some("AKST"),
                    -10 => Some("HST"),
                    _ => None,
                }
            };
            if let Some(a) = abbrev {
                return a.to_string();
            }
        }
        return format!("UTC{:+}", hrs);
    }

    let hrs_f = offset_secs as f32 / 3600.0;
    format!("UTC{:+.1}", hrs_f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_us_timezone_abbreviations() {
        let winter = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let summer = NaiveDate::from_ymd_opt(2026, 7, 15).unwrap();

        assert!(!is_us_dst(winter));
        assert!(is_us_dst(summer));

        // Local PC clock abbreviations
        assert_eq!(format_tz_abbrev(-5 * 3600, winter, None), "EST");
        assert_eq!(format_tz_abbrev(-4 * 3600, summer, None), "EDT");
        assert_eq!(format_tz_abbrev(-6 * 3600, winter, None), "CST");
        assert_eq!(format_tz_abbrev(-5 * 3600, summer, None), "CDT");
        assert_eq!(format_tz_abbrev(-7 * 3600, winter, None), "MST");
        assert_eq!(format_tz_abbrev(-6 * 3600, summer, None), "MDT");
        assert_eq!(format_tz_abbrev(-8 * 3600, winter, None), "PST");
        assert_eq!(format_tz_abbrev(-7 * 3600, summer, None), "PDT");

        // Southern Hemisphere (Chile) never gets mislabeled as EDT/EST
        assert_eq!(
            format_tz_abbrev(-4 * 3600, summer, Some((-30.47, -70.76))),
            "UTC-4"
        );
    }
}
