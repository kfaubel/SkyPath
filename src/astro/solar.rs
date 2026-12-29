use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};

use super::coords::{eq_to_horiz, Equatorial, Horizontal};
use super::time::{julian_date, utc_from_jd};
use super::normalize_deg;

/// Solar position (apparent equatorial coordinates) using Meeus Ch. 25 low-precision method (~0.01°).
pub fn sun_position(jd: f64) -> Equatorial {
    let t = (jd - 2451545.0) / 36525.0;

    // Geometric mean longitude of the Sun (deg)
    let l0 = normalize_deg(280.46646 + 36000.76983 * t + 0.0003032 * t * t);
    // Mean anomaly of the Sun (deg)
    let m = normalize_deg(357.52911 + 35999.05029 * t - 0.0001537 * t * t);
    let m_rad = m.to_radians();

    // Equation of center
    let c = (1.914602 - 0.004817 * t - 0.000014 * t * t) * m_rad.sin()
        + (0.019993 - 0.000101 * t) * (2.0 * m_rad).sin()
        + 0.000289 * (3.0 * m_rad).sin();

    let true_lon = l0 + c;
    let omega = (125.04 - 1934.136 * t).to_radians();
    let apparent_lon = (true_lon - 0.00569 - 0.00478 * omega.sin()).to_radians();

    // Mean obliquity of the ecliptic + nutation correction
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.8150 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    let eps = (eps0 + 0.00256 * omega.cos()).to_radians();

    let ra_rad = (eps.cos() * apparent_lon.sin()).atan2(apparent_lon.cos());
    let dec_rad = (eps.sin() * apparent_lon.sin()).clamp(-1.0, 1.0).asin();

    Equatorial {
        ra_deg: normalize_deg(ra_rad.to_degrees()),
        dec_deg: dec_rad.to_degrees(),
    }
}

/// Sun horizontal position at a given Julian Date and observer location.
pub fn sun_horizontal(jd: f64, lat_deg: f64, lon_deg: f64) -> Horizontal {
    eq_to_horiz(sun_position(jd), jd, lat_deg, lon_deg)
}

/// Human-readable sky phase label based on Sun altitude and whether before/after solar midnight.
pub fn sky_phase_label(sun_alt_deg: f64, is_evening: bool) -> &'static str {
    if sun_alt_deg >= -0.833 {
        "Daytime"
    } else if sun_alt_deg >= -6.0 {
        if is_evening { "Civil Twilight" } else { "Civil Dawn" }
    } else if sun_alt_deg >= -12.0 {
        if is_evening { "Nautical Twilight" } else { "Nautical Dawn" }
    } else if sun_alt_deg >= -18.0 {
        if is_evening { "Astro Twilight" } else { "Astro Dawn" }
    } else {
        "Astronomical Dark"
    }
}

/// Describes the sunset, twilight, astronomical darkness, and sunrise events for a given night.
#[derive(Debug, Clone)]
pub struct NightWindow {
    /// Start of the plotted night (typically sunset, or evening fallback for polar regions).
    pub plot_start_jd: f64,
    /// End of the plotted night (typically sunrise, or morning fallback for polar regions).
    pub plot_end_jd: f64,
    /// Extended scrubber start (~1 hour before sunset so daytime->twilight->dark->dawn->daytime is visible).
    pub scrubber_start_jd: f64,
    /// Extended scrubber end (~1 hour after sunrise).
    pub scrubber_end_jd: f64,
    pub sunset: Option<DateTime<Utc>>,
    pub civil_dusk: Option<DateTime<Utc>>,
    pub nautical_dusk: Option<DateTime<Utc>>,
    pub astro_dusk: Option<DateTime<Utc>>,
    pub astro_dawn: Option<DateTime<Utc>>,
    pub nautical_dawn: Option<DateTime<Utc>>,
    pub civil_dawn: Option<DateTime<Utc>>,
    pub sunrise: Option<DateTime<Utc>>,
    /// True if the sun never drops below -0.833° (midnight sun).
    pub is_midnight_sun: bool,
    /// True if the sun never rises above -0.833° (polar night).
    pub is_polar_night: bool,
    /// Solar midnight JD (lowest sun altitude during the noon-to-noon interval).
    pub solar_midnight_jd: f64,
}

/// Refine a crossing of `sun_alt(jd) == threshold` between `jd_a` and `jd_b` via bisection.
fn bisect_sun_crossing(
    mut a: f64,
    mut b: f64,
    threshold: f64,
    lat_deg: f64,
    lon_deg: f64,
) -> f64 {
    let fa = sun_horizontal(a, lat_deg, lon_deg).alt_deg - threshold;
    for _ in 0..24 {
        let mid = 0.5 * (a + b);
        let fm = sun_horizontal(mid, lat_deg, lon_deg).alt_deg - threshold;
        if (fa >= 0.0 && fm >= 0.0) || (fa < 0.0 && fm < 0.0) {
            a = mid;
        } else {
            b = mid;
        }
    }
    0.5 * (a + b)
}

/// Compute twilight & night bounds for the "Night of `date`" (local noon on `date` to local noon next day).
pub fn compute_night_window(
    date: NaiveDate,
    tz_offset_secs: i32,
    lat_deg: f64,
    lon_deg: f64,
) -> NightWindow {
    let tz = FixedOffset::east_opt(tz_offset_secs)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let noon_local = date
        .and_hms_opt(12, 0, 0)
        .expect("valid noon");
    let noon_utc = tz
        .from_local_datetime(&noon_local)
        .single()
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|| Utc::now());

    let start_jd = julian_date(noon_utc);
    let end_jd = start_jd + 1.0;

    // Sample every 5 minutes (288 intervals) across the 24-hour noon-to-noon span
    let steps = 288usize;
    let dt = (end_jd - start_jd) / steps as f64;

    let mut min_alt = f64::INFINITY;
    let mut max_alt = f64::NEG_INFINITY;
    let mut solar_midnight_jd = start_jd + 0.5;

    let mut sunset = None;
    let mut civil_dusk = None;
    let mut nautical_dusk = None;
    let mut astro_dusk = None;
    let mut astro_dawn = None;
    let mut nautical_dawn = None;
    let mut civil_dawn = None;
    let mut sunrise = None;

    let mut prev_jd = start_jd;
    let mut prev_alt = sun_horizontal(prev_jd, lat_deg, lon_deg).alt_deg;
    min_alt = min_alt.min(prev_alt);
    max_alt = max_alt.max(prev_alt);

    for i in 1..=steps {
        let cur_jd = start_jd + i as f64 * dt;
        let cur_alt = sun_horizontal(cur_jd, lat_deg, lon_deg).alt_deg;

        if cur_alt < min_alt {
            min_alt = cur_alt;
            solar_midnight_jd = cur_jd;
        }
        if cur_alt > max_alt {
            max_alt = cur_alt;
        }

        // Setting transitions (prev >= thresh > cur)
        let check_down = |slot: &mut Option<DateTime<Utc>>, thresh: f64| {
            if slot.is_none() && prev_alt >= thresh && cur_alt < thresh {
                let cross = bisect_sun_crossing(prev_jd, cur_jd, thresh, lat_deg, lon_deg);
                *slot = Some(utc_from_jd(cross));
            }
        };
        // Rising transitions (prev <= thresh < cur)
        let check_up = |slot: &mut Option<DateTime<Utc>>, thresh: f64| {
            if prev_alt <= thresh && cur_alt > thresh {
                let cross = bisect_sun_crossing(prev_jd, cur_jd, thresh, lat_deg, lon_deg);
                *slot = Some(utc_from_jd(cross));
            }
        };

        check_down(&mut sunset, -0.833);
        check_down(&mut civil_dusk, -6.0);
        check_down(&mut nautical_dusk, -12.0);
        check_down(&mut astro_dusk, -18.0);

        check_up(&mut astro_dawn, -18.0);
        check_up(&mut nautical_dawn, -12.0);
        check_up(&mut civil_dawn, -6.0);
        check_up(&mut sunrise, -0.833);

        prev_jd = cur_jd;
        prev_alt = cur_alt;
    }

    let is_midnight_sun = min_alt >= -0.833;
    let is_polar_night = max_alt < -0.833;

    let (plot_start_jd, plot_end_jd) = match (sunset, sunrise) {
        (Some(ss), Some(sr)) if sr > ss => (julian_date(ss), julian_date(sr)),
        _ if is_polar_night => {
            // 18:00 to 06:00 local (12h centered on solar midnight)
            (solar_midnight_jd - 0.25, solar_midnight_jd + 0.25)
        }
        _ => {
            // Midnight sun fallback: 8h window centered on solar midnight
            (solar_midnight_jd - 4.0 / 24.0, solar_midnight_jd + 4.0 / 24.0)
        }
    };

    let (scrubber_start_jd, scrubber_end_jd) = match (sunset, sunrise) {
        (Some(ss), Some(sr)) if sr > ss => {
            let s0 = (julian_date(ss) - 1.0 / 24.0).max(start_jd);
            let s1 = (julian_date(sr) + 1.0 / 24.0).min(end_jd);
            (s0, s1)
        }
        _ => (plot_start_jd, plot_end_jd),
    };

    NightWindow {
        plot_start_jd,
        plot_end_jd,
        scrubber_start_jd,
        scrubber_end_jd,
        sunset,
        civil_dusk,
        nautical_dusk,
        astro_dusk,
        astro_dawn,
        nautical_dawn,
        civil_dawn,
        sunrise,
        is_midnight_sun,
        is_polar_night,
        solar_midnight_jd,
    }
}
