use eframe::egui;

use crate::app::LelaApp;
use crate::core::model::ThemeMode;
use crate::ui::{icons, theme, widgets};

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    ui.add_space(10.0);
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let settings_tint = app.settings.settings_open.then_some(palette.accent_ink);
                if widgets::icon_button_tinted(
                    ui,
                    icons::TUNE,
                    if app.settings.settings_open {
                        "Hide settings"
                    } else {
                        "Show settings"
                    },
                    settings_tint,
                    true,
                    26.0,
                )
                .clicked()
                {
                    app.toggle_settings();
                }

                widgets::separator_vertical(ui);
                if widgets::primary(ui, Some(icons::FOLDER_OPEN), "Open folder", true).clicked() {
                    app.pick_folder();
                }
                if widgets::secondary(ui, Some(icons::FILE_PLUS), "Add files", true).clicked() {
                    app.pick_files();
                }
                if widgets::icon_button(ui, icons::FOLDER, "Add folders").clicked() {
                    app.pick_folders();
                }
                if widgets::icon_button_enabled(
                    ui,
                    icons::REFRESH,
                    "Rescan folders",
                    !app.scan_roots.is_empty(),
                )
                .clicked()
                {
                    app.rescan();
                }

                widgets::aligned_right(ui, |ui| {
                    let menu_text =
                        widgets::icon_family_text(icons::DOTS_HORIZONTAL, 16.0, palette.text_muted);
                    ui.menu_button(menu_text, |ui| {
                        ui.set_min_width(220.0);
                        if ui.button("Open output folder").clicked() {
                            app.open_output_folder();
                            ui.close();
                        }
                        let log_label = if app.show_log {
                            "Hide activity log"
                        } else {
                            "Show activity log"
                        };
                        if ui.button(log_label).clicked() {
                            app.show_log = !app.show_log;
                            ui.close();
                        }
                        let clear_label = if app.has_active_filters() {
                            "Clear filtered list"
                        } else {
                            "Clear list"
                        };
                        if ui
                            .add_enabled(
                                !app.files.is_empty() && !app.is_running(),
                                egui::Button::new(clear_label),
                            )
                            .clicked()
                        {
                            app.clear_files();
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                !app.selected_visible_indices().is_empty() && !app.is_running(),
                                egui::Button::new("Bulk rename selected…"),
                            )
                            .clicked()
                        {
                            app.request_bulk_rename();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("About Lela").clicked() {
                            app.open_about();
                            ui.close();
                        }
                        if ui.button("Quit Lela").clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            ui.close();
                        }
                    });

                    let (theme_glyph, theme_tip) = match app.settings.theme {
                        ThemeMode::Dark => (icons::SUN, "Switch to light theme"),
                        ThemeMode::Light => (icons::MOON, "Switch to dark theme"),
                    };
                    if widgets::icon_button(ui, theme_glyph, theme_tip).clicked() {
                        app.toggle_theme(ui.ctx());
                    }

                    let log_tint = app.show_log.then_some(palette.accent_ink);
                    if widgets::icon_button_tinted(
                        ui,
                        icons::CLOCK,
                        "Activity log",
                        log_tint,
                        true,
                        26.0,
                    )
                    .clicked()
                    {
                        app.show_log = !app.show_log;
                    }
                });
            });
        });
}
