use eframe::egui::{self, RichText};

use crate::catalog::OnlineCache;
use crate::config::{AppConfig, TimezoneMode};

pub struct OptionsAction {
    pub config_changed: bool,
    pub recompute_needed: bool,
    pub clear_online_cache: bool,
}

/// Renders the Options controls inside the left slide-out drawer.
pub fn render_options_contents(
    ui: &mut egui::Ui,
    config: &mut AppConfig,
    online_cache: &OnlineCache,
) -> OptionsAction {
    let mut action = OptionsAction {
        config_changed: false,
        recompute_needed: false,
        clear_online_cache: false,
    };

    // --- Section 1: Sky Chart Overlays ---
    ui.strong("Sky Chart Overlays");
    ui.add_space(4.0);

    let opts = &mut config.options;
    if ui
        .checkbox(
            &mut opts.dynamic_sky_brightness,
            "Dynamic sky brightness (daytime → twilight → dark → dawn)",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(
            &mut opts.show_altitude_rings,
            "Show concentric altitude rings (30°, 60°)",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_custom_horizon, "Show horizon")
        .changed()
    {
        action.config_changed = true;
    }
    if opts.show_custom_horizon {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label("Shade opacity:");
            let mut pct = (opts.horizon_opacity * 100.0).round();
            if ui
                .add(
                    egui::Slider::new(&mut pct, 0.0..=100.0)
                        .step_by(5.0)
                        .suffix("%"),
                )
                .changed()
            {
                opts.horizon_opacity = (pct / 100.0).clamp(0.0, 1.0);
                action.config_changed = true;
            }
        });
    }
    if ui
        .checkbox(
            &mut opts.use_horizon_for_rise_set,
            "Use local horizon for Rise/Set & Dark Hours",
        )
        .changed()
    {
        action.config_changed = true;
        action.recompute_needed = true;
    }
    if ui
        .checkbox(&mut opts.show_meridian_line, "Show N–S meridian line")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_polaris, "Show Polaris reference marker")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_moon_path, "Show Moon path & illumination")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(
            &mut opts.show_twilight_arcs,
            "Show twilight arcs (dashed) outside dark sky",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(
            &mut opts.show_hourly_markers,
            "Show hourly time markers along tracks",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(
            &mut opts.show_transit_markers,
            "Show meridian transit indicators (◆)",
        )
        .changed()
    {
        action.config_changed = true;
    }

    ui.add_space(10.0);
    ui.separator();

    // --- Section 2: Object Table Columns ---
    ui.strong("Object Table Columns");
    ui.add_space(4.0);
    if ui
        .checkbox(&mut opts.show_col_moon_angle, "Show Moon Angle (∠) column")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_col_transit, "Show Transit (Max Alt) column")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_col_at_time, "Show At Time (Alt/Az) column")
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.show_col_dark_hours, "Show Dark Hours column")
        .changed()
    {
        action.config_changed = true;
    }

    ui.add_space(10.0);
    ui.separator();

    // --- Section 3: Appearance, Text Size & Time ---
    ui.strong("Appearance, Text Size & Time");
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label("Text size:");
        let mut pct = (opts.text_scale * 100.0).round();
        if ui
            .add(
                egui::Slider::new(&mut pct, 85.0..=160.0)
                    .step_by(5.0)
                    .suffix("%"),
            )
            .changed()
        {
            opts.text_scale = (pct / 100.0).clamp(0.85, 1.60);
            action.config_changed = true;
        }
    });

    ui.add_space(4.0);
    if ui
        .checkbox(
            &mut opts.red_night_vision,
            "Red night-vision mode (dark adaptation)",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(&mut opts.use_24h_time, "Use 24-hour clock format")
        .changed()
    {
        action.config_changed = true;
    }

    ui.horizontal_wrapped(|ui| {
        ui.label("Clock:");
        for mode in [
            TimezoneMode::SiteTimezone,
            TimezoneMode::LocalTimezone,
            TimezoneMode::Utc,
            TimezoneMode::Custom,
        ] {
            if ui
                .selectable_label(opts.timezone_mode == mode, mode.label())
                .clicked()
            {
                opts.timezone_mode = mode;
                action.config_changed = true;
                action.recompute_needed = true;
            }
        }
    });

    if opts.timezone_mode == TimezoneMode::Custom {
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label("UTC offset:");
            if ui
                .add(
                    egui::Slider::new(&mut opts.custom_tz_offset_hours, -12.0..=14.0)
                        .step_by(0.5)
                        .prefix("UTC ")
                        .suffix("h"),
                )
                .changed()
            {
                action.config_changed = true;
                action.recompute_needed = true;
            }
        });
    }

    ui.add_space(10.0);
    ui.separator();

    // --- Section 4: Catalog & Updates ---
    ui.strong("Catalog & Updates");
    ui.add_space(4.0);

    if ui
        .checkbox(
            &mut opts.online_lookup_enabled,
            "Enable online SIMBAD / CDS Sesame fallback",
        )
        .changed()
    {
        action.config_changed = true;
    }
    if ui
        .checkbox(
            &mut opts.check_updates_on_startup,
            "Check for GitHub release updates on startup",
        )
        .changed()
    {
        action.config_changed = true;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!(
                "Offline: 13,370+ objects  •  Online cache: {}",
                online_cache.entries.len()
            ))
            .small(),
        );
        if !online_cache.entries.is_empty() && ui.small_button("Clear Cache").clicked() {
            action.clear_online_cache = true;
        }
    });

    action
}
