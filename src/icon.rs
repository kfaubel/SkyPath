use eframe::egui;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blend `fg` (with alpha `a` in 0..=1) over premultiplied-like RGB `bg`.
fn blend(bg: [f32; 3], fg: [f32; 3], a: f32) -> [f32; 3] {
    let a = a.clamp(0.0, 1.0);
    [
        bg[0] * (1.0 - a) + fg[0] * a,
        bg[1] * (1.0 - a) + fg[1] * a,
        bg[2] * (1.0 - a) + fg[2] * a,
    ]
}

/// Additive soft glow helper.
fn add_glow(bg: [f32; 3], fg: [f32; 3], strength: f32) -> [f32; 3] {
    let s = strength.clamp(0.0, 1.0);
    [
        (bg[0] + fg[0] * s).min(1.0),
        (bg[1] + fg[1] * s).min(1.0),
        (bg[2] + fg[2] * s).min(1.0),
    ]
}

/// Distance from point `p` to an arc of circle centered at `(cx, cy)` with radius `r`,
/// restricted to angular span `[ang_min, ang_max]` (in radians, standard atan2).
fn dist_to_arc(px: f32, py: f32, cx: f32, cy: f32, r: f32, ang_min: f32, ang_max: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let ang = dy.atan2(dx);
    if ang >= ang_min && ang <= ang_max {
        ((dx * dx + dy * dy).sqrt() - r).abs()
    } else {
        let p0x = cx + r * ang_min.cos();
        let p0y = cy + r * ang_min.sin();
        let p1x = cx + r * ang_max.cos();
        let p1y = cy + r * ang_max.sin();
        let d0 = ((px - p0x).powi(2) + (py - p0y).powi(2)).sqrt();
        let d1 = ((px - p1x).powi(2) + (py - p1y).powi(2)).sqrt();
        d0.min(d1)
    }
}

/// Evaluate one normalized sample `(nx, ny)` in `[-1, 1] x [-1, 1]` of the SkyPath icon.
fn sample_icon(nx: f32, ny: f32) -> [f32; 4] {
    // Rounded-square app badge SDF (radius 0.24)
    let bx = nx.abs() - 0.72;
    let by = ny.abs() - 0.72;
    let sdf_badge = bx.max(0.0).hypot(by.max(0.0)) + bx.max(by).min(0.0) - 0.24;
    let badge_alpha = 1.0 - smoothstep(-0.015, 0.015, sdf_badge);
    if badge_alpha <= 0.001 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    // Subtle deep-space navy gradient backdrop
    let grad = ((ny + 1.0) * 0.5).clamp(0.0, 1.0);
    let mut rgb = [
        0.045 + 0.025 * (1.0 - grad),
        0.068 + 0.040 * (1.0 - grad),
        0.125 + 0.060 * (1.0 - grad),
    ];

    // Outer badge border highlight
    let badge_rim = 1.0 - smoothstep(0.0, 0.032, (sdf_badge + 0.018).abs());
    rgb = blend(rgb, [0.35, 0.48, 0.72], badge_rim * 0.42);

    // Central all-sky circular dome (radius = 0.78)
    let dome_r = 0.78_f32;
    let r = nx.hypot(ny);
    let in_dome = 1.0 - smoothstep(dome_r - 0.012, dome_r + 0.012, r);

    // Inside dome: rich dark zenith-to-horizon radial gradient
    let radial = (r / dome_r).clamp(0.0, 1.0);
    let dome_col = [
        0.035 + 0.045 * radial * radial,
        0.065 + 0.070 * radial * radial,
        0.145 + 0.115 * radial * radial,
    ];
    rgb = blend(rgb, dome_col, in_dome);

    if in_dome > 0.01 {
        // Subtle 45° altitude ring
        let d_ring = (r - dome_r * 0.52).abs();
        let ring_a = (1.0 - smoothstep(0.004, 0.018, d_ring)) * 0.26 * in_dome;
        rgb = blend(rgb, [0.55, 0.72, 0.95], ring_a);

        // Faint N-S meridian line
        let d_merid = nx.abs();
        let merid_a = (1.0 - smoothstep(0.003, 0.014, d_merid)) * 0.18 * in_dome;
        rgb = blend(rgb, [0.55, 0.72, 0.95], merid_a);

        // Cardinal ticks (N, E, S, W) tucked inside the dome rim
        let in_tick_band = smoothstep(dome_r - 0.13, dome_r - 0.11, r) * in_dome;
        let on_ns = 1.0 - smoothstep(0.012, 0.024, nx.abs());
        let on_ew = 1.0 - smoothstep(0.012, 0.024, ny.abs());
        rgb = blend(rgb, [0.78, 0.88, 1.0], (on_ns.max(on_ew)) * in_tick_band * 0.75);

        // Glowing DSO night path arcs sweeping across the sky dome!
        // Arc 1: Vibrant Sky Cyan (high sweeping arc)
        let d_cyan = dist_to_arc(nx, ny, 0.02, 0.88, 1.04, -2.38, -0.76);
        rgb = add_glow(rgb, [0.22, 0.78, 1.0], (1.0 - smoothstep(0.0, 0.11, d_cyan)) * 0.45 * in_dome);
        rgb = blend(rgb, [0.35, 0.86, 1.0], (1.0 - smoothstep(0.018, 0.036, d_cyan)) * in_dome);

        // Arc 2: Warm Solar Gold (mid dome sweeping arc)
        let d_gold = dist_to_arc(nx, ny, 0.0, 1.06, 0.92, -2.26, -0.88);
        rgb = add_glow(rgb, [1.0, 0.80, 0.24], (1.0 - smoothstep(0.0, 0.10, d_gold)) * 0.42 * in_dome);
        rgb = blend(rgb, [1.0, 0.86, 0.36], (1.0 - smoothstep(0.016, 0.034, d_gold)) * in_dome);

        // Arc 3: Coral Orange (southern sweeping arc)
        let d_coral = dist_to_arc(nx, ny, -0.02, 1.24, 0.84, -2.14, -1.00);
        rgb = add_glow(rgb, [1.0, 0.44, 0.26], (1.0 - smoothstep(0.0, 0.10, d_coral)) * 0.42 * in_dome);
        rgb = blend(rgb, [1.0, 0.54, 0.34], (1.0 - smoothstep(0.016, 0.034, d_coral)) * in_dome);

        // Bright live-position object beads on each arc
        let beads: &[(f32, f32, [f32; 3])] = &[
            (-0.18, -0.14, [0.65, 0.96, 1.0]),
            (0.20, 0.16, [1.0, 0.94, 0.60]),
            (-0.08, 0.40, [1.0, 0.72, 0.56]),
        ];
        for &(bx, by, col) in beads {
            let db = (nx - bx).hypot(ny - by);
            rgb = add_glow(rgb, col, (1.0 - smoothstep(0.0, 0.14, db)) * 0.55 * in_dome);
            rgb = blend(rgb, [1.0, 1.0, 1.0], (1.0 - smoothstep(0.030, 0.052, db)) * in_dome);
        }

        // Crisp 4-point glowing Polaris star near upper North
        let px = nx - 0.0;
        let py = ny + 0.48;
        let dp = px.hypot(py);
        let spike_v = (1.0 - smoothstep(0.0, 0.024, px.abs())) * (1.0 - smoothstep(0.0, 0.14, py.abs()));
        let spike_h = (1.0 - smoothstep(0.0, 0.024, py.abs())) * (1.0 - smoothstep(0.0, 0.14, px.abs()));
        let star_core = 1.0 - smoothstep(0.024, 0.055, dp);
        let star_a = (spike_v.max(spike_h) * 0.92).max(star_core);
        rgb = add_glow(rgb, [1.0, 0.94, 0.62], (1.0 - smoothstep(0.0, 0.18, dp)) * 0.65 * in_dome);
        rgb = blend(rgb, [1.0, 0.98, 0.84], star_a * in_dome);
    }

    // Crisp outer horizon ring stroke
    let d_rim = (r - dome_r).abs();
    let rim_glow = (1.0 - smoothstep(0.0, 0.065, d_rim)) * 0.25;
    rgb = add_glow(rgb, [0.45, 0.72, 1.0], rim_glow);
    let rim_line = 1.0 - smoothstep(0.014, 0.032, d_rim);
    rgb = blend(rgb, [0.76, 0.88, 1.0], rim_line);

    [rgb[0], rgb[1], rgb[2], badge_alpha]
}

/// Render the SkyPath icon at `size x size` pixels with 4x supersampling (RGBA8).
pub fn render_icon_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let offsets = [0.25_f32, 0.75_f32];

    for y in 0..size {
        for x in 0..size {
            let mut acc = [0.0_f32; 4];
            for &oy in &offsets {
                for &ox in &offsets {
                    let nx = ((x as f32 + ox) / size as f32) * 2.0 - 1.0;
                    let ny = ((y as f32 + oy) / size as f32) * 2.0 - 1.0;
                    let s = sample_icon(nx, ny);
                    for c in 0..4 {
                        acc[c] += s[c];
                    }
                }
            }
            let idx = ((y * size + x) * 4) as usize;
            for c in 0..4 {
                out[idx + c] = ((acc[c] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Build `egui::IconData` for the native window titlebar and Windows taskbar.
pub fn egui_window_icon() -> egui::IconData {
    let size = 64u32;
    egui::IconData {
        rgba: render_icon_rgba(size),
        width: size,
        height: size,
    }
}

/// Build an `egui::ColorImage` for displaying the SkyPath icon inside the About dialog.
pub fn egui_about_color_image() -> egui::ColorImage {
    let size = 128u32;
    let rgba = render_icon_rgba(size);
    egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn encode_png_bytes(size: u32, rgba: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut buf, size, size);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("png header");
            writer.write_image_data(rgba).expect("png data");
        }
        buf
    }

    /// Generates `assets/skypath.png` (512x512) and multi-size Windows `assets/skypath.ico`.
    #[test]
    #[ignore]
    fn export_icon_assets() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        fs::create_dir_all(&assets).expect("create assets dir");

        let png_512 = encode_png_bytes(512, &render_icon_rgba(512));
        fs::write(assets.join("skypath.png"), &png_512).expect("write skypath.png");

        // Build standard Windows multi-resolution ICO with PNG payloads (16, 32, 48, 256)
        let sizes: &[u32] = &[16, 32, 48, 256];
        let frames: Vec<(u32, Vec<u8>)> = sizes
            .iter()
            .map(|&s| (s, encode_png_bytes(s, &render_icon_rgba(s))))
            .collect();

        let mut ico = Vec::new();
        // ICONDIR header (6 bytes)
        ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
        ico.extend_from_slice(&(frames.len() as u16).to_le_bytes());

        // ICONDIRENTRY table (16 bytes each)
        let mut offset = 6u32 + (frames.len() as u32) * 16;
        for (s, data) in &frames {
            let dim = if *s >= 256 { 0u8 } else { *s as u8 };
            ico.push(dim); // width
            ico.push(dim); // height
            ico.push(0); // color count
            ico.push(0); // reserved
            ico.extend_from_slice(&1u16.to_le_bytes()); // color planes
            ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
            ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
            ico.extend_from_slice(&offset.to_le_bytes());
            offset += data.len() as u32;
        }
        for (_, data) in &frames {
            ico.extend_from_slice(data);
        }
        fs::write(assets.join("skypath.ico"), &ico).expect("write skypath.ico");
    }
}
