use chrono::{DateTime, Utc};

use super::coords::{
    angular_separation_deg, eq_to_horiz, precess_j2000_to_jnow, Equatorial, Horizontal,
};
use super::horizon::HorizonProfile;
use super::lunar::moon_info;
use super::solar::{sun_horizontal, NightWindow};
use super::time::utc_from_jd;

/// A single sampled point along an object's (or Moon's) night trajectory.
#[derive(Debug, Clone)]
pub struct TrackPoint {
    pub jd: f64,
    pub utc: DateTime<Utc>,
    pub horiz: Horizontal,
    pub is_astro_dark: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibilityClass {
    Normal,
    Circumpolar,
    NeverRises,
}

/// Complete nightly ephemeris and sampled sky track for a deep sky object.
#[derive(Debug, Clone)]
pub struct ObjectEphemeris {
    pub visibility: VisibilityClass,
    pub rise_time: Option<DateTime<Utc>>,
    pub transit_time: Option<DateTime<Utc>>,
    pub transit_alt_deg: f64,
    pub set_time: Option<DateTime<Utc>>,
    /// Hours during astronomical darkness where object altitude >= `min_alt_deg`.
    pub dark_hours_above_min: f64,
    /// Minimum angular separation from the Moon during astronomical darkness (degrees).
    pub min_moon_sep_deg: Option<f64>,
    /// Sampled path across `[night.plot_start_jd, night.plot_end_jd]`.
    pub track: Vec<TrackPoint>,
    /// Exact transit point if it falls within the plotted night window (and above horizon).
    pub night_transit_point: Option<TrackPoint>,
}

fn bisect_obj_crossing(
    eq_jnow: Equatorial,
    mut a: f64,
    mut b: f64,
    lat_deg: f64,
    lon_deg: f64,
    horizon: &HorizonProfile,
) -> f64 {
    let clearance = |jd: f64| {
        let h = eq_to_horiz(eq_jnow, jd, lat_deg, lon_deg);
        h.alt_deg - horizon.altitude_at_az(h.az_deg)
    };
    let fa = clearance(a);
    for _ in 0..24 {
        let mid = 0.5 * (a + b);
        let fm = clearance(mid);
        if (fa >= 0.0 && fm >= 0.0) || (fa < 0.0 && fm < 0.0) {
            a = mid;
        } else {
            b = mid;
        }
    }
    0.5 * (a + b)
}

/// Refine maximum altitude (meridian transit) using golden-section search in `[a, b]`.
fn refine_transit(eq_jnow: Equatorial, mut a: f64, mut b: f64, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
    const INV_PHI: f64 = 0.6180339887498949;
    let mut c = b - (b - a) * INV_PHI;
    let mut d = a + (b - a) * INV_PHI;
    for _ in 0..32 {
        let fc = eq_to_horiz(eq_jnow, c, lat_deg, lon_deg).alt_deg;
        let fd = eq_to_horiz(eq_jnow, d, lat_deg, lon_deg).alt_deg;
        if fc > fd {
            b = d;
            d = c;
            c = b - (b - a) * INV_PHI;
        } else {
            a = c;
            c = d;
            d = a + (b - a) * INV_PHI;
        }
    }
    let mid = 0.5 * (a + b);
    let alt = eq_to_horiz(eq_jnow, mid, lat_deg, lon_deg).alt_deg;
    (mid, alt)
}

/// Compute full 24h rise/transit/set times + high-resolution night track for an object.
/// When `horizon` has obstructions, Rise/Set reflect crossing the local horizon profile.
pub fn compute_object_ephemeris(
    eq_j2000: Equatorial,
    night: &NightWindow,
    lat_deg: f64,
    lon_deg: f64,
    min_alt_deg: f64,
    horizon: &HorizonProfile,
) -> ObjectEphemeris {
    let eq_jnow = precess_j2000_to_jnow(eq_j2000, night.solar_midnight_jd);

    // 1. Scan 24 hours centered on solar midnight to find rise, transit, and set
    let scan_start = night.solar_midnight_jd - 0.5;
    let scan_end = night.solar_midnight_jd + 0.5;
    let scan_steps = 288usize; // 5-minute steps
    let dt = (scan_end - scan_start) / scan_steps as f64;

    let mut min_clear = f64::INFINITY;
    let mut max_clear = f64::NEG_INFINITY;
    let mut max_alt = f64::NEG_INFINITY;
    let mut best_i = 0usize;
    let mut samples = Vec::with_capacity(scan_steps + 1);

    for i in 0..=scan_steps {
        let jd = scan_start + i as f64 * dt;
        let h = eq_to_horiz(eq_jnow, jd, lat_deg, lon_deg);
        let clear = h.alt_deg - horizon.altitude_at_az(h.az_deg);
        if clear < min_clear {
            min_clear = clear;
        }
        if clear > max_clear {
            max_clear = clear;
        }
        if h.alt_deg > max_alt {
            max_alt = h.alt_deg;
            best_i = i;
        }
        samples.push((jd, clear));
    }

    let visibility = if min_clear > 0.0 {
        VisibilityClass::Circumpolar
    } else if max_clear <= 0.0 {
        VisibilityClass::NeverRises
    } else {
        VisibilityClass::Normal
    };

    // Refine transit around best_i
    let a_idx = best_i.saturating_sub(1);
    let b_idx = (best_i + 1).min(scan_steps);
    let (transit_jd, transit_alt_deg) =
        refine_transit(eq_jnow, samples[a_idx].0, samples[b_idx].0, lat_deg, lon_deg);
    let transit_time = Some(utc_from_jd(transit_jd));

    // Find rise & set crossings against the active horizon profile
    let mut rise_time = None;
    let mut set_time = None;
    if visibility == VisibilityClass::Normal {
        for i in 1..=scan_steps {
            let (jd0, c0) = samples[i - 1];
            let (jd1, c1) = samples[i];
            if c0 <= 0.0 && c1 > 0.0 {
                let cross = bisect_obj_crossing(eq_jnow, jd0, jd1, lat_deg, lon_deg, horizon);
                let replace = match rise_time {
                    None => true,
                    Some(prev_utc) => {
                        let prev_jd = super::time::julian_date(prev_utc);
                        (cross - night.solar_midnight_jd).abs()
                            < (prev_jd - night.solar_midnight_jd).abs()
                    }
                };
                if replace {
                    rise_time = Some(utc_from_jd(cross));
                }
            }
            if c0 >= 0.0 && c1 < 0.0 {
                let cross = bisect_obj_crossing(eq_jnow, jd0, jd1, lat_deg, lon_deg, horizon);
                let replace = match set_time {
                    None => true,
                    Some(prev_utc) => {
                        let prev_jd = super::time::julian_date(prev_utc);
                        (cross - night.solar_midnight_jd).abs()
                            < (prev_jd - night.solar_midnight_jd).abs()
                    }
                };
                if replace {
                    set_time = Some(utc_from_jd(cross));
                }
            }
        }
    }

    // 2. Sample track across [plot_start_jd, plot_end_jd] every ~3 minutes
    let span_days = (night.plot_end_jd - night.plot_start_jd).max(1.0 / 24.0);
    let step_days = 3.0 / 1440.0;
    let n_steps = ((span_days / step_days).ceil() as usize).clamp(24, 480);
    let actual_step = span_days / n_steps as f64;

    let mut track = Vec::with_capacity(n_steps + 1);
    let mut dark_samples_above_min = 0usize;
    let mut min_moon_sep: Option<f64> = None;

    for i in 0..=n_steps {
        let jd = night.plot_start_jd + i as f64 * actual_step;
        let horiz = eq_to_horiz(eq_jnow, jd, lat_deg, lon_deg);
        let sun_alt = sun_horizontal(jd, lat_deg, lon_deg).alt_deg;
        let is_astro_dark = sun_alt <= -18.0;
        let local_min = horizon.altitude_at_az(horiz.az_deg).max(min_alt_deg);

        if is_astro_dark && horiz.alt_deg >= local_min {
            dark_samples_above_min += 1;
        }
        if is_astro_dark && horiz.alt_deg > 0.0 && i % 5 == 0 {
            let m = moon_info(jd, lat_deg, lon_deg);
            let sep = angular_separation_deg(eq_jnow, m.eq);
            min_moon_sep = Some(match min_moon_sep {
                Some(prev) => prev.min(sep),
                None => sep,
            });
        }

        track.push(TrackPoint {
            jd,
            utc: utc_from_jd(jd),
            horiz,
            is_astro_dark,
        });
    }

    let dark_hours_above_min = dark_samples_above_min as f64 * actual_step * 24.0;

    let night_transit_point = if transit_jd >= night.plot_start_jd
        && transit_jd <= night.plot_end_jd
        && transit_alt_deg > 0.0
    {
        let horiz = eq_to_horiz(eq_jnow, transit_jd, lat_deg, lon_deg);
        let is_astro_dark = sun_horizontal(transit_jd, lat_deg, lon_deg).alt_deg <= -18.0;
        Some(TrackPoint {
            jd: transit_jd,
            utc: utc_from_jd(transit_jd),
            horiz,
            is_astro_dark,
        })
    } else {
        None
    };

    ObjectEphemeris {
        visibility,
        rise_time,
        transit_time,
        transit_alt_deg,
        set_time,
        dark_hours_above_min,
        min_moon_sep_deg: min_moon_sep,
        track,
        night_transit_point,
    }
}

/// Complete nightly ephemeris and sampled sky track for the Moon.
#[derive(Debug, Clone)]
pub struct MoonEphemeris {
    pub visibility: VisibilityClass,
    pub rise_time: Option<DateTime<Utc>>,
    pub transit_time: Option<DateTime<Utc>>,
    pub transit_alt_deg: f64,
    pub set_time: Option<DateTime<Utc>>,
    /// Hours during astronomical darkness when the Moon is above the horizon.
    pub dark_hours_up: f64,
    /// Sampled path across `[night.plot_start_jd, night.plot_end_jd]`.
    pub track: Vec<TrackPoint>,
}

fn bisect_moon_crossing(mut a: f64, mut b: f64, lat_deg: f64, lon_deg: f64) -> f64 {
    let fa = moon_info(a, lat_deg, lon_deg).horiz.alt_deg;
    for _ in 0..24 {
        let mid = 0.5 * (a + b);
        let fm = moon_info(mid, lat_deg, lon_deg).horiz.alt_deg;
        if (fa >= 0.0 && fm >= 0.0) || (fa < 0.0 && fm < 0.0) {
            a = mid;
        } else {
            b = mid;
        }
    }
    0.5 * (a + b)
}

fn refine_moon_transit(mut a: f64, mut b: f64, lat_deg: f64, lon_deg: f64) -> (f64, f64) {
    const INV_PHI: f64 = 0.6180339887498949;
    let mut c = b - (b - a) * INV_PHI;
    let mut d = a + (b - a) * INV_PHI;
    for _ in 0..28 {
        let fc = moon_info(c, lat_deg, lon_deg).horiz.alt_deg;
        let fd = moon_info(d, lat_deg, lon_deg).horiz.alt_deg;
        if fc > fd {
            b = d;
            d = c;
            c = b - (b - a) * INV_PHI;
        } else {
            a = c;
            c = d;
            d = a + (b - a) * INV_PHI;
        }
    }
    let mid = 0.5 * (a + b);
    let alt = moon_info(mid, lat_deg, lon_deg).horiz.alt_deg;
    (mid, alt)
}

/// Compute 24h Moon rise/transit/set times + high-resolution night track.
pub fn compute_moon_ephemeris(
    night: &NightWindow,
    lat_deg: f64,
    lon_deg: f64,
) -> MoonEphemeris {
    // 1. Scan 24 hours centered on solar midnight
    let scan_start = night.solar_midnight_jd - 0.5;
    let scan_end = night.solar_midnight_jd + 0.5;
    let scan_steps = 288usize;
    let dt = (scan_end - scan_start) / scan_steps as f64;

    let mut min_alt = f64::INFINITY;
    let mut max_alt = f64::NEG_INFINITY;
    let mut best_i = 0usize;
    let mut alts = Vec::with_capacity(scan_steps + 1);

    for i in 0..=scan_steps {
        let jd = scan_start + i as f64 * dt;
        let alt = moon_info(jd, lat_deg, lon_deg).horiz.alt_deg;
        if alt < min_alt {
            min_alt = alt;
        }
        if alt > max_alt {
            max_alt = alt;
            best_i = i;
        }
        alts.push((jd, alt));
    }

    let visibility = if min_alt > 0.0 {
        VisibilityClass::Circumpolar
    } else if max_alt <= 0.0 {
        VisibilityClass::NeverRises
    } else {
        VisibilityClass::Normal
    };

    let a_idx = best_i.saturating_sub(1);
    let b_idx = (best_i + 1).min(scan_steps);
    let (transit_jd, transit_alt_deg) =
        refine_moon_transit(alts[a_idx].0, alts[b_idx].0, lat_deg, lon_deg);
    let transit_time = Some(utc_from_jd(transit_jd));

    let mut rise_time = None;
    let mut set_time = None;
    if visibility == VisibilityClass::Normal {
        for i in 1..=scan_steps {
            let (jd0, a0) = alts[i - 1];
            let (jd1, a1) = alts[i];
            if a0 <= 0.0 && a1 > 0.0 {
                let cross = bisect_moon_crossing(jd0, jd1, lat_deg, lon_deg);
                let replace = match rise_time {
                    None => true,
                    Some(prev_utc) => {
                        let prev_jd = super::time::julian_date(prev_utc);
                        (cross - night.solar_midnight_jd).abs()
                            < (prev_jd - night.solar_midnight_jd).abs()
                    }
                };
                if replace {
                    rise_time = Some(utc_from_jd(cross));
                }
            }
            if a0 >= 0.0 && a1 < 0.0 {
                let cross = bisect_moon_crossing(jd0, jd1, lat_deg, lon_deg);
                let replace = match set_time {
                    None => true,
                    Some(prev_utc) => {
                        let prev_jd = super::time::julian_date(prev_utc);
                        (cross - night.solar_midnight_jd).abs()
                            < (prev_jd - night.solar_midnight_jd).abs()
                    }
                };
                if replace {
                    set_time = Some(utc_from_jd(cross));
                }
            }
        }
    }

    // 2. Sample track across [plot_start_jd, plot_end_jd]
    let span_days = (night.plot_end_jd - night.plot_start_jd).max(1.0 / 24.0);
    let n_steps = 144usize;
    let step = span_days / n_steps as f64;
    let mut track = Vec::with_capacity(n_steps + 1);
    let mut dark_samples_up = 0usize;

    for i in 0..=n_steps {
        let jd = night.plot_start_jd + i as f64 * step;
        let m = moon_info(jd, lat_deg, lon_deg);
        let is_astro_dark = sun_horizontal(jd, lat_deg, lon_deg).alt_deg <= -18.0;
        if is_astro_dark && m.horiz.alt_deg >= 0.0 {
            dark_samples_up += 1;
        }
        track.push(TrackPoint {
            jd,
            utc: utc_from_jd(jd),
            horiz: m.horiz,
            is_astro_dark,
        });
    }

    let dark_hours_up = dark_samples_up as f64 * step * 24.0;

    MoonEphemeris {
        visibility,
        rise_time,
        transit_time,
        transit_alt_deg,
        set_time,
        dark_hours_up,
        track,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::astro::coords::POLARIS_J2000;
    use crate::astro::solar::compute_night_window;
    use crate::astro::time::julian_date;
    use chrono::{NaiveDate, TimeZone, Utc};

    #[test]
    fn test_j2000_julian_date() {
        let j2000 = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).unwrap();
        assert!((julian_date(j2000) - 2451545.0).abs() < 1e-6);
    }

    #[test]
    fn test_polaris_altitude_near_latitude() {
        let dt = Utc.with_ymd_and_hms(2026, 12, 28, 5, 0, 0).unwrap();
        let jd = julian_date(dt);
        let lat = 40.0;
        let lon = -75.0;
        let pol_now = precess_j2000_to_jnow(POLARIS_J2000, jd);
        let h = eq_to_horiz(pol_now, jd, lat, lon);
        // Polaris is within ~0.7° of the north celestial pole
        assert!((h.alt_deg - lat).abs() < 1.0, "Polaris alt = {}", h.alt_deg);
        assert!(h.az_deg < 2.0 || h.az_deg > 358.0, "Polaris az = {}", h.az_deg);
    }

    #[test]
    fn test_winter_night_window_mid_latitude() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        // Eastern Standard Time (-5h), 40°N, 75°W (near Philadelphia)
        let night = compute_night_window(date, -5 * 3600, 40.0, -75.0);
        assert!(!night.is_midnight_sun);
        assert!(!night.is_polar_night);
        assert!(night.sunset.is_some());
        assert!(night.astro_dusk.is_some());
        assert!(night.astro_dawn.is_some());
        assert!(night.sunrise.is_some());
        let dur_hrs = (night.plot_end_jd - night.plot_start_jd) * 24.0;
        // Late December night at 40°N is ~14.6 hours sunset-to-sunrise
        assert!(dur_hrs > 14.0 && dur_hrs < 15.5, "night duration = {dur_hrs}h");
    }

    #[test]
    fn test_m42_orion_transits_high_in_december() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let night = compute_night_window(date, -5 * 3600, 40.0, -75.0);
        let m42 = Equatorial {
            ra_deg: 83.81867,
            dec_deg: -5.38967,
        };
        let ephem = compute_object_ephemeris(m42, &night, 40.0, -75.0, 20.0, &HorizonProfile::Flat);
        assert_eq!(ephem.visibility, VisibilityClass::Normal);
        // Max alt at 40°N for Dec -5.39° is ~44.6°
        assert!((ephem.transit_alt_deg - 44.6).abs() < 0.5, "max alt = {}", ephem.transit_alt_deg);
        assert!(ephem.night_transit_point.is_some());
        assert!(ephem.dark_hours_above_min > 5.0);
    }

    #[test]
    fn test_moon_ephemeris_computes_transit_and_track() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let night = compute_night_window(date, -5 * 3600, 40.0, -75.0);
        let moon = compute_moon_ephemeris(&night, 40.0, -75.0);
        assert!(moon.transit_time.is_some());
        assert!(!moon.track.is_empty());
        assert!(moon.dark_hours_up >= 0.0 && moon.dark_hours_up <= 24.0);
    }
}
