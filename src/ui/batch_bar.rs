use eframe::egui::{self, Align, Align2, Id, Layout, Margin, Order, RichText, Stroke, Vec2};

use crate::app::LelaApp;
use crate::core::util;
use crate::ui::{icons, theme, widgets};

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    let stats = app.stats();
    let total_size: u64 = app.files.iter().map(|file| file.in_size).sum();
    let selected_count = app.selected_visible_count();
    let selected_size = app.selected_visible_size();
    let marked_count = app.marked_visible_count();
    let folder = match app.scan_roots.as_slice() {
        [] => "No folder loaded".to_string(),
        [root] => root.display().to_string(),
        [first, ..] => format!("{} +{} folders", first.display(), app.scan_roots.len() - 1),
    };

    egui::Frame::NONE
        .fill(palette.surface)
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let response = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(
                                RichText::new(icons::FOLDER_OPEN)
                                    .family(icons::family())
                                    .size(11.0)
                                    .color(palette.text_faint),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(widgets::truncate(&folder, 58))
                                        .size(9.5)
                                        .color(palette.text_faint),
                                )
                                .truncate(),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "· {} files · {}",
                                    app.files.len(),
                                    util::format_bytes(total_size)
                                ))
                                .size(9.5)
                                .color(palette.text_muted),
                            );
                        })
                        .response;
                    response.on_hover_text(folder);

                    if app.batch_total > 0 {
                        ui.horizontal(|ui| {
                            widgets::progress_bar(ui, app.batch_progress(), 150.0);
                            let finished =
                                stats.done + stats.failed + stats.skipped + stats.cancelled;
                            let elapsed = app
                                .batch_started
                                .map(|start| start.elapsed().as_secs_f32())
                                .unwrap_or(0.0);
                            ui.label(
                                RichText::new(format!(
                                    "{finished} of {} · {:.0}s",
                                    app.batch_total, elapsed
                                ))
                                .size(9.0)
                                .color(palette.text_muted),
                            );
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new(icons::CHECK)
                                    .family(icons::family())
                                    .size(10.0)
                                    .color(palette.accent),
                            )
                            .on_hover_text("Selected files are included in the batch");
                            ui.label(
                                RichText::new(format!(
                                    "{} selected · {}",
                                    selected_count,
                                    util::format_bytes(selected_size)
                                ))
                                .size(9.5)
                                .color(palette.accent),
                            );
                            ui.label(
                                RichText::new(icons::BOOKMARK)
                                    .family(icons::family())
                                    .size(10.0)
                                    .color(palette.info),
                            )
                            .on_hover_text("Marked files are a separate bulk-action highlight");
                            ui.label(
                                RichText::new(format!("{marked_count} marked"))
                                    .size(9.5)
                                    .color(palette.info),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Done {} · Queued {} · Issues {}",
                                    stats.done,
                                    stats.queued + stats.running,
                                    stats.failed + stats.skipped
                                ))
                                .size(9.0)
                                .color(palette.text_faint),
                            );
                            if stats.saved > 0 {
                                ui.label(
                                    RichText::new(format!(
                                        "{} saved",
                                        util::format_bytes(stats.saved)
                                    ))
                                    .size(9.0)
                                    .color(palette.success),
                                );
                            }
                        });
                    }
                });

                widgets::aligned_right(ui, |ui| {
                    let deletable = app.deletable_originals_count();
                    if deletable > 0 && !app.is_running() {
                        let response = ui.add(
                            egui::Button::new(
                                RichText::new(format!("Delete {deletable} original(s)"))
                                    .size(9.0)
                                    .color(palette.danger),
                            )
                            .frame(false)
                            .min_size(egui::vec2(0.0, 22.0)),
                        );
                        if response.clicked() {
                            app.request_delete_originals();
                        }
                        response.on_hover_text(
                            "Permanently remove selected converted originals; outputs are kept",
                        );
                    }

                    if !app.is_running() && selected_count > 0 {
                        let rename = widgets::ghost(ui, Some(icons::TUNE), "Rename", true);
                        if rename.clicked() {
                            app.request_bulk_rename();
                        }
                        rename.on_hover_text(
                            "Bulk rename selected outputs or files; preview changes before applying",
                        );
                    }

                    if app.is_running() {
                        if widgets::danger_ghost(ui, Some(icons::STOP), "Cancel", true).clicked() {
                            app.cancel_batch();
                        }
                    } else {
                        let included = app.included_count();
                        let enabled = app.ffmpeg.is_some() && included > 0;
                        let label = if included == 0 {
                            "Start conversion".to_string()
                        } else if included == 1 {
                            "Convert 1 file".to_string()
                        } else {
                            format!("Convert {included} files")
                        };
                        let start = widgets::primary(ui, Some(icons::PLAY), label, enabled);
                        if start.clicked() {
                            app.start_batch();
                        }
                        if app.ffmpeg.is_none() {
                            start.on_hover_text("ffmpeg is missing");
                        } else if included == 0 {
                            start.on_hover_text("Include at least one filtered file");
                        }
                    }

                    if widgets::ghost(ui, Some(icons::FOLDER_OPEN), "Open output", true).clicked() {
                        app.open_output_folder();
                    }
                });
            });
        });

    toast(app, ui.ctx());
}

fn toast(app: &LelaApp, ctx: &egui::Context) {
    let Some((message, _)) = &app.toast else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    egui::Area::new(Id::unique("lela-toast"))
        .anchor(
            Align2::RIGHT_BOTTOM,
            Vec2::new(-20.0, -(theme::BATCHBAR_HEIGHT + 10.0)),
        )
        .order(Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(palette.surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(Margin::symmetric(11, 7))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 6],
                    blur: 24,
                    spread: 0,
                    color: palette.shadow,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(icons::CHECK_CIRCLE)
                                .family(icons::family())
                                .size(13.0)
                                .color(palette.success),
                        );
                        ui.label(RichText::new(message).size(11.0).color(palette.text));
                    });
                });
        });
}

pub fn log_panel(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icons::CLOCK)
                .family(icons::family())
                .size(13.0)
                .color(palette.text_faint),
        );
        ui.label(
            RichText::new("Activity")
                .size(11.0)
                .strong()
                .color(palette.text),
        );
        widgets::aligned_right(ui, |ui| {
            if widgets::icon_button_sized(ui, icons::CLOSE, "Hide log", 24.0).clicked() {
                app.show_log = false;
            }
            if widgets::icon_button_sized(ui, icons::TRASH, "Clear log", 24.0).clicked() {
                app.logs.clear();
            }
        });
    });
    ui.add_space(2.0);
    widgets::separator_horizontal(ui);
    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if app.logs.is_empty() {
                theme::helper(ui, "Nothing has happened yet.");
            }
            for line in &app.logs {
                let color = if line.contains("Failed") || line.contains("error") {
                    palette.danger
                } else if line.contains("Skipped") {
                    palette.warning
                } else {
                    palette.text_muted
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .family(egui::FontFamily::Monospace)
                            .size(9.5)
                            .color(color),
                    )
                    .wrap(),
                );
            }
        });
    let _ = Layout::top_down(Align::LEFT);
}
