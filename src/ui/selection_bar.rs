use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke, StrokeKind, Vec2};

use crate::app::{KindFilter, LelaApp, StatusFilter};
use crate::core::model::ViewMode;
use crate::ui::{icons, theme, widgets};

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    if app.files.is_empty() {
        return;
    }
    let palette = theme::Palette::get(ui.ctx());

    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let search_width = (ui.available_width() * 0.45).clamp(140.0, 320.0);
        search_field(app, ui, search_width);
        widgets::separator_vertical(ui);
        let mut recursive = app.settings.recursive;
        widgets::switch(ui, &mut recursive);
        ui.label(
            RichText::new("Subfolders")
                .size(10.5)
                .color(palette.text_muted),
        )
        .on_hover_text("Scan nested folders when opening or adding a folder");
        if recursive != app.settings.recursive {
            app.settings.recursive = recursive;
            if !app.scan_roots.is_empty() {
                app.rescan();
            }
        }

        widgets::aligned_right(ui, |ui| {
            let grid_tint =
                (app.settings.view_mode == ViewMode::Grid).then_some(palette.accent_ink);
            if widgets::icon_button_tinted(ui, icons::VIEW_GRID, "Grid view", grid_tint, true, 24.0)
                .clicked()
            {
                app.settings.view_mode = ViewMode::Grid;
            }
            let list_tint =
                (app.settings.view_mode == ViewMode::List).then_some(palette.accent_ink);
            if widgets::icon_button_tinted(ui, icons::VIEW_LIST, "List view", list_tint, true, 24.0)
                .clicked()
            {
                app.settings.view_mode = ViewMode::List;
            }
            widgets::separator_vertical(ui);
            let inspector_tint = app.settings.show_details.then_some(palette.accent_ink);
            if widgets::icon_button_tinted(
                ui,
                icons::SIDEBAR_RIGHT,
                if app.settings.show_details {
                    "Hide inspector"
                } else {
                    "Show inspector"
                },
                inspector_tint,
                true,
                24.0,
            )
            .clicked()
            {
                app.settings.show_details = !app.settings.show_details;
            }
        });
    });
    ui.add_space(3.0);

    ui.horizontal(|ui| {
        let kind_icon = match app.filter {
            KindFilter::All => icons::IMAGE_MULTIPLE,
            KindFilter::Images => icons::IMAGE,
            KindFilter::Videos => icons::MOVIE,
        };
        ui.label(
            RichText::new(kind_icon)
                .family(icons::family())
                .size(13.0)
                .color(palette.text_muted),
        );
        let kinds = [
            (KindFilter::All, "All media"),
            (KindFilter::Images, "Photos"),
            (KindFilter::Videos, "Videos"),
        ];
        widgets::combo(ui, "kind_filter", &mut app.filter, &kinds, 96.0);

        let status_icon = match app.status_filter {
            StatusFilter::Ready => icons::CLOCK,
            StatusFilter::Queued => icons::CLOCK,
            StatusFilter::Running => icons::PLAY,
            StatusFilter::Done => icons::CHECK_CIRCLE,
            StatusFilter::Issues => icons::ALERT_CIRCLE,
            StatusFilter::All => icons::FILTER,
        };
        ui.label(
            RichText::new(status_icon)
                .family(icons::family())
                .size(13.0)
                .color(palette.text_muted),
        );
        let statuses = [
            (StatusFilter::All, "Any status"),
            (StatusFilter::Ready, "Ready"),
            (StatusFilter::Queued, "Queued"),
            (StatusFilter::Running, "Converting"),
            (StatusFilter::Done, "Done"),
            (StatusFilter::Issues, "Issues"),
        ];
        widgets::combo(
            ui,
            "status_filter",
            &mut app.status_filter,
            &statuses,
            104.0,
        );
        if (app.filter != KindFilter::All || app.status_filter != StatusFilter::All)
            && widgets::icon_button(ui, icons::CLOSE, "Clear filters").clicked()
        {
            app.clear_list_filters();
        }

        let flagged: Vec<u64> = app
            .files
            .iter()
            .filter(|file| app.looks_like_output(file) && !file.allow_reconvert)
            .map(|file| file.id)
            .collect();
        if !flagged.is_empty() {
            let tip = format!(
                "Review {} output-looking file(s); they are skipped unless explicitly allowed",
                flagged.len()
            );
            if widgets::icon_button_tinted(
                ui,
                icons::ALERT,
                &tip,
                Some(palette.warning),
                true,
                24.0,
            )
            .clicked()
            {
                app.dialogs.review_outputs = Some(flagged);
            }
        }

        widgets::aligned_right(ui, |ui| {
            let marking = ui.menu_button(
                RichText::new("Marking ▾").size(10.5).color(palette.info),
                |ui| {
                    if ui.button("Mark filtered").clicked() {
                        app.set_all_marked(true);
                        ui.close();
                    }
                    if ui.button("Unmark filtered").clicked() {
                        app.set_all_marked(false);
                        ui.close();
                    }
                    if ui.button("Invert marks").clicked() {
                        app.invert_marks_visible();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Merge marked into selection").clicked() {
                        app.merge_marked_into_selection();
                        ui.close();
                    }
                    if ui.button("Replace selection with marked").clicked() {
                        app.select_marked_visible();
                        ui.close();
                    }
                },
            );
            marking
                .response
                .on_hover_text("Blue marks are a separate bulk-action highlight");
            let selection = ui.menu_button(
                RichText::new("Selection ▾")
                    .size(10.5)
                    .color(palette.accent),
                |ui| {
                    if ui.button("Select filtered").clicked() {
                        app.set_all_selected(true);
                        ui.close();
                    }
                    if ui.button("Deselect filtered").clicked() {
                        app.set_all_selected(false);
                        ui.close();
                    }
                    if ui.button("Invert filtered").clicked() {
                        app.invert_selection();
                        ui.close();
                    }
                },
            );
            selection
                .response
                .on_hover_text("Amber selection is what the batch converts");
            widgets::separator_vertical(ui);
            let selected = app.selected_visible_count();
            let remove = widgets::danger_ghost(
                ui,
                Some(icons::CLOSE),
                "Remove",
                selected > 0 && !app.is_running(),
            );
            if remove.clicked() {
                app.remove_selected();
            }
            remove
                .on_hover_text("Remove selected filtered files from list (does not delete files)");
        });
    });
    ui.add_space(4.0);
}

fn search_field(app: &mut LelaApp, ui: &mut egui::Ui, width: f32) {
    let palette = theme::Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    let radius = egui::CornerRadius::same(theme::RADIUS_SM);
    painter.rect_filled(rect, radius, palette.surface_alt);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(rect.left() + 9.0, rect.center().y),
        Align2::LEFT_CENTER,
        icons::MAGNIFY,
        FontId::new(14.0, icons::family()),
        palette.text_faint,
    );

    let clear_width = if app.search.is_empty() { 0.0 } else { 22.0 };
    let text_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 27.0, rect.top() + 2.0),
        egui::pos2(rect.right() - clear_width - 6.0, rect.bottom() - 2.0),
    );
    let response = ui.put(
        text_rect,
        egui::TextEdit::singleline(&mut app.search)
            .frame(egui::Frame::NONE)
            .hint_text("Search files")
            .align(Align2::LEFT_CENTER)
            .desired_width(text_rect.width()),
    );

    if !app.search.is_empty() {
        let clear_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 15.0, rect.center().y),
            Vec2::new(16.0, 16.0),
        );
        if ui
            .put(
                clear_rect,
                egui::Button::new(
                    RichText::new(icons::CLOSE)
                        .family(icons::family())
                        .size(12.0)
                        .color(palette.text_faint),
                )
                .frame(false),
            )
            .clicked()
        {
            app.search.clear();
        }
    }

    if response.has_focus() {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, palette.accent),
            StrokeKind::Inside,
        );
    }
}
