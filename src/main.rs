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
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SkyPath — All-Sky Deep Sky Object Planner")
            .with_icon(icon::egui_window_icon())
            .with_inner_size([1420.0, 880.0])
            .with_min_inner_size([880.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SkyPath",
        options,
        Box::new(|cc| Ok(Box::new(ui::app::SkyPathApp::new(cc)))),
    )
}
