use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, RichText, Stroke};

use crate::catalog::csv_io::{export_object_list_csv, parse_object_list_csv};
use crate::catalog::{EmbeddedCatalog, ResolvedObject};
use crate::config::TargetObject;
use crate::theme::ChartPalette;

enum CsvIoEvent {
    Imported {
        filename: String,
        contents: String,
    },
    Exported(String),
    Cancelled,
    Error(String),
}

pub struct ObjectsDrawerState {
    pub search_query: String,
    pub replace_on_import: bool,
    pub io_status: Option<(String, bool)>,
    dragging_index: Option<usize>,
    busy: bool,
    tx: Sender<CsvIoEvent>,
    rx: Receiver<CsvIoEvent>,
}

impl Default for ObjectsDrawerState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            search_query: String::new(),
            replace_on_import: false,
            io_status: None,
            dragging_index: None,
            busy: false,
            tx,
            rx,
        }
    }
}

pub struct ObjectsDrawerAction {
    pub submit_query: Option<String>,
    pub picked_object: Option<ResolvedObject>,
    pub remove_index: Option<usize>,
    pub swap_indices: Option<(usize, usize)>,
    pub config_changed: bool,
    pub request_clear_all: bool,
}

impl ObjectsDrawerState {
    pub fn poll_csv_io(&mut self, catalog: &EmbeddedCatalog) -> Option<(Vec<ResolvedObject>, bool)> {
        let mut imported = None;
        while let Ok(ev) = self.rx.try_recv() {
            self.busy = false;
            match ev {
                CsvIoEvent::Imported { filename, contents } => {
                    match parse_object_list_csv(&contents, catalog) {
                        Ok(objs) => {
                            let n = objs.len();
                            self.io_status = Some((
                                format!(
                                    "Imported {} object{} from {}",
                                    n,
                                    if n == 1 { "" } else { "s" },
                                    filename
                                ),
                                false,
                            ));
                            imported = Some((objs, self.replace_on_import));
                        }
                        Err(e) => {
                            self.io_status = Some((e, true));
                        }
                    }
                }
                CsvIoEvent::Exported(msg) => {
                    self.io_status = Some((msg, false));
                }
                CsvIoEvent::Cancelled => {}
                CsvIoEvent::Error(e) => {
                    self.io_status = Some((e, true));
                }
            }
        }
        imported
    }

    pub fn import_csv_path(
        &mut self,
        path: &PathBuf,
        catalog: &EmbeddedCatalog,
    ) -> Option<(Vec<ResolvedObject>, bool)> {
        match fs::read_to_string(path) {
            Ok(contents) => match parse_object_list_csv(&contents, catalog) {
                Ok(objs) => {
                    let fname = path
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or_else(|| "objects.csv".to_string());
                    let n = objs.len();
                    self.io_status = Some((
                        format!(
                            "Imported {} object{} from {}",
                            n,
                            if n == 1 { "" } else { "s" },
                            fname
                        ),
                        false,
                    ));
                    Some((objs, self.replace_on_import))
                }
                Err(e) => {
                    self.io_status = Some((e, true));
                    None
                }
            },
            Err(e) => {
                self.io_status = Some((format!("Could not read file: {e}"), true));
                None
            }
        }
    }

    fn launch_import_picker(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        self.busy = true;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let ev = pick_csv_to_import_windows();
            let _ = tx.send(ev);
            ctx_clone.request_repaint();
        });
    }

    fn launch_export_picker(&mut self, targets: &[TargetObject], ctx: &egui::Context) {
        if self.busy {
            return;
        }
        self.busy = true;
        let csv_content = export_object_list_csv(targets);
        let count = targets.len();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let ev = pick_csv_to_export_windows(&csv_content, count);
            let _ = tx.send(ev);
            ctx_clone.request_repaint();
        });
    }
}

fn run_hidden_powershell(script: &str) -> Result<String, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Sta",
        "-WindowStyle",
        "Hidden",
        "-Command",
        script,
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
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn pick_csv_to_import_windows() -> CsvIoEvent {
    let ps = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$dlg = New-Object System.Windows.Forms.OpenFileDialog; ",
        "$dlg.Title = 'Import Object List (Telescopius / CSV)'; ",
        "$dlg.Filter = 'CSV & text files (*.csv;*.txt)|*.csv;*.txt|All files (*.*)|*.*'; ",
        "if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
        "Write-Output $dlg.FileName }"
    );

    match run_hidden_powershell(ps) {
        Ok(path_str) if path_str.is_empty() => CsvIoEvent::Cancelled,
        Ok(path_str) => {
            let path = PathBuf::from(&path_str);
            match fs::read_to_string(&path) {
                Ok(contents) => {
                    let filename = path
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or(path_str);
                    CsvIoEvent::Imported { filename, contents }
                }
                Err(e) => CsvIoEvent::Error(format!("Could not read file: {e}")),
            }
        }
        Err(e) => CsvIoEvent::Error(e),
    }
}

fn pick_csv_to_export_windows(csv_content: &str, count: usize) -> CsvIoEvent {
    let ps = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$dlg = New-Object System.Windows.Forms.SaveFileDialog; ",
        "$dlg.Title = 'Export Object List (Telescopius CSV)'; ",
        "$dlg.Filter = 'CSV files (*.csv)|*.csv|All files (*.*)|*.*'; ",
        "$dlg.FileName = 'SkyPath-Objects.csv'; ",
        "if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; ",
        "Write-Output $dlg.FileName }"
    );

    match run_hidden_powershell(ps) {
        Ok(path_str) if path_str.is_empty() => CsvIoEvent::Cancelled,
        Ok(path_str) => {
            let path = PathBuf::from(&path_str);
            match fs::write(&path, csv_content) {
                Ok(()) => {
                    let filename = path
                        .file_name()
                        .map(|f| f.to_string_lossy().to_string())
                        .unwrap_or(path_str);
                    CsvIoEvent::Exported(format!(
                        "Exported {} object{} to {}",
                        count,
                        if count == 1 { "" } else { "s" },
                        filename
                    ))
                }
                Err(e) => CsvIoEvent::Error(format!("Failed to write file: {e}")),
            }
        }
        Err(e) => CsvIoEvent::Error(e),
    }
}

/// Crisp vector 6-dot drag grip handle.
fn drag_grip_handle(ui: &mut egui::Ui, color: Color32, hover_color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(12.0, 18.0), egui::Sense::drag());
    let col = if resp.hovered() || resp.dragged() {
        hover_color
    } else {
        color
    };
    let p = ui.painter();
    let cx = rect.center().x;
    let cy = rect.center().y;
    for dy in [-4.5_f32, 0.0, 4.5] {
        for dx in [-2.2_f32, 2.2] {
            p.circle_filled(egui::pos2(cx + dx, cy + dy), 1.35, col);
        }
    }
    resp
}

/// Crisp vector up or down arrow icon button.
fn arrow_icon_button(
    ui: &mut egui::Ui,
    up: bool,
    enabled: bool,
    base_color: Color32,
    hover_color: Color32,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), sense);
    let col = if !enabled {
        base_color.gamma_multiply(0.32)
    } else if resp.hovered() {
        hover_color
    } else {
        base_color
    };

    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(rect, 3.0, hover_color.gamma_multiply(0.14));
    }

    let c = rect.center();
    let s = Stroke::new(1.5_f32, col);
    if up {
        // Stem + upward chevron
        p.line_segment([egui::pos2(c.x, c.y + 4.5), egui::pos2(c.x, c.y - 4.0)], s);
        p.line_segment([egui::pos2(c.x - 3.8, c.y - 0.6), egui::pos2(c.x, c.y - 4.4)], s);
        p.line_segment([egui::pos2(c.x + 3.8, c.y - 0.6), egui::pos2(c.x, c.y - 4.4)], s);
    } else {
        // Stem + downward chevron
        p.line_segment([egui::pos2(c.x, c.y - 4.5), egui::pos2(c.x, c.y + 4.0)], s);
        p.line_segment([egui::pos2(c.x - 3.8, c.y + 0.6), egui::pos2(c.x, c.y + 4.4)], s);
        p.line_segment([egui::pos2(c.x + 3.8, c.y + 0.6), egui::pos2(c.x, c.y + 4.4)], s);
    }
    resp
}

/// Crisp vector trashcan icon button for removing objects in the Objects drawer.
fn trashcan_button(ui: &mut egui::Ui, base_color: Color32, hover_color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let col = if resp.hovered() {
        hover_color
    } else {
        base_color
    };
    let p = ui.painter();
    let s = Stroke::new(1.3_f32, col);

    let cx = rect.center().x;
    let top = rect.top() + 2.5;

    // Lid handle & bar
    p.line_segment([egui::pos2(cx - 2.2, top), egui::pos2(cx + 2.2, top)], s);
    p.line_segment(
        [egui::pos2(cx - 5.5, top + 2.4), egui::pos2(cx + 5.5, top + 2.4)],
        s,
    );
    // Tapered bin body
    let b_top = top + 3.5;
    let b_bot = rect.bottom() - 2.2;
    p.line_segment([egui::pos2(cx - 4.4, b_top), egui::pos2(cx - 3.4, b_bot)], s);
    p.line_segment([egui::pos2(cx - 3.4, b_bot), egui::pos2(cx + 3.4, b_bot)], s);
    p.line_segment([egui::pos2(cx + 3.4, b_bot), egui::pos2(cx + 4.4, b_top)], s);
    // Vertical ribs
    let rib = Stroke::new(1.0_f32, col);
    p.line_segment(
        [egui::pos2(cx - 1.5, b_top + 1.5), egui::pos2(cx - 1.2, b_bot - 1.8)],
        rib,
    );
    p.line_segment(
        [egui::pos2(cx + 1.5, b_top + 1.5), egui::pos2(cx + 1.2, b_bot - 1.8)],
        rib,
    );

    resp
}

#[allow(clippy::too_many_arguments)]
pub fn render_objects_contents(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut ObjectsDrawerState,
    catalog: &EmbeddedCatalog,
    targets: &mut [TargetObject],
    palette: &ChartPalette,
    online_lookup_enabled: bool,
    pending_lookups: usize,
    lookup_status: Option<&(String, bool)>,
) -> ObjectsDrawerAction {
    let mut action = ObjectsDrawerAction {
        submit_query: None,
        picked_object: None,
        remove_index: None,
        swap_indices: None,
        config_changed: false,
        request_clear_all: false,
    };

    // --- Section 1: Add Deep Sky Object ---
    ui.strong("Add Deep Sky Object");
    ui.add_space(4.0);

    let mut submit_now = false;
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(&mut state.search_query)
                .hint_text("M31, NGC 7000, Orion Nebula, Sh2-101...")
                .desired_width((ui.available_width() - 62.0).max(140.0)),
        );
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit_now = true;
        }
        if ui
            .add_enabled(!state.search_query.trim().is_empty(), egui::Button::new("Add"))
            .clicked()
        {
            submit_now = true;
        }
    });

    ui.label(
        RichText::new("Tip: Enter a catalog ID or common name, or separate multiple names with commas.")
            .small()
            .color(palette.subtle_text),
    );

    if submit_now {
        let q = state.search_query.clone();
        state.search_query.clear();
        action.submit_query = Some(q);
    }

    // Live offline autocomplete dropdown
    if !state.search_query.trim().is_empty() && !state.search_query.contains(',') {
        let suggestions = catalog.search(&state.search_query, 10);
        if !suggestions.is_empty() {
            ui.add_space(4.0);
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(6))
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
                            action.picked_object = Some(ResolvedObject::from(entry));
                            state.search_query.clear();
                        }
                    }
                });
        } else if online_lookup_enabled {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Not in offline catalog — press Enter or Add to query SIMBAD online.")
                    .small()
                    .color(palette.subtle_text),
            );
        }
    }

    // Lookup spinner / status
    if pending_lookups > 0 {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spinner();
            if let Some((msg, _)) = lookup_status {
                ui.label(RichText::new(msg).small());
            }
        });
    } else if let Some((msg, is_err)) = lookup_status {
        ui.add_space(4.0);
        let col = if *is_err {
            Color32::from_rgb(245, 110, 95)
        } else {
            palette.subtle_text
        };
        ui.label(RichText::new(msg).small().color(col));
    }

    ui.add_space(10.0);
    ui.separator();

    // --- Section 2: Editable, Reorderable Object List ---
    ui.horizontal(|ui| {
        ui.strong(format!("Objects ({})", targets.len()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!targets.is_empty(), egui::Button::new("Clear All…"))
                .on_hover_text("Remove all deep sky objects (asks for confirmation)")
                .clicked()
            {
                action.request_clear_all = true;
            }
        });
    });
    ui.add_space(4.0);

    if targets.is_empty() {
        ui.label(
            RichText::new("No deep sky objects yet. Add one above or import a CSV below.")
                .small()
                .color(palette.subtle_text),
        );
    } else {
        let len = targets.len();
        let hover_del = if palette.night_vision {
            Color32::from_rgb(255, 95, 70)
        } else {
            Color32::from_rgb(245, 110, 95)
        };
        let hover_icon = palette.cardinal_text;
        let mut row_rects: Vec<egui::Rect> = Vec::with_capacity(len);

        for idx in 0..len {
            let is_dragged = state.dragging_index == Some(idx);
            let mut frame = egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::symmetric(6, 4));
            if is_dragged {
                frame = frame.stroke(Stroke::new(1.5_f32, hover_icon));
            }

            let frame_resp = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    // Drag-to-reorder 6-dot grip handle
                    let grip = drag_grip_handle(ui, palette.subtle_text, hover_icon)
                        .on_hover_text("Drag to reorder");
                    if grip.drag_started() {
                        state.dragging_index = Some(idx);
                    }
                    if grip.hovered() || grip.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::Grab);
                    }

                    // Crisp vector Up / Down reorder icon buttons
                    if arrow_icon_button(ui, true, idx > 0, palette.subtle_text, hover_icon)
                        .on_hover_text("Move up")
                        .clicked()
                    {
                        action.swap_indices = Some((idx, idx - 1));
                    }
                    if arrow_icon_button(ui, false, idx + 1 < len, palette.subtle_text, hover_icon)
                        .on_hover_text("Move down")
                        .clicked()
                    {
                        action.swap_indices = Some((idx, idx + 1));
                    }

                    // Show checkbox
                    if ui
                        .checkbox(&mut targets[idx].visible, "")
                        .on_hover_text("Show/hide on chart")
                        .changed()
                    {
                        action.config_changed = true;
                    }

                    // Color swatch picker
                    let mut srgb = Color32::from_rgb(
                        targets[idx].color[0],
                        targets[idx].color[1],
                        targets[idx].color[2],
                    );
                    if ui.color_edit_button_srgba(&mut srgb).changed() {
                        targets[idx].color = [srgb.r(), srgb.g(), srgb.b()];
                        action.config_changed = true;
                    }

                    let obj_col = palette.object_color(targets[idx].color);

                    // Right-aligned trashcan delete button
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if trashcan_button(ui, palette.subtle_text, hover_del)
                            .on_hover_text("Remove object")
                            .clicked()
                        {
                            action.remove_index = Some(idx);
                        }

                        // Catalog ID + common name (fills middle area cleanly)
                        ui.with_layout(
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new(&targets[idx].name)
                                        .strong()
                                        .color(obj_col),
                                );
                                if let Some(ref common) = targets[idx].common_name {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(common)
                                                .small()
                                                .color(palette.subtle_text),
                                        )
                                        .truncate(),
                                    );
                                }
                            },
                        );
                    });
                });
            });
            row_rects.push(frame_resp.response.rect);
        }

        // Live drag-to-reorder tracking across neighbor rows
        if let Some(drag_idx) = state.dragging_index {
            let pointer_down = ctx.input(|i| i.pointer.primary_down());
            if !pointer_down || drag_idx >= row_rects.len() {
                state.dragging_index = None;
            } else if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if drag_idx > 0 && pos.y < row_rects[drag_idx - 1].center().y {
                    action.swap_indices = Some((drag_idx, drag_idx - 1));
                    state.dragging_index = Some(drag_idx - 1);
                } else if drag_idx + 1 < row_rects.len()
                    && pos.y > row_rects[drag_idx + 1].center().y
                {
                    action.swap_indices = Some((drag_idx, drag_idx + 1));
                    state.dragging_index = Some(drag_idx + 1);
                }
            }
        }
    }

    ui.add_space(10.0);
    ui.separator();

    // --- Section 3: Import & Export Object Lists ---
    ui.strong("Import & Export Object Lists");
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Supports Telescopius Observing List CSV, Telescopius Mosaic CSV, SkyPath CSV, or plain name lists (or drag & drop a .csv file onto SkyPath).",
        )
        .small()
        .color(palette.subtle_text),
    );
    ui.add_space(6.0);

    ui.checkbox(
        &mut state.replace_on_import,
        "Replace current object list on import",
    );
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        let import_lbl = if state.busy {
            "Opening…"
        } else {
            "📂 Import CSV…"
        };
        if ui
            .add_enabled(!state.busy, egui::Button::new(import_lbl))
            .clicked()
        {
            state.launch_import_picker(ctx);
        }

        let can_export = !state.busy && !targets.is_empty();
        if ui
            .add_enabled(can_export, egui::Button::new("💾 Export CSV…"))
            .on_hover_text("Export current objects in Telescopius / N.I.N.A.-compatible CSV format")
            .clicked()
        {
            state.launch_export_picker(targets, ctx);
        }
    });

    if let Some((ref msg, is_err)) = state.io_status {
        ui.add_space(4.0);
        let col = if is_err {
            Color32::from_rgb(245, 110, 95)
        } else {
            palette.subtle_text
        };
        ui.label(RichText::new(msg).small().color(col));
    }

    action
}
