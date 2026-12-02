use eframe::egui::{
    self, Align, CornerRadius, Layout, Rect, RichText, Sense, Stroke, StrokeKind, UiBuilder, Vec2,
};

use crate::app::LelaApp;
use crate::core::model::{CropRect, JobStatus, MediaEdits, MediaKind, MediaMeta};
use crate::core::util;
use crate::ui::{icons, theme, widgets};

struct Snapshot {
    id: u64,
    path: std::path::PathBuf,
    name: String,
    parent: String,
    kind: MediaKind,
    in_size: u64,
    meta: MediaMeta,
    edits: MediaEdits,
    has_edits: bool,
    status: JobStatus,
    planned: std::path::PathBuf,
    out_path: Option<std::path::PathBuf>,
    selected: bool,
}

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    let full = ui.max_rect();
    inspector_resizer(app, ui, full, &palette);
    let content = full.shrink2(Vec2::new(12.0, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Min)),
        |ui| inspector_body(app, ui),
    );
}

fn inspector_body(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Inspector")
                .size(13.0)
                .strong()
                .color(palette.text),
        );
        widgets::aligned_right(ui, |ui| {
            if widgets::icon_button(ui, icons::CLOSE, "Hide inspector").clicked() {
                app.settings.show_details = false;
            }
        });
    });
    ui.add_space(4.0);
    widgets::separator_horizontal(ui);
    ui.add_space(2.0);

    let Some(id) = app.selected_id else {
        empty(app, ui);
        return;
    };
    let Some(index) = app.files.iter().position(|file| file.id == id) else {
        app.selected_id = None;
        empty(app, ui);
        return;
    };

    let snapshot = {
        let file = &app.files[index];
        Snapshot {
            id: file.id,
            path: file.path.clone(),
            name: file.display_name(),
            parent: file
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            kind: file.kind,
            in_size: file.in_size,
            meta: file.meta.clone().unwrap_or_default(),
            edits: app.draft_for(&file.path),
            has_edits: app.has_edits(&file.path),
            status: file.status.clone(),
            planned: app.planned_out_path(file),
            out_path: file.out_path.clone(),
            selected: file.selected,
        }
    };

    app.thumbs.request(
        snapshot.id,
        &snapshot.path,
        snapshot.kind,
        app.ffmpeg.clone(),
    );
    let image_texture = (snapshot.kind == MediaKind::Image)
        .then(|| {
            app.thumbs
                .rotated_texture(ui.ctx(), snapshot.id, snapshot.edits.image.rotation_deg)
        })
        .flatten();
    let video_poster = (snapshot.kind == MediaKind::Video)
        .then(|| app.thumbs.texture(snapshot.id).cloned())
        .flatten();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(4.0);
            let content_width = (ui.available_width() - 8.0).max(120.0);
            ui.set_max_width(content_width);
            let width = ui.available_width().min(560.0);
            let preview_height = (width * 0.52).clamp(100.0, 260.0);
            if snapshot.kind == MediaKind::Video {
                app.video_preview
                    .ui(ui, &snapshot.path, video_poster.as_ref());
            } else {
                image_preview(
                    ui,
                    &snapshot,
                    image_texture.as_ref(),
                    width,
                    preview_height,
                    &palette,
                );
            }

            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(&snapshot.name)
                        .size(13.0)
                        .strong()
                        .color(palette.text),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&snapshot.parent)
                        .size(9.0)
                        .color(palette.text_faint),
                )
                .truncate(),
            )
            .on_hover_text(snapshot.path.display().to_string());

            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let _ = widgets::pill(ui, snapshot.kind.label(), widgets::Tone::Neutral);
                if let Some(resolution) = snapshot.meta.resolution() {
                    let _ = widgets::pill(ui, resolution, widgets::Tone::Neutral);
                }
                if let Some(duration) = snapshot.meta.duration_s {
                    let _ =
                        widgets::pill(ui, util::format_duration(duration), widgets::Tone::Neutral);
                }
                let _ = widgets::pill(
                    ui,
                    util::format_bytes(snapshot.in_size),
                    widgets::Tone::Neutral,
                );
                if snapshot.has_edits {
                    let _ = widgets::pill_icon(ui, icons::PENCIL, "Edited", widgets::Tone::Accent);
                }
            });
            if let Some(details) = technical_details(&snapshot.meta) {
                ui.add_space(2.0);
                ui.label(RichText::new(details).size(9.0).color(palette.text_faint));
            }

            ui.add_space(1.0);
            theme::divider(ui);

            let mut edits = snapshot.edits.clone();
            theme::section_label(ui, Some(icons::TUNE), "Edits");
            if snapshot.kind == MediaKind::Image {
                image_edits_ui(ui, &mut edits);
            } else {
                video_edits_ui(ui, &mut edits, snapshot.meta.duration_s, &palette);
            }
            let normalized = edits.normalized();
            if normalized != snapshot.edits {
                *app.draft_mut(&snapshot.path) = normalized;
            }

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                if widgets::secondary(ui, Some(icons::CHECK), "Save draft", true).clicked() {
                    app.save_edits(&snapshot.path);
                }
                if widgets::ghost(ui, Some(icons::RESTORE), "Reset edits", snapshot.has_edits)
                    .clicked()
                {
                    app.reset_edits(&snapshot.path);
                }
            });

            theme::divider(ui);
            theme::section_label(ui, Some(icons::TRAY_DOWN), "Output");
            theme::muted_frame(palette).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(snapshot.planned.display().to_string())
                            .family(egui::FontFamily::Monospace)
                            .size(9.0)
                            .color(palette.text_muted),
                    )
                    .wrap(),
                );
            });
            ui.add_space(2.0);
            status_ui(ui, &snapshot);

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                let has_output = snapshot.out_path.as_ref().is_some_and(|path| path.exists());
                if widgets::secondary(ui, Some(icons::OPEN_IN_NEW), "Reveal output", has_output)
                    .clicked()
                    && let Some(path) = &snapshot.out_path
                {
                    util::reveal_path(path);
                }
                if widgets::ghost(ui, Some(icons::FOLDER), "Reveal source", true).clicked() {
                    util::reveal_path(&snapshot.path);
                }
            });

            ui.add_space(4.0);
            let mut included = snapshot.selected;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Include in batch")
                        .size(11.0)
                        .color(palette.text),
                )
                .on_hover_text("Unchecked files stay in the list untouched");
                widgets::aligned_right(ui, |ui| {
                    if widgets::switch(ui, &mut included)
                        && let Some(file) = app.item_mut(snapshot.id)
                    {
                        file.selected = included;
                    }
                });
            });

            ui.add_space(4.0);
            if widgets::danger_ghost(
                ui,
                Some(icons::TRASH),
                "Remove from list",
                !app.is_running(),
            )
            .clicked()
            {
                app.remove_file(snapshot.id);
            }
            ui.add_space(12.0);
        });
}

fn inspector_resizer(app: &mut LelaApp, ui: &mut egui::Ui, full: Rect, palette: &theme::Palette) {
    let strip = Rect::from_min_size(full.min, Vec2::new(10.0, full.height()));
    let response = ui.interact(
        strip,
        ui.make_persistent_id("inspector_resizer"),
        Sense::drag(),
    );
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let line = Rect::from_center_size(
        egui::pos2(strip.left() + 1.0, full.center().y),
        Vec2::new(if active { 2.0 } else { 1.0 }, full.height()),
    );
    ui.painter().rect_filled(
        line,
        0,
        if active {
            palette.accent
        } else {
            palette.border_strong
        },
    );
    if response.dragged() {
        app.settings.inspector_width =
            (app.settings.inspector_width - response.drag_delta().x).clamp(280.0, 760.0);
    }
    response.on_hover_text("Drag to resize the inspector");
}

fn image_preview(
    ui: &mut egui::Ui,
    snapshot: &Snapshot,
    texture: Option<&egui::TextureHandle>,
    width: f32,
    height: f32,
    palette: &theme::Palette,
) {
    let Some(texture) = texture else {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), palette.surface_alt);
        let glyph = widgets::kind_icon(snapshot.kind);
        let galley = ui.painter().layout_no_wrap(
            glyph.to_string(),
            egui::FontId::new(24.0, icons::family()),
            palette.text_faint,
        );
        ui.painter().galley(
            egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            palette.text_faint,
        );
        return;
    };
    let response = ui.add(
        egui::Image::new(texture)
            .max_size(Vec2::new(width, height))
            .corner_radius(8.0),
    );
    if let Some(crop) = snapshot.edits.image.crop {
        crop_overlay(ui, response.rect, crop.clamped(), palette);
    }
}

fn crop_overlay(ui: &egui::Ui, rect: Rect, crop: CropRect, palette: &theme::Palette) {
    let crop_rect = Rect::from_min_max(
        egui::pos2(
            rect.left() + rect.width() * crop.x,
            rect.top() + rect.height() * crop.y,
        ),
        egui::pos2(
            rect.left() + rect.width() * (crop.x + crop.w),
            rect.top() + rect.height() * (crop.y + crop.h),
        ),
    );
    let mask = egui::Color32::from_black_alpha(135);
    let painter = ui.painter();
    painter.rect_filled(
        Rect::from_min_max(rect.min, egui::pos2(rect.right(), crop_rect.top())),
        0,
        mask,
    );
    painter.rect_filled(
        Rect::from_min_max(egui::pos2(rect.left(), crop_rect.bottom()), rect.max),
        0,
        mask,
    );
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(rect.left(), crop_rect.top()),
            egui::pos2(crop_rect.left(), crop_rect.bottom()),
        ),
        0,
        mask,
    );
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(crop_rect.right(), crop_rect.top()),
            egui::pos2(rect.right(), crop_rect.bottom()),
        ),
        0,
        mask,
    );
    painter.rect_stroke(
        crop_rect,
        0,
        Stroke::new(1.5, palette.accent),
        StrokeKind::Inside,
    );
    for corner in [
        crop_rect.left_top(),
        crop_rect.right_top(),
        crop_rect.left_bottom(),
        crop_rect.right_bottom(),
    ] {
        painter.rect_filled(
            Rect::from_center_size(corner, Vec2::splat(5.0)),
            1,
            palette.accent,
        );
    }
}

fn image_edits_ui(ui: &mut egui::Ui, edits: &mut MediaEdits) {
    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Rotation",
            "Click to rotate the preview and output 90° clockwise.",
        );
        widgets::aligned_right(ui, |ui| {
            ui.label(
                RichText::new(format!("{}°", edits.image.rotation_deg % 360))
                    .family(egui::FontFamily::Monospace)
                    .size(9.0)
                    .color(theme::Palette::get(ui.ctx()).text_faint),
            );
            let button = widgets::secondary(ui, Some(icons::ROTATE_RIGHT), "Rotate 90°", true);
            if button.clicked() {
                edits.image.rotation_deg = (edits.image.rotation_deg + 90) % 360;
                ui.ctx().request_repaint();
            }
        });
    });

    ui.horizontal(|ui| {
        widgets::label_help(
            ui,
            "Crop",
            "Crop the rotated image; the preview shows the crop area.",
        );
        widgets::aligned_right(ui, |ui| {
            if edits.image.crop.is_some() {
                if widgets::icon_button_sized(ui, icons::CLOSE, "Remove crop", 22.0).clicked() {
                    edits.image.crop = None;
                }
            } else if widgets::secondary(ui, Some(icons::CROP), "Add crop", true).clicked() {
                edits.image.crop = Some(CropRect::default());
            }
        });
    });
    if let Some(mut crop) = edits.image.crop {
        let mut percent_x = crop.x * 100.0;
        let mut percent_y = crop.y * 100.0;
        let mut percent_w = crop.w * 100.0;
        let mut percent_h = crop.h * 100.0;
        let changed = ui
            .horizontal(|ui| {
                let changed = percent_field(ui, "X", &mut percent_x);
                let changed = percent_field(ui, "Y", &mut percent_y) || changed;
                let changed = percent_field(ui, "W", &mut percent_w) || changed;
                percent_field(ui, "H", &mut percent_h) || changed
            })
            .inner;
        if changed {
            crop.x = percent_x / 100.0;
            crop.y = percent_y / 100.0;
            crop.w = percent_w / 100.0;
            crop.h = percent_h / 100.0;
            edits.image.crop = Some(crop.clamped());
        }
    }
}

fn percent_field(ui: &mut egui::Ui, label: &str, value: &mut f32) -> bool {
    ui.label(
        RichText::new(label)
            .size(9.0)
            .color(theme::Palette::get(ui.ctx()).text_faint),
    );
    let mut changed = false;
    let response = ui.add(
        egui::DragValue::new(value)
            .range(2.0..=100.0)
            .speed(1.0)
            .suffix("%")
            .max_decimals(0),
    );
    changed |= response.changed();
    changed
}

fn video_edits_ui(
    ui: &mut egui::Ui,
    edits: &mut MediaEdits,
    duration: Option<f64>,
    palette: &theme::Palette,
) {
    if let Some(duration) = duration.filter(|duration| *duration > 0.0) {
        let mut start = edits.video.start().clamp(0.0, (duration - 0.05).max(0.0));
        let mut end = edits.video.end(duration).clamp(start + 0.05, duration);
        ui.horizontal(|ui| {
            widgets::label_help(ui, "Trim start", "Applied to the output before encoding.");
            widgets::aligned_right(ui, |ui| {
                let response = ui.add(
                    egui::DragValue::new(&mut start)
                        .range(0.0..=(duration - 0.05).max(0.0))
                        .speed(0.05)
                        .max_decimals(2)
                        .suffix(" s"),
                );
                if response.changed() && start + 0.05 > end {
                    end = start + 0.05;
                }
            });
        });
        ui.horizontal(|ui| {
            widgets::label_help(
                ui,
                "Trim end",
                "The trimmed clip is encoded at its new duration.",
            );
            widgets::aligned_right(ui, |ui| {
                let response = ui.add(
                    egui::DragValue::new(&mut end)
                        .range((start + 0.05).min(duration)..=duration)
                        .speed(0.05)
                        .max_decimals(2)
                        .suffix(" s"),
                );
                if response.changed() && end < start + 0.05 {
                    start = (end - 0.05).max(0.0);
                }
            });
        });
        let start = start.clamp(0.0, duration);
        let end = end.clamp(start, duration);
        edits.video.trim_start_s = if start <= 0.001 { None } else { Some(start) };
        edits.video.trim_end_s = if end >= duration - 0.001 {
            None
        } else {
            Some(end)
        };
        trim_bar(ui, start, end, duration, palette);
        if edits.video.is_edited() {
            ui.add_space(2.0);
            if widgets::ghost(ui, Some(icons::RESTORE), "Reset trim", true).clicked() {
                edits.video.trim_start_s = None;
                edits.video.trim_end_s = None;
            }
        }
    } else {
        ui.horizontal(|ui| {
            widgets::label_help(ui, "Trim", "Video duration is still being read.");
            widgets::aligned_right(ui, |ui| {
                ui.label(RichText::new("—").size(10.0).color(palette.text_faint));
            });
        });
    }
}

fn trim_bar(ui: &mut egui::Ui, start: f64, end: f64, duration: f64, palette: &theme::Palette) {
    ui.add_space(2.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 12.0), Sense::hover());
    let bar = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 4.0));
    let painter = ui.painter();
    painter.rect_filled(bar, CornerRadius::same(1), palette.border_strong);
    let left = bar.left() + bar.width() * (start / duration).clamp(0.0, 1.0) as f32;
    let right = bar.left() + bar.width() * (end / duration).clamp(0.0, 1.0) as f32;
    painter.rect_filled(
        Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(right, bar.bottom())),
        CornerRadius::same(1),
        palette.accent,
    );
    for x in [left, right] {
        painter.circle_filled(egui::pos2(x, bar.center().y), 4.0, palette.surface);
        painter.circle_stroke(
            egui::pos2(x, bar.center().y),
            4.0,
            Stroke::new(1.0, palette.accent),
        );
    }
}

fn technical_details(meta: &MediaMeta) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(fps) = meta.fps {
        parts.push(format!("{fps:.2} fps"));
    }
    if let Some(codec) = &meta.video_codec {
        parts.push(codec.clone());
    }
    if let Some(codec) = &meta.audio_codec {
        let bitrate = meta
            .audio_bitrate_kbps
            .map(|bitrate| format!(" {bitrate} kbps"))
            .unwrap_or_default();
        parts.push(format!("{codec}{bitrate}"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn status_ui(ui: &mut egui::Ui, snapshot: &Snapshot) {
    match &snapshot.status {
        JobStatus::Done { out_size } => {
            let savings = util::savings_percent(snapshot.in_size, *out_size);
            ui.horizontal(|ui| {
                let _ = widgets::pill_icon(
                    ui,
                    icons::CHECK_CIRCLE,
                    format!("{} saved", util::format_bytes(*out_size)),
                    widgets::Tone::Success,
                );
                let _ = widgets::pill(ui, format!("{savings:.0}% smaller"), widgets::Tone::Success);
            });
        }
        JobStatus::Failed { error } => {
            widgets::alert(
                ui,
                icons::ALERT_CIRCLE,
                "Conversion failed",
                error,
                widgets::Tone::Danger,
            );
            if widgets::ghost(ui, Some(icons::CONTENT_COPY), "Copy error", true).clicked() {
                ui.ctx().copy_text(error.clone());
            }
        }
        JobStatus::Skipped { reason } => {
            widgets::alert(ui, icons::ALERT, "Skipped", reason, widgets::Tone::Warning);
        }
        JobStatus::Running {
            progress,
            speed,
            pass,
        } => {
            widgets::progress_bar(ui, *progress, ui.available_width());
            let speed_text = util::format_speed(*speed);
            theme::helper(
                ui,
                format!(
                    "Pass {pass}{}{}",
                    if speed_text.is_empty() { "" } else { " · " },
                    speed_text
                ),
            );
        }
        JobStatus::Queued => {
            let _ = widgets::pill(ui, "Queued", widgets::Tone::Accent);
        }
        JobStatus::Cancelled => {
            let _ = widgets::pill(ui, "Cancelled", widgets::Tone::Neutral);
        }
        JobStatus::Pending => {
            let _ = widgets::pill(ui, "Ready", widgets::Tone::Neutral);
        }
    }
}

fn empty(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    let stats = app.stats();
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        widgets::centered_icon(ui, icons::IMAGE_OUTLINE, 34.0, palette.text_faint);
        ui.add_space(8.0);
        ui.label(
            RichText::new("Nothing selected")
                .size(13.0)
                .strong()
                .color(palette.text),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Select a file to inspect and edit it.")
                .size(10.5)
                .color(palette.text_muted),
        );
    });
    ui.add_space(16.0);
    theme::muted_frame(palette).show(ui, |ui| {
        widgets::key_value(ui, "Files", &app.files.len().to_string());
        widgets::key_value(ui, "Included", &stats.selected.to_string());
        widgets::key_value(ui, "Batch size", &util::format_bytes(stats.selected_size));
        if stats.done > 0 {
            widgets::key_value(
                ui,
                "Saved",
                &format!(
                    "{} ({:.0}%)",
                    util::format_bytes(stats.saved),
                    stats.saved_percent()
                ),
            );
        }
    });
}
