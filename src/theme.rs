use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle, Visuals};

/// High-contrast, distinct colors assigned sequentially to deep sky objects.
pub const DEFAULT_OBJECT_COLORS: &[[u8; 3]] = &[
    [80, 200, 255],  // Sky Cyan
    [255, 130, 80],  // Coral Orange
    [110, 235, 140], // Mint Emerald
    [235, 120, 245], // Orchid Magenta
    [255, 215, 75],  // Solar Gold
    [255, 95, 135],  // Rose Crimson
    [130, 155, 255], // Periwinkle Blue
    [80, 235, 210],  // Aqua Teal
    [210, 235, 90],  // Lime Chartreuse
    [255, 165, 200], // Soft Pink
];

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    Color32::from_rgb(ch(0), ch(1), ch(2))
}

/// Compute smooth sky-dome background color based on Sun altitude:
/// Daytime (+12° and up) -> Golden/Horizon (-0.8°) -> Civil (-6°) -> Nautical (-12°) -> Astro Dark (-18°).
pub fn sky_brightness_color(sun_alt_deg: f64, red_night_vision: bool) -> Color32 {
    let stops: &[(f64, [u8; 3])] = if red_night_vision {
        &[
            (-18.0, [14, 3, 3]),   // Astronomical darkness (deep crimson black)
            (-12.0, [24, 5, 5]),   // Nautical twilight
            (-6.0, [38, 8, 7]),    // Civil twilight
            (-0.8, [54, 12, 10]),  // Sunset / Sunrise horizon
            (4.0, [68, 16, 13]),   // Low daytime sun
            (12.0, [82, 20, 16]),  // Daytime (still red-safe)
        ]
    } else {
        &[
            (-18.0, [11, 16, 30]),   // Astronomical darkness
            (-12.0, [18, 30, 62]),   // Nautical twilight
            (-6.0, [34, 54, 104]),   // Civil twilight
            (-0.8, [74, 82, 134]),   // Sunset / Sunrise dusk-dawn glow
            (4.0, [74, 114, 168]),   // Low sun blue
            (12.0, [82, 142, 206]),  // Clear daytime sky blue
        ]
    };

    if sun_alt_deg <= stops[0].0 {
        let c = stops[0].1;
        return Color32::from_rgb(c[0], c[1], c[2]);
    }
    for w in stops.windows(2) {
        let (a_alt, a_col) = w[0];
        let (b_alt, b_col) = w[1];
        if sun_alt_deg <= b_alt {
            let t = ((sun_alt_deg - a_alt) / (b_alt - a_alt)) as f32;
            return lerp_rgb(a_col, b_col, t);
        }
    }
    let last = stops[stops.len() - 1].1;
    Color32::from_rgb(last[0], last[1], last[2])
}

/// Palette used by the sky chart and UI, supporting standard dark mode and red night-vision mode.
#[derive(Debug, Clone, Copy)]
pub struct ChartPalette {
    pub canvas_bg: Color32,
    pub dome_fill: Color32,
    pub dome_border: Color32,
    pub grid_ring: Color32,
    pub meridian_line: Color32,
    pub cardinal_text: Color32,
    pub intercardinal_text: Color32,
    pub subtle_text: Color32,
    pub polaris_color: Color32,
    pub moon_color: Color32,
    pub moon_track: Color32,
    pub tooltip_bg: Color32,
    pub night_vision: bool,
}

impl ChartPalette {
    pub fn for_mode(red_night_vision: bool, dynamic_sky_alt: Option<f64>) -> Self {
        let mut p = if red_night_vision {
            Self {
                canvas_bg: Color32::from_rgb(8, 2, 2),
                dome_fill: Color32::from_rgb(16, 4, 4),
                dome_border: Color32::from_rgb(165, 38, 38),
                grid_ring: Color32::from_rgba_unmultiplied(165, 36, 36, 105),
                meridian_line: Color32::from_rgba_unmultiplied(180, 40, 40, 120),
                cardinal_text: Color32::from_rgb(252, 88, 68),
                intercardinal_text: Color32::from_rgb(208, 68, 56),
                subtle_text: Color32::from_rgb(198, 68, 56),
                polaris_color: Color32::from_rgb(255, 110, 78),
                moon_color: Color32::from_rgb(245, 95, 70),
                moon_track: Color32::from_rgb(245, 95, 70),
                tooltip_bg: Color32::from_rgba_unmultiplied(22, 4, 4, 240),
                night_vision: true,
            }
        } else {
            Self {
                canvas_bg: Color32::from_rgb(10, 14, 24),
                dome_fill: Color32::from_rgb(13, 19, 34),
                dome_border: Color32::from_rgb(105, 132, 178),
                grid_ring: Color32::from_rgba_unmultiplied(145, 175, 220, 85),
                meridian_line: Color32::from_rgba_unmultiplied(165, 195, 235, 110),
                cardinal_text: Color32::from_rgb(245, 250, 255),
                intercardinal_text: Color32::from_rgb(192, 212, 240),
                subtle_text: Color32::from_rgb(184, 204, 232),
                polaris_color: Color32::from_rgb(255, 238, 150),
                moon_color: Color32::WHITE,
                moon_track: Color32::WHITE,
                tooltip_bg: Color32::from_rgba_unmultiplied(12, 18, 32, 242),
                night_vision: false,
            }
        };

        if let Some(sun_alt) = dynamic_sky_alt {
            let dome = sky_brightness_color(sun_alt, red_night_vision);
            p.dome_fill = dome;
            // Gently tint surrounding canvas so daytime/twilight/night ambience is felt cleanly
            let base = [p.canvas_bg.r(), p.canvas_bg.g(), p.canvas_bg.b()];
            let target = [dome.r(), dome.g(), dome.b()];
            p.canvas_bg = lerp_rgb(base, target, 0.42);
            // Boost grid visibility slightly on bright daytime/civil twilight skies
            if !red_night_vision && sun_alt > -8.0 {
                p.dome_border = Color32::from_rgb(215, 230, 250);
                p.grid_ring = Color32::from_rgba_unmultiplied(235, 245, 255, 105);
                p.meridian_line = Color32::from_rgba_unmultiplied(245, 250, 255, 130);
                p.subtle_text = Color32::from_rgb(225, 236, 250);
                p.intercardinal_text = Color32::from_rgb(220, 232, 248);
            }
        }
        p
    }

    /// Return the object's assigned RGB color so paths always match their swatches in the object table.
    pub fn object_color(&self, rgb: [u8; 3]) -> Color32 {
        Color32::from_rgb(rgb[0], rgb[1], rgb[2])
    }
}

/// Apply either the sleek dark astronomy theme or the red night-vision theme to `egui::Context`.
pub fn apply_egui_theme(ctx: &egui::Context, red_night_vision: bool) {
    let mut visuals = Visuals::dark();
    if red_night_vision {
        let bg_dark = Color32::from_rgb(10, 2, 2);
        let bg_panel = Color32::from_rgb(16, 4, 4);
        let bg_widget = Color32::from_rgb(28, 7, 7);
        let bg_hover = Color32::from_rgb(48, 12, 12);
        let fg_red = Color32::from_rgb(238, 72, 56);
        let fg_bright = Color32::from_rgb(255, 102, 80);
        let stroke_red = Stroke::new(1.0_f32, Color32::from_rgb(125, 28, 28));

        visuals.override_text_color = Some(fg_red);
        visuals.hyperlink_color = Color32::from_rgb(255, 112, 82);
        visuals.panel_fill = bg_panel;
        visuals.window_fill = bg_panel;
        visuals.extreme_bg_color = bg_dark;
        visuals.faint_bg_color = Color32::from_rgb(22, 5, 5);
        visuals.window_stroke = stroke_red;

        visuals.widgets.noninteractive.bg_fill = bg_panel;
        visuals.widgets.noninteractive.bg_stroke = stroke_red;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, fg_red);

        visuals.widgets.inactive.bg_fill = bg_widget;
        visuals.widgets.inactive.bg_stroke = stroke_red;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, fg_red);

        visuals.widgets.hovered.bg_fill = bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, fg_bright);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, fg_bright);

        visuals.widgets.active.bg_fill = Color32::from_rgb(70, 16, 16);
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, fg_bright);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, fg_bright);

        visuals.selection.bg_fill = Color32::from_rgb(95, 20, 20);
        visuals.selection.stroke = Stroke::new(1.0_f32, fg_bright);
    } else {
        let fg_text = Color32::from_rgb(228, 236, 248);
        let fg_bright = Color32::from_rgb(246, 250, 255);

        visuals.override_text_color = Some(fg_text);
        visuals.hyperlink_color = Color32::from_rgb(122, 206, 255);
        visuals.panel_fill = Color32::from_rgb(15, 20, 31);
        visuals.window_fill = Color32::from_rgb(18, 24, 38);
        visuals.extreme_bg_color = Color32::from_rgb(10, 14, 23);
        visuals.faint_bg_color = Color32::from_rgb(20, 27, 42);
        visuals.selection.bg_fill = Color32::from_rgb(45, 90, 155);

        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, fg_text);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, fg_text);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, fg_bright);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    }
    ctx.set_visuals(visuals);
}

/// Apply scalable UI text sizes across all `egui::TextStyle` entries.
pub fn apply_text_scale(ctx: &egui::Context, scale: f32) {
    let s = scale.clamp(0.85, 1.60);
    ctx.style_mut(|style| {
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new((11.0 * s).round(), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new((14.0 * s).round(), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            FontId::new((14.0 * s).round(), FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new((13.0 * s).round(), FontFamily::Monospace),
        );
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new((19.0 * s).round(), FontFamily::Proportional),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sky_brightness_monotonic_from_dark_to_daytime() {
        let dark = sky_brightness_color(-20.0, false);
        let naut = sky_brightness_color(-12.0, false);
        let civil = sky_brightness_color(-6.0, false);
        let day = sky_brightness_color(12.0, false);

        let luma = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
        assert!(luma(dark) < luma(naut));
        assert!(luma(naut) < luma(civil));
        assert!(luma(civil) < luma(day));

        // Red night-vision mode stays strictly red-dominant with minimal blue/green
        let red_day = sky_brightness_color(12.0, true);
        assert!(red_day.r() > red_day.g() * 3 && red_day.r() > red_day.b() * 3);
    }
}
