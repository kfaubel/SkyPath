use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, RichText};

use crate::astro::{parse_hrz, HorizonProfile};
use crate::config::{AppConfig, SavedLocation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HorizonEditMode {
    Flat,
    Uniform,
    Custom36,
}

struct FilePickResult {
    result: Result<Option<(String, HorizonProfile)>, String>,
}

pub struct LocationsDialogState {
    pub editing_index: Option<usize>,
    pub name_input: String,
    pub lat_input: String,
    pub lon_input: String,
    pub tz_offset_hours: f32,
    pub notes_input: String,

    // Horizon editor state
    horizon_mode: HorizonEditMode,
    uniform_alt_deg: f64,
    grid_36: [f64; 36],
    fill_all_deg: f64,
    /// Preserves non-10° imported `.hrz` profiles unless user edits a grid cell.
    imported_exact: Option<HorizonProfile>,
    horizon_status: Option<String>,

    // Background native Windows file dialog channel
    file_pick_tx: Sender<FilePickResult>,
    file_pick_rx: Receiver<FilePickResult>,
    picking_file: bool,

    pub error_msg: Option<String>,
}

impl Default for LocationsDialogState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            editing_index: None,
            name_input: String::new(),
            lat_input: String::new(),
            lon_input: String::new(),
            tz_offset_hours: 0.0,
            notes_input: String::new(),
            horizon_mode: HorizonEditMode::Flat,
            uniform_alt_deg: 10.0,
            grid_36: [0.0; 36],
            fill_all_deg: 10.0,
            imported_exact: None,
            horizon_status: None,
            file_pick_tx: tx,
            file_pick_rx: rx,
            picking_file: false,
            error_msg: None,
        }
    }
}

impl LocationsDialogState {
    pub fn prepare_for_open(&mut self, config: &AppConfig) {
        if self.editing_index.is_none() && self.name_input.is_empty() {
            self.lat_input = format!("{:.4}", config.lat_deg);
            self.lon_input = format!("{:.4}", config.lon_deg);
            self.tz_offset_hours = config.site_tz_offset_hours;
            self.load_horizon_into_editor(&config.active_horizon);
        }
        self.error_msg = None;
    }

    fn load_horizon_into_editor(&mut self, profile: &HorizonProfile) {
        self.horizon_status = None;
        match profile {
            HorizonProfile::Flat => {
                self.horizon_mode = HorizonEditMode::Flat;
                self.uniform_alt_deg = 10.0;
                self.grid_36 = [0.0; 36];
                self.imported_exact = None;
            }
            HorizonProfile::Uniform(alt) => {
                self.horizon_mode = HorizonEditMode::Uniform;
                self.uniform_alt_deg = *alt;
                self.grid_36 = profile.to_36_grid();
                self.imported_exact = None;
            }
            HorizonProfile::Custom(_) => {
                self.horizon_mode = HorizonEditMode::Custom36;
                self.grid_36 = profile.to_36_grid();
                self.imported_exact = Some(profile.clone());
            }
        }
    }

    fn build_horizon_profile(&self) -> HorizonProfile {
        match self.horizon_mode {
            HorizonEditMode::Flat => HorizonProfile::Flat,
            HorizonEditMode::Uniform => {
                let v = self.uniform_alt_deg.clamp(0.0, 89.0);
                if v <= 0.05 {
                    HorizonProfile::Flat
                } else {
                    HorizonProfile::Uniform(v)
                }
            }
            HorizonEditMode::Custom36 => {
                if let Some(ref exact) = self.imported_exact {
                    exact.clone()
                } else {
                    HorizonProfile::from_36_grid(&self.grid_36)
                }
            }
        }
    }

    pub fn import_hrz_path(&mut self, path: &PathBuf, config: &mut AppConfig) -> bool {
        match fs::read_to_string(path) {
            Ok(text) => match parse_hrz(&text) {
                Ok(profile) => {
                    let fname = path
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| "horizon.hrz".to_string());
                    self.apply_imported_horizon(fname, profile, config)
                }
                Err(e) => {
                    self.error_msg = Some(e);
                    false
                }
            },
            Err(e) => {
                self.error_msg = Some(format!("Could not read file: {e}"));
                false
            }
        }
    }

    /// Populate editor with an imported `.hrz` profile AND immediately persist it to the
    /// edited location (or active location if not creating a brand-new named site).
    /// Returns `true` if `config` was updated and saved.
    fn apply_imported_horizon(
        &mut self,
        fname: String,
        profile: HorizonProfile,
        config: &mut AppConfig,
    ) -> bool {
        self.horizon_mode = HorizonEditMode::Custom36;
        self.grid_36 = profile.to_36_grid();
        let summary = profile.summary();
        self.imported_exact = Some(profile.clone());
        self.error_msg = None;

        // 1. If editing an existing saved location, save directly into it
        if let Some(ed_idx) = self.editing_index {
            if let Some(loc) = config.saved_locations.get_mut(ed_idx) {
                let loc_name = loc.name.clone();
                loc.horizon = profile.clone();
                if config.selected_location.as_deref() == Some(loc_name.as_str()) {
                    config.active_horizon = profile;
                }
                config.save();
                self.horizon_status = Some(format!(
                    "Imported & saved {} to '{}' — {}",
                    fname, loc_name, summary
                ));
                return true;
            }
        }

        // 2. If user typed the name of an existing saved location, update & save it
        let typed_name = self.name_input.trim().to_string();
        if !typed_name.is_empty() {
            if let Some(loc) = config
                .saved_locations
                .iter_mut()
                .find(|l| l.name.eq_ignore_ascii_case(&typed_name))
            {
                let loc_name = loc.name.clone();
                loc.horizon = profile.clone();
                if config.selected_location.as_deref() == Some(loc_name.as_str()) {
                    config.active_horizon = profile;
                }
                config.save();
                self.horizon_status = Some(format!(
                    "Imported & saved {} to '{}' — {}",
                    fname, loc_name, summary
                ));
                return true;
            }
            // Brand-new unsaved observatory name in the form: keep in editor ready to create
            self.horizon_status = Some(format!(
                "Imported {} — {} (click Save to add new site)",
                fname, summary
            ));
            return false;
        }

        // 3. Otherwise, apply & auto-save directly to the currently active location
        config.active_horizon = profile.clone();
        let mut saved_label = "active site".to_string();
        if let Some(ref sel) = config.selected_location {
            if let Some(loc) = config.saved_locations.iter_mut().find(|l| &l.name == sel) {
                loc.horizon = profile;
                saved_label = sel.clone();
            }
        }
        config.save();
        self.horizon_status = Some(format!(
            "Imported & saved {} to '{}' — {}",
            fname, saved_label, summary
        ));
        true
    }

    fn load_for_edit(&mut self, idx: usize, loc: &SavedLocation) {
        self.editing_index = Some(idx);
        self.name_input = loc.name.clone();
        self.lat_input = format!("{:.4}", loc.lat_deg);
        self.lon_input = format!("{:.4}", loc.lon_deg);
        self.tz_offset_hours = loc.tz_offset_hours;
        self.notes_input = loc.notes.clone();
        self.load_horizon_into_editor(&loc.horizon);
        self.error_msg = None;
    }

    fn reset_form(&mut self, config: &AppConfig) {
        self.editing_index = None;
        self.name_input.clear();
        self.lat_input = format!("{:.4}", config.lat_deg);
        self.lon_input = format!("{:.4}", config.lon_deg);
        self.tz_offset_hours = config.site_tz_offset_hours;
        self.notes_input.clear();
        self.horizon_mode = HorizonEditMode::Flat;
        self.uniform_alt_deg = 10.0;
        self.grid_36 = [0.0; 36];
        self.imported_exact = None;
        self.horizon_status = None;
        self.error_msg = None;
    }

    /// Returns true if the form has new or modified data ready to save.
    fn has_changes_to_save(&self, config: &AppConfig) -> bool {
        let name = self.name_input.trim();
        if name.is_empty() {
            return false;
        }
        let Ok(lat_v) = self.lat_input.trim().parse::<f64>() else {
            return false;
        };
        let Ok(lon_v) = self.lon_input.trim().parse::<f64>() else {
            return false;
        };
        if !(-90.0..=90.0).contains(&lat_v) || !(-180.0..=180.0).contains(&lon_v) {
            return false;
        }

        if let Some(ed_idx) = self.editing_index {
            if let Some(existing) = config.saved_locations.get(ed_idx) {
                let cur_horizon = self.build_horizon_profile();
                let changed = existing.name != name
                    || (existing.lat_deg - lat_v).abs() > 1e-6
                    || (existing.lon_deg - lon_v).abs() > 1e-6
                    || (existing.tz_offset_hours - self.tz_offset_hours).abs() > 1e-3
                    || existing.notes != self.notes_input.trim()
                    || existing.horizon != cur_horizon;
                return changed;
            }
        }

        // Adding a new observatory with valid name & coordinates
        true
    }

    pub fn poll_file_picker(&mut self, config: &mut AppConfig) -> bool {
        let mut saved = false;
        while let Ok(msg) = self.file_pick_rx.try_recv() {
            self.picking_file = false;
            match msg.result {
                Ok(Some((fname, profile))) => {
                    if self.apply_imported_horizon(fname, profile, config) {
                        saved = true;
                    }
                }
                Ok(None) => {} // User cancelled dialog
                Err(e) => {
                    self.error_msg = Some(e);
                }
            }
        }
        saved
    }

    fn launch_hrz_file_picker(&mut self, ctx: &egui::Context) {
        if self.picking_file {
            return;
        }
        self.picking_file = true;
        let tx = self.file_pick_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let res = pick_and_parse_hrz_windows();
            let _ = tx.send(FilePickResult { result: res });
            ctx_clone.request_repaint();
        });
    }
}

/// Opens a native Windows File Open dialog (without flashing a console window) and parses the selected `.hrz` file.
fn pick_and_parse_hrz_windows() -> Result<Option<(String, HorizonProfile)>, String> {
    let ps_script = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$dlg = New-Object System.Windows.Forms.OpenFileDialog; ",
        "$dlg.Title = 'Import Horizon File (.hrz)'; ",
        "$dlg.Filter = 'Horizon files (*.hrz;*.txt)|*.hrz;*.txt|All files (*.*)|*.*'; ",
        "if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
        "Write-Output $dlg.FileName }"
    );

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Sta",
        "-WindowStyle",
        "Hidden",
        "-Command",
        ps_script,
    ]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to open file dialog: {e}"))?;
    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path_str.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(&path_str);
    let text =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read '{}': {e}", path_str))?;
    let profile = parse_hrz(&text)?;
    let fname = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or(path_str);
    Ok(Some((fname, profile)))
}

pub struct LocationsAction {
    pub config_changed: bool,
    pub recompute_needed: bool,
}

/// Renders the Observing Locations & Custom Horizon manager inside the left slide-out drawer.
pub fn render_locations_contents(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut LocationsDialogState,
    config: &mut AppConfig,
) -> LocationsAction {
    let mut action = LocationsAction {
        config_changed: false,
        recompute_needed: false,
    };

    let mut select_idx: Option<usize> = None;
    let mut edit_idx: Option<usize> = None;
    let mut delete_idx: Option<usize> = None;

    if config.saved_locations.is_empty() {
        ui.label("No saved locations yet. Add one below.");
    }
    for (i, loc) in config.saved_locations.iter().enumerate() {
        let is_active = config.selected_location.as_deref() == Some(loc.name.as_str());
        egui::Frame::group(ui.style())
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let title = if is_active {
                            format!("★ {}", loc.name)
                        } else {
                            loc.name.clone()
                        };
                        ui.strong(title);
                        let info_str = format!(
                            "Lat {:.4}°  •  Lon {:.4}°  •  UTC{:+.1}h  •  Horizon: {}",
                            loc.lat_deg,
                            loc.lon_deg,
                            loc.tz_offset_hours,
                            loc.horizon.summary()
                        );
                        ui.label(RichText::new(info_str).small());
                        if !loc.notes.is_empty() {
                            ui.label(RichText::new(&loc.notes).small());
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("Delete")
                            .on_hover_text("Remove this location")
                            .clicked()
                        {
                            delete_idx = Some(i);
                        }
                        if ui.button("Edit").clicked() {
                            edit_idx = Some(i);
                        }
                        let use_lbl = if is_active { "Active" } else { "Select" };
                        if ui
                            .add_enabled(!is_active, egui::Button::new(use_lbl))
                            .clicked()
                        {
                            select_idx = Some(i);
                        }
                    });
                });
            });
    }

    if let Some(i) = select_idx {
        let loc = config.saved_locations[i].clone();
        config.apply_location(&loc);
        action.config_changed = true;
        action.recompute_needed = true;
    }
    if let Some(i) = edit_idx {
        let loc = config.saved_locations[i].clone();
        state.load_for_edit(i, &loc);
    }
    if let Some(i) = delete_idx {
        let removed = config.saved_locations.remove(i);
        if config.selected_location.as_deref() == Some(removed.name.as_str()) {
            config.selected_location = None;
        }
        if state.editing_index == Some(i) {
            state.reset_form(config);
        } else if let Some(ed) = state.editing_index {
            if ed > i {
                state.editing_index = Some(ed - 1);
            }
        }
        action.config_changed = true;
    }

    ui.add_space(8.0);
    ui.separator();

    // --- Add / Edit Observatory Form ---
    let form_title = match state.editing_index {
        Some(_) => "Edit Observatory",
        None => "Add New Observatory",
    };
    ui.heading(form_title);

    egui::Grid::new("location_form_grid")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("Name:");
            ui.add(
                egui::TextEdit::singleline(&mut state.name_input)
                    .hint_text("e.g. Red Cedars Observatory, Chile Remote")
                    .desired_width(340.0),
            );
            ui.end_row();

            ui.label("Coordinates:");
            ui.horizontal(|ui| {
                ui.label("Lat:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.lat_input)
                        .desired_width(82.0)
                        .hint_text("-90..90"),
                );
                ui.label("Lon:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.lon_input)
                        .desired_width(86.0)
                        .hint_text("-180..180"),
                );
                if ui
                    .small_button("Use Current")
                    .on_hover_text("Fill from active site coordinates")
                    .clicked()
                {
                    state.lat_input = format!("{:.4}", config.lat_deg);
                    state.lon_input = format!("{:.4}", config.lon_deg);
                }
            });
            ui.end_row();

            ui.label("Site Timezone:");
            ui.horizontal(|ui| {
                ui.add(
                    egui::Slider::new(&mut state.tz_offset_hours, -12.0..=14.0)
                        .step_by(0.5)
                        .prefix("UTC ")
                        .suffix("h"),
                );
                if ui
                    .small_button("Est. from Lon")
                    .on_hover_text("Estimate timezone offset as round(Lon / 15)")
                    .clicked()
                {
                    if let Ok(lon) = state.lon_input.trim().parse::<f64>() {
                        state.tz_offset_hours =
                            ((lon / 15.0).round() as f32).clamp(-12.0, 14.0);
                    }
                }
            });
            ui.end_row();

            ui.label("Notes:");
            ui.add(
                egui::TextEdit::singleline(&mut state.notes_input)
                    .hint_text("Optional (e.g. Bortle 2 • Pier 4)")
                    .desired_width(340.0),
            );
            ui.end_row();
        });

    ui.add_space(8.0);

    // --- Custom Horizon Editor for this Location ---
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Local Horizon:");
                if ui
                    .selectable_label(state.horizon_mode == HorizonEditMode::Flat, "Flat (0°)")
                    .clicked()
                {
                    state.horizon_mode = HorizonEditMode::Flat;
                    state.imported_exact = None;
                }
                if ui
                    .selectable_label(
                        state.horizon_mode == HorizonEditMode::Uniform,
                        "Uniform (all directions)",
                    )
                    .clicked()
                {
                    state.horizon_mode = HorizonEditMode::Uniform;
                    state.imported_exact = None;
                }
                if ui
                    .selectable_label(
                        state.horizon_mode == HorizonEditMode::Custom36,
                        "Custom (36 pts / .hrz)",
                    )
                    .clicked()
                {
                    state.horizon_mode = HorizonEditMode::Custom36;
                }
            });

            ui.add_space(4.0);

            match state.horizon_mode {
                HorizonEditMode::Flat => {
                    ui.label(RichText::new("Unobstructed 0° horizon in all directions.").small());
                }
                HorizonEditMode::Uniform => {
                    ui.horizontal(|ui| {
                        ui.label("Horizon altitude (all 360°):");
                        ui.add(
                            egui::Slider::new(&mut state.uniform_alt_deg, 0.0..=85.0)
                                .step_by(1.0)
                                .suffix("°"),
                        );
                    });
                    ui.label(
                        RichText::new(
                            "Ideal for remote observatories with a uniform wall/roof clearance (e.g. 10° or 20°).",
                        )
                        .small(),
                    );
                }
                HorizonEditMode::Custom36 => {
                    ui.horizontal_wrapped(|ui| {
                        let import_lbl = if state.picking_file {
                            "Opening…"
                        } else {
                            "📂 Import .hrz File…"
                        };
                        if ui
                            .add_enabled(!state.picking_file, egui::Button::new(import_lbl))
                            .on_hover_text(
                                "Import a N.I.N.A. / Stellarium .hrz horizon file (auto-saves immediately)",
                            )
                            .clicked()
                        {
                            state.launch_hrz_file_picker(ctx);
                        }

                        ui.separator();
                        ui.label("Fill all:");
                        ui.add(
                            egui::DragValue::new(&mut state.fill_all_deg)
                                .range(0.0..=90.0)
                                .speed(0.5)
                                .suffix("°"),
                        );
                        if ui.small_button("Apply").clicked() {
                            state.grid_36.fill(state.fill_all_deg.clamp(0.0, 90.0));
                            state.imported_exact = None;
                            state.horizon_status = Some(format!(
                                "Filled all 36 positions with {:.0}°",
                                state.fill_all_deg
                            ));
                        }
                    });

                    if let Some(ref st) = state.horizon_status {
                        ui.label(RichText::new(st).small());
                    }

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Altitude (°) at each 10° azimuth from 0° to 350°:").small(),
                    );

                    // 6x6 compact grid covering all 36 azimuth positions (0°, 10°, ..., 350°)
                    egui::Grid::new("horizon_36_grid")
                        .num_columns(6)
                        .spacing([6.0, 4.0])
                        .show(ui, |ui| {
                            for row in 0..6 {
                                for col in 0..6 {
                                    let idx = row * 6 + col;
                                    let az = idx * 10;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        ui.monospace(format!("{:>3}°", az));
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut state.grid_36[idx])
                                                    .range(0.0..=90.0)
                                                    .speed(0.5)
                                                    .max_decimals(1)
                                                    .suffix("°"),
                                            )
                                            .changed()
                                        {
                                            state.imported_exact = None;
                                        }
                                    });
                                }
                                ui.end_row();
                            }
                        });
                }
            }
        });

    if let Some(ref err) = state.error_msg {
        ui.add_space(4.0);
        ui.label(RichText::new(err).color(Color32::from_rgb(245, 110, 95)));
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let can_save = state.has_changes_to_save(config);
        if ui
            .add_enabled(can_save, egui::Button::new("Save"))
            .clicked()
        {
            let name = state.name_input.trim().to_string();
            let lat = state.lat_input.trim().parse::<f64>();
            let lon = state.lon_input.trim().parse::<f64>();

            if name.is_empty() {
                state.error_msg = Some("Please enter a name for the location.".to_string());
            } else if let (Ok(lat_v), Ok(lon_v)) = (lat, lon) {
                if !(-90.0..=90.0).contains(&lat_v) || !(-180.0..=180.0).contains(&lon_v) {
                    state.error_msg = Some(
                        "Latitude must be -90..+90 and Longitude must be -180..+180.".to_string(),
                    );
                } else {
                    let horizon = state.build_horizon_profile();
                    let loc = SavedLocation {
                        name: name.clone(),
                        lat_deg: lat_v,
                        lon_deg: lon_v,
                        tz_offset_hours: state.tz_offset_hours,
                        notes: state.notes_input.trim().to_string(),
                        horizon,
                    };

                    if let Some(ed_idx) = state.editing_index {
                        let was_selected = config.selected_location.as_deref()
                            == config.saved_locations.get(ed_idx).map(|l| l.name.as_str());
                        if ed_idx < config.saved_locations.len() {
                            config.saved_locations[ed_idx] = loc.clone();
                            if was_selected {
                                config.apply_location(&loc);
                                action.recompute_needed = true;
                            }
                        }
                    } else {
                        if let Some(existing) =
                            config.saved_locations.iter_mut().find(|l| l.name == name)
                        {
                            *existing = loc.clone();
                        } else {
                            config.saved_locations.push(loc.clone());
                        }
                        config.apply_location(&loc);
                        action.recompute_needed = true;
                    }
                    state.reset_form(config);
                    action.config_changed = true;
                }
            } else {
                state.error_msg =
                    Some("Please enter valid numeric Latitude and Longitude.".to_string());
            }
        }

        if state.editing_index.is_some() && ui.button("Cancel Edit").clicked() {
            state.reset_form(config);
        }
    });

    action
}
