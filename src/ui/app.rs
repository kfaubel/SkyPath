use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use chrono::{Datelike, Days, FixedOffset, Local, NaiveDate, TimeZone, Utc};
use eframe::egui::{self, Color32, Order, Pos2, RichText, Stroke, TextureHandle, TextureOptions};

use crate::astro::time::{julian_date, utc_from_jd};
use crate::astro::{
    compute_moon_ephemeris, compute_night_window, compute_object_ephemeris, sky_phase_label,
    sun_horizontal, Equatorial, MoonEphemeris, NightWindow, ObjectEphemeris,
};
use crate::catalog::{resolve_online_sesame, EmbeddedCatalog, OnlineCache, ResolvedObject};
use crate::config::{AppConfig, TargetObject};
use crate::icon::egui_about_color_image;
use crate::theme::{apply_egui_theme, apply_text_scale, sky_brightness_color, ChartPalette};
use crate::updater::{check_github_release, UpdateStatus};

use super::format_time;
use super::left_drawer::{
    render_left_drawer_overlay, render_left_tab_rail, LeftDrawerState, LeftTab,
};
use super::locations_dialog::LocationsDialogState;
use super::object_table::{ideal_table_panel_width, render_object_table};
use super::sky_chart::render_sky_chart;

struct LookupResponse {
    query: String,
    result: Result<ResolvedObject, String>,
}

pub struct SkyPathApp {
    config: AppConfig,
    catalog: EmbeddedCatalog,
    online_cache: OnlineCache,

    // Observing night date & calendar popup state
    night_date: NaiveDate,
    calendar_open: bool,
    calendar_just_opened: bool,
    calendar_view_year: i32,
    calendar_view_month: u32,
    calendar_anchor: Pos2,

    // Search & lookup state
    search_query: String,
    status_message: Option<(String, bool)>,
    pending_lookups: usize,
    lookup_tx: Sender<LookupResponse>,
    lookup_rx: Receiver<LookupResponse>,

    // GitHub release update check state
    update_status: UpdateStatus,
    update_tx: Sender<UpdateStatus>,
    update_rx: Receiver<UpdateStatus>,

    // Computed ephemeris cache
    night: NightWindow,
    ephemerides: Vec<ObjectEphemeris>,
    moon_ephem: MoonEphemeris,

    // Time scrubber & playback (0.0 = scrubber_start_jd, 1.0 = scrubber_end_jd)
    scrubber_frac: f64,
    playing: bool,
    last_frame_instant: std::time::Instant,

    // UI state
    selected_target: Option<usize>,
    confirm_clear_open: bool,
    left_drawer: LeftDrawerState,
    locations_state: LocationsDialogState,
    icon_texture: Option<TextureHandle>,
    last_red_mode: Option<bool>,
    last_text_scale: Option<f32>,
}

impl SkyPathApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = AppConfig::load();
        let catalog = EmbeddedCatalog::load();
        let online_cache = OnlineCache::load();
        let night_date = Local::now().date_naive();

        let (lookup_tx, lookup_rx) = mpsc::channel();
        let (update_tx, update_rx) = mpsc::channel();

        let tz_secs = config.effective_tz_offset_secs_for_date(night_date);
        let night = compute_night_window(night_date, tz_secs, config.lat_deg, config.lon_deg);
        let moon_ephem = compute_moon_ephemeris(&night, config.lat_deg, config.lon_deg);

        let icon_texture = Some(cc.egui_ctx.load_texture(
            "skypath_app_icon",
            egui_about_color_image(),
            TextureOptions::LINEAR,
        ));

        let check_startup = config.options.check_updates_on_startup;

        let mut app = Self {
            config,
            catalog,
            online_cache,
            night_date,
            calendar_open: false,
            calendar_just_opened: false,
            calendar_view_year: night_date.year(),
            calendar_view_month: night_date.month(),
            calendar_anchor: Pos2::new(110.0, 36.0),
            search_query: String::new(),
            status_message: None,
            pending_lookups: 0,
            lookup_tx,
            lookup_rx,
            update_status: UpdateStatus::Idle,
            update_tx,
            update_rx,
            night,
            ephemerides: Vec::new(),
            moon_ephem,
            scrubber_frac: 0.5,
            playing: false,
            last_frame_instant: std::time::Instant::now(),
            selected_target: None,
            confirm_clear_open: false,
            left_drawer: LeftDrawerState::default(),
            locations_state: LocationsDialogState::default(),
            icon_texture,
            last_red_mode: None,
            last_text_scale: None,
        };

        app.recompute_all();
        app.jump_scrubber_to_smart_default();

        if check_startup {
            app.start_update_check(&cc.egui_ctx);
        }

        app
    }

    fn start_update_check(&mut self, ctx: &egui::Context) {
        if matches!(self.update_status, UpdateStatus::Checking) {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        let tx = self.update_tx.clone();
        let ctx_clone = ctx.clone();
        thread::spawn(move || {
            let status = check_github_release();
            let _ = tx.send(status);
            ctx_clone.request_repaint();
        });
    }

    fn poll_update_results(&mut self) {
        while let Ok(status) = self.update_rx.try_recv() {
            self.update_status = status;
        }
    }

    fn tz_secs(&self) -> i32 {
        self.config.effective_tz_offset_secs_for_date(self.night_date)
    }

    fn scrubber_jd(&self) -> f64 {
        self.night.scrubber_start_jd
            + self.scrubber_frac.clamp(0.0, 1.0)
                * (self.night.scrubber_end_jd - self.night.scrubber_start_jd)
    }

    /// Exact Julian Date for local clock midnight (`00:00`) on the observing night (`night_date + 1 day`).
    fn clock_midnight_jd(&self) -> f64 {
        let tz = FixedOffset::east_opt(self.tz_secs())
            .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
        let next_day = self
            .night_date
            .checked_add_days(Days::new(1))
            .unwrap_or(self.night_date);
        let mid_naive = next_day.and_hms_opt(0, 0, 0).expect("valid midnight");
        tz.from_local_datetime(&mid_naive)
            .single()
            .map(|dt| julian_date(dt.with_timezone(&Utc)))
            .unwrap_or(self.night.solar_midnight_jd)
    }

    fn jump_scrubber_to_smart_default(&mut self) {
        let span = (self.night.scrubber_end_jd - self.night.scrubber_start_jd).max(1e-6);
        let now_jd = julian_date(Utc::now());
        if now_jd >= self.night.scrubber_start_jd && now_jd <= self.night.scrubber_end_jd {
            self.scrubber_frac = ((now_jd - self.night.scrubber_start_jd) / span).clamp(0.0, 1.0);
        } else {
            self.scrubber_frac =
                ((self.clock_midnight_jd() - self.night.scrubber_start_jd) / span).clamp(0.0, 1.0);
        }
    }

    fn recompute_all(&mut self) {
        let tz_secs = self.tz_secs();
        self.night = compute_night_window(
            self.night_date,
            tz_secs,
            self.config.lat_deg,
            self.config.lon_deg,
        );
        let eff_horizon = self.config.effective_horizon();
        self.ephemerides = self
            .config
            .targets
            .iter()
            .map(|t| {
                compute_object_ephemeris(
                    Equatorial {
                        ra_deg: t.ra_deg,
                        dec_deg: t.dec_deg,
                    },
                    &self.night,
                    self.config.lat_deg,
                    self.config.lon_deg,
                    0.0,
                    &eff_horizon,
                )
            })
            .collect();
        self.moon_ephem =
            compute_moon_ephemeris(&self.night, self.config.lat_deg, self.config.lon_deg);
    }

    fn add_resolved_object(&mut self, obj: ResolvedObject) {
        if let Some(existing_idx) = self.config.targets.iter().position(|t| {
            t.name.eq_ignore_ascii_case(&obj.name)
                || ((t.ra_deg - obj.ra_deg).abs() < 0.017 && (t.dec_deg - obj.dec_deg).abs() < 0.017)
        }) {
            self.selected_target = Some(existing_idx);
            self.status_message = Some((format!("'{}' is already in the list", obj.name), false));
            return;
        }

        let color = self.config.next_color();
        let target = TargetObject {
            name: obj.name.clone(),
            common_name: obj.common_name,
            obj_type: obj.obj_type,
            ra_deg: obj.ra_deg,
            dec_deg: obj.dec_deg,
            color,
            visible: true,
            source: obj.source,
        };
        let eff_horizon = self.config.effective_horizon();
        let ephem = compute_object_ephemeris(
            Equatorial {
                ra_deg: target.ra_deg,
                dec_deg: target.dec_deg,
            },
            &self.night,
            self.config.lat_deg,
            self.config.lon_deg,
            0.0,
            &eff_horizon,
        );
        self.config.targets.push(target);
        self.ephemerides.push(ephem);
        self.selected_target = Some(self.config.targets.len() - 1);
        self.config.save();
        self.status_message = Some((
            format!("Added {} ({})", obj.name, obj.source.label()),
            false,
        ));
    }

    fn submit_query(&mut self, raw_query: &str, ctx: &egui::Context) {
        let parts: Vec<String> = raw_query
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return;
        }

        for q in parts {
            if let Some(entry) = self.catalog.find_exact(&q) {
                self.add_resolved_object(ResolvedObject::from(entry));
                continue;
            }
            if let Some(cached) = self.online_cache.get(&q) {
                self.add_resolved_object(cached);
                continue;
            }
            let matches = self.catalog.search(&q, 2);
            if matches.len() == 1
                && matches[0]
                    .common_names
                    .iter()
                    .any(|c| c.to_lowercase().contains(&q.to_lowercase()))
            {
                self.add_resolved_object(ResolvedObject::from(matches[0]));
                continue;
            }
            if self.config.options.online_lookup_enabled {
                self.pending_lookups += 1;
                self.status_message = Some((format!("Querying SIMBAD for '{q}'..."), false));
                let tx = self.lookup_tx.clone();
                let ctx_clone = ctx.clone();
                let query_owned = q.clone();
                thread::spawn(move || {
                    let result = resolve_online_sesame(&query_owned);
                    let _ = tx.send(LookupResponse {
                        query: query_owned,
                        result,
                    });
                    ctx_clone.request_repaint();
                });
            } else {
                self.status_message = Some((
                    format!("'{q}' not in offline catalog (online lookup disabled)"),
                    true,
                ));
            }
        }
    }

    fn poll_lookup_results(&mut self) {
        while let Ok(resp) = self.lookup_rx.try_recv() {
            self.pending_lookups = self.pending_lookups.saturating_sub(1);
            match resp.result {
                Ok(obj) => {
                    self.online_cache.insert(&resp.query, obj.clone());
                    self.add_resolved_object(obj);
                }
                Err(err) => {
                    self.status_message = Some((err, true));
                }
            }
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) -> f32 {
        let mut recompute = false;
        let mut save_cfg = false;

        let top_resp = egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(ref tex) = self.icon_texture {
                    ui.image((tex.id(), egui::vec2(20.0, 20.0)));
                }
                ui.strong("SkyPath");
                ui.separator();

                // Date controls: ◀ [YYYY-MM-DD (click for calendar)] ▶
                if ui.small_button("◀").on_hover_text("Previous night").clicked() {
                    if let Some(d) = self.night_date.checked_sub_days(Days::new(1)) {
                        self.night_date = d;
                        self.calendar_view_year = d.year();
                        self.calendar_view_month = d.month();
                        recompute = true;
                    }
                }
                let date_label = self.night_date.format("%Y-%m-%d").to_string();
                let date_btn = ui
                    .button(&date_label)
                    .on_hover_text("Click to open calendar date picker");
                if date_btn.clicked() {
                    self.calendar_open = !self.calendar_open;
                    if self.calendar_open {
                        self.calendar_just_opened = true;
                        self.calendar_view_year = self.night_date.year();
                        self.calendar_view_month = self.night_date.month();
                        self.calendar_anchor =
                            Pos2::new(date_btn.rect.left(), date_btn.rect.bottom() + 4.0);
                    }
                }
                if ui.small_button("▶").on_hover_text("Next night").clicked() {
                    if let Some(d) = self.night_date.checked_add_days(Days::new(1)) {
                        self.night_date = d;
                        self.calendar_view_year = d.year();
                        self.calendar_view_month = d.month();
                        recompute = true;
                    }
                }

                ui.separator();

                // Quick Observatory selector dropdown (with Manage locations… at bottom)
                let current_site = self
                    .config
                    .selected_location
                    .clone()
                    .unwrap_or_else(|| "Custom Site".to_string());
                let site_tip = format!(
                    "Lat {:.4}°, Lon {:.4}°  •  Horizon: {}",
                    self.config.lat_deg,
                    self.config.lon_deg,
                    self.config.active_horizon.summary()
                );
                let combo = egui::ComboBox::from_id_salt("site_selector")
                    .selected_text(current_site)
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        let sites = self.config.saved_locations.clone();
                        for loc in sites {
                            let selected = self.config.selected_location.as_deref()
                                == Some(loc.name.as_str());
                            let tz_str = crate::astro::time::format_tz_abbrev(
                                (loc.tz_offset_hours * 3600.0).round() as i32,
                                self.night_date,
                                Some((loc.lat_deg, loc.lon_deg)),
                            );
                            let label = format!("{} ({})", loc.name, tz_str);
                            if ui.selectable_label(selected, label).clicked() {
                                self.config.apply_location(&loc);
                                recompute = true;
                                save_cfg = true;
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(false, "Manage locations…").clicked() {
                            self.locations_state.prepare_for_open(&self.config);
                            self.left_drawer.open(LeftTab::Locations);
                        }
                    });
                combo.response.on_hover_text(site_tip);

                // Right-aligned controls: Update pill (if available), Red Mode
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let red_active = self.config.options.red_night_vision;
                    if ui
                        .selectable_label(red_active, "Red Mode")
                        .on_hover_text("Toggle red night-vision theme")
                        .clicked()
                    {
                        self.config.options.red_night_vision = !red_active;
                        save_cfg = true;
                    }

                    if let UpdateStatus::UpdateAvailable {
                        ref latest_version, ..
                    } = self.update_status
                    {
                        if ui
                            .button(
                                RichText::new(format!("⬆ v{latest_version}"))
                                    .color(Color32::from_rgb(255, 215, 90)),
                            )
                            .on_hover_text("New SkyPath release available — click for details")
                            .clicked()
                        {
                            self.left_drawer.open(LeftTab::About);
                        }
                    }
                });
            });
        });

        if recompute {
            self.recompute_all();
        }
        if save_cfg {
            self.config.save();
        }
        top_resp.response.rect.bottom()
    }

    fn render_calendar_popup(&mut self, ctx: &egui::Context) {
        if !self.calendar_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.calendar_open = false;
            return;
        }

        let today = Local::now().date_naive();
        let mut picked_date: Option<NaiveDate> = None;
        let mut jump_to_tonight = false;

        let month_name = match self.calendar_view_month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            _ => "December",
        };

        let visuals = ctx.style().visuals.clone();
        let area_resp = egui::Area::new(egui::Id::new("calendar_date_picker_popup"))
            .order(Order::Foreground)
            .fixed_pos(self.calendar_anchor)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(visuals.window_fill)
                    .stroke(Stroke::new(1.2_f32, visuals.window_stroke.color))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        // Month / Year header
                        ui.horizontal(|ui| {
                            if ui.small_button("«").on_hover_text("Previous year").clicked() {
                                self.calendar_view_year -= 1;
                            }
                            if ui.small_button("◀").on_hover_text("Previous month").clicked() {
                                if self.calendar_view_month == 1 {
                                    self.calendar_view_month = 12;
                                    self.calendar_view_year -= 1;
                                } else {
                                    self.calendar_view_month -= 1;
                                }
                            }
                            ui.with_layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                                ui.strong(format!("{} {}", month_name, self.calendar_view_year));
                            });
                            if ui.small_button("▶").on_hover_text("Next month").clicked() {
                                if self.calendar_view_month == 12 {
                                    self.calendar_view_month = 1;
                                    self.calendar_view_year += 1;
                                } else {
                                    self.calendar_view_month += 1;
                                }
                            }
                            if ui.small_button("»").on_hover_text("Next year").clicked() {
                                self.calendar_view_year += 1;
                            }
                        });

                        ui.add_space(4.0);

                        // Weekday headers + day grid
                        let first_day = NaiveDate::from_ymd_opt(
                            self.calendar_view_year,
                            self.calendar_view_month,
                            1,
                        )
                        .unwrap_or(today);
                        let start_col = first_day.weekday().num_days_from_sunday() as usize;

                        let next_month_first = if self.calendar_view_month == 12 {
                            NaiveDate::from_ymd_opt(self.calendar_view_year + 1, 1, 1)
                        } else {
                            NaiveDate::from_ymd_opt(
                                self.calendar_view_year,
                                self.calendar_view_month + 1,
                                1,
                            )
                        }
                        .unwrap_or(first_day);
                        let days_in_month = (next_month_first - first_day).num_days() as u32;

                        egui::Grid::new("calendar_days_grid")
                            .num_columns(7)
                            .spacing([4.0, 4.0])
                            .show(ui, |ui| {
                                for wd in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
                                    ui.strong(wd);
                                }
                                ui.end_row();

                                let mut day = 1u32;
                                for row in 0..6 {
                                    if day > days_in_month {
                                        break;
                                    }
                                    for col in 0..7 {
                                        if (row == 0 && col < start_col) || day > days_in_month {
                                            ui.label("");
                                        } else {
                                            let cell_date = NaiveDate::from_ymd_opt(
                                                self.calendar_view_year,
                                                self.calendar_view_month,
                                                day,
                                            )
                                            .unwrap();
                                            let is_selected = cell_date == self.night_date;
                                            let is_today = cell_date == today;

                                            let label_text = if is_today {
                                                RichText::new(format!("{:>2}", day)).underline()
                                            } else {
                                                RichText::new(format!("{:>2}", day))
                                            };

                                            let btn = ui.selectable_label(is_selected, label_text);
                                            if btn.clicked() {
                                                picked_date = Some(cell_date);
                                            }
                                            day += 1;
                                        }
                                    }
                                    ui.end_row();
                                }
                            });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .button(format!("Tonight ({})", today.format("%Y-%m-%d")))
                                .clicked()
                            {
                                jump_to_tonight = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Close").clicked() {
                                    self.calendar_open = false;
                                }
                            });
                        });
                    });
            });

        // Click outside calendar closes it (skip the exact frame the button opened it)
        if self.calendar_just_opened {
            self.calendar_just_opened = false;
        } else if area_resp.response.clicked_elsewhere() {
            self.calendar_open = false;
        }

        if jump_to_tonight {
            self.night_date = today;
            self.calendar_view_year = today.year();
            self.calendar_view_month = today.month();
            self.calendar_open = false;
            self.recompute_all();
            self.jump_scrubber_to_smart_default();
        } else if let Some(d) = picked_date {
            self.night_date = d;
            self.calendar_open = false;
            self.recompute_all();
        }
    }

    fn render_side_panel(&mut self, ctx: &egui::Context, palette: &ChartPalette) {

        let tz_secs = self.tz_secs();
        let tz_abbrev = self.config.tz_abbrev(self.night_date);
        let scrubber_jd = self.scrubber_jd();
        let ideal_w = ideal_table_panel_width(&self.config.options);

        // Key the panel's default width to the active column/scale signature so it opens
        // cleanly without a horizontal scrollbar on first launch or column changes.
        let panel_id = format!(
            "objects_panel_{}_{}_{}_{}_{}_{}",
            self.config.options.show_col_moon_angle as u8,
            self.config.options.show_col_transit as u8,
            self.config.options.show_col_at_time as u8,
            self.config.options.show_col_dark_hours as u8,
            self.config.options.use_24h_time as u8,
            (self.config.options.text_scale * 100.0).round() as i32
        );

        egui::SidePanel::right(panel_id)
            .resizable(true)
            .default_width(ideal_w)
            .min_width(300.0)
            .max_width(940.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.heading("Objects");
                ui.add_space(2.0);

                // Search & Add bar
                let mut submit_now = false;
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Enter DSO (M31, NGC 7000, Orion, Sh2-101)...")
                            .desired_width((ui.available_width() - 115.0).max(110.0)),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit_now = true;
                    }
                    if ui.button("Add").clicked() {
                        submit_now = true;
                    }
                    if ui
                        .add_enabled(!self.config.targets.is_empty(), egui::Button::new("Clear"))
                        .on_hover_text("Remove all deep sky objects")
                        .clicked()
                    {
                        self.confirm_clear_open = true;
                    }
                });

                if submit_now {
                    let q = self.search_query.clone();
                    self.search_query.clear();
                    self.submit_query(&q, ctx);
                }

                // Live offline autocomplete dropdown
                if !self.search_query.trim().is_empty() && !self.search_query.contains(',') {
                    let suggestions = self.catalog.search(&self.search_query, 8);
                    if !suggestions.is_empty() {
                        let mut picked: Option<ResolvedObject> = None;
                        egui::Frame::group(ui.style())
                            .inner_margin(egui::Margin::same(4))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                for entry in suggestions {
                                    let label = if let Some(m) = entry.mag {
                                        format!(
                                            "{}  [{} • {} • mag {:.1}]",
                                            entry.primary_label(),
                                            entry.obj_type,
                                            entry.constellation,
                                            m
                                        )
                                    } else {
                                        format!(
                                            "{}  [{} • {}]",
                                            entry.primary_label(),
                                            entry.obj_type,
                                            entry.constellation
                                        )
                                    };
                                    if ui.selectable_label(false, label).clicked() {
                                        picked = Some(ResolvedObject::from(entry));
                                    }
                                }
                            });
                        if let Some(obj) = picked {
                            self.search_query.clear();
                            self.add_resolved_object(obj);
                        }
                    } else if self.config.options.online_lookup_enabled {
                        ui.label(
                            RichText::new(
                                "Not in offline catalog — press Enter or Add to query SIMBAD online.",
                            )
                            .small()
                            .color(palette.subtle_text),
                        );
                    }
                }

                // Status message / spinner
                if self.pending_lookups > 0 {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        if let Some((ref msg, _)) = self.status_message {
                            ui.label(RichText::new(msg).small());
                        }
                    });
                } else if let Some((ref msg, is_err)) = self.status_message {
                    let col = if is_err {
                        Color32::from_rgb(245, 110, 95)
                    } else {
                        palette.subtle_text
                    };
                    ui.label(RichText::new(msg).small().color(col));
                }

                ui.separator();

                // Night twilight summary strip (includes EST/EDT/CST/CDT/MST/MDT/PST/PDT label)
                let use_24h = self.config.options.use_24h_time;
                let fmt_opt = |o: Option<chrono::DateTime<Utc>>| {
                    o.map(|t| format_time(t, tz_secs, use_24h))
                        .unwrap_or_else(|| "—".to_string())
                };

                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Sunset: {}   Dark: {}–{}   Sunrise: {} ({})",
                                    fmt_opt(self.night.sunset),
                                    fmt_opt(self.night.astro_dusk),
                                    fmt_opt(self.night.astro_dawn),
                                    fmt_opt(self.night.sunrise),
                                    tz_abbrev,
                                ))
                                .small(),
                            )
                            .on_hover_text(format!(
                                "Civil twilight: {} – {} {}\nNautical twilight: {} – {} {}\nAstronomical darkness: {} – {} {}",
                                fmt_opt(self.night.civil_dusk),
                                fmt_opt(self.night.civil_dawn),
                                tz_abbrev,
                                fmt_opt(self.night.nautical_dusk),
                                fmt_opt(self.night.nautical_dawn),
                                tz_abbrev,
                                fmt_opt(self.night.astro_dusk),
                                fmt_opt(self.night.astro_dawn),
                                tz_abbrev,
                            ));
                        });
                    });

                ui.add_space(4.0);

                // Object Ephemeris Table (Moon pinned at top, followed by all DSOs)
                let tbl_action = render_object_table(
                    ui,
                    &mut self.config.targets,
                    &self.ephemerides,
                    &self.moon_ephem,
                    &mut self.config.options,
                    palette,
                    &self.night,
                    self.config.lat_deg,
                    self.config.lon_deg,
                    tz_secs,
                    scrubber_jd,
                    self.selected_target,
                );

                if let Some(rm) = tbl_action.remove_index {
                    self.config.targets.remove(rm);
                    self.ephemerides.remove(rm);
                    if self.selected_target == Some(rm) {
                        self.selected_target = None;
                    } else if let Some(sel) = self.selected_target {
                        if sel > rm {
                            self.selected_target = Some(sel - 1);
                        }
                    }
                    self.config.save();
                } else if tbl_action.changed {
                    self.config.save();
                }

                if let Some(sel) = tbl_action.select_index {
                    self.selected_target = if self.selected_target == Some(sel) {
                        None
                    } else {
                        Some(sel)
                    };
                }
            });
    }

    fn render_scrubber_bar(&mut self, ui: &mut egui::Ui, palette: &ChartPalette) {
        let tz_secs = self.tz_secs();
        let tz_abbrev = self.config.tz_abbrev(self.night_date);
        let use_24h = self.config.options.use_24h_time;
        let cur_jd = self.scrubber_jd();
        let cur_utc = utc_from_jd(cur_jd);
        let cur_time_str = format!("{} {}", format_time(cur_utc, tz_secs, use_24h), tz_abbrev);
        let sun_alt = sun_horizontal(cur_jd, self.config.lat_deg, self.config.lon_deg).alt_deg;
        let phase_lbl = sky_phase_label(sun_alt, cur_jd <= self.night.solar_midnight_jd);

        ui.horizontal(|ui| {
            let play_lbl = if self.playing { "⏸ Pause" } else { "▶ Play" };
            if ui.button(play_lbl).clicked() {
                self.playing = !self.playing;
                self.last_frame_instant = std::time::Instant::now();
            }

            if ui
                .button("Midnight")
                .on_hover_text("Jump to clock midnight (00:00)")
                .clicked()
            {
                let span =
                    (self.night.scrubber_end_jd - self.night.scrubber_start_jd).max(1e-6);
                self.scrubber_frac =
                    ((self.clock_midnight_jd() - self.night.scrubber_start_jd) / span)
                        .clamp(0.0, 1.0);
                self.playing = false;
            }

            let start_lbl =
                format_time(utc_from_jd(self.night.scrubber_start_jd), tz_secs, use_24h);
            let end_lbl = format_time(utc_from_jd(self.night.scrubber_end_jd), tz_secs, use_24h);

            ui.label(RichText::new(start_lbl).small().color(palette.subtle_text));

            // Full sky-brightness gradient bar (Daytime -> Twilight -> Darkness -> Twilight -> Dawn)
            let slider_w = (ui.available_width() - 285.0).max(90.0);
            ui.vertical(|ui| {
                let (bar_rect, _) =
                    ui.allocate_exact_size(egui::vec2(slider_w, 8.0), egui::Sense::hover());
                let p = ui.painter();
                let segs = 64usize;
                let span =
                    (self.night.scrubber_end_jd - self.night.scrubber_start_jd).max(1e-6);
                let seg_w = bar_rect.width() / segs as f32;

                for i in 0..segs {
                    let f = (i as f64 + 0.5) / segs as f64;
                    let jd = self.night.scrubber_start_jd + f * span;
                    let alt = sun_horizontal(jd, self.config.lat_deg, self.config.lon_deg).alt_deg;
                    let col = sky_brightness_color(alt, self.config.options.red_night_vision);
                    let r = egui::Rect::from_min_max(
                        egui::pos2(bar_rect.left() + i as f32 * seg_w, bar_rect.top()),
                        egui::pos2(
                            bar_rect.left() + (i + 1) as f32 * seg_w + 0.5,
                            bar_rect.bottom(),
                        ),
                    );
                    p.rect_filled(r, 0.0, col);
                }

                let mark_col = Color32::from_rgba_unmultiplied(255, 255, 255, 130);
                for opt_t in [
                    self.night.sunset,
                    self.night.astro_dusk,
                    self.night.astro_dawn,
                    self.night.sunrise,
                ] {
                    if let Some(t) = opt_t {
                        let f = ((julian_date(t) - self.night.scrubber_start_jd) / span) as f32;
                        if (0.0..=1.0).contains(&f) {
                            let x = bar_rect.left() + f * bar_rect.width();
                            p.line_segment(
                                [egui::pos2(x, bar_rect.top()), egui::pos2(x, bar_rect.bottom())],
                                Stroke::new(1.0_f32, mark_col),
                            );
                        }
                    }
                }

                p.rect_stroke(
                    bar_rect,
                    2.0,
                    Stroke::new(0.8_f32, palette.grid_ring),
                    egui::StrokeKind::Outside,
                );

                ui.spacing_mut().slider_width = slider_w;
                if ui
                    .add(egui::Slider::new(&mut self.scrubber_frac, 0.0..=1.0).show_value(false))
                    .dragged()
                {
                    self.playing = false;
                }
            });

            ui.label(RichText::new(end_lbl).small().color(palette.subtle_text));
            ui.separator();
            ui.strong(&cur_time_str);
            ui.label(RichText::new(phase_lbl).small().color(palette.subtle_text));
        });
    }
}

impl eframe::App for SkyPathApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_lookup_results();
        self.poll_update_results();

        // Handle drag-and-drop of `.hrz` horizon files directly onto the window
        let dropped_paths: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped_paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext == "hrz" || ext == "txt" {
                if self.left_drawer.active_tab == Some(LeftTab::Locations) {
                    if self.locations_state.import_hrz_path(&path, &mut self.config) {
                        self.recompute_all();
                    }
                } else if let Ok(text) = std::fs::read_to_string(&path) {
                    match crate::astro::parse_hrz(&text) {
                        Ok(profile) => {
                            let summary = profile.summary();
                            self.config.active_horizon = profile.clone();
                            if let Some(ref sel) = self.config.selected_location {
                                if let Some(loc) = self
                                    .config
                                    .saved_locations
                                    .iter_mut()
                                    .find(|l| &l.name == sel)
                                {
                                    loc.horizon = profile;
                                }
                            }
                            self.config.save();
                            self.recompute_all();
                            self.status_message =
                                Some((format!("Loaded horizon: {summary}"), false));
                        }
                        Err(e) => {
                            self.status_message = Some((e, true));
                        }
                    }
                }
            }
        }

        // Update theme if red night-vision toggled
        if self.last_red_mode != Some(self.config.options.red_night_vision) {
            apply_egui_theme(ctx, self.config.options.red_night_vision);
            self.last_red_mode = Some(self.config.options.red_night_vision);
        }

        // Update text scale if changed
        let scale = self.config.options.text_scale;
        if self
            .last_text_scale
            .map(|prev| (prev - scale).abs() > 1e-4)
            .unwrap_or(true)
        {
            apply_text_scale(ctx, scale);
            self.last_text_scale = Some(scale);
        }

        // Advance time scrubber if playing
        if self.playing {
            let now = std::time::Instant::now();
            let dt = (now - self.last_frame_instant).as_secs_f64();
            self.last_frame_instant = now;
            self.scrubber_frac = (self.scrubber_frac + dt / 18.0) % 1.0;
            ctx.request_repaint();
        }

        let cur_jd = self.scrubber_jd();
        let dynamic_sun_alt = if self.config.options.dynamic_sky_brightness {
            Some(sun_horizontal(cur_jd, self.config.lat_deg, self.config.lon_deg).alt_deg)
        } else {
            None
        };
        let palette = ChartPalette::for_mode(self.config.options.red_night_vision, dynamic_sun_alt);

        // Top controls bar
        let top_bar_bottom = self.render_top_bar(ctx);

        // Slim left-edge vertical tab rail (Locations | Options | About)
        let rail_right = render_left_tab_rail(
            ctx,
            &mut self.left_drawer,
            &mut self.locations_state,
            &self.config,
            &self.update_status,
        );

        // Right objects panel (auto-sized to avoid horizontal scrollbar)
        self.render_side_panel(ctx, &palette);

        // Central pane: scrubber bar at the top of the plot pane + sky chart filling the rest
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.canvas_bg))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        self.render_scrubber_bar(ui, &palette);
                    });

                let chart_h = ui.available_height().max(160.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), chart_h), |ui| {
                    let chart_out = render_sky_chart(
                        ui,
                        &self.config.options,
                        &palette,
                        &self.night,
                        &self.config.active_horizon,
                        self.config.lat_deg,
                        self.config.lon_deg,
                        self.tz_secs(),
                        cur_jd,
                        &self.config.targets,
                        &self.ephemerides,
                        &self.moon_ephem,
                        self.selected_target,
                    );
                    if let Some(idx) = chart_out.clicked_target {
                        self.selected_target = Some(idx);
                    }
                });
            });

        // Calendar date picker popup (when user clicks the date in top bar)
        self.render_calendar_popup(ctx);

        // Confirmation dialog for clearing all deep sky objects
        if self.confirm_clear_open {
            let mut open = self.confirm_clear_open;
            let count = self.config.targets.len();
            egui::Window::new("Clear All Objects?")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Remove all {} deep sky object{} from the list?",
                        count,
                        if count == 1 { "" } else { "s" }
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            self.confirm_clear_open = false;
                        }
                        if ui
                            .button(
                                RichText::new("Clear All")
                                    .color(Color32::from_rgb(245, 110, 95)),
                            )
                            .clicked()
                        {
                            self.config.targets.clear();
                            self.ephemerides.clear();
                            self.selected_target = None;
                            self.confirm_clear_open = false;
                            self.config.save();
                        }
                    });
                });
            if !open {
                self.confirm_clear_open = false;
            }
        }

        // Left slide-out drawer overlay (Locations / Options / About)
        let drawer_action = render_left_drawer_overlay(
            ctx,
            &mut self.left_drawer,
            &mut self.locations_state,
            &mut self.config,
            &self.online_cache,
            &self.update_status,
            self.icon_texture.as_ref(),
            rail_right,
            top_bar_bottom,
        );
        if drawer_action.clear_online_cache {
            self.online_cache.entries.clear();
            self.online_cache.save();
        }
        if drawer_action.recompute_needed {
            self.recompute_all();
            if drawer_action.locations_changed_site {
                self.jump_scrubber_to_smart_default();
            }
        }
        if drawer_action.config_changed {
            self.config.save();
        }
        if drawer_action.trigger_update_check {
            self.start_update_check(ctx);
        }
    }
}
