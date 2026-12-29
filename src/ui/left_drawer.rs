use std::f32::consts::FRAC_PI_2;

use eframe::egui::epaint::TextShape;
use eframe::egui::{
    self, Color32, FontId, Order, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, Vec2,
};

use crate::catalog::OnlineCache;
use crate::config::AppConfig;
use crate::updater::UpdateStatus;

use super::about_dialog::render_about_contents;
use super::locations_dialog::{render_locations_contents, LocationsDialogState};
use super::options_dialog::render_options_contents;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftTab {
    Locations,
    Options,
    About,
}

impl LeftTab {
    pub fn label(self) -> &'static str {
        match self {
            LeftTab::Locations => "Locations",
            LeftTab::Options => "Options",
            LeftTab::About => "About",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            LeftTab::Locations => "Observing Locations",
            LeftTab::Options => "Options",
            LeftTab::About => "About SkyPath",
        }
    }
}

pub struct LeftDrawerState {
    pub active_tab: Option<LeftTab>,
    last_tab: LeftTab,
}

impl Default for LeftDrawerState {
    fn default() -> Self {
        Self {
            active_tab: None,
            last_tab: LeftTab::Locations,
        }
    }
}

impl LeftDrawerState {
    pub fn toggle(&mut self, tab: LeftTab) {
        if self.active_tab == Some(tab) {
            self.active_tab = None;
        } else {
            self.active_tab = Some(tab);
            self.last_tab = tab;
        }
    }

    pub fn open(&mut self, tab: LeftTab) {
        self.active_tab = Some(tab);
        self.last_tab = tab;
    }

    pub fn close(&mut self) {
        self.active_tab = None;
    }
}

pub struct LeftDrawerAction {
    pub config_changed: bool,
    pub recompute_needed: bool,
    pub clear_online_cache: bool,
    pub trigger_update_check: bool,
    pub locations_changed_site: bool,
}

/// Draw one vertical rotated (-90°, bottom-to-top) tab along the left edge rail.
fn vertical_tab_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    red_mode: bool,
    has_badge: bool,
    rail_w: f32,
    text_scale: f32,
) -> egui::Response {
    let font = FontId::proportional((13.0 * text_scale.clamp(0.9, 1.35)).round());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let text_w = galley.size().x;
    let text_h = galley.size().y;

    let tab_h = (text_w + 26.0).max(74.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(rail_w, tab_h), Sense::click());

    let painter = ui.painter();
    let accent = if red_mode {
        Color32::from_rgb(235, 70, 55)
    } else {
        Color32::from_rgb(80, 195, 255)
    };

    if active {
        let fill = if red_mode {
            Color32::from_rgb(44, 10, 10)
        } else {
            Color32::from_rgb(28, 42, 68)
        };
        painter.rect_filled(rect, 0.0, fill);
        // Crisp active bar on left edge
        painter.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.left() + 3.0, rect.bottom())),
            0.0,
            accent,
        );
    } else if resp.hovered() {
        let fill = if red_mode {
            Color32::from_rgb(30, 7, 7)
        } else {
            Color32::from_rgb(22, 32, 52)
        };
        painter.rect_filled(rect, 0.0, fill);
    }

    // Subtle bottom divider between tabs
    let div_col = if red_mode {
        Color32::from_rgba_unmultiplied(125, 28, 28, 95)
    } else {
        Color32::from_rgba_unmultiplied(90, 115, 160, 75)
    };
    painter.line_segment(
        [
            Pos2::new(rect.left() + 4.0, rect.bottom()),
            Pos2::new(rect.right() - 4.0, rect.bottom()),
        ],
        Stroke::new(1.0_f32, div_col),
    );

    let text_col = if active {
        if red_mode {
            Color32::from_rgb(255, 100, 80)
        } else {
            Color32::from_rgb(240, 248, 255)
        }
    } else if resp.hovered() {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };

    // Center the -90° rotated galley inside `rect`
    let c = rect.center();
    let anchor = Pos2::new(c.x - text_h * 0.5 + 1.0, c.y + text_w * 0.5);
    painter.add(Shape::Text(
        TextShape::new(anchor, galley, text_col).with_angle(-FRAC_PI_2),
    ));

    // Optional gold notification dot (e.g., update available on About tab)
    if has_badge {
        let dot_col = if red_mode {
            Color32::from_rgb(255, 110, 75)
        } else {
            Color32::from_rgb(255, 210, 75)
        };
        painter.circle_filled(Pos2::new(rect.right() - 7.0, rect.top() + 8.0), 3.5, dot_col);
    }

    resp
}

/// Render the slim left-edge vertical tab rail for Locations, Options, and About.
/// Returns the x-coordinate of the right edge of the rail so the slide-out drawer aligns cleanly.
pub fn render_left_tab_rail(
    ctx: &egui::Context,
    state: &mut LeftDrawerState,
    locations_state: &mut LocationsDialogState,
    config: &AppConfig,
    update_status: &UpdateStatus,
) -> f32 {
    let ts = config.options.text_scale.clamp(0.85, 1.60);
    let rail_w = (32.0 * ts.clamp(0.95, 1.25)).round();
    let red_mode = config.options.red_night_vision;
    let has_update = matches!(update_status, UpdateStatus::UpdateAvailable { .. });

    let resp = egui::SidePanel::left("left_tab_rail")
        .resizable(false)
        .exact_width(rail_w)
        .frame(
            egui::Frame::NONE
                .fill(ctx.style().visuals.panel_fill)
                .stroke(Stroke::new(
                    1.0_f32,
                    ctx.style().visuals.widgets.noninteractive.bg_stroke.color,
                )),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(4.0);

            for tab in [LeftTab::Locations, LeftTab::Options, LeftTab::About] {
                let is_active = state.active_tab == Some(tab);
                let badge = tab == LeftTab::About && has_update;
                let btn = vertical_tab_button(
                    ui,
                    tab.label(),
                    is_active,
                    red_mode,
                    badge,
                    rail_w,
                    ts,
                );
                let tip = if is_active {
                    format!("Click to hide {}", tab.label())
                } else {
                    format!("Click to expand {}", tab.label())
                };
                if btn.on_hover_text(tip).clicked() {
                    let opening_locs = tab == LeftTab::Locations && !is_active;
                    state.toggle(tab);
                    if opening_locs {
                        locations_state.prepare_for_open(config);
                    }
                }
            }
        });

    resp.response.rect.right()
}

/// Render the animated left-side slide-out drawer emerging from the right edge of the tab rail.
#[allow(clippy::too_many_arguments)]
pub fn render_left_drawer_overlay(
    ctx: &egui::Context,
    state: &mut LeftDrawerState,
    locations_state: &mut LocationsDialogState,
    config: &mut AppConfig,
    online_cache: &OnlineCache,
    update_status: &UpdateStatus,
    icon_texture: Option<&TextureHandle>,
    rail_right: f32,
    top_bar_bottom: f32,
) -> LeftDrawerAction {
    let mut action = LeftDrawerAction {
        config_changed: false,
        recompute_needed: false,
        clear_online_cache: false,
        trigger_update_check: false,
        locations_changed_site: false,
    };

    // Always poll background `.hrz` file picker even while animating
    if locations_state.poll_file_picker(config) {
        action.config_changed = true;
        action.recompute_needed = true;
    }

    if state.active_tab.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.close();
    }

    let anim = ctx.animate_bool_with_time(
        egui::Id::new("left_drawer_slide_anim"),
        state.active_tab.is_some(),
        0.20,
    );
    if anim <= 0.001 {
        return action;
    }

    let tab = state.active_tab.unwrap_or(state.last_tab);
    let screen = ctx.screen_rect();
    let ts = config.options.text_scale.clamp(0.95, 1.30);
    let base_w = match tab {
        LeftTab::Locations => 570.0 * ts,
        LeftTab::Options => 415.0 * ts,
        LeftTab::About => 440.0 * ts,
    };
    let avail_w = (screen.right() - rail_right - 16.0).max(260.0);
    let drawer_w = base_w.min(avail_w);
    let drawer_top = top_bar_bottom.max(screen.top());
    let drawer_h = (screen.bottom() - drawer_top).max(160.0);

    // Slide smoothly out from behind `rail_right`
    let visible_w = (drawer_w * anim).max(1.0);
    let drawer_right = rail_right + visible_w;

    // 1. Dim click-to-close backdrop to the right of the drawer
    if drawer_right < screen.right() {
        let scrim_rect = Rect::from_min_max(
            Pos2::new(drawer_right, drawer_top),
            Pos2::new(screen.right(), screen.bottom()),
        );
        egui::Area::new(egui::Id::new("left_drawer_scrim"))
            .order(Order::Middle)
            .fixed_pos(scrim_rect.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(scrim_rect.size(), Sense::click());
                let alpha = (85.0 * anim).round() as u8;
                ui.painter()
                    .rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, alpha));
                if resp.clicked() {
                    state.close();
                }
            });
    }

    // 2. Slide-out drawer panel (anchored at `rail_right` and expanding rightward)
    let visuals = ctx.style().visuals.clone();
    let clip_rect = Rect::from_min_max(
        Pos2::new(rail_right, drawer_top),
        Pos2::new(drawer_right, screen.bottom()),
    );
    let drawer_pos = Pos2::new(rail_right - drawer_w * (1.0 - anim), drawer_top);

    egui::Area::new(egui::Id::new("left_slide_drawer"))
        .order(Order::Foreground)
        .fixed_pos(drawer_pos)
        .show(ctx, |ui| {
            ui.set_clip_rect(clip_rect);
            let frame = egui::Frame::NONE
                .fill(visuals.window_fill)
                .stroke(Stroke::new(1.2_f32, visuals.window_stroke.color))
                .inner_margin(egui::Margin::symmetric(14, 10));

            frame.show(ui, |ui| {
                ui.set_min_size(Vec2::new(drawer_w - 28.0, drawer_h - 20.0));
                ui.set_max_size(Vec2::new(drawer_w - 28.0, drawer_h - 20.0));

                // Drawer header with close button
                ui.horizontal(|ui| {
                    ui.heading(tab.title());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("✕")
                            .on_hover_text("Collapse panel (Esc)")
                            .clicked()
                        {
                            state.close();
                        }
                    });
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt(("left_drawer_scroll", tab as u8))
                    .auto_shrink([false, false])
                    .show(ui, |ui| match tab {
                        LeftTab::Locations => {
                            let loc_act =
                                render_locations_contents(ui, ctx, locations_state, config);
                            if loc_act.config_changed {
                                action.config_changed = true;
                            }
                            if loc_act.recompute_needed {
                                action.recompute_needed = true;
                                action.locations_changed_site = true;
                            }
                        }
                        LeftTab::Options => {
                            let opt_act = render_options_contents(ui, config, online_cache);
                            if opt_act.config_changed {
                                action.config_changed = true;
                            }
                            if opt_act.recompute_needed {
                                action.recompute_needed = true;
                            }
                            if opt_act.clear_online_cache {
                                action.clear_online_cache = true;
                            }
                        }
                        LeftTab::About => {
                            let about_act =
                                render_about_contents(ui, update_status, icon_texture);
                            if about_act.trigger_update_check {
                                action.trigger_update_check = true;
                            }
                        }
                    });
            });
        });

    action
}
