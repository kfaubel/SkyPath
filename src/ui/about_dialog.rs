use eframe::egui::{self, Color32, RichText, TextureHandle};

use crate::app_info::{
    APP_AUTHOR, APP_COPYRIGHT, APP_NAME, APP_VERSION, GITHUB_REPO, RELEASES_URL,
};
use crate::updater::UpdateStatus;

pub struct AboutAction {
    pub trigger_update_check: bool,
}

/// Renders the About & Check for Updates panel contents inside the left slide-out drawer.
pub fn render_about_contents(
    ui: &mut egui::Ui,
    update_status: &UpdateStatus,
    icon_texture: Option<&TextureHandle>,
) -> AboutAction {
    let mut action = AboutAction {
        trigger_update_check: false,
    };

    // Header with icon, app name, version, author & copyright
    ui.horizontal(|ui| {
        if let Some(tex) = icon_texture {
            ui.image((tex.id(), egui::vec2(64.0, 64.0)));
            ui.add_space(10.0);
        }
        ui.vertical(|ui| {
            ui.heading(format!("{APP_NAME}  v{APP_VERSION}"));
            ui.label("All-Sky Deep Sky Object Night Path Planner");
            ui.add_space(2.0);
            ui.label(RichText::new(format!("Author: {APP_AUTHOR}")).small());
            ui.label(RichText::new(APP_COPYRIGHT).small());
        });
    });

    ui.add_space(8.0);
    ui.separator();

    // Releases & Update check section
    ui.horizontal_wrapped(|ui| {
        ui.strong("Releases:");
        ui.hyperlink_to(format!("github.com/{GITHUB_REPO}/releases"), RELEASES_URL);
    });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let checking = matches!(update_status, UpdateStatus::Checking);
        if ui
            .add_enabled(!checking, egui::Button::new("Check for Updates"))
            .clicked()
        {
            action.trigger_update_check = true;
        }

        match update_status {
            UpdateStatus::Idle => {}
            UpdateStatus::Checking => {
                ui.spinner();
                ui.label("Checking GitHub releases…");
            }
            UpdateStatus::UpToDate => {
                ui.label(
                    RichText::new(format!("You are up to date (v{APP_VERSION})."))
                        .color(Color32::from_rgb(110, 225, 145)),
                );
            }
            UpdateStatus::UpdateAvailable {
                latest_version,
                release_url,
                release_name,
            } => {
                ui.label(
                    RichText::new(format!(
                        "Update available: v{latest_version} ({release_name})"
                    ))
                    .strong()
                    .color(Color32::from_rgb(255, 210, 90)),
                );
                ui.hyperlink_to("Download Release ↗", release_url);
            }
            UpdateStatus::NotPublishedYet => {
                ui.label(RichText::new("No published GitHub release found yet.").small());
            }
            UpdateStatus::Error(err) => {
                ui.label(
                    RichText::new(err)
                        .small()
                        .color(Color32::from_rgb(245, 115, 100)),
                );
            }
        }
    });

    ui.add_space(10.0);
    ui.separator();

    // Concise How-To guide (full body font for comfortable reading)
    ui.heading("How to Use SkyPath");
    ui.add_space(6.0);
    let tips = [
        "• Add deep sky objects by catalog ID or common name (e.g., M31, NGC 7000, Orion Nebula, Sh2-101). Built-in OpenNGC resolves 13,370+ objects offline, with automatic SIMBAD fallback.",
        "• Sky-view orientation looks upward at the dome: North at top, East on the left, West on the right, and zenith at the center.",
        "• Solid colored arcs show astronomical darkness (Sun < −18°); dashed arcs show twilight; ◆ marks meridian transit; the solid white line traces the Moon.",
        "• Drag the top timeline slider or press Play to watch objects cross the sky as the background shifts from daytime through twilight, darkness, and dawn.",
        "• Open the Locations tab on the left edge (or Manage locations… in the site dropdown) to configure remote observatories, per-site timezones, and uniform or 36-point / .hrz custom horizons.",
        "• Open the Options tab on the left edge to customize overlays, horizon shade opacity, table columns, text size, Red Night-Vision mode, and startup update checks.",
    ];
    for tip in tips {
        ui.label(tip);
        ui.add_space(5.0);
    }

    action
}
