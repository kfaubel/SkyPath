use super::{lmst_deg, normalize_deg};

/// Equatorial coordinates in degrees (RA in `[0, 360)`, Dec in `[-90, +90]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Equatorial {
    pub ra_deg: f64,
    pub dec_deg: f64,
}

/// Horizontal coordinates in degrees (Alt in `[-90, +90]`, Az in `[0, 360)` N=0, E=90, S=180, W=270).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Horizontal {
    pub alt_deg: f64,
    pub az_deg: f64,
}

/// Polaris (Alpha Ursae Minoris) J2000 coordinates: RA 02h 31m 49.09s, Dec +89° 15' 50.8".
pub const POLARIS_J2000: Equatorial = Equatorial {
    ra_deg: (2.0 + 31.0 / 60.0 + 49.09 / 3600.0) * 15.0,
    dec_deg: 89.0 + 15.0 / 60.0 + 50.8 / 3600.0,
};

/// Precess J2000.0 equatorial coordinates to the equinox of date `jd` (Meeus Ch. 21).
pub fn precess_j2000_to_jnow(eq: Equatorial, jd: f64) -> Equatorial {
    let t = (jd - 2451545.0) / 36525.0;
    let t2 = t * t;
    let t3 = t2 * t;

    let zeta = ((2306.2181 * t + 0.30188 * t2 + 0.017998 * t3) / 3600.0).to_radians();
    let z = ((2306.2181 * t + 1.09468 * t2 + 0.018203 * t3) / 3600.0).to_radians();
    let theta = ((2004.3109 * t - 0.42665 * t2 - 0.041833 * t3) / 3600.0).to_radians();

    let ra = eq.ra_deg.to_radians();
    let dec = eq.dec_deg.to_radians();

    let a = dec.cos() * (ra + zeta).sin();
    let b = theta.cos() * dec.cos() * (ra + zeta).cos() - theta.sin() * dec.sin();
    let c = theta.sin() * dec.cos() * (ra + zeta).cos() + theta.cos() * dec.sin();

    let ra_now = normalize_deg((a.atan2(b) + z).to_degrees());
    // Using atan2(c, hypot(a, b)) maintains full precision near the celestial poles (e.g. Polaris).
    let dec_now = c.atan2(a.hypot(b)).to_degrees();

    Equatorial {
        ra_deg: ra_now,
        dec_deg: dec_now,
    }
}

/// Convert equatorial coordinates (equinox of date) to horizontal Alt/Az.
pub fn eq_to_horiz(eq: Equatorial, jd: f64, lat_deg: f64, lon_deg: f64) -> Horizontal {
    let lst = lmst_deg(jd, lon_deg);
    let ha = (lst - eq.ra_deg).to_radians();
    let lat = lat_deg.to_radians();
    let dec = eq.dec_deg.to_radians();

    let sin_alt = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * ha.cos()).clamp(-1.0, 1.0);
    let alt_deg = sin_alt.asin().to_degrees();

    let y = -dec.cos() * ha.sin();
    let x = lat.cos() * dec.sin() - lat.sin() * dec.cos() * ha.cos();
    let az_deg = normalize_deg(y.atan2(x).to_degrees());

    Horizontal { alt_deg, az_deg }
}

/// Angular separation in degrees between two equatorial points.
pub fn angular_separation_deg(a: Equatorial, b: Equatorial) -> f64 {
    let ra1 = a.ra_deg.to_radians();
    let dec1 = a.dec_deg.to_radians();
    let ra2 = b.ra_deg.to_radians();
    let dec2 = b.dec_deg.to_radians();

    let d_ra = ra2 - ra1;
    let d_dec = dec2 - dec1;
    let h = (d_dec / 2.0).sin().powi(2) + dec1.cos() * dec2.cos() * (d_ra / 2.0).sin().powi(2);
    2.0 * h.sqrt().clamp(0.0, 1.0).asin().to_degrees()
}

/// Approximate atmospheric airmass (Pickering 2002). Returns `None` if below horizon.
pub fn airmass(alt_deg: f64) -> Option<f64> {
    if alt_deg <= 0.0 {
        return None;
    }
    let arg = (alt_deg + 244.0 / (165.0 + 47.0 * alt_deg.powf(1.1))).to_radians();
    Some(1.0 / arg.sin())
}

/// Format RA in degrees as `HHh MMm SS.Ss`.
pub fn format_ra(ra_deg: f64) -> String {
    let total_secs = (normalize_deg(ra_deg) / 15.0 * 3600.0).round() as u32 % 86400;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{:02}h {:02}m {:02}s", h, m, s)
}

/// Format Dec in degrees as `+DD° MM' SS"`.
pub fn format_dec(dec_deg: f64) -> String {
    let sign = if dec_deg < 0.0 { '-' } else { '+' };
    let total_secs = (dec_deg.abs() * 3600.0).round() as u32;
    let d = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{}{:02}° {:02}' {:02}\"", sign, d, m, s)
}
