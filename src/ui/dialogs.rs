use eframe::egui::{self, RichText, Stroke};

use crate::app::LelaApp;
use crate::core::model::JobStatus;
use crate::core::util;
use crate::ui::{icons, theme, widgets};

pub fn show(app: &mut LelaApp, ctx: &egui::Context) {
    ffmpeg_dialog(app, ctx);
    preset_dialog(app, ctx);
    preflight_dialog(app, ctx);
    delete_originals_dialog(app, ctx);
    rename_preset_dialog(app, ctx);
    review_outputs_dialog(app, ctx);
    bulk_rename_dialog(app, ctx);
    about_dialog(app, ctx);
}

fn modal(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let palette = theme::Palette::get(ctx);
    let frame = egui::Frame::NONE
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: palette.shadow,
        });
    let _ = egui::Modal::new(egui::Id::unique(id))
        .frame(frame)
        .backdrop_color(palette.overlay)
        .show(ctx, |ui| {
            ui.set_width(width);
            add(ui);
        });
}

fn ffmpeg_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    if !app.dialogs.ffmpeg_missing {
        return;
    }
    let palette = theme::Palette::get(ctx);
    let mut locate = false;
    let mut recheck = false;
    let mut quit = false;
    let summary = app.ffmpeg.as_ref().map(|ffmpeg| ffmpeg.summary());

    modal(ctx, "ffmpeg-missing", 460.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::ALERT_CIRCLE)
                    .family(icons::family())
                    .size(20.0)
                    .color(palette.danger),
            );
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("ffmpeg is required")
                        .size(16.0)
                        .strong()
                        .color(palette.text),
                );
                ui.label(
                    RichText::new("Lela uses ffmpeg for every encode.")
                        .size(10.5)
                        .color(palette.text_muted),
                );
            });
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new("It wasn't found next to the app, in vendor/ffmpeg, or on PATH.")
                .size(10.5)
                .color(palette.text_muted),
        );
        ui.add_space(6.0);
        theme::muted_frame(palette).show(ui, |ui| {
            ui.label(
                RichText::new("Packaged builds keep it in Contents/Resources/bin.")
                    .size(10.5)
                    .color(palette.text_muted),
            );
            ui.label(
                RichText::new(
                    "For development, run scripts/fetch_ffmpeg.sh or install with brew install ffmpeg.",
                )
                .size(10.5)
                .color(palette.text_muted),
            );
        });
        if let Some(summary) = &summary {
            ui.add_space(6.0);
            let _ = widgets::pill_icon(
                ui,
                icons::CHECK_CIRCLE,
                format!("Found {summary}"),
                widgets::Tone::Success,
            );
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if widgets::primary(ui, Some(icons::FOLDER_OPEN), "Locate ffmpeg…", true).clicked() {
                locate = true;
            }
            if widgets::secondary(ui, Some(icons::REFRESH), "Re-check", true).clicked() {
                recheck = true;
            }
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Quit", true).clicked() {
                    quit = true;
                }
            });
        });
    });

    if locate {
        app.locate_ffmpeg();
    }
    if recheck {
        app.refresh_ffmpeg();
    }
    if quit {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn preset_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some(initial) = app.dialogs.preset_name.clone() else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    let mut name = initial;
    let category = app.dialogs.preset_category;
    let mut save = false;
    let mut cancel = false;

    modal(ctx, "preset-name", 400.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::STAR)
                    .family(icons::family())
                    .size(18.0)
                    .color(palette.accent_ink),
            );
            ui.label(
                RichText::new("Save preset")
                    .size(16.0)
                    .strong()
                    .color(palette.text),
            );
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new("Store the current settings and output rules for later.")
                .size(12.0)
                .color(palette.text_muted),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("{} preset name", category.label()))
                .size(10.0)
                .color(palette.text_faint),
        );
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text("Web delivery")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Cancel", true).clicked() {
                    cancel = true;
                }
                if widgets::primary(ui, Some(icons::CHECK), "Save preset", true).clicked() {
                    save = true;
                }
            });
        });
    });

    if save {
        app.dialogs.preset_name = None;
        app.save_preset(&name, category);
    } else if cancel {
        app.dialogs.preset_name = None;
    }
}

fn preflight_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some(preflight) = app.dialogs.confirm_preflight else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    let mut confirm = false;
    let mut cancel = false;

    modal(ctx, "confirm-preflight", 440.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::ALERT)
                    .family(icons::family())
                    .size(18.0)
                    .color(palette.warning),
            );
            ui.label(
                RichText::new("Confirm destructive output settings")
                    .size(15.0)
                    .strong()
                    .color(palette.text),
            );
        });
        ui.add_space(6.0);
        if preflight.delete_originals > 0 {
            ui.label(
                RichText::new(format!(
                    "{} original file(s) will be permanently deleted after successful conversion.",
                    preflight.delete_originals
                ))
                .size(10.5)
                .color(palette.danger),
            );
            if preflight.reuse_names > 0 {
                ui.label(
                    RichText::new(
                        "Outputs will be renamed to the original file names where possible.",
                    )
                    .size(10.0)
                    .color(palette.warning),
                );
            } else {
                ui.label(
                    RichText::new("Outputs will keep their prefix and suffix.")
                        .size(10.0)
                        .color(palette.text_muted),
                );
            }
        }
        if preflight.overwrite_outputs > 0 {
            ui.label(
                RichText::new(format!(
                    "{} existing output file(s) will be replaced.",
                    preflight.overwrite_outputs
                ))
                .size(10.5)
                .color(palette.warning),
            );
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new("Review your output settings before continuing.")
                .size(10.0)
                .color(palette.text_muted),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Cancel", true).clicked() {
                    cancel = true;
                }
                if widgets::button(
                    ui,
                    widgets::ButtonKind::Danger,
                    Some(icons::CHECK),
                    "Continue",
                    true,
                )
                .clicked()
                {
                    confirm = true;
                }
            });
        });
    });

    if confirm {
        app.dialogs.confirm_preflight = None;
        app.begin_batch(true);
    } else if cancel {
        app.dialogs.confirm_preflight = None;
    }
}

fn delete_originals_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some(count) = app.dialogs.confirm_delete_originals else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    let reuse_names = app
        .selected_visible_indices()
        .into_iter()
        .filter(|&index| {
            let file = &app.files[index];
            matches!(file.status, JobStatus::Done { .. })
                && util::output_settings(&app.settings, file.kind).reuse_original_name
        })
        .count();
    let mut confirm = false;
    let mut cancel = false;

    modal(ctx, "delete-originals", 430.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::TRASH)
                    .family(icons::family())
                    .size(20.0)
                    .color(palette.danger),
            );
            ui.label(
                RichText::new("Delete converted originals?")
                    .size(15.0)
                    .strong()
                    .color(palette.text),
            );
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "This permanently removes {count} selected source file(s). Converted outputs are kept."
            ))
            .size(10.5)
            .color(palette.text_muted),
        );
        ui.label(
            RichText::new(if reuse_names > 0 {
                "Outputs will be renamed to the original file names where possible."
            } else {
                "Outputs will keep their current prefix and suffix."
            })
            .size(10.0)
            .color(if reuse_names > 0 {
                palette.warning
            } else {
                palette.text_muted
            }),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Cancel", true).clicked() {
                    cancel = true;
                }
                if widgets::button(
                    ui,
                    widgets::ButtonKind::Danger,
                    Some(icons::TRASH),
                    "Delete originals",
                    true,
                )
                .clicked()
                {
                    confirm = true;
                }
            });
        });
    });

    if confirm {
        app.dialogs.confirm_delete_originals = None;
        app.delete_selected_originals();
    } else if cancel {
        app.dialogs.confirm_delete_originals = None;
    }
}

fn rename_preset_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some((index, initial)) = app.dialogs.rename_preset.clone() else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    let mut name = initial;
    let mut save = false;
    let mut cancel = false;

    modal(ctx, "rename-preset", 380.0, |ui| {
        ui.label(
            RichText::new("Rename preset")
                .size(15.0)
                .strong()
                .color(palette.text),
        );
        ui.add_space(6.0);
        ui.label(RichText::new("Name").size(10.0).color(palette.text_faint));
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .desired_width(f32::INFINITY)
                .hint_text("Preset name"),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Cancel", true).clicked() {
                    cancel = true;
                }
                if widgets::primary(ui, Some(icons::CHECK), "Save name", true).clicked() {
                    save = true;
                }
            });
        });
    });

    if save {
        app.dialogs.rename_preset = None;
        app.rename_preset(index, &name);
    } else if cancel {
        app.dialogs.rename_preset = None;
    }
}

fn review_outputs_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some(ids) = app.dialogs.review_outputs.clone() else {
        return;
    };
    let palette = theme::Palette::get(ctx);
    let names: Vec<String> = app
        .files
        .iter()
        .filter(|file| ids.contains(&file.id))
        .map(|file| file.file_name())
        .collect();
    if names.is_empty() {
        app.dialogs.review_outputs = None;
        return;
    }
    let mut keep_excluded = false;
    let mut allow = false;

    modal(ctx, "review-outputs", 470.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::ALERT)
                    .family(icons::family())
                    .size(18.0)
                    .color(palette.warning),
            );
            ui.label(
                RichText::new("These look like converted outputs")
                    .size(15.0)
                    .strong()
                    .color(palette.text),
            );
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Their names match your output prefix, suffix, or subfolder. They were left unselected so they are not converted again.",
            )
            .size(10.5)
            .color(palette.text_muted),
        );
        ui.add_space(4.0);
        for name in names.iter().take(4) {
            ui.label(RichText::new(name).size(9.5).color(palette.text_faint));
        }
        if names.len() > 4 {
            ui.label(
                RichText::new(format!("and {} more", names.len() - 4))
                    .size(9.5)
                    .color(palette.text_faint),
            );
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Review them in the list, change the output naming, or explicitly allow them below. Allowed conversions will not append duplicate suffixes.",
            )
            .size(10.0)
            .color(palette.text_muted),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Keep excluded", true).clicked() {
                    keep_excluded = true;
                }
                if widgets::secondary(ui, Some(icons::CHECK), "Select and allow", true).clicked() {
                    allow = true;
                }
            });
        });
    });

    if allow {
        for file in &mut app.files {
            if ids.contains(&file.id) {
                file.selected = true;
                file.allow_reconvert = true;
            }
        }
        app.log(format!("Allowed {} output-looking file(s)", ids.len()));
        app.dialogs.review_outputs = None;
    } else if keep_excluded {
        app.dialogs.review_outputs = None;
    }
}

fn about_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    if !app.dialogs.about_open {
        return;
    }
    let palette = theme::Palette::get(ctx);
    let mut close = false;
    let mut open_url: Option<&'static str> = None;

    modal(ctx, "about", 460.0, |ui| {
        ui.horizontal(|ui| {
            if let Some(icon) = &app.app_icon {
                ui.add(
                    egui::Image::new(icon)
                        .fit_to_exact_size(egui::Vec2::splat(34.0))
                        .corner_radius(8.0),
                );
                ui.add_space(4.0);
            }
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Lela File Convertor")
                        .size(16.0)
                        .strong()
                        .color(palette.text),
                );
                ui.label(
                    RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                        .size(10.0)
                        .color(palette.text_faint),
                );
            });
        });
        ui.add_space(8.0);

        theme::muted_frame(palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::centered_icon(ui, icons::ACCOUNT_CIRCLE, 16.0, palette.accent_ink);
                ui.label(
                    RichText::new("Created by Zemichael")
                        .size(11.5)
                        .strong()
                        .color(palette.text),
                );
                widgets::aligned_right(ui, |ui| {
                    if widgets::ghost(ui, Some(icons::GITHUB), "@Zemichaelmd", true).clicked() {
                        open_url = Some("https://github.com/Zemichaelmd");
                    }
                });
            });
            ui.label(
                RichText::new(
                    "Batch image and video converter with a native Rust + egui interface.",
                )
                .size(10.0)
                .color(palette.text_muted),
            );
        });
        ui.add_space(8.0);

        theme::section_label(ui, Some(icons::HEART), "Credits");
        let credits: [(&str, &str); 6] = [
            ("Rust & Cargo", "The language and toolchain behind Lela."),
            ("ffmpeg & ffprobe", "Every encode runs through ffmpeg."),
            (
                "egui, eframe, egui_extras",
                "The GUI toolkit that draws the interface.",
            ),
            (
                "image, rfd, serde, walkdir",
                "Decoding, dialogs, settings, and folder scanning.",
            ),
            (
                "Material Design Icons",
                "Icon font by Pictogrammers, via egui_icons.",
            ),
            ("Martin Riedl", "Static ffmpeg builds for macOS and Linux."),
        ];
        for (name, detail) in credits {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(10.5).strong().color(palette.text));
                ui.label(RichText::new(detail).size(9.5).color(palette.text_faint));
            });
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new("Full license breakdown in THIRD_PARTY_NOTICES.md.")
                .size(9.0)
                .color(palette.text_faint),
        );

        ui.add_space(8.0);
        theme::section_label(ui, Some(icons::LICENSE), "License");
        ui.label(
            RichText::new(
                "MIT License. Copyright © 2026 Zemichael. Redistributions must keep this notice.",
            )
            .size(10.0)
            .color(palette.text_muted),
        );
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if widgets::ghost(ui, Some(icons::OPEN_IN_NEW), "Project on GitHub", true).clicked() {
                open_url = Some("https://github.com/ZemichaelMD/Lela-FIle-Convertor");
            }
        });

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::primary(ui, Some(icons::CHECK), "Close", true).clicked() {
                    close = true;
                }
            });
        });
    });

    if let Some(url) = open_url
        && !util::open_url(url)
    {
        app.toast("Could not open the browser");
    }
    if close {
        app.dialogs.about_open = false;
    }
}

fn bulk_rename_dialog(app: &mut LelaApp, ctx: &egui::Context) {
    let Some(mut state) = app.dialogs.bulk_rename.clone() else {
        return;
    };
    eprintln!(
        "bulk rename dialog: selected={}",
        app.selected_visible_count()
    );
    let plan = app.bulk_rename_plan(&state);
    let palette = theme::Palette::get(ctx);
    let mut apply = false;
    let mut cancel = false;

    modal(ctx, "bulk-rename", 660.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icons::TUNE)
                    .family(icons::family())
                    .size(18.0)
                    .color(palette.accent_ink),
            );
            ui.label(
                RichText::new("Bulk rename")
                    .size(15.0)
                    .strong()
                    .color(palette.text),
            );
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Renames selected outputs in place; files without an output use their source path. Extensions are preserved and existing files are never overwritten.",
            )
            .size(10.0)
            .color(palette.text_muted),
        );
        ui.add_space(8.0);

        egui::Grid::new("bulk-rename-fields")
            .num_columns(4)
            .spacing(egui::vec2(8.0, 6.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Remove prefix")
                        .size(10.5)
                        .color(palette.text),
                )
                .on_hover_text("Exact prefix stripped from every target name");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.remove_prefix).hint_text("e.g. web_"),
                );
                ui.label(
                    RichText::new("Remove suffix")
                        .size(10.5)
                        .color(palette.text),
                )
                .on_hover_text("Exact suffix stripped before the extension");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.remove_suffix).hint_text("e.g. _min"),
                );
                ui.end_row();

                ui.label(RichText::new("Find").size(10.5).color(palette.text))
                    .on_hover_text("Case-sensitive text replaced in the name stem");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.find).hint_text("optional"),
                );
                ui.label(RichText::new("Replace with").size(10.5).color(palette.text))
                    .on_hover_text("Replacement for Find; leave empty to delete matches");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.replace).hint_text("optional"),
                );
                ui.end_row();

                ui.label(RichText::new("Add prefix").size(10.5).color(palette.text))
                    .on_hover_text("Added after removal and replacement");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.add_prefix).hint_text("optional"),
                );
                ui.label(RichText::new("Add suffix").size(10.5).color(palette.text))
                    .on_hover_text("Added before the extension");
                ui.add_sized(
                    [150.0, 22.0],
                    egui::TextEdit::singleline(&mut state.add_suffix).hint_text("optional"),
                );
                ui.end_row();
            });

        ui.horizontal(|ui| {
            if widgets::ghost(ui, None, "Use output affixes", true).clicked() {
                state.reset_to_output_naming();
            }
            if widgets::ghost(ui, None, "Clear rules", true).clicked() {
                state.clear_rules();
            }
        });
        ui.add_space(6.0);

        if let Some(error) = &plan.field_error {
            ui.label(RichText::new(error).size(10.0).color(palette.danger));
        } else {
            let ready = plan.ready_count();
            let problems = plan.problem_count();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{ready} ready"))
                        .size(10.0)
                        .color(if ready > 0 {
                            palette.success
                        } else {
                            palette.text_muted
                        }),
                );
                ui.label(
                    RichText::new(format!("{problems} need attention"))
                        .size(10.0)
                        .color(if problems > 0 {
                            palette.danger
                        } else {
                            palette.text_muted
                        }),
                );
                if plan.unchanged > 0 {
                    ui.label(
                        RichText::new(format!("{} unchanged", plan.unchanged))
                            .size(10.0)
                            .color(palette.text_faint),
                    );
                }
            });
            ui.add_space(3.0);
            if plan.rows.is_empty() {
                ui.label(
                    RichText::new("No names change with these rules.")
                        .size(10.0)
                        .color(palette.text_muted),
                );
            } else {
                egui::ScrollArea::vertical()
                    .max_height(230.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for row in &plan.rows {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if row.is_output { "output" } else { "source" })
                                        .size(8.5)
                                        .color(if row.is_output {
                                            palette.info
                                        } else {
                                            palette.text_faint
                                        }),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&row.current_name)
                                            .family(egui::FontFamily::Monospace)
                                            .size(9.5)
                                            .color(palette.text_muted),
                                    )
                                    .truncate(),
                                );
                                ui.label(RichText::new("→").size(9.5).color(palette.text_faint));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&row.new_name)
                                            .family(egui::FontFamily::Monospace)
                                            .size(9.5)
                                            .color(if row.issue.is_some() {
                                                palette.danger
                                            } else {
                                                palette.text
                                            }),
                                    )
                                    .truncate(),
                                );
                            });
                            if let Some(issue) = &row.issue {
                                ui.label(RichText::new(issue).size(9.0).color(palette.danger));
                            }
                        }
                    });
            }
        }

        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Collisions are blocked. Delete or move the conflicting file first, or adjust the rules.",
            )
            .size(9.5)
            .color(palette.text_faint),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            widgets::aligned_right(ui, |ui| {
                if widgets::ghost(ui, None, "Cancel", true).clicked() {
                    cancel = true;
                }
                let ready = plan.ready_count();
                if widgets::primary(
                    ui,
                    Some(icons::CHECK),
                    format!("Rename {ready} file(s)"),
                    plan.can_apply(),
                )
                .clicked()
                {
                    apply = true;
                }
            });
        });
    });

    if apply {
        app.apply_bulk_rename(&state);
    } else if cancel {
        app.dialogs.bulk_rename = None;
    } else {
        app.dialogs.bulk_rename = Some(state);
    }
}
