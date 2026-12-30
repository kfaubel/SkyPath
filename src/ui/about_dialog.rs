use eframe::egui::{self, Color32, RichText, TextureHandle};

use crate::app_info::{
    APP_AUTHOR, APP_COPYRIGHT, APP_NAME, APP_VERSION, GITHUB_REPO, RELEASES_URL, WHATS_NEW_URL,
};
use crate::updater::UpdateStatus;

const EMBEDDED_WHATS_NEW: &str = include_str!("../../WHATS_NEW.md");

/// Render lightweight Markdown (`#`/`##`/`###`, `---`, `- ` bullets, `**bold**`) cleanly in egui.
pub fn render_markdown_notes(ui: &mut egui::Ui, markdown: &str) {
    for raw_line in markdown.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            ui.add_space(4.0);
        } else if line == "---" || line == "***" {
            ui.separator();
        } else if let Some(rest) = line.strip_prefix("### ") {
            ui.add_space(4.0);
            ui.strong(rest.replace("**", ""));
        } else if let Some(rest) = line.strip_prefix("## ") {
            ui.add_space(6.0);
            ui.heading(rest.replace("**", ""));
        } else if let Some(rest) = line.strip_prefix("# ") {
            ui.heading(rest.replace("**", ""));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            let clean = rest.replace("**", "").replace('`', "");
            ui.label(format!("• {clean}"));
        } else {
            let clean = line.replace("**", "").replace('`', "");
            ui.label(clean);
        }
    }
}

/// Centered modal window shown when a newer GitHub release is detected.
pub fn render_update_available_dialog(
    ctx: &egui::Context,
    open: &mut bool,
    update_status: &UpdateStatus,
) {
    if !*open {
        return;
    }

    let UpdateStatus::UpdateAvailable {
        latest_version,
        release_url,
        release_name,
        notes_markdown,
    } = update_status
    else {
        *open = false;
        return;
    };

    let mut is_open = *open;
    let mut dismiss = false;
    egui::Window::new(format!("{APP_NAME} Update Available"))
        .open(&mut is_open)
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(540.0)
        .show(ctx, |ui| {
            ui.heading(format!("New version v{latest_version} is available"));
            ui.label(format!(
                "You are currently running v{APP_VERSION}. Latest release: {release_name}."
            ));
            ui.add_space(6.0);
            ui.separator();

            ui.strong("What's New");
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("update_notes_scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    if let Some(md) = notes_markdown {
                        render_markdown_notes(ui, md);
                    } else {
                        ui.label("Open the What's New page on GitHub to see the latest changes.");
                    }
                });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(
                        RichText::new("Download Update ↗")
                            .strong()
                            .color(Color32::from_rgb(122, 206, 255)),
                    )
                    .clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(release_url));
                }
                ui.add_space(8.0);
                ui.hyperlink_to("Open Full What's New ↗", WHATS_NEW_URL);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Remind Me Later").clicked() {
                        dismiss = true;
                    }
                });
            });
        });

    if dismiss {
        is_open = false;
    }
    *open = is_open;
}

/// One-time welcome/What's New dialog shown after upgrading to a newer version (e.g. portable .exe users).
pub fn render_post_upgrade_dialog(ctx: &egui::Context, upgraded_from: &mut Option<String>) {
    let Some(prev_ver) = upgraded_from.clone() else {
        return;
    };

    let mut is_open = true;
    let mut dismiss = false;
    egui::Window::new(format!("Welcome to {APP_NAME} v{APP_VERSION}"))
        .open(&mut is_open)
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(540.0)
        .show(ctx, |ui| {
            ui.label(format!(
                "{APP_NAME} was updated from v{prev_ver} to v{APP_VERSION}."
            ));
            ui.add_space(6.0);
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("post_upgrade_whats_new_scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    render_markdown_notes(ui, EMBEDDED_WHATS_NEW);
                });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.hyperlink_to("View What's New on GitHub ↗", WHATS_NEW_URL);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Got It").clicked() {
                        dismiss = true;
                    }
                });
            });
        });

    if !is_open || dismiss {
        *upgraded_from = None;
    }
}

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

    // Releases, What's New & Update check section
    ui.horizontal_wrapped(|ui| {
        ui.strong("Releases:");
        ui.hyperlink_to(format!("github.com/{GITHUB_REPO}/releases"), RELEASES_URL);
    });
    ui.horizontal_wrapped(|ui| {
        ui.strong("What's New:");
        ui.hyperlink_to("View Release Notes on GitHub ↗", WHATS_NEW_URL);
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
                ..
            } => {
                ui.label(
                    RichText::new(format!(
                        "Update available: v{latest_version} ({release_name})"
                    ))
                    .strong()
                    .color(Color32::from_rgb(255, 210, 90)),
                );
                ui.hyperlink_to("Download Release ↗", release_url);
                ui.hyperlink_to("What's New ↗", WHATS_NEW_URL);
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
        "• Locations - Use this to manage your observatory locations, including setting horizon information.",
		"• Options - Change what items appear and the overall UI appearance.",
		"• The main pane on the left shows the path of tracked objects with an option to animate the view.",
		"• The Objects pane on the right provides a way to manage the objects in view and the color of the path.",
    ];
    for tip in tips {
        ui.label(tip);
        ui.add_space(5.0);
    }

    action
}
