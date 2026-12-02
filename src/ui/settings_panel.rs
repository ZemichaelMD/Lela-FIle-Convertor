use std::collections::HashSet;

use eframe::egui::{self, RichText};

use crate::app::{LelaApp, SettingsTab};
use crate::core::command;
use crate::core::model::{
    AudioMode, Container, Exists, ImageFormat, OutputSettings, RateMode, ResizeMode, SpeedPreset,
    SubtitleMode, VideoCodec,
};
use crate::core::presets::PresetCategory;
use crate::core::util;
use crate::ui::{icons, theme, widgets};

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(icons::TUNE)
                .family(icons::family())
                .size(14.0)
                .color(palette.accent_ink),
        );
        ui.label(
            RichText::new("Settings")
                .size(13.0)
                .strong()
                .color(palette.text),
        );
        widgets::aligned_right(ui, |ui| {
            if widgets::icon_button(ui, icons::CLOSE, "Hide settings").clicked() {
                app.settings.settings_open = false;
            }
        });
    });
    ui.add_space(4.0);

    let mut tab = app.tab;
    let options = [
        (SettingsTab::Images, "Photos", Some(icons::IMAGE)),
        (SettingsTab::Videos, "Videos", Some(icons::MOVIE)),
    ];
    if widgets::segmented(ui, &mut tab, &options) {
        app.tab = tab;
    }
    ui.add_space(2.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: 0,
                    right: 8,
                    top: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    match app.tab {
                        SettingsTab::Images => photos_tab(app, ui),
                        SettingsTab::Videos => videos_tab(app, ui),
                    }
                    ui.add_space(12.0);
                });
        });
}

fn presets_section(app: &mut LelaApp, ui: &mut egui::Ui, tab: PresetCategory) {
    let entries: Vec<(usize, String, String, PresetCategory)> = app
        .presets
        .iter()
        .enumerate()
        .map(|(index, preset)| {
            (
                index,
                preset.name.clone(),
                preset.summary(),
                preset.category,
            )
        })
        .collect();
    let active_photo = app.active_image_preset();
    let active_video = app.active_video_preset();
    let active = match tab {
        PresetCategory::Images => active_photo,
        _ => active_video,
    };
    let title = if tab == PresetCategory::Images {
        "Photo presets"
    } else {
        "Video presets"
    };
    let count = entries
        .iter()
        .filter(|(_, _, _, category)| *category == tab || *category == PresetCategory::Both)
        .count();
    let open = if tab == PresetCategory::Images {
        app.settings.photo_presets_open
    } else {
        app.settings.video_presets_open
    };
    let chevron = if open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    if widgets::ghost(ui, Some(chevron), format!("{title} ({count})"), true).clicked() {
        if tab == PresetCategory::Images {
            app.settings.photo_presets_open = !open;
        } else {
            app.settings.video_presets_open = !open;
        }
    }
    if !open {
        return;
    }

    let mut apply = None;
    let mut delete = None;
    let mut rename = None;
    for (index, name, summary, category) in entries {
        if !(category == tab || category == PresetCategory::Both) {
            continue;
        }
        let is_active = active == Some(index);
        preset_row(
            ui,
            index,
            &name,
            &summary,
            is_active,
            &mut apply,
            &mut delete,
            &mut rename,
        );
    }

    if widgets::ghost(
        ui,
        Some(icons::PLUS),
        if tab == PresetCategory::Images {
            "Save current photo settings"
        } else {
            "Save current video settings"
        },
        true,
    )
    .clicked()
    {
        app.dialogs.preset_category = tab;
        app.dialogs.preset_name = Some(if tab == PresetCategory::Images {
            "My photo preset".to_string()
        } else {
            "My video preset".to_string()
        });
    }
    if widgets::ghost(ui, Some(icons::RESTORE), "Restore built-in presets", true).clicked() {
        app.reset_presets();
    }

    if let Some(index) = apply {
        app.apply_preset(index);
    }
    if let Some(index) = delete {
        app.delete_preset(index);
    }
    if let Some(index) = rename
        && let Some(preset) = app.presets.get(index)
    {
        app.dialogs.rename_preset = Some((index, preset.name.clone()));
    }
}

#[allow(clippy::too_many_arguments)]
fn preset_row(
    ui: &mut egui::Ui,
    index: usize,
    name: &str,
    summary: &str,
    active: bool,
    apply: &mut Option<usize>,
    delete: &mut Option<usize>,
    rename: &mut Option<usize>,
) {
    let palette = theme::Palette::get(ui.ctx());
    egui::Frame::NONE
        .fill(palette.surface_alt)
        .stroke(egui::Stroke::new(1.0, palette.border))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_SM))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(RichText::new(name).size(11.5).strong().color(palette.text))
                        .truncate(),
                )
                .on_hover_text(summary);
                if active {
                    ui.add_space(2.0);
                    let _ = widgets::pill(ui, "Active", widgets::Tone::Accent);
                }
                widgets::aligned_right(ui, |ui| {
                    if !active && widgets::ghost(ui, Some(icons::CHECK), "Apply", true).clicked() {
                        *apply = Some(index);
                    }
                    let menu = ui.menu_button(
                        widgets::icon_family_text(icons::DOTS_HORIZONTAL, 14.0, palette.text_muted),
                        |ui| {
                            if !active && ui.button("Apply preset").clicked() {
                                *apply = Some(index);
                                ui.close();
                            }
                            if ui.button("Rename preset…").clicked() {
                                *rename = Some(index);
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Delete preset").clicked() {
                                *delete = Some(index);
                                ui.close();
                            }
                        },
                    );
                    menu.response.on_hover_text("Preset actions");
                });
            });
        })
        .response
        .context_menu(|ui| {
            if ui.button("Apply preset").clicked() {
                *apply = Some(index);
                ui.close();
            }
            if ui.button("Rename preset…").clicked() {
                *rename = Some(index);
                ui.close();
            }
            ui.separator();
            if ui.button("Delete preset").clicked() {
                *delete = Some(index);
                ui.close();
            }
        });
    ui.add_space(3.0);
}

fn photos_tab(app: &mut LelaApp, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = 4.0;
    presets_section(app, ui, PresetCategory::Images);
    theme::divider(ui);

    let preview_ext = app
        .settings
        .images
        .effective_format("jpg")
        .extension()
        .to_string();
    let images = &mut app.settings.images;
    let formats = [
        (ImageFormat::Keep, "Keep original"),
        (ImageFormat::Jpeg, "JPEG"),
        (ImageFormat::Png, "PNG"),
        (ImageFormat::WebP, "WebP"),
        (ImageFormat::Avif, "AVIF"),
    ];
    widgets::combo_row(
        ui,
        "Format",
        "HEIC/HEIF become JPEG; BMP/TIFF become PNG. Other formats are re-encoded in place.",
        "image_format",
        &mut images.target,
        &formats,
    );
    widgets::slider_field(
        ui,
        "Quality",
        "Lower values save space; 75–85 is a good web default.",
        &mut images.quality,
        1..=100,
        "%",
    );
    let modes = [
        (ResizeMode::None, "No resize"),
        (ResizeMode::LongEdge, "Fit long edge"),
        (ResizeMode::Width, "Fit width"),
        (ResizeMode::Height, "Fit height"),
        (ResizeMode::Percent, "Scale by percent"),
    ];
    widgets::combo_row(
        ui,
        "Resize",
        "Scales down only; smaller originals stay untouched.",
        "resize_mode",
        &mut images.resize.mode,
        &modes,
    );
    if images.resize.mode != ResizeMode::None {
        let percent = images.resize.mode == ResizeMode::Percent;
        ui.horizontal(|ui| {
            widgets::label_help(ui, "Size", "Maximum output size");
            widgets::aligned_right(ui, |ui| {
                ui.add(
                    egui::DragValue::new(&mut images.resize.value)
                        .range(if percent { 5..=100 } else { 16..=16384 })
                        .speed(if percent { 1 } else { 10 })
                        .suffix(if percent { " %" } else { " px" }),
                );
            });
        });
    }
    widgets::switch_row(
        ui,
        "Auto-orient",
        "Bakes EXIF orientation into the pixels before metadata is stripped",
        &mut images.auto_orient,
    );
    widgets::switch_row(
        ui,
        "Strip metadata",
        "Removes EXIF and GPS details from the output",
        &mut images.strip_metadata,
    );
    widgets::switch_row(
        ui,
        "Sharpen after downscale",
        "Applies light unsharp masking after resizing to keep downscaled images crisp",
        &mut images.sharpen,
    );
    widgets::switch_row(
        ui,
        "Keep only if smaller",
        "Skips same-format outputs that grow; format conversions always produce a file",
        &mut images.keep_only_if_smaller,
    );
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Min file size",
            "Skip images smaller than this; 0 disables the limit",
        );
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::DragValue::new(&mut images.min_file_kb)
                    .range(0..=2_000_000)
                    .speed(10)
                    .suffix(" KB"),
            );
        });
    });
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Min resolution",
            "Skip images whose longest side is below this; 0 disables the limit",
        );
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::DragValue::new(&mut images.min_long_edge)
                    .range(0..=20_000)
                    .speed(10)
                    .suffix(" px"),
            );
        });
    });

    theme::divider(ui);
    theme::section_label(ui, Some(icons::FOLDER), "Photo output");
    output_fields(ui, &mut images.output, "IMG_4021.jpg", &preview_ext);

    theme::divider(ui);
    theme::section_label(ui, Some(icons::SPEEDOMETER), "Performance");
    widgets::slider_field(
        ui,
        "Photo workers",
        "More workers speed up large photo batches",
        &mut app.settings.image_workers,
        1..=8,
        "",
    );
}

fn videos_tab(app: &mut LelaApp, ui: &mut egui::Ui) {
    let ffmpeg = app.ffmpeg.clone();
    let empty = HashSet::new();
    let encoders = ffmpeg
        .as_ref()
        .map(|ffmpeg| &ffmpeg.encoders)
        .unwrap_or(&empty);
    ui.spacing_mut().item_spacing.y = 4.0;
    presets_section(app, ui, PresetCategory::Videos);
    theme::divider(ui);

    let preview_ext = app
        .settings
        .videos
        .effective_container("mp4")
        .extension()
        .to_string();
    let video = &mut app.settings.videos;
    let containers = [
        (Container::Keep, "Keep original"),
        (Container::Mp4, "MP4"),
        (Container::Mkv, "MKV"),
        (Container::WebM, "WebM"),
    ];
    widgets::combo_row(
        ui,
        "Container",
        "MP4 plays everywhere; WebM is built for the web; MKV holds anything.",
        "video_container",
        &mut video.container,
        &containers,
    );
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Codec",
            "Hardware encoders are fast but usually produce larger files.",
        );
        widgets::aligned_right(ui, |ui| {
            egui::ComboBox::from_id_salt("video_codec")
                .width(136.0)
                .selected_text(video.codec.short_label())
                .show_ui(ui, |ui| {
                    for codec in [
                        VideoCodec::H264,
                        VideoCodec::H265,
                        VideoCodec::Av1,
                        VideoCodec::Vp9,
                        VideoCodec::H264Hw,
                        VideoCodec::H265Hw,
                    ] {
                        if codec.is_hardware() && !cfg!(target_os = "macos") {
                            continue;
                        }
                        let available = command::codec_available(codec, encoders);
                        ui.add_enabled_ui(available, |ui| {
                            if ui
                                .selectable_label(video.codec == codec, codec.short_label())
                                .clicked()
                            {
                                video.codec = codec;
                                ui.close();
                            }
                        });
                    }
                });
        });
    });

    let rates = [
        (RateMode::Crf, "Quality (CRF)"),
        (RateMode::Bitrate, "Average bitrate"),
        (RateMode::TargetSize, "Target file size"),
    ];
    widgets::combo_row(
        ui,
        "Mode",
        "Target file size uses a two-pass encode.",
        "rate_mode",
        &mut video.rate_mode,
        &rates,
    );
    match video.rate_mode {
        RateMode::Crf => {
            widgets::slider_field(
                ui,
                "Quality",
                "Lower means better quality and larger files.",
                &mut video.crf,
                14..=40,
                "",
            );
        }
        RateMode::Bitrate => {
            ui.horizontal(|ui| {
                widgets::label_help(ui, "Bitrate", "Average video bitrate");
                widgets::aligned_right(ui, |ui| {
                    ui.add(
                        egui::DragValue::new(&mut video.bitrate_kbps)
                            .range(100..=100_000)
                            .speed(50)
                            .suffix(" kbps"),
                    );
                });
            });
        }
        RateMode::TargetSize => {
            ui.horizontal(|ui| {
                widgets::label_help(ui, "Target size", "Aim for this file size");
                widgets::aligned_right(ui, |ui| {
                    ui.add(
                        egui::DragValue::new(&mut video.target_mib)
                            .range(0.2..=500.0)
                            .speed(0.1)
                            .suffix(" MB"),
                    );
                });
            });
        }
    }

    let speeds = [
        (SpeedPreset::Fastest, "Fastest"),
        (SpeedPreset::Fast, "Fast"),
        (SpeedPreset::Medium, "Balanced"),
        (SpeedPreset::Slow, "Slow"),
        (SpeedPreset::Slowest, "Slowest"),
    ];
    widgets::combo_row(
        ui,
        "Speed",
        "Slower presets usually produce smaller files.",
        "speed_preset",
        &mut video.speed,
        &speeds,
    );
    let heights = [
        (None, "Original"),
        (Some(2160_u32), "2160p"),
        (Some(1440), "1440p"),
        (Some(1080), "1080p"),
        (Some(720), "720p"),
        (Some(480), "480p"),
    ];
    widgets::combo_row(
        ui,
        "Max height",
        "Scales down only; never upscales.",
        "max_height",
        &mut video.max_height,
        &heights,
    );
    let fps_options = [
        (None, "Original"),
        (Some(60_u32), "60 fps"),
        (Some(30), "30 fps"),
        (Some(24), "24 fps"),
        (Some(15), "15 fps"),
    ];
    widgets::combo_row(
        ui,
        "Max FPS",
        "Caps the frame rate.",
        "fps_cap",
        &mut video.fps_cap,
        &fps_options,
    );

    let audio_modes = [
        (AudioMode::Copy, "Copy original"),
        (AudioMode::Aac, "AAC"),
        (AudioMode::Opus, "Opus"),
        (AudioMode::None, "Remove audio"),
    ];
    widgets::combo_row(
        ui,
        "Audio",
        "Copy keeps the original track when the container supports it.",
        "audio_mode",
        &mut video.audio,
        &audio_modes,
    );
    if matches!(video.audio, AudioMode::Aac | AudioMode::Opus) {
        ui.horizontal(|ui| {
            widgets::label_help(ui, "Audio bitrate", "Higher means better quality");
            widgets::aligned_right(ui, |ui| {
                ui.add(
                    egui::DragValue::new(&mut video.audio_bitrate_kbps)
                        .range(32..=512)
                        .speed(8)
                        .suffix(" kbps"),
                );
            });
        });
    }
    let subtitle_modes = [
        (SubtitleMode::Strip, "Strip"),
        (SubtitleMode::Keep, "Keep tracks"),
        (SubtitleMode::BurnIn, "Burn in"),
    ];
    widgets::combo_row(
        ui,
        "Subtitles",
        "Keep copies embedded subtitle tracks; burn-in renders text subtitles into the picture.",
        "subtitle_mode",
        &mut video.subtitle_mode,
        &subtitle_modes,
    );
    widgets::switch_row(
        ui,
        "Strip metadata",
        "Drops camera and location metadata",
        &mut video.strip_metadata,
    );
    widgets::switch_row(
        ui,
        "Keep only if smaller",
        "Skips same-format outputs that grow; format conversions always produce a file",
        &mut video.keep_only_if_smaller,
    );
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Min file size",
            "Skip videos smaller than this; 0 disables the limit",
        );
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::DragValue::new(&mut video.min_file_kb)
                    .range(0..=10_000_000)
                    .speed(100)
                    .suffix(" KB"),
            );
        });
    });
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Min duration",
            "Skip videos shorter than this; 0 disables the limit",
        );
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::DragValue::new(&mut video.min_duration_s)
                    .range(0..=86_400)
                    .speed(1)
                    .suffix(" s"),
            );
        });
    });

    theme::divider(ui);
    theme::section_label(ui, Some(icons::FOLDER), "Video output");
    output_fields(ui, &mut video.output, "clip-720p.mp4", &preview_ext);
    widgets::switch_row(
        ui,
        "Web faststart",
        "Moves the MP4 index to the front for quick browser playback",
        &mut video.faststart,
    );

    theme::divider(ui);
    theme::section_label(ui, Some(icons::SPEEDOMETER), "Performance");
    widgets::slider_field(
        ui,
        "Video workers",
        "Video encoders already use every core",
        &mut app.settings.video_workers,
        1..=4,
        "",
    );

    let normalized = command::normalize_video(video, encoders);
    if !normalized.warnings.is_empty() {
        ui.add_space(4.0);
        for warning in &normalized.warnings {
            widgets::alert(
                ui,
                icons::ALERT,
                "Adjusted for compatibility",
                warning,
                widgets::Tone::Warning,
            );
            ui.add_space(3.0);
        }
    }
    if normalized.settings != *video {
        *video = normalized.settings;
    }
}

fn naming_preview(output: &OutputSettings, source: &str, target_ext: &str) -> String {
    let source_path = std::path::Path::new(source);
    let source_stem = source_path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let prefix = util::sanitize_suffix(&output.prefix);
    let suffix = util::sanitize_suffix(&output.suffix);
    let mut target_stem = source_stem;
    if !prefix.is_empty() && !target_stem.starts_with(&prefix) {
        target_stem = format!("{prefix}{target_stem}");
    }
    if !suffix.is_empty() && !target_stem.ends_with(&suffix) {
        target_stem = format!("{target_stem}{suffix}");
    }
    let file = format!("{target_stem}.{target_ext}");
    let subfolder = util::sanitize_subfolder_text(&output.subfolder);
    let target = if subfolder.is_empty() {
        file
    } else {
        format!("{subfolder}/{file}")
    };
    format!("{source} → {target}")
}

fn output_fields(
    ui: &mut egui::Ui,
    output: &mut OutputSettings,
    sample_source: &str,
    target_ext: &str,
) {
    let palette = theme::Palette::get(ui.ctx());
    let mut destination = if output.custom_dir.is_some() { 1_u8 } else { 0 };
    let changed = widgets::combo_row(
        ui,
        "Location",
        "Write outputs next to the originals or into a folder you choose.",
        "destination",
        &mut destination,
        &[(0, "Next to originals"), (1, "Custom folder")],
    );
    if changed {
        if destination == 1 {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Choose an output folder")
                .pick_folder()
            {
                output.custom_dir = Some(folder);
            }
        } else {
            output.custom_dir = None;
        }
    }
    if let Some(folder) = output.custom_dir.clone() {
        theme::muted_frame(palette).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icons::FOLDER_OUTLINE)
                        .family(icons::family())
                        .size(13.0)
                        .color(palette.text_muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(folder.display().to_string())
                            .size(9.0)
                            .color(palette.text_muted),
                    )
                    .truncate(),
                )
                .on_hover_text(folder.display().to_string());
                widgets::aligned_right(ui, |ui| {
                    if widgets::icon_button_sized(ui, icons::CLOSE, "Use source folder", 22.0)
                        .clicked()
                    {
                        output.custom_dir = None;
                    }
                });
            });
        });
    }

    ui.horizontal(|ui| {
        widgets::label_help(ui, "Subfolder", "Optional folder inside the destination");
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut output.subfolder)
                    .hint_text("converted")
                    .desired_width(136.0),
            );
        });
    });
    ui.horizontal(|ui| {
        widgets::label_help(ui, "Prefix", "Added before the original file name");
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut output.prefix)
                    .hint_text("web_")
                    .desired_width(136.0),
            );
        });
    });
    ui.horizontal(|ui| {
        widgets::label_help(ui, "Suffix", "Added before the new extension");
        widgets::aligned_right(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut output.suffix)
                    .hint_text("_min")
                    .desired_width(136.0),
            );
        });
    });
    let preview = naming_preview(output, sample_source, target_ext);
    theme::muted_frame(palette).show(ui, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(preview)
                    .family(egui::FontFamily::Monospace)
                    .size(9.0)
                    .color(palette.text_muted),
            )
            .wrap(),
        )
        .on_hover_text("Live filename preview");
    });
    widgets::switch_row(
        ui,
        "Mirror folders",
        "Recreate subfolders inside the destination",
        &mut output.preserve_structure,
    );
    let exists = [
        (Exists::Skip, "Skip"),
        (Exists::Overwrite, "Overwrite"),
        (Exists::Rename, "Auto-rename"),
    ];
    widgets::combo_row(
        ui,
        "If a file exists",
        "Auto-rename appends -1, -2, and so on.",
        "exists_policy",
        &mut output.on_exists,
        &exists,
    );
    widgets::switch_row_danger(
        ui,
        "Delete originals after success",
        "Asks for confirmation before the batch, then permanently removes each source after its output is written",
        &mut output.delete_original,
    );
    if output.delete_original {
        widgets::switch_row(
            ui,
            "Reuse original names when deleting",
            "After a source is deleted, rename its output to the original base name when possible",
            &mut output.reuse_original_name,
        );
    } else {
        output.reuse_original_name = false;
        let mut off = false;
        ui.horizontal(|ui| {
            widgets::label_help_colored(
                ui,
                "Reuse original names when deleting",
                "Enable Delete originals after success to use original output names",
                palette.text_faint,
                palette.text_faint,
            );
            widgets::aligned_right(ui, |ui| {
                ui.add_enabled_ui(false, |ui| {
                    widgets::switch(ui, &mut off);
                });
            });
        })
        .response
        .on_hover_text("Enable Delete originals after success first");
    }
    let timestamps = widgets::switch_row(
        ui,
        "Preserve file timestamps",
        "Copies created/modified dates onto outputs; creation-time preservation is best-effort on macOS",
        &mut output.preserve_timestamps,
    );
    let _ = timestamps;
    if util::sanitize_suffix(&output.prefix).is_empty()
        && util::sanitize_suffix(&output.suffix).is_empty()
        && output.custom_dir.is_none()
    {
        widgets::alert(
            ui,
            icons::ALERT,
            "Empty file name",
            "Same-format outputs could overwrite the source.",
            widgets::Tone::Warning,
        );
    }
}
