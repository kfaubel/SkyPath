#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_info;
mod astro;
mod catalog;
mod config;
mod icon;
mod theme;
mod ui;
mod updater;

use eframe::egui;

fn main() -> eframe::Result {
    let saved_cfg = config::AppConfig::load();
    let win = &saved_cfg.window;

    let width = win.width.unwrap_or(1420.0).clamp(880.0, 7680.0);
    let height = win.height.unwrap_or(880.0).clamp(620.0, 4320.0);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SkyPath — All-Sky Deep Sky Object Planner")
        .with_icon(icon::egui_window_icon())
        .with_inner_size([width, height])
        .with_min_inner_size([880.0, 620.0]);

    if let (Some(x), Some(y)) = (win.x, win.y) {
        // Guard against Windows minimized off-screen sentinel coordinates (-32000)
        if x > -8000.0 && x < 16000.0 && y > -4000.0 && y < 8000.0 {
            viewport = viewport.with_position([x, y]);
        }
    }
    if win.maximized {
        viewport = viewport.with_maximized(true);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "SkyPath",
        options,
        Box::new(|cc| Ok(Box::new(ui::app::SkyPathApp::new(cc)))),
    )
}
