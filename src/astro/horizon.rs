use serde::{Deserialize, Serialize};

use super::normalize_deg;

/// Local observing horizon profile for a location.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum HorizonProfile {
    /// Unobstructed 0° geometric horizon in all directions.
    #[default]
    Flat,
    /// Uniform minimum altitude in all directions (e.g. 10° for a remote observatory).
    Uniform(f64),
    /// Custom `(azimuth_deg, altitude_deg)` vertices sorted by azimuth in `[0, 360)`.
    /// Typically 36 entries at 0°, 10°, ..., 350°, or arbitrary points from an imported `.hrz` file.
    Custom(Vec<(f64, f64)>),
}

impl HorizonProfile {
    /// Return the local horizon altitude (degrees) at a given azimuth (degrees, N=0, E=90, S=180, W=270).
    pub fn altitude_at_az(&self, az_deg: f64) -> f64 {
        match self {
            HorizonProfile::Flat => 0.0,
            HorizonProfile::Uniform(alt) => alt.clamp(0.0, 90.0),
            HorizonProfile::Custom(pts) => {
                if pts.is_empty() {
                    return 0.0;
                }
                if pts.len() == 1 {
                    return pts[0].1.clamp(0.0, 90.0);
                }
                let az = normalize_deg(az_deg);

                // Find bracketing points with wrap-around across 360° -> 0°
                let mut prev = pts[pts.len() - 1];
                let mut next = pts[0];
                let mut prev_az = prev.0 - 360.0;
                let mut next_az = next.0;

                if az >= pts[0].0 && az <= pts[pts.len() - 1].0 {
                    // Binary search / linear scan (typical len = 36)
                    for w in pts.windows(2) {
                        if az >= w[0].0 && az <= w[1].0 {
                            prev = w[0];
                            next = w[1];
                            prev_az = prev.0;
                            next_az = next.0;
                            break;
                        }
                    }
                } else if az > pts[pts.len() - 1].0 {
                    prev = pts[pts.len() - 1];
                    next = pts[0];
                    prev_az = prev.0;
                    next_az = next.0 + 360.0;
                }

                let span = next_az - prev_az;
                if span.abs() < 1e-9 {
                    return prev.1.clamp(0.0, 90.0);
                }
                let t = ((az - prev_az) / span).clamp(0.0, 1.0);
                (prev.1 + t * (next.1 - prev.1)).clamp(0.0, 90.0)
            }
        }
    }

    /// True if this profile blocks anything above 0°.
    pub fn has_obstruction(&self) -> bool {
        match self {
            HorizonProfile::Flat => false,
            HorizonProfile::Uniform(a) => *a > 0.05,
            HorizonProfile::Custom(pts) => pts.iter().any(|&(_, a)| a > 0.05),
        }
    }

    /// Convert any horizon profile to a 36-element array sampled at 0°, 10°, 20°, ..., 350°.
    pub fn to_36_grid(&self) -> [f64; 36] {
        let mut grid = [0.0f64; 36];
        for (i, slot) in grid.iter_mut().enumerate() {
            *slot = self.altitude_at_az((i * 10) as f64);
        }
        grid
    }

    /// Construct a `Custom` horizon from a 36-element 10°-spaced grid (`0°, 10°, ..., 350°`).
    pub fn from_36_grid(grid: &[f64; 36]) -> Self {
        let pts: Vec<(f64, f64)> = grid
            .iter()
            .enumerate()
            .map(|(i, &alt)| ((i * 10) as f64, alt.clamp(0.0, 90.0)))
            .collect();
        HorizonProfile::Custom(pts)
    }

    /// Concise human-readable summary for location cards and legends.
    pub fn summary(&self) -> String {
        match self {
            HorizonProfile::Flat => "Flat (0°)".to_string(),
            HorizonProfile::Uniform(a) => format!("Uniform {:.0}°", a),
            HorizonProfile::Custom(pts) => {
                if pts.is_empty() {
                    "Flat (0°)".to_string()
                } else {
                    let min_a = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
                    let max_a = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                    format!("Custom ({:.0}°–{:.0}°, {} pts)", min_a, max_a, pts.len())
                }
            }
        }
    }
}

/// Parse a standard N.I.N.A. / Stellarium / Cartes du Ciel `.hrz` horizon file.
/// Lines contain `<azimuth_deg> <altitude_deg>` (whitespace or comma separated).
/// Blank lines and comments starting with `#`, `;`, or `//` are ignored.
pub fn parse_hrz(contents: &str) -> Result<HorizonProfile, String> {
    let mut pts: Vec<(f64, f64)> = Vec::new();

    for (line_no, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with(';')
            || line.starts_with("//")
        {
            continue;
        }
        // Strip inline comments if present
        let clean = line
            .split('#')
            .next()
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if clean.is_empty() {
            continue;
        }

        let tokens: Vec<&str> = clean
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.len() < 2 {
            return Err(format!(
                "Line {} could not be parsed as '<az> <alt>': '{}'",
                line_no + 1,
                line
            ));
        }
        let az: f64 = tokens[0]
            .parse()
            .map_err(|_| format!("Invalid azimuth on line {}: '{}'", line_no + 1, tokens[0]))?;
        let alt: f64 = tokens[1]
            .parse()
            .map_err(|_| format!("Invalid altitude on line {}: '{}'", line_no + 1, tokens[1]))?;

        // Ignore duplicate 360° endpoint if 0° is present; normalize to [0, 360)
        let norm_az = normalize_deg(az);
        let clamped_alt = alt.clamp(0.0, 90.0);
        pts.push((norm_az, clamped_alt));
    }

    if pts.len() < 2 {
        return Err("Horizon file must contain at least 2 valid '<az> <alt>' points.".to_string());
    }

    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    // Deduplicate identical azimuths (keep latest)
    let mut dedup: Vec<(f64, f64)> = Vec::with_capacity(pts.len());
    for (az, alt) in pts {
        if let Some(last) = dedup.last_mut() {
            if (last.0 - az).abs() < 1e-6 {
                last.1 = alt;
                continue;
            }
        }
        dedup.push((az, alt));
    }

    Ok(HorizonProfile::Custom(dedup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hrz_and_interpolation() {
        let sample = "\
# Sample horizon
0 15
10 15
180 32
190 90
300 90
310 15
350 15
";
        let h = parse_hrz(sample).expect("parse ok");
        assert!((h.altitude_at_az(0.0) - 15.0).abs() < 1e-6);
        assert!((h.altitude_at_az(190.0) - 90.0).abs() < 1e-6);
        assert!((h.altitude_at_az(245.0) - 90.0).abs() < 1e-6);
        // Midpoint between 180° (32°) and 190° (90°) is 61°
        assert!((h.altitude_at_az(185.0) - 61.0).abs() < 1e-6);
        // Wrap-around between 350° (15°) and 0° (15°)
        assert!((h.altitude_at_az(355.0) - 15.0).abs() < 1e-6);
    }

    #[test]
    fn test_uniform_and_36_grid_roundtrip() {
        let u = HorizonProfile::Uniform(10.0);
        assert!((u.altitude_at_az(123.4) - 10.0).abs() < 1e-6);
        let grid = u.to_36_grid();
        assert_eq!(grid.len(), 36);
        assert!(grid.iter().all(|&a| (a - 10.0).abs() < 1e-6));
        let custom = HorizonProfile::from_36_grid(&grid);
        assert!((custom.altitude_at_az(275.0) - 10.0).abs() < 1e-6);
    }

    #[test]
    fn test_parse_red_cedars_36_point_crlf_hrz() {
        let hrz = "0 15\r\n10 15\r\n20 15\r\n30 15\r\n40 15\r\n50 25\r\n60 25\r\n70 25\r\n80 25\r\n90 25\r\n100 25\r\n110 25\r\n120 25\r\n130 32\r\n140 25\r\n150 25\r\n160 25\r\n170 25\r\n180 32\r\n190 90\r\n200 90\r\n210 90\r\n220 90\r\n230 90\r\n240 90\r\n250 90\r\n260 90\r\n270 90\r\n280 90\r\n290 90\r\n300 90\r\n310 15\r\n320 15\r\n330 15\r\n340 15\r\n350 15\r\n";
        let profile = parse_hrz(hrz).expect("valid 36-point hrz");
        if let HorizonProfile::Custom(ref pts) = profile {
            assert_eq!(pts.len(), 36);
        } else {
            panic!("expected Custom profile");
        }
        assert!((profile.altitude_at_az(130.0) - 32.0).abs() < 1e-6);
        assert!((profile.altitude_at_az(250.0) - 90.0).abs() < 1e-6);
        assert!((profile.altitude_at_az(350.0) - 15.0).abs() < 1e-6);
        assert!((profile.altitude_at_az(355.0) - 15.0).abs() < 1e-6);
    }
}
