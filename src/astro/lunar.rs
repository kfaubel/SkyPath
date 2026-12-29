use super::coords::{angular_separation_deg, eq_to_horiz, Equatorial, Horizontal};
use super::solar::sun_position;
use super::normalize_deg;

#[derive(Debug, Clone)]
pub struct MoonInfo {
    pub eq: Equatorial,
    pub horiz: Horizontal,
    /// Illuminated fraction in percent `[0.0, 100.0]`.
    pub illumination_pct: f64,
    pub phase_name: &'static str,
}

/// Geocentric apparent equatorial position of the Moon (Meeus Ch. 47 truncated series, ~0.1° accuracy).
pub fn moon_geocentric(jd: f64) -> Equatorial {
    let t = (jd - 2451545.0) / 36525.0;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;

    // Mean longitude L', mean elongation D, Sun's mean anomaly M, Moon's mean anomaly M', argument of latitude F
    let lp = normalize_deg(218.3164477 + 481267.88123421 * t - 0.0015786 * t2 + t3 / 538841.0 - t4 / 65194000.0);
    let d = normalize_deg(297.8501921 + 445267.1114034 * t - 0.0018819 * t2 + t3 / 545868.0 - t4 / 113065000.0).to_radians();
    let m = normalize_deg(357.5291092 + 35999.0502909 * t - 0.0001536 * t2 + t3 / 24490000.0).to_radians();
    let mp = normalize_deg(134.9633964 + 477198.8675055 * t + 0.0087414 * t2 + t3 / 69699.0 - t4 / 14712000.0).to_radians();
    let f = normalize_deg(93.2720950 + 483202.0175233 * t - 0.0036539 * t2 - t3 / 3526000.0 + t4 / 863310000.0).to_radians();

    let e = 1.0 - 0.002516 * t - 0.0000074 * t2;

    // Major longitude terms (in degrees)
    let sigma_l = 6.288774 * mp.sin()
        + 1.274027 * (2.0 * d - mp).sin()
        + 0.658314 * (2.0 * d).sin()
        + 0.213618 * (2.0 * mp).sin()
        - 0.185116 * e * m.sin()
        - 0.114332 * (2.0 * f).sin()
        + 0.058793 * (2.0 * d - 2.0 * mp).sin()
        + 0.057066 * e * (2.0 * d - m - mp).sin()
        + 0.053322 * (2.0 * d + mp).sin()
        + 0.045758 * e * (2.0 * d - m).sin()
        - 0.040923 * e * (m - mp).sin()
        - 0.034720 * d.sin()
        - 0.030383 * e * (m + mp).sin()
        + 0.015327 * (2.0 * d - 2.0 * f).sin()
        - 0.012528 * (mp + 2.0 * f).sin()
        + 0.010980 * (mp - 2.0 * f).sin();

    // Major latitude terms (in degrees)
    let sigma_b = 5.128122 * f.sin()
        + 0.280602 * (mp + f).sin()
        + 0.277693 * (mp - f).sin()
        + 0.173237 * (2.0 * d - f).sin()
        + 0.055413 * (2.0 * d - mp + f).sin()
        + 0.046271 * (2.0 * d - mp - f).sin()
        + 0.032573 * (2.0 * d + f).sin()
        + 0.017198 * (2.0 * mp + f).sin()
        + 0.009266 * (2.0 * d + mp - f).sin()
        + 0.008822 * (2.0 * mp - f).sin();

    let lambda = normalize_deg(lp + sigma_l).to_radians();
    let beta = sigma_b.to_radians();

    // Obliquity of ecliptic
    let eps = (23.439291 - 0.0130042 * t).to_radians();

    let sin_ra = lambda.sin() * eps.cos() - beta.tan() * eps.sin();
    let cos_ra = lambda.cos();
    let ra_deg = normalize_deg(sin_ra.atan2(cos_ra).to_degrees());

    let sin_dec = (beta.sin() * eps.cos() + beta.cos() * eps.sin() * lambda.sin()).clamp(-1.0, 1.0);
    let dec_deg = sin_dec.asin().to_degrees();

    Equatorial { ra_deg, dec_deg }
}

/// Full lunar info including topocentric parallax-adjusted altitude, illumination %, and phase name.
pub fn moon_info(jd: f64, lat_deg: f64, lon_deg: f64) -> MoonInfo {
    let eq = moon_geocentric(jd);
    let mut horiz = eq_to_horiz(eq, jd, lat_deg, lon_deg);
    // Approximate horizontal parallax correction (~0.95° at horizon)
    let parallax = 0.9507 * horiz.alt_deg.to_radians().cos();
    horiz.alt_deg -= parallax;

    let sun_eq = sun_position(jd);
    let elong_deg = angular_separation_deg(sun_eq, eq);
    // Illuminated fraction k = (1 - cos(elong)) / 2 (accurate to < 0.3%)
    let illum = 0.5 * (1.0 - elong_deg.to_radians().cos()) * 100.0;

    // Waxing if Moon's RA is ahead of Sun's RA by 0..180° (equivalently elongation growing)
    let d_ra = normalize_deg(eq.ra_deg - sun_eq.ra_deg);
    let waxing = d_ra < 180.0;

    let phase_name = if illum < 2.0 {
        "New Moon"
    } else if illum > 98.0 {
        "Full Moon"
    } else if (45.0..=55.0).contains(&illum) {
        if waxing { "First Quarter" } else { "Last Quarter" }
    } else if illum < 50.0 {
        if waxing { "Waxing Crescent" } else { "Waning Crescent" }
    } else if waxing {
        "Waxing Gibbous"
    } else {
        "Waning Gibbous"
    };

    MoonInfo {
        eq,
        horiz,
        illumination_pct: illum,
        phase_name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::astro::time::julian_date;
    use chrono::{TimeZone, Utc};

    #[test]
    fn test_moon_illumination_in_valid_range() {
        let dt = Utc.with_ymd_and_hms(2026, 12, 28, 5, 0, 0).unwrap();
        let info = moon_info(julian_date(dt), 40.0, -75.0);
        assert!((0.0..=100.0).contains(&info.illumination_pct));
        assert!(!info.phase_name.is_empty());
    }
}
