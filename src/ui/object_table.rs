use chrono::{DateTime, Utc};
use eframe::egui::{self, Color32, RichText, Stroke};
use egui_extras::{Column, TableBuilder};

use crate::astro::events::VisibilityClass;
use crate::astro::{
    angular_separation_deg, eq_to_horiz, format_dec, format_ra, moon_info, precess_j2000_to_jnow,
    Equatorial, MoonEphemeris, NightWindow, ObjectEphemeris,
};
use crate::config::{DisplayOptions, TargetObject};
use crate::theme::ChartPalette;

use super::{compass_dir, format_time};

pub struct TableAction {
    pub remove_index: Option<usize>,
    pub select_index: Option<usize>,
    pub changed: bool,
}

/// Compute the exact right-panel width needed so the object table opens with no horizontal scrollbar.
pub fn ideal_table_panel_width(options: &DisplayOptions) -> f32 {
    let ts = options.text_scale.clamp(0.85, 1.60);
    let mut cols = 4usize; // Show, Object, RA/Dec, Rise/Set
    let mut sum = (48.0 * ts).round() // Show + color + delete tucked below
        + (126.0 * ts).round() // Object
        + (94.0 * ts).round() // RA / Dec (compact fixed width)
        + if options.use_24h_time {
            (72.0 * ts).round()
        } else {
            (88.0 * ts).round()
        }; // Rise / Set

    if options.show_col_moon_angle {
        cols += 1;
        sum += (50.0 * ts).round();
    }
    if options.show_col_transit {
        cols += 1;
        sum += (84.0 * ts).round();
    }
    if options.show_col_at_time {
        cols += 1;
        sum += (68.0 * ts).round();
    }
    if options.show_col_dark_hours {
        cols += 1;
        sum += (52.0 * ts).round();
    }

    // Account for TableBuilder column separators/spacing + side panel inner margin & vertical scrollbar
    let spacing = (cols.saturating_sub(1) as f32) * 8.0;
    (sum + spacing + 34.0).clamp(320.0, 920.0)
}

/// Render a crisp vector trashcan icon button.
fn trashcan_button(ui: &mut egui::Ui, base_color: Color32, hover_color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    let col = if resp.hovered() {
        hover_color
    } else {
        base_color
    };
    let p = ui.painter();
    let s = Stroke::new(1.25_f32, col);

    let cx = rect.center().x;
    let top = rect.top() + 2.0;

    // Lid handle
    p.line_segment(
        [egui::pos2(cx - 2.0, top), egui::pos2(cx + 2.0, top)],
        s,
    );
    // Lid bar
    p.line_segment(
        [egui::pos2(cx - 5.2, top + 2.2), egui::pos2(cx + 5.2, top + 2.2)],
        s,
    );
    // Tapered bin body (left wall, bottom, right wall)
    let b_top = top + 3.2;
    let b_bot = rect.bottom() - 2.0;
    p.line_segment([egui::pos2(cx - 4.2, b_top), egui::pos2(cx - 3.3, b_bot)], s);
    p.line_segment([egui::pos2(cx - 3.3, b_bot), egui::pos2(cx + 3.3, b_bot)], s);
    p.line_segment([egui::pos2(cx + 3.3, b_bot), egui::pos2(cx + 4.2, b_top)], s);
    // Two subtle vertical ribs inside bin
    let rib_stroke = Stroke::new(1.0_f32, col);
    p.line_segment(
        [egui::pos2(cx - 1.4, b_top + 1.5), egui::pos2(cx - 1.1, b_bot - 1.8)],
        rib_stroke,
    );
    p.line_segment(
        [egui::pos2(cx + 1.4, b_top + 1.5), egui::pos2(cx + 1.1, b_bot - 1.8)],
        rib_stroke,
    );

    resp
}

fn render_rise_set_cell(
    ui: &mut egui::Ui,
    visibility: VisibilityClass,
    rise_time: Option<DateTime<Utc>>,
    set_time: Option<DateTime<Utc>>,
    circumpolar_label: &str,
    tz_offset_secs: i32,
    use_24h: bool,
    subtle_color: Color32,
) {
    ui.vertical(|ui| match visibility {
        VisibilityClass::Circumpolar => {
            ui.label(circumpolar_label);
            ui.label(RichText::new("—").color(subtle_color));
        }
        VisibilityClass::NeverRises => {
            ui.label(RichText::new("Never").color(subtle_color));
            ui.label(RichText::new("—").color(subtle_color));
        }
        VisibilityClass::Normal => {
            let rise_str = rise_time
                .map(|t| format!("R {}", format_time(t, tz_offset_secs, use_24h)))
                .unwrap_or_else(|| "R —".to_string());
            let set_str = set_time
                .map(|t| format!("S {}", format_time(t, tz_offset_secs, use_24h)))
                .unwrap_or_else(|| "S —".to_string());
            // Matching font size, weight, and color for Rise and Set
            ui.label(rise_str);
            ui.label(set_str);
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render_object_table(
    ui: &mut egui::Ui,
    targets: &mut [TargetObject],
    ephemerides: &[ObjectEphemeris],
    moon_ephem: &MoonEphemeris,
    options: &mut DisplayOptions,
    palette: &ChartPalette,
    night: &NightWindow,
    lat_deg: f64,
    lon_deg: f64,
    tz_offset_secs: i32,
    scrubber_jd: f64,
    selected_target: Option<usize>,
) -> TableAction {
    let mut action = TableAction {
        remove_index: None,
        select_index: None,
        changed: false,
    };

    let ts = options.text_scale.clamp(0.85, 1.60);
    let row_h = (44.0 * ts).round();
    let header_h = if options.show_col_moon_angle {
        (32.0 * ts).round()
    } else {
        (24.0 * ts).round()
    };
    let cur_moon = moon_info(scrubber_jd, lat_deg, lon_deg);
    let use_24h = options.use_24h_time;
    let show_transit = options.show_col_transit;
    let show_at_time = options.show_col_at_time;
    let show_dark_h = options.show_col_dark_hours;
    let show_moon_angle = options.show_col_moon_angle;

    let col_sig = (
        show_transit,
        show_at_time,
        show_dark_h,
        show_moon_angle,
        use_24h,
        (ts * 100.0).round() as i32,
    );

    let rise_set_w = if use_24h {
        (72.0 * ts).round()
    } else {
        (88.0 * ts).round()
    };

    egui::ScrollArea::horizontal()
        .id_salt(("dso_table_hscroll", col_sig))
        .show(ui, |ui| {
            let mut table = TableBuilder::new(ui)
                .id_salt(("dso_table_inner", col_sig))
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact((48.0 * ts).round())) // Show + Color + Delete tucked below
                .column(Column::initial((126.0 * ts).round()).at_least((90.0 * ts).round())) // Object
                .column(Column::exact((94.0 * ts).round())) // RA / Dec (stays compact)
                .column(Column::exact(rise_set_w)); // Rise / Set

            if show_moon_angle {
                table = table.column(Column::exact((50.0 * ts).round()));
            }
            if show_transit {
                table = table.column(Column::exact((84.0 * ts).round()));
            }
            if show_at_time {
                table = table.column(Column::exact((68.0 * ts).round()));
            }
            if show_dark_h {
                table = table.column(Column::exact((52.0 * ts).round()));
            }

            table
                .header(header_h, |mut header| {
                    header.col(|ui| {
                        ui.strong("Show");
                    });
                    header.col(|ui| {
                        ui.strong("Object");
                    });
                    header.col(|ui| {
                        ui.strong("RA / Dec");
                    });
                    header.col(|ui| {
                        ui.strong("Rise / Set");
                    });
                    if show_moon_angle {
                        header.col(|ui| {
                            ui.vertical(|ui| {
                                ui.strong("Moon");
                                ui.strong("angle");
                            })
                            .response
                            .on_hover_text(
                                "Angular separation between the object and the Moon at the selected time",
                            );
                        });
                    }
                    if show_transit {
                        header.col(|ui| {
                            ui.strong("Transit");
                        });
                    }
                    if show_at_time {
                        header.col(|ui| {
                            ui.strong("At Time");
                        });
                    }
                    if show_dark_h {
                        header.col(|ui| {
                            ui.strong("Dark h").on_hover_text(
                                "DSOs: hours in astronomical darkness above the local horizon\nMoon: hours above 0° during astronomical darkness",
                            );
                        });
                    }
                })
                .body(|mut body| {
                    // --- Pinned Row 0: Moon (always at top of object list) ---
                    body.row(row_h, |mut row| {
                        // Show + Moon icon
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                if ui.checkbox(&mut options.show_moon_path, "").changed() {
                                    action.changed = true;
                                }
                                let (icon_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter();
                                let c = icon_rect.center();
                                p.circle_filled(c, 6.2, palette.moon_color);
                                p.circle_stroke(
                                    c,
                                    6.2,
                                    Stroke::new(1.0_f32, palette.dome_border),
                                );
                            });
                        });

                        // Object: Moon + phase/illum
                        row.col(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Moon")
                                        .strong()
                                        .color(palette.moon_color),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{} ({:.0}%)",
                                            cur_moon.phase_name, cur_moon.illumination_pct
                                        ))
                                        .small()
                                        .color(palette.subtle_text),
                                    )
                                    .truncate(),
                                );
                            });
                        });

                        // Live Moon RA / Dec
                        row.col(|ui| {
                            ui.vertical(|ui| {
                                ui.monospace(RichText::new(format_ra(cur_moon.eq.ra_deg)).small());
                                ui.monospace(
                                    RichText::new(format_dec(cur_moon.eq.dec_deg))
                                        .small()
                                        .color(palette.subtle_text),
                                );
                            });
                        });

                        // Combined Rise / Set
                        row.col(|ui| {
                            render_rise_set_cell(
                                ui,
                                moon_ephem.visibility,
                                moon_ephem.rise_time,
                                moon_ephem.set_time,
                                "Up all day",
                                tz_offset_secs,
                                use_24h,
                                palette.subtle_text,
                            );
                        });

                        if show_moon_angle {
                            row.col(|ui| {
                                ui.label(RichText::new("—").color(palette.subtle_text));
                            });
                        }

                        if show_transit {
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    let t_str = moon_ephem
                                        .transit_time
                                        .map(|t| format_time(t, tz_offset_secs, use_24h))
                                        .unwrap_or_else(|| "—".to_string());
                                    ui.label(t_str);
                                    ui.label(
                                        RichText::new(format!(
                                            "Max {:.0}°",
                                            moon_ephem.transit_alt_deg
                                        ))
                                        .small()
                                        .color(palette.subtle_text),
                                    );
                                });
                            });
                        }

                        if show_at_time {
                            row.col(|ui| {
                                let h = cur_moon.horiz;
                                ui.vertical(|ui| {
                                    if h.alt_deg >= 0.0 {
                                        ui.label(format!("{:.1}°", h.alt_deg));
                                        ui.label(
                                            RichText::new(format!(
                                                "{:.0}° {}",
                                                h.az_deg,
                                                compass_dir(h.az_deg)
                                            ))
                                            .small()
                                            .color(palette.subtle_text),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Below")
                                                .small()
                                                .color(palette.subtle_text),
                                        );
                                        ui.label(
                                            RichText::new(format!("{:.0}°", h.alt_deg))
                                                .small()
                                                .color(palette.subtle_text),
                                        );
                                    }
                                });
                            });
                        }

                        if show_dark_h {
                            row.col(|ui| {
                                let hrs = moon_ephem.dark_hours_up;
                                let txt = if hrs < 0.05 {
                                    "0.0h".to_string()
                                } else {
                                    format!("{:.1}h", hrs)
                                };
                                ui.label(txt).on_hover_text(
                                    "Hours the Moon is above the horizon during astronomical darkness",
                                );
                            });
                        }
                    });

                    // --- Deep Sky Object Rows ---
                    for idx in 0..targets.len() {
                        let is_selected = selected_target == Some(idx);
                        body.row(row_h, |mut row| {
                            row.set_selected(is_selected);

                            // Col 0: Visibility checkbox + Color swatch on top, Delete '×' tucked neatly underneath
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if ui.checkbox(&mut targets[idx].visible, "").changed() {
                                            action.changed = true;
                                        }
                                        let mut srgb = Color32::from_rgb(
                                            targets[idx].color[0],
                                            targets[idx].color[1],
                                            targets[idx].color[2],
                                        );
                                        if ui.color_edit_button_srgba(&mut srgb).changed() {
                                            targets[idx].color = [srgb.r(), srgb.g(), srgb.b()];
                                            action.changed = true;
                                        }
                                    });
                                    let hover_col = if palette.night_vision {
                                        Color32::from_rgb(255, 95, 70)
                                    } else {
                                        Color32::from_rgb(245, 110, 95)
                                    };
                                    if trashcan_button(ui, palette.subtle_text, hover_col)
                                        .on_hover_text("Remove object")
                                        .clicked()
                                    {
                                        action.remove_index = Some(idx);
                                    }
                                });
                            });

                            let obj_col = palette.object_color(targets[idx].color);
                            let ephem = &ephemerides[idx];
                            let eq_now = precess_j2000_to_jnow(
                                Equatorial {
                                    ra_deg: targets[idx].ra_deg,
                                    dec_deg: targets[idx].dec_deg,
                                },
                                night.solar_midnight_jd,
                            );

                            // Name + common name
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    let resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&targets[idx].name)
                                                .strong()
                                                .color(obj_col),
                                        )
                                        .truncate()
                                        .sense(egui::Sense::click()),
                                    );
                                    if resp.clicked() {
                                        action.select_index = Some(idx);
                                    }
                                    if let Some(ref common) = targets[idx].common_name {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(common)
                                                    .small()
                                                    .color(palette.subtle_text),
                                            )
                                            .truncate(),
                                        );
                                    } else {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{} • {}",
                                                    targets[idx].obj_type,
                                                    targets[idx].source.label()
                                                ))
                                                .small()
                                                .color(palette.subtle_text),
                                            )
                                            .truncate(),
                                        );
                                    }
                                });
                            });

                            // RA / Dec (J2000) — compact fixed width
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    ui.monospace(
                                        RichText::new(format_ra(targets[idx].ra_deg)).small(),
                                    );
                                    ui.monospace(
                                        RichText::new(format_dec(targets[idx].dec_deg))
                                            .small()
                                            .color(palette.subtle_text),
                                    );
                                });
                            });

                            // Combined Rise / Set (matching fonts)
                            row.col(|ui| {
                                render_rise_set_cell(
                                    ui,
                                    ephem.visibility,
                                    ephem.rise_time,
                                    ephem.set_time,
                                    "Circumpolar",
                                    tz_offset_secs,
                                    use_24h,
                                    palette.subtle_text,
                                );
                            });

                            // Optional Moon angle column
                            if show_moon_angle {
                                row.col(|ui| {
                                    let sep = angular_separation_deg(eq_now, cur_moon.eq);
                                    let txt = format!("{:.0}°", sep);
                                    let rich = if !palette.night_vision && sep < 30.0 {
                                        RichText::new(txt).color(Color32::from_rgb(255, 190, 90))
                                    } else {
                                        RichText::new(txt)
                                    };
                                    let resp = ui.label(rich);
                                    let tip = if let Some(min_sep) = ephem.min_moon_sep_deg {
                                        format!(
                                            "Angle to Moon at selected time: {:.1}°\nMinimum angle during dark sky: {:.1}°",
                                            sep, min_sep
                                        )
                                    } else {
                                        format!("Angle to Moon at selected time: {:.1}°", sep)
                                    };
                                    resp.on_hover_text(tip);
                                });
                            }

                            if show_transit {
                                row.col(|ui| {
                                    ui.vertical(|ui| {
                                        let t_str = ephem
                                            .transit_time
                                            .map(|t| format_time(t, tz_offset_secs, use_24h))
                                            .unwrap_or_else(|| "—".to_string());
                                        ui.label(t_str);
                                        let alt_str = format!("Max {:.0}°", ephem.transit_alt_deg);
                                        ui.label(
                                            RichText::new(alt_str)
                                                .small()
                                                .color(palette.subtle_text),
                                        );
                                    });
                                });
                            }

                            if show_at_time {
                                row.col(|ui| {
                                    let h = eq_to_horiz(eq_now, scrubber_jd, lat_deg, lon_deg);
                                    ui.vertical(|ui| {
                                        if h.alt_deg >= 0.0 {
                                            ui.label(format!("{:.1}°", h.alt_deg));
                                            ui.label(
                                                RichText::new(format!(
                                                    "{:.0}° {}",
                                                    h.az_deg,
                                                    compass_dir(h.az_deg)
                                                ))
                                                .small()
                                                .color(palette.subtle_text),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Below")
                                                    .small()
                                                    .color(palette.subtle_text),
                                            );
                                            ui.label(
                                                RichText::new(format!("{:.0}°", h.alt_deg))
                                                    .small()
                                                    .color(palette.subtle_text),
                                            );
                                        }
                                    });
                                });
                            }

                            if show_dark_h {
                                row.col(|ui| {
                                    let hrs = ephem.dark_hours_above_min;
                                    let txt = if hrs < 0.05 {
                                        "0.0h".to_string()
                                    } else {
                                        format!("{:.1}h", hrs)
                                    };
                                    let resp = ui.label(txt);
                                    if let Some(sep) = ephem.min_moon_sep_deg {
                                        resp.on_hover_text(format!(
                                            "Min Moon separation in dark sky: {:.0}°",
                                            sep
                                        ));
                                    }
                                });
                            }
                        });
                    }
                });
        });

    if targets.is_empty() {
        ui.add_space(6.0);
        ui.label(
            RichText::new("Add deep sky objects above (e.g., M31, NGC 7000, Orion Nebula, Sh2-101).")
                .small()
                .color(palette.subtle_text),
        );
    }

    action
}
