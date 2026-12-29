use chrono::{DateTime, FixedOffset, Timelike, Utc};
use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::astro::{
    airmass, eq_to_horiz, moon_info, precess_j2000_to_jnow, sky_phase_label, sun_horizontal,
    Equatorial, HorizonProfile, Horizontal, MoonEphemeris, NightWindow, ObjectEphemeris,
    TrackPoint, POLARIS_J2000,
};
use crate::config::{DisplayOptions, TargetObject};
use crate::theme::ChartPalette;

use super::{compass_dir, format_hour_tick, format_time};

/// Project Horizontal (Alt, Az) onto the sky-view circle (N top, E left, S bottom, W right).
/// Equidistant azimuthal projection: zenith (90°) at center, horizon (0°) at `radius`.
pub fn project_sky_view(center: Pos2, radius: f32, horiz: Horizontal) -> Pos2 {
    let r = radius * ((90.0 - horiz.alt_deg) / 90.0) as f32;
    let az = horiz.az_deg.to_radians() as f32;
    Pos2::new(center.x - r * az.sin(), center.y - r * az.cos())
}

/// Interpolate the horizon crossing (alt == 0) between two adjacent track points.
fn interpolate_horizon(p0: &TrackPoint, p1: &TrackPoint) -> Horizontal {
    let a0 = p0.horiz.alt_deg;
    let a1 = p1.horiz.alt_deg;
    let denom = a1 - a0;
    let t = if denom.abs() < 1e-9 {
        0.5
    } else {
        (-a0 / denom).clamp(0.0, 1.0)
    };
    let mut d_az = p1.horiz.az_deg - p0.horiz.az_deg;
    if d_az > 180.0 {
        d_az -= 360.0;
    } else if d_az < -180.0 {
        d_az += 360.0;
    }
    Horizontal {
        alt_deg: 0.0,
        az_deg: (p0.horiz.az_deg + t * d_az).rem_euclid(360.0),
    }
}

/// Draw a dashed polyline by walking segments with dash/gap lengths in screen pixels.
fn draw_dashed_polyline(
    painter: &egui::Painter,
    points: &[Pos2],
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    if points.len() < 2 {
        return;
    }
    let pattern_len = dash_len + gap_len;
    let mut dist_in_pattern = 0.0f32;

    for seg in points.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let vec = b - a;
        let seg_len = vec.length();
        if seg_len < 1e-4 {
            continue;
        }
        let dir = vec / seg_len;
        let mut covered = 0.0f32;

        while covered < seg_len {
            let in_dash = dist_in_pattern < dash_len;
            let rem_in_phase = if in_dash {
                dash_len - dist_in_pattern
            } else {
                pattern_len - dist_in_pattern
            };
            let step = rem_in_phase.min(seg_len - covered);
            if in_dash && step > 0.25 {
                let p0 = a + dir * covered;
                let p1 = a + dir * (covered + step);
                painter.line_segment([p0, p1], stroke);
            }
            covered += step;
            dist_in_pattern = (dist_in_pattern + step) % pattern_len;
        }
    }
}

/// Draw a dashed circle centered at `center` with `radius`.
fn draw_dashed_circle(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let steps = 128usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let ang = (i as f32 / steps as f32) * std::f32::consts::TAU;
        pts.push(Pos2::new(
            center.x + radius * ang.cos(),
            center.y + radius * ang.sin(),
        ));
    }
    draw_dashed_polyline(painter, &pts, stroke, dash_len, gap_len);
}

/// Draw a small 4-point star for Polaris.
fn draw_star_marker(painter: &egui::Painter, pos: Pos2, size: f32, color: Color32) {
    let inner = size * 0.32;
    let pts = vec![
        Pos2::new(pos.x, pos.y - size),
        Pos2::new(pos.x + inner, pos.y - inner),
        Pos2::new(pos.x + size, pos.y),
        Pos2::new(pos.x + inner, pos.y + inner),
        Pos2::new(pos.x, pos.y + size),
        Pos2::new(pos.x - inner, pos.y + inner),
        Pos2::new(pos.x - size, pos.y),
        Pos2::new(pos.x - inner, pos.y - inner),
    ];
    painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    painter.circle_filled(pos, size * 0.26, Color32::WHITE.gamma_multiply(0.85));
}

/// Draw a small diamond marker (used for meridian transit points).
fn draw_diamond(painter: &egui::Painter, pos: Pos2, size: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        Pos2::new(pos.x, pos.y - size),
        Pos2::new(pos.x + size, pos.y),
        Pos2::new(pos.x, pos.y + size),
        Pos2::new(pos.x - size, pos.y),
    ];
    painter.add(Shape::convex_polygon(pts, fill, stroke));
}

/// Draw a tiny directional arrowhead along a track segment.
fn draw_arrow_head(painter: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let len = dir.length();
    if len < 1e-4 {
        return;
    }
    let u = dir / len;
    let perp = Vec2::new(-u.y, u.x);
    let left = tip - u * size + perp * (size * 0.52);
    let right = tip - u * size - perp * (size * 0.52);
    painter.add(Shape::convex_polygon(vec![tip, left, right], color, Stroke::NONE));
}

struct HoverCandidate {
    dist_sq: f32,
    pos: Pos2,
    title: String,
    subtitle: Option<String>,
    time_utc: Option<DateTime<Utc>>,
    horiz: Horizontal,
    sky_state: Option<&'static str>,
    extra: Option<String>,
    accent: Color32,
    target_idx: Option<usize>,
}

pub struct SkyChartOutput {
    pub clicked_target: Option<usize>,
}

/// Draw a shaded triangulated silhouette for the obstructed region between 0° and the custom horizon.
fn draw_custom_horizon_overlay(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    horizon: &HorizonProfile,
    palette: &ChartPalette,
    opacity: f32,
) {
    if !horizon.has_obstruction() {
        return;
    }

    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    // Distinct warm terrain-slate silhouette (clearly visible against both dark night and bright daytime sky)
    let fill_col = if palette.night_vision {
        Color32::from_rgba_unmultiplied(78, 16, 13, alpha)
    } else {
        Color32::from_rgba_unmultiplied(64, 52, 44, alpha)
    };
    let edge_col = if palette.night_vision {
        Color32::from_rgba_unmultiplied(215, 62, 44, 220)
    } else {
        Color32::from_rgba_unmultiplied(228, 158, 82, 220)
    };

    let steps = 180usize; // 2° angular resolution
    let mut mesh = Mesh::default();
    let mut inner_pts = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let az = (i as f64 / steps as f64) * 360.0;
        let h_alt = horizon.altitude_at_az(az).clamp(0.0, 90.0);
        let p_out = project_sky_view(
            center,
            radius,
            Horizontal {
                alt_deg: 0.0,
                az_deg: az,
            },
        );
        let p_in = project_sky_view(
            center,
            radius,
            Horizontal {
                alt_deg: h_alt,
                az_deg: az,
            },
        );
        inner_pts.push(p_in);

        if alpha > 0 {
            mesh.vertices.push(Vertex {
                pos: p_out,
                uv: WHITE_UV,
                color: fill_col,
            });
            mesh.vertices.push(Vertex {
                pos: p_in,
                uv: WHITE_UV,
                color: fill_col,
            });
        }
    }

    if alpha > 0 {
        for i in 0..steps {
            let base = (i * 2) as u32;
            mesh.indices.extend_from_slice(&[
                base,
                base + 1,
                base + 2,
                base + 1,
                base + 3,
                base + 2,
            ]);
        }
        painter.add(Shape::mesh(mesh));
    }

    painter.add(Shape::line(inner_pts, Stroke::new(1.9_f32, edge_col)));
}

#[allow(clippy::too_many_arguments)]
pub fn render_sky_chart(
    ui: &mut egui::Ui,
    options: &DisplayOptions,
    palette: &ChartPalette,
    night: &NightWindow,
    horizon: &HorizonProfile,
    lat_deg: f64,
    lon_deg: f64,
    tz_offset_secs: i32,
    scrubber_jd: f64,
    targets: &[TargetObject],
    ephemerides: &[ObjectEphemeris],
    moon_ephem: &MoonEphemeris,
    selected_target: Option<usize>,
) -> SkyChartOutput {
    let ts = options.text_scale.clamp(0.85, 1.60);
    let avail = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    // Background fill (responds to sky brightness when dynamic_sky_brightness is enabled)
    painter.rect_filled(rect, 0.0, palette.canvas_bg);

    // Reserve scaled margin for N/S/E/W + NE/SE/SW/NW labels so the circle fills most of the screen
    let margin = (30.0 * ts + 14.0).clamp(38.0, 66.0);
    let radius = ((rect.width().min(rect.height()) * 0.5) - margin).max(40.0);
    let center = rect.center();

    // 1. Sky dome circle (color reflects daytime / twilight / astronomical darkness / dawn)
    painter.circle_filled(center, radius, palette.dome_fill);

    // 1b. Custom local horizon obstruction silhouette (shaded area between 0° outer rim and local horizon)
    if options.show_custom_horizon && horizon.has_obstruction() {
        draw_custom_horizon_overlay(
            &painter,
            center,
            radius,
            horizon,
            palette,
            options.horizon_opacity,
        );
    }

    // 2. Subtle azimuth ticks around perimeter every 15°
    for deg_i in (0..360).step_by(15) {
        let az = (deg_i as f32).to_radians();
        let dir = Vec2::new(-az.sin(), -az.cos());
        let is_major = deg_i % 45 == 0;
        let inner_r = if is_major { radius - 7.5 } else { radius - 4.0 };
        let tick_color = if is_major {
            palette.dome_border
        } else {
            palette.grid_ring
        };
        painter.line_segment(
            [center + dir * inner_r, center + dir * radius],
            Stroke::new(if is_major { 1.4_f32 } else { 0.9_f32 }, tick_color),
        );
    }

    // 3. Concentric altitude rings (30°, 60°) + zenith crosshair
    if options.show_altitude_rings {
        for alt in [30.0f64, 60.0] {
            let r = radius * ((90.0 - alt) / 90.0) as f32;
            draw_dashed_circle(
                &painter,
                center,
                r,
                Stroke::new(1.0_f32, palette.grid_ring),
                5.0,
                5.0,
            );
            let label_pos = Pos2::new(center.x + r * 0.707 + 4.0, center.y - r * 0.707 - 2.0);
            painter.text(
                label_pos,
                Align2::LEFT_BOTTOM,
                format!("{}°", alt as i32),
                FontId::proportional(11.0 * ts),
                palette.subtle_text,
            );
        }
    }

    // 4. N–S Meridian line (and faint E–W line)
    if options.show_meridian_line {
        draw_dashed_polyline(
            &painter,
            &[
                Pos2::new(center.x, center.y - radius),
                Pos2::new(center.x, center.y + radius),
            ],
            Stroke::new(1.2_f32, palette.meridian_line),
            6.0,
            4.0,
        );
        draw_dashed_polyline(
            &painter,
            &[
                Pos2::new(center.x - radius, center.y),
                Pos2::new(center.x + radius, center.y),
            ],
            Stroke::new(0.8_f32, palette.grid_ring.gamma_multiply(0.55)),
            4.0,
            6.0,
        );
    }

    // Zenith '+' mark
    painter.line_segment(
        [Pos2::new(center.x - 4.5, center.y), Pos2::new(center.x + 4.5, center.y)],
        Stroke::new(1.0_f32, palette.subtle_text),
    );
    painter.line_segment(
        [Pos2::new(center.x, center.y - 4.5), Pos2::new(center.x, center.y + 4.5)],
        Stroke::new(1.0_f32, palette.subtle_text),
    );

    // Outer horizon ring border
    painter.circle_stroke(center, radius, Stroke::new(2.0_f32, palette.dome_border));

    // 5. Perimeter 8-point Sky-View compass labels (N top, E left, S bottom, W right)
    let compass_points: [(&str, f32, bool); 8] = [
        ("N", 0.0, true),
        ("NE", 45.0, false),
        ("E", 90.0, true),
        ("SE", 135.0, false),
        ("S", 180.0, true),
        ("SW", 225.0, false),
        ("W", 270.0, true),
        ("NW", 315.0, false),
    ];

    for (label, az_deg, is_cardinal) in compass_points {
        let az = az_deg.to_radians();
        let label_r = radius + if is_cardinal { 18.0 * ts + 4.0 } else { 17.0 * ts + 4.0 };
        let pos = Pos2::new(center.x - label_r * az.sin(), center.y - label_r * az.cos());
        let font = if is_cardinal {
            FontId::proportional(18.0 * ts)
        } else {
            FontId::proportional(13.5 * ts)
        };
        let color = if is_cardinal {
            palette.cardinal_text
        } else {
            palette.intercardinal_text
        };
        painter.text(pos, Align2::CENTER_CENTER, label, font, color);
    }

    let hover_pos = response.hover_pos();
    let mut best_hover: Option<HoverCandidate> = None;
    let hover_thresh_sq = 16.0f32 * 16.0f32;

    let mut check_hover = |cand: HoverCandidate| {
        if cand.dist_sq <= hover_thresh_sq {
            let better = match &best_hover {
                None => true,
                Some(prev) => cand.dist_sq < prev.dist_sq,
            };
            if better {
                best_hover = Some(cand);
            }
        }
    };

    // 6. Moon track (solid white line) & current Moon position
    let moon_track = &moon_ephem.track;
    if options.show_moon_path && !moon_track.is_empty() {
        let mut seg_pts: Vec<Pos2> = Vec::new();
        let draw_moon_seg = |pts: &mut Vec<Pos2>| {
            if pts.len() >= 2 {
                painter.add(Shape::line(
                    pts.clone(),
                    Stroke::new(5.0_f32, palette.moon_track.gamma_multiply(0.18)),
                ));
                painter.add(Shape::line(
                    pts.clone(),
                    Stroke::new(2.2_f32, palette.moon_track),
                ));
            }
            pts.clear();
        };

        for w in moon_track.windows(2) {
            let p0 = &w[0];
            let p1 = &w[1];
            match (p0.horiz.alt_deg >= 0.0, p1.horiz.alt_deg >= 0.0) {
                (true, true) => {
                    if seg_pts.is_empty() {
                        seg_pts.push(project_sky_view(center, radius, p0.horiz));
                    }
                    seg_pts.push(project_sky_view(center, radius, p1.horiz));
                }
                (true, false) => {
                    if seg_pts.is_empty() {
                        seg_pts.push(project_sky_view(center, radius, p0.horiz));
                    }
                    let cross = interpolate_horizon(p0, p1);
                    seg_pts.push(project_sky_view(center, radius, cross));
                    draw_moon_seg(&mut seg_pts);
                }
                (false, true) => {
                    let cross = interpolate_horizon(p0, p1);
                    seg_pts.push(project_sky_view(center, radius, cross));
                    seg_pts.push(project_sky_view(center, radius, p1.horiz));
                }
                (false, false) => {}
            }
        }
        draw_moon_seg(&mut seg_pts);

        if let Some(hp) = hover_pos {
            let cur_moon_meta = moon_info(scrubber_jd, lat_deg, lon_deg);
            for tp in moon_track {
                if tp.horiz.alt_deg >= 0.0 {
                    let pos = project_sky_view(center, radius, tp.horiz);
                    let d2 = pos.distance_sq(hp);
                    if d2 <= hover_thresh_sq {
                        check_hover(HoverCandidate {
                            dist_sq: d2,
                            pos,
                            title: "Moon".to_string(),
                            subtitle: Some(format!(
                                "{} ({:.0}% illuminated)",
                                cur_moon_meta.phase_name, cur_moon_meta.illumination_pct
                            )),
                            time_utc: Some(tp.utc),
                            horiz: tp.horiz,
                            sky_state: Some(if tp.is_astro_dark {
                                "Astronomical Dark"
                            } else {
                                "Twilight"
                            }),
                            extra: None,
                            accent: palette.moon_color,
                            target_idx: None,
                        });
                    }
                }
            }
        }

        let cur_moon = moon_info(scrubber_jd, lat_deg, lon_deg);
        if cur_moon.horiz.alt_deg >= 0.0 {
            let pos = project_sky_view(center, radius, cur_moon.horiz);
            painter.circle_filled(pos, 8.5, palette.moon_color.gamma_multiply(0.24));
            painter.circle_filled(pos, 5.8, palette.moon_color);
            painter.circle_stroke(pos, 5.8, Stroke::new(1.0_f32, palette.dome_fill));
            painter.text(
                pos + Vec2::new(9.0, -7.0),
                Align2::LEFT_CENTER,
                format!("Moon {:.0}%", cur_moon.illumination_pct),
                FontId::proportional(12.0 * ts),
                palette.moon_color,
            );
        }
    }

    // 7. Polaris reference star
    if options.show_polaris {
        let pol_now = precess_j2000_to_jnow(POLARIS_J2000, scrubber_jd);
        let pol_h = eq_to_horiz(pol_now, scrubber_jd, lat_deg, lon_deg);
        if pol_h.alt_deg >= 0.0 {
            let pos = project_sky_view(center, radius, pol_h);
            draw_star_marker(&painter, pos, 7.0, palette.polaris_color);
            painter.text(
                pos + Vec2::new(9.0, -2.0),
                Align2::LEFT_CENTER,
                "Polaris",
                FontId::proportional(12.0 * ts),
                palette.polaris_color,
            );
            if let Some(hp) = hover_pos {
                let d2 = pos.distance_sq(hp);
                if d2 <= hover_thresh_sq {
                    check_hover(HoverCandidate {
                        dist_sq: d2,
                        pos,
                        title: "Polaris (α UMi)".to_string(),
                        subtitle: Some("North Star reference".to_string()),
                        time_utc: None,
                        horiz: pol_h,
                        sky_state: None,
                        extra: None,
                        accent: palette.polaris_color,
                        target_idx: None,
                    });
                }
            }
        }
    }

    // 8. Deep sky object tracks
    let tz = FixedOffset::east_opt(tz_offset_secs)
        .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());

    for (idx, (target, ephem)) in targets.iter().zip(ephemerides.iter()).enumerate() {
        if !target.visible {
            continue;
        }
        let base_color = palette.object_color(target.color);
        let is_selected = selected_target == Some(idx);
        let solid_width = if is_selected { 3.6_f32 } else { 2.6_f32 };
        let dash_width = if is_selected { 2.2_f32 } else { 1.6_f32 };
        let twilight_color = base_color.gamma_multiply(0.55);
        let glow_color = base_color.gamma_multiply(if is_selected { 0.30 } else { 0.18 });

        let mut dark_run: Vec<Pos2> = Vec::new();
        let mut twil_run: Vec<Pos2> = Vec::new();
        let mut all_visible_pts: Vec<Pos2> = Vec::new();

        let flush_dark = |pts: &mut Vec<Pos2>| {
            if pts.len() >= 2 {
                painter.add(Shape::line(pts.clone(), Stroke::new(solid_width + 3.2, glow_color)));
                painter.add(Shape::line(pts.clone(), Stroke::new(solid_width, base_color)));
            }
            pts.clear();
        };
        let flush_twil = |pts: &mut Vec<Pos2>| {
            if options.show_twilight_arcs && pts.len() >= 2 {
                draw_dashed_polyline(
                    &painter,
                    pts,
                    Stroke::new(dash_width, twilight_color),
                    5.0,
                    4.0,
                );
            }
            pts.clear();
        };

        for w in ephem.track.windows(2) {
            let p0 = &w[0];
            let p1 = &w[1];
            let blocked = options.show_custom_horizon
                && horizon.has_obstruction()
                && p0.horiz.alt_deg < horizon.altitude_at_az(p0.horiz.az_deg)
                && p1.horiz.alt_deg < horizon.altitude_at_az(p1.horiz.az_deg);
            let seg_dark = p0.is_astro_dark && p1.is_astro_dark && !blocked;

            let pair: Option<(Pos2, Pos2)> =
                match (p0.horiz.alt_deg >= 0.0, p1.horiz.alt_deg >= 0.0) {
                    (true, true) => Some((
                        project_sky_view(center, radius, p0.horiz),
                        project_sky_view(center, radius, p1.horiz),
                    )),
                    (true, false) => {
                        let cross = interpolate_horizon(p0, p1);
                        Some((
                            project_sky_view(center, radius, p0.horiz),
                            project_sky_view(center, radius, cross),
                        ))
                    }
                    (false, true) => {
                        let cross = interpolate_horizon(p0, p1);
                        Some((
                            project_sky_view(center, radius, cross),
                            project_sky_view(center, radius, p1.horiz),
                        ))
                    }
                    (false, false) => None,
                };

            if let Some((a, b)) = pair {
                all_visible_pts.push(a);
                if seg_dark {
                    flush_twil(&mut twil_run);
                    if dark_run.is_empty() {
                        dark_run.push(a);
                    }
                    dark_run.push(b);
                } else {
                    flush_dark(&mut dark_run);
                    if twil_run.is_empty() {
                        twil_run.push(a);
                    }
                    twil_run.push(b);
                }
                if p1.horiz.alt_deg < 0.0 {
                    flush_dark(&mut dark_run);
                    flush_twil(&mut twil_run);
                }
            } else {
                flush_dark(&mut dark_run);
                flush_twil(&mut twil_run);
            }
        }
        flush_dark(&mut dark_run);
        flush_twil(&mut twil_run);

        // Direction arrow near midpoint of visible arc
        if all_visible_pts.len() >= 6 {
            let mid = all_visible_pts.len() / 2;
            let p_prev = all_visible_pts[mid.saturating_sub(1)];
            let p_tip = all_visible_pts[mid];
            draw_arrow_head(&painter, p_tip, p_tip - p_prev, 8.0, base_color);
        }

        // Hourly markers along visible track
        if options.show_hourly_markers {
            let mut last_label_pos: Option<Pos2> = None;
            let min_spacing = 24.0 * ts;
            for w in ephem.track.windows(2) {
                let p0 = &w[0];
                let p1 = &w[1];
                if !options.show_twilight_arcs && !p0.is_astro_dark && !p1.is_astro_dark {
                    continue;
                }
                let l0 = p0.utc.with_timezone(&tz);
                let l1 = p1.utc.with_timezone(&tz);
                if l0.hour() != l1.hour() {
                    let frac = (3600.0 - (l0.minute() as f64 * 60.0 + l0.second() as f64))
                        / ((p1.jd - p0.jd) * 86400.0).max(1.0);
                    let t = frac.clamp(0.0, 1.0);
                    let hour_jd = p0.jd + t * (p1.jd - p0.jd);
                    let eq_now = precess_j2000_to_jnow(
                        Equatorial {
                            ra_deg: target.ra_deg,
                            dec_deg: target.dec_deg,
                        },
                        night.solar_midnight_jd,
                    );
                    let h = eq_to_horiz(eq_now, hour_jd, lat_deg, lon_deg);
                    if h.alt_deg >= 0.0 {
                        let pos = project_sky_view(center, radius, h);
                        let is_dark = p0.is_astro_dark || p1.is_astro_dark;
                        let dot_col = if is_dark { base_color } else { twilight_color };
                        painter.circle_filled(pos, 3.0, dot_col);
                        let far_enough = last_label_pos
                            .map(|prev| prev.distance(pos) >= min_spacing)
                            .unwrap_or(true);
                        if far_enough {
                            let label =
                                format_hour_tick(p1.utc, tz_offset_secs, options.use_24h_time);
                            painter.text(
                                pos + Vec2::new(5.0, -5.0),
                                Align2::LEFT_BOTTOM,
                                label,
                                FontId::proportional(10.5 * ts),
                                dot_col.gamma_multiply(0.95),
                            );
                            last_label_pos = Some(pos);
                        }
                    }
                }
            }
        }

        // Meridian transit diamond indicator
        if options.show_transit_markers {
            if let Some(ref tp) = ephem.night_transit_point {
                if options.show_twilight_arcs || tp.is_astro_dark {
                    let pos = project_sky_view(center, radius, tp.horiz);
                    draw_diamond(
                        &painter,
                        pos,
                        5.5,
                        palette.dome_fill,
                        Stroke::new(2.0_f32, base_color),
                    );
                }
            }
        }

        // Scrubber live position marker + object label
        let eq_now = precess_j2000_to_jnow(
            Equatorial {
                ra_deg: target.ra_deg,
                dec_deg: target.dec_deg,
            },
            night.solar_midnight_jd,
        );
        let cur_h = eq_to_horiz(eq_now, scrubber_jd, lat_deg, lon_deg);
        if cur_h.alt_deg >= 0.0 {
            let pos = project_sky_view(center, radius, cur_h);
            painter.circle_filled(pos, 6.5, palette.dome_fill);
            painter.circle_filled(pos, 4.6, base_color);
            painter.circle_stroke(pos, 6.5, Stroke::new(1.6_f32, base_color));
            painter.text(
                pos + Vec2::new(9.0, 2.0),
                Align2::LEFT_CENTER,
                &target.name,
                FontId::proportional(12.5 * ts),
                base_color,
            );
        } else if let Some(first_vis) = ephem.track.iter().find(|p| p.horiz.alt_deg >= 0.0) {
            if let Some(best_pt) = ephem
                .track
                .iter()
                .filter(|p| p.horiz.alt_deg >= 0.0)
                .max_by(|a, b| {
                    a.horiz
                        .alt_deg
                        .partial_cmp(&b.horiz.alt_deg)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .or(Some(first_vis))
            {
                let pos = project_sky_view(center, radius, best_pt.horiz);
                painter.text(
                    pos + Vec2::new(6.0, -8.0),
                    Align2::LEFT_BOTTOM,
                    &target.name,
                    FontId::proportional(11.5 * ts),
                    base_color.gamma_multiply(0.88),
                );
            }
        }

        // Hover detection along this target's track
        if let Some(hp) = hover_pos {
            for tp in &ephem.track {
                if tp.horiz.alt_deg < 0.0 {
                    continue;
                }
                if !options.show_twilight_arcs && !tp.is_astro_dark {
                    continue;
                }
                let pos = project_sky_view(center, radius, tp.horiz);
                let d2 = pos.distance_sq(hp);
                if d2 <= hover_thresh_sq {
                    let am = airmass(tp.horiz.alt_deg)
                        .map(|a| format!("Airmass {:.2}", a))
                        .unwrap_or_default();
                    let local_h = horizon.altitude_at_az(tp.horiz.az_deg);
                    let extra_str = if options.show_custom_horizon
                        && horizon.has_obstruction()
                        && tp.horiz.alt_deg < local_h
                    {
                        if am.is_empty() {
                            format!("Blocked by horizon ({:.0}°)", local_h)
                        } else {
                            format!("{am}  •  Blocked (horizon {:.0}°)", local_h)
                        }
                    } else {
                        am
                    };
                    check_hover(HoverCandidate {
                        dist_sq: d2,
                        pos,
                        title: target.name.clone(),
                        subtitle: target.common_name.clone(),
                        time_utc: Some(tp.utc),
                        horiz: tp.horiz,
                        sky_state: Some(if tp.is_astro_dark {
                            "Astronomical Dark"
                        } else {
                            "Twilight"
                        }),
                        extra: if extra_str.is_empty() {
                            None
                        } else {
                            Some(extra_str)
                        },
                        accent: base_color,
                        target_idx: Some(idx),
                    });
                }
            }
        }
    }

    // 9. Draw hover highlight & tooltip card
    let mut clicked_target = None;
    if let Some(h) = best_hover {
        if response.clicked() {
            clicked_target = h.target_idx;
        }
        painter.circle_stroke(h.pos, 7.8, Stroke::new(2.0_f32, h.accent));
        painter.circle_filled(h.pos, 3.2, Color32::WHITE);

        let mut lines = vec![h.title.clone()];
        if let Some(sub) = h.subtitle {
            lines.push(sub);
        }
        if let Some(t) = h.time_utc {
            let t_str = format_time(t, tz_offset_secs, options.use_24h_time);
            if let Some(state) = h.sky_state {
                lines.push(format!("{t_str}  •  {state}"));
            } else {
                lines.push(t_str);
            }
        }
        lines.push(format!(
            "Alt {:.1}°  •  Az {:.1}° ({})",
            h.horiz.alt_deg,
            h.horiz.az_deg,
            compass_dir(h.horiz.az_deg)
        ));
        if let Some(ex) = h.extra {
            lines.push(ex);
        }

        let font = FontId::proportional(12.5 * ts);
        let title_font = FontId::proportional(13.5 * ts);
        let mut max_w = 0.0f32;
        let line_h = 17.5 * ts;
        for (i, line) in lines.iter().enumerate() {
            let galley = painter.layout_no_wrap(
                line.clone(),
                if i == 0 {
                    title_font.clone()
                } else {
                    font.clone()
                },
                Color32::WHITE,
            );
            max_w = max_w.max(galley.size().x);
        }

        let pad = Vec2::new(10.0 * ts, 7.0 * ts);
        let box_size = Vec2::new(
            max_w + pad.x * 2.0,
            lines.len() as f32 * line_h + pad.y * 2.0,
        );
        let mut box_min = h.pos + Vec2::new(14.0, -box_size.y * 0.5);
        if box_min.x + box_size.x > rect.right() - 6.0 {
            box_min.x = h.pos.x - box_size.x - 14.0;
        }
        box_min.y = box_min
            .y
            .clamp(rect.top() + 6.0, rect.bottom() - box_size.y - 6.0);
        let box_rect = Rect::from_min_size(box_min, box_size);

        painter.rect_filled(box_rect, 6.0, palette.tooltip_bg);
        painter.rect_stroke(
            box_rect,
            6.0,
            Stroke::new(1.2_f32, h.accent.gamma_multiply(0.85)),
            egui::StrokeKind::Outside,
        );

        for (i, line) in lines.iter().enumerate() {
            let y = box_rect.top() + pad.y + i as f32 * line_h;
            let col = if i == 0 {
                h.accent
            } else {
                palette.cardinal_text
            };
            painter.text(
                Pos2::new(box_rect.left() + pad.x, y),
                Align2::LEFT_TOP,
                line,
                if i == 0 {
                    title_font.clone()
                } else {
                    font.clone()
                },
                col,
            );
        }
    }

    // 10. Top-left legend & top-right live sky brightness phase indicator
    let legend_pos = Pos2::new(rect.left() + 12.0, rect.top() + 10.0);
    let legend_text = if night.is_midnight_sun {
        "Midnight sun (Sun stays above horizon)"
    } else if night.is_polar_night {
        "Polar night (continuous darkness)"
    } else {
        "Solid = Astro Dark  •  Dashed = Twilight  •  ◆ = Transit"
    };
    painter.text(
        legend_pos,
        Align2::LEFT_TOP,
        legend_text,
        FontId::proportional(11.0 * ts),
        palette.subtle_text,
    );

    let sun_alt = sun_horizontal(scrubber_jd, lat_deg, lon_deg).alt_deg;
    let is_evening = scrubber_jd <= night.solar_midnight_jd;
    let phase = sky_phase_label(sun_alt, is_evening);
    painter.text(
        Pos2::new(rect.right() - 12.0, rect.top() + 10.0),
        Align2::RIGHT_TOP,
        format!("{}  (Sun {:+.1}°)", phase, sun_alt),
        FontId::proportional(11.5 * ts),
        palette.cardinal_text,
    );

    SkyChartOutput { clicked_target }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sky_view_projection_cardinals() {
        let c = Pos2::new(500.0, 500.0);
        let r = 400.0;

        let n = project_sky_view(c, r, Horizontal { alt_deg: 0.0, az_deg: 0.0 });
        let e = project_sky_view(c, r, Horizontal { alt_deg: 0.0, az_deg: 90.0 });
        let s = project_sky_view(c, r, Horizontal { alt_deg: 0.0, az_deg: 180.0 });
        let w = project_sky_view(c, r, Horizontal { alt_deg: 0.0, az_deg: 270.0 });
        let z = project_sky_view(c, r, Horizontal { alt_deg: 90.0, az_deg: 123.0 });

        assert!((n.x - 500.0).abs() < 1e-3 && (n.y - 100.0).abs() < 1e-3);
        assert!((e.x - 100.0).abs() < 1e-3 && (e.y - 500.0).abs() < 1e-3);
        assert!((s.x - 500.0).abs() < 1e-3 && (s.y - 900.0).abs() < 1e-3);
        assert!((w.x - 900.0).abs() < 1e-3 && (w.y - 500.0).abs() < 1e-3);
        assert!((z.x - 500.0).abs() < 1e-3 && (z.y - 500.0).abs() < 1e-3);
    }
}
