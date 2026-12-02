use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Label, Layout, Rect, RichText,
    Sense, Stroke, StrokeKind, UiBuilder, Vec2,
};

use crate::app::{LelaApp, SortKey};
use crate::core::model::{JobStatus, MediaKind, MediaMeta, ViewMode};
use crate::core::util;
use crate::ui::{icons, theme, widgets};

const HEADER_HEIGHT: f32 = 26.0;
const CHECK_WIDTH: f32 = 24.0;
const MARK_WIDTH: f32 = 22.0;
const THUMB_WIDTH: f32 = 52.0;
const SIZES_WIDTH: f32 = 100.0;
const STATUS_WIDTH: f32 = 100.0;
const ACTIONS_WIDTH: f32 = 52.0;
const GAP: f32 = 8.0;
const CARD_HEIGHT: f32 = 156.0;
const CARD_GAP: f32 = 10.0;

fn fixed_width() -> f32 {
    CHECK_WIDTH + MARK_WIDTH + THUMB_WIDTH + SIZES_WIDTH + STATUS_WIDTH + ACTIONS_WIDTH + GAP * 6.0
}

struct Columns {
    check: Rect,
    mark: Rect,
    thumb: Rect,
    name: Rect,
    sizes: Rect,
    status: Rect,
    actions: Rect,
}

fn columns(rect: Rect, name_width: f32) -> Columns {
    let check = Rect::from_min_size(rect.min, Vec2::new(CHECK_WIDTH, rect.height()));
    let mark = Rect::from_min_size(
        egui::pos2(check.right() + GAP, rect.top()),
        Vec2::new(MARK_WIDTH, rect.height()),
    );
    let thumb = Rect::from_min_size(
        egui::pos2(mark.right() + GAP, rect.top()),
        Vec2::new(THUMB_WIDTH, rect.height()),
    );
    let name_left = thumb.right() + GAP;
    let name = Rect::from_min_size(
        egui::pos2(name_left, rect.top()),
        Vec2::new(name_width, rect.height()),
    );
    let sizes = Rect::from_min_size(
        egui::pos2(name.right() + GAP, rect.top()),
        Vec2::new(SIZES_WIDTH, rect.height()),
    );
    let status = Rect::from_min_size(
        egui::pos2(sizes.right() + GAP, rect.top()),
        Vec2::new(STATUS_WIDTH, rect.height()),
    );
    let actions = Rect::from_min_size(
        egui::pos2(status.right() + GAP, rect.top()),
        Vec2::new(ACTIONS_WIDTH, rect.height()),
    );
    Columns {
        check,
        mark,
        thumb,
        name,
        sizes,
        status,
        actions,
    }
}

fn layout_widths(app: &LelaApp, available: f32) -> (f32, f32) {
    let fill = (available - fixed_width()).max(160.0);
    let name = fill.max(app.settings.name_column_width);
    (name, fixed_width() + name)
}

enum RowAction {
    Remove(u64),
    Reveal(PathBuf),
    CopyPath(PathBuf),
}

struct Snapshot {
    id: u64,
    name: String,
    path: PathBuf,
    subtitle: String,
    kind: MediaKind,
    in_size: u64,
    status: JobStatus,
    out_path: Option<PathBuf>,
    selected: bool,
    marked: bool,
    edited: bool,
    likely_output: bool,
}

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    if app.files.is_empty() {
        empty_state(app, ui);
        return;
    }
    let visible = app.visible_indices();
    if visible.is_empty() {
        no_matches(app, ui);
        return;
    }

    let mut actions = Vec::new();
    match app.settings.view_mode {
        ViewMode::List => list_view(app, ui, &visible, &mut actions),
        ViewMode::Grid => grid_view(app, ui, &visible, &mut actions),
    }
    for action in actions {
        match action {
            RowAction::Remove(id) => app.remove_file(id),
            RowAction::Reveal(path) => {
                util::reveal_path(&path);
            }
            RowAction::CopyPath(path) => {
                ui.ctx().copy_text(path.display().to_string());
            }
        }
    }
}

fn list_view(
    app: &mut LelaApp,
    ui: &mut egui::Ui,
    visible: &[usize],
    actions: &mut Vec<RowAction>,
) {
    let available = (ui.available_width() - 14.0).max(120.0);
    let (name_width, content_width) = layout_widths(app, available);
    header(app, ui, name_width, content_width, visible);

    ui.spacing_mut().item_spacing.y = 0.0;
    let list_height = ui.available_height();
    let output = egui::ScrollArea::both()
        .id_salt("file-list-scroll")
        .max_height(list_height)
        .auto_shrink([false, false])
        .show_rows(ui, theme::ROW_HEIGHT, visible.len(), |ui, range| {
            ui.set_min_width(content_width);
            let (visible_start, visible_end) = (range.start, range.end);
            for row_index in range {
                let index = visible[row_index];
                list_row(app, ui, index, visible, name_width, content_width, actions);
            }
            let prefetch_start = visible_start.saturating_sub(12);
            let prefetch_end = (visible_end + 24).min(visible.len());
            for (offset, &index) in visible[prefetch_start..prefetch_end].iter().enumerate() {
                let row_index = prefetch_start + offset;
                if row_index >= visible_start && row_index < visible_end {
                    continue;
                }
                let (id, path, kind) = {
                    let file = &app.files[index];
                    (file.id, file.path.clone(), file.kind)
                };
                app.thumbs
                    .request_background(id, &path, kind, app.ffmpeg.clone());
            }
        });
    app.list_scroll_x = output.state.clamped_offset().x;
}

fn header(
    app: &mut LelaApp,
    ui: &mut egui::Ui,
    name_width: f32,
    content_width: f32,
    visible: &[usize],
) {
    let palette = theme::Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (viewport, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    painter.rect_filled(viewport, 0.0, palette.surface);
    painter.line_segment(
        [
            egui::pos2(viewport.left(), viewport.bottom() - 0.5),
            egui::pos2(viewport.right(), viewport.bottom() - 0.5),
        ],
        Stroke::new(1.0, palette.border),
    );

    let content = Rect::from_min_size(
        egui::pos2(viewport.left() - app.list_scroll_x, viewport.top()),
        Vec2::new(content_width, HEADER_HEIGHT),
    );
    let cols = columns(content, name_width);

    let total = visible.len();
    let selected = visible
        .iter()
        .filter(|&&index| app.files[index].selected)
        .count();
    let all = total > 0 && selected == total;
    let partial = selected > 0 && !all;
    let select_all = widgets::checkbox_at(ui, "select-all", cols.check, all, partial);
    if select_all.clicked() {
        app.set_all_selected(!all);
    }
    select_all.on_hover_text("Selected files are included in the batch (amber)");
    let mark_legend = ui
        .interact(
            cols.mark,
            egui::Id::unique("marked-column-header"),
            Sense::hover(),
        )
        .on_hover_text("Marked files carry a blue bookmark and are used for bulk marking actions");
    painter.text(
        mark_legend.rect.center(),
        Align2::CENTER_CENTER,
        icons::BOOKMARK,
        FontId::new(14.0, icons::family()),
        palette.info,
    );

    if widgets::sort_label(
        ui,
        cols.name,
        "Name",
        app.sort.key == SortKey::Name,
        app.sort.ascending,
    )
    .clicked()
    {
        app.set_sort(SortKey::Name);
    }
    if widgets::sort_label(
        ui,
        cols.sizes,
        "Size",
        app.sort.key == SortKey::Size,
        app.sort.ascending,
    )
    .clicked()
    {
        app.set_sort(SortKey::Size);
    }
    if widgets::sort_label(
        ui,
        cols.status,
        "Status",
        app.sort.key == SortKey::Status,
        app.sort.ascending,
    )
    .clicked()
    {
        app.set_sort(SortKey::Status);
    }

    let handle_center = egui::pos2(cols.name.right() + GAP * 0.5, viewport.center().y);
    let handle_rect = Rect::from_center_size(handle_center, Vec2::new(10.0, HEADER_HEIGHT));
    let handle = ui
        .interact(
            handle_rect,
            egui::Id::unique("name-column-resize"),
            Sense::drag(),
        )
        .on_hover_text("Drag right to widen the name column");
    let active = handle.hovered() || handle.dragged();
    if active {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        painter.line_segment(
            [
                egui::pos2(handle_center.x, viewport.top() + 4.0),
                egui::pos2(handle_center.x, viewport.bottom() - 4.0),
            ],
            Stroke::new(2.0, palette.accent),
        );
    } else {
        painter.line_segment(
            [
                egui::pos2(handle_center.x, viewport.top() + 6.0),
                egui::pos2(handle_center.x, viewport.bottom() - 6.0),
            ],
            Stroke::new(1.0, palette.border),
        );
    }
    if handle.drag_started() {
        app.settings.name_column_width = cols.name.width();
    }
    if handle.dragged() {
        let minimum = (viewport.width() - fixed_width()).max(160.0);
        app.settings.name_column_width =
            (app.settings.name_column_width + handle.drag_delta().x).max(minimum);
    }
}

fn list_row(
    app: &mut LelaApp,
    ui: &mut egui::Ui,
    index: usize,
    visible: &[usize],
    name_width: f32,
    content_width: f32,
    actions: &mut Vec<RowAction>,
) {
    let palette = theme::Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(content_width, theme::ROW_HEIGHT), Sense::click());
    let snapshot = snapshot(app, index);
    let focused = app.settings.show_details && app.selected_id == Some(snapshot.id);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.1);
    let (shift, toggle) = ui.input(|input| {
        (
            input.modifiers.shift,
            input.modifiers.command || input.modifiers.ctrl,
        )
    });

    // Hierarchy of row states (strongest last): selection is only a whisper,
    // marking is clearly visible, and the file open in the inspector is the boldest.
    let selected_tint = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        14,
    );
    let marked_tint =
        Color32::from_rgba_unmultiplied(palette.info.r(), palette.info.g(), palette.info.b(), 30);
    let focus_tint = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        38,
    );
    let mut fill = if focused {
        focus_tint
    } else if snapshot.marked {
        marked_tint
    } else if snapshot.selected {
        selected_tint
    } else {
        Color32::TRANSPARENT
    };
    if hover > 0.0 {
        let hover_fill = Color32::from_rgba_unmultiplied(
            palette.elevated.r(),
            palette.elevated.g(),
            palette.elevated.b(),
            (hover * 190.0) as u8,
        );
        fill = theme::mix(fill, hover_fill, if fill.a() > 0 { 0.45 } else { 0.75 });
    }
    if fill.a() > 0 {
        painter.rect_filled(rect, CornerRadius::ZERO, fill);
    }
    if focused {
        let accent_border = Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            150,
        );
        painter.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.0, accent_border),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            CornerRadius::ZERO,
            palette.accent,
        );
    } else if snapshot.marked {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            CornerRadius::ZERO,
            palette.info,
        );
    }
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                palette.border.r(),
                palette.border.g(),
                palette.border.b(),
                150,
            ),
        ),
    );

    let cols = columns(rect, name_width);
    let mut interactive = false;

    let select_response = widgets::checkbox_at(
        ui,
        ("select", snapshot.id),
        cols.check,
        snapshot.selected,
        false,
    );
    if select_response.clicked() {
        app.toggle_file_selected(snapshot.id);
        interactive = true;
    }
    select_response.on_hover_text("Selected for conversion (amber)");

    let mark_response = ui.interact(
        cols.mark,
        ui.scope_id().with(("mark", snapshot.id)),
        Sense::click(),
    );
    if snapshot.marked || mark_response.hovered() {
        let (glyph, color) = if snapshot.marked {
            (icons::BOOKMARK, palette.info)
        } else {
            (icons::BOOKMARK_OUTLINE, palette.text_faint)
        };
        painter.text(
            cols.mark.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(16.0, icons::family()),
            color,
        );
    }
    if mark_response.clicked() {
        app.toggle_mark(snapshot.id);
        interactive = true;
    }
    mark_response.on_hover_text(if snapshot.marked {
        "Marked (blue). Click to unmark"
    } else {
        "Mark for bulk actions (blue). Click to mark"
    });

    app.thumbs.request(
        snapshot.id,
        &snapshot.path,
        snapshot.kind,
        app.ffmpeg.clone(),
    );
    let thumb_rect = Rect::from_center_size(cols.thumb.center(), Vec2::new(46.0, 30.0));
    if let Some(texture) = app.thumbs.texture(snapshot.id).cloned() {
        ui.put(
            thumb_rect,
            egui::Image::new(&texture)
                .fit_to_exact_size(Vec2::new(46.0, 30.0))
                .corner_radius(6.0),
        );
    } else {
        painter.rect_filled(thumb_rect, CornerRadius::same(6), palette.surface_alt);
        let galley = painter.layout_no_wrap(
            widgets::kind_icon(snapshot.kind).to_string(),
            FontId::new(16.0, icons::family()),
            palette.text_faint,
        );
        painter.galley(
            egui::pos2(
                thumb_rect.center().x - galley.size().x / 2.0,
                thumb_rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            palette.text_faint,
        );
    }

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(cols.name.shrink2(Vec2::new(0.0, 5.0)))
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(
                Label::new(
                    RichText::new(&snapshot.name)
                        .size(12.0)
                        .strong()
                        .color(palette.text),
                )
                .truncate(),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(widgets::kind_icon(snapshot.kind))
                        .family(icons::family())
                        .size(10.0)
                        .color(palette.text_faint),
                );
                ui.add(
                    Label::new(
                        RichText::new(&snapshot.subtitle)
                            .size(11.0)
                            .color(palette.text_faint),
                    )
                    .truncate(),
                );
                if snapshot.edited {
                    ui.label(
                        RichText::new(icons::PENCIL)
                            .family(icons::family())
                            .size(10.0)
                            .color(palette.accent),
                    )
                    .on_hover_text("Edit draft applies at conversion");
                }
                if snapshot.likely_output {
                    ui.label(
                        RichText::new(icons::ALERT)
                            .family(icons::family())
                            .size(10.0)
                            .color(palette.warning),
                    )
                    .on_hover_text(
                        "Matches the output prefix/suffix or subfolder; excluded from conversion unless explicitly allowed",
                    );
                }
            });
        },
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(cols.sizes.shrink2(Vec2::new(6.0, 5.0)))
            .layout(Layout::top_down(Align::RIGHT)),
        |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(util::format_bytes(snapshot.in_size))
                    .family(egui::FontFamily::Monospace)
                    .size(10.0)
                    .color(palette.text_muted),
            );
            match &snapshot.status {
                JobStatus::Done { out_size } => {
                    ui.label(
                        RichText::new(util::format_bytes(*out_size))
                            .family(egui::FontFamily::Monospace)
                            .size(11.0)
                            .color(palette.success),
                    );
                }
                _ => {
                    ui.label(RichText::new("—").size(10.0).color(palette.text_faint));
                }
            }
        },
    );

    status_cell(ui, cols.status, &snapshot);

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(cols.actions.shrink2(Vec2::new(0.0, 7.0)))
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            if widgets::icon_button_tinted(
                ui,
                icons::CLOSE,
                "Remove from list",
                None,
                !app.is_running(),
                22.0,
            )
            .clicked()
            {
                actions.push(RowAction::Remove(snapshot.id));
                interactive = true;
            }
            let ready = snapshot.out_path.as_ref().is_some_and(|path| path.exists());
            if widgets::icon_button_tinted(
                ui,
                icons::OPEN_IN_NEW,
                "Reveal output",
                None,
                ready,
                22.0,
            )
            .clicked()
                && let Some(path) = &snapshot.out_path
            {
                actions.push(RowAction::Reveal(path.clone()));
                interactive = true;
            }
        },
    );

    let pointer = ui.input(|input| input.pointer.interact_pos());
    let pointer_down = ui.input(|input| input.pointer.primary_down());
    let dragging = ui.input(|input| input.pointer.is_decidedly_dragging());
    if pointer_down
        && dragging
        && ui.rect_contains_pointer(rect)
        && let Some(pointer) = pointer
        && !cols.check.contains(pointer)
        && !cols.mark.contains(pointer)
        && !cols.actions.contains(pointer)
    {
        app.mark_for_drag(snapshot.id);
    }
    if !interactive && response.double_clicked() {
        app.selected_id = Some(snapshot.id);
        app.settings.show_details = true;
    } else if !interactive && response.clicked() {
        app.mark_file(snapshot.id, visible, shift, toggle);
    }
    let response = response.on_hover_text(
        "Checkbox: select for conversion (amber). Bookmark or row click: mark for bulk actions (blue). Double-click: open the inspector.",
    );
    response.context_menu(|ui| {
        ui.set_min_width(200.0);
        let label = if snapshot.selected {
            "Deselect"
        } else {
            "Select"
        };
        if ui.button(label).clicked() {
            app.toggle_file_selected(snapshot.id);
            ui.close();
        }
        let mark_label = if snapshot.marked { "Unmark" } else { "Mark" };
        if ui.button(mark_label).clicked() {
            app.toggle_mark(snapshot.id);
            ui.close();
        }
        if snapshot.out_path.as_ref().is_some_and(|path| path.exists())
            && ui.button("Reveal output").clicked()
        {
            actions.push(RowAction::Reveal(snapshot.out_path.clone().unwrap()));
            ui.close();
        }
        if ui.button("Reveal source").clicked() {
            actions.push(RowAction::Reveal(snapshot.path.clone()));
            ui.close();
        }
        if ui.button("Copy path").clicked() {
            actions.push(RowAction::CopyPath(snapshot.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(!app.is_running(), egui::Button::new("Remove from list"))
            .clicked()
        {
            actions.push(RowAction::Remove(snapshot.id));
            ui.close();
        }
    });

    // The cells above are painted with child UIs; those child UIs move the parent
    // cursor to their own content bottoms. Restore it to the full row so rows stay
    // exactly ROW_HEIGHT tall and the virtualized scroll offsets remain accurate.
    ui.advance_cursor_after_rect(rect);
}

fn grid_view(
    app: &mut LelaApp,
    ui: &mut egui::Ui,
    visible: &[usize],
    actions: &mut Vec<RowAction>,
) {
    let available = ui.available_width();
    let columns = (((available + CARD_GAP) / (160.0 + CARD_GAP)).floor() as usize).max(1);
    let card_width =
        ((available - CARD_GAP * (columns.saturating_sub(1) as f32)) / columns as f32).max(140.0);
    let rows = visible.len().div_ceil(columns);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, CARD_HEIGHT, rows, |ui, range| {
            ui.spacing_mut().item_spacing.y = CARD_GAP;
            let (visible_start, visible_end) = (range.start, range.end);
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = CARD_GAP;
                    for column in 0..columns {
                        let index = row * columns + column;
                        if index >= visible.len() {
                            break;
                        }
                        grid_card(app, ui, visible[index], visible, card_width, actions);
                    }
                });
            }
            let prefetch_start = visible_start.saturating_sub(1) * columns;
            let prefetch_end = ((visible_end + 2) * columns).min(visible.len());
            for &file_index in visible
                .iter()
                .skip(prefetch_start)
                .take(prefetch_end.saturating_sub(prefetch_start))
            {
                let (id, path, kind) = {
                    let file = &app.files[file_index];
                    (file.id, file.path.clone(), file.kind)
                };
                app.thumbs
                    .request_background(id, &path, kind, app.ffmpeg.clone());
            }
        });
}

fn grid_card(
    app: &mut LelaApp,
    ui: &mut egui::Ui,
    index: usize,
    visible: &[usize],
    card_width: f32,
    actions: &mut Vec<RowAction>,
) {
    let palette = theme::Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(card_width, CARD_HEIGHT), Sense::click());
    let snapshot = snapshot(app, index);
    let focused = app.settings.show_details && app.selected_id == Some(snapshot.id);
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.1);
    let (shift, toggle) = ui.input(|input| {
        (
            input.modifiers.shift,
            input.modifiers.command || input.modifiers.ctrl,
        )
    });

    let selected_tint = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        14,
    );
    let fill = if focused {
        palette.accent_soft
    } else if snapshot.selected {
        selected_tint
    } else {
        palette.surface
    };
    painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let selected_border = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        110,
    );
    let border = if focused {
        Stroke::new(1.5, palette.accent)
    } else if snapshot.selected {
        Stroke::new(1.0, selected_border)
    } else if hover > 0.0 {
        Stroke::new(1.0, palette.border_strong)
    } else {
        Stroke::new(1.0, palette.border)
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(theme::RADIUS),
        border,
        StrokeKind::Inside,
    );
    if snapshot.marked {
        painter.rect_stroke(
            rect,
            CornerRadius::same(theme::RADIUS),
            Stroke::new(1.5, palette.info),
            StrokeKind::Inside,
        );
    }

    let thumb = Rect::from_min_size(
        egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
        Vec2::new(rect.width() - 12.0, CARD_HEIGHT - 62.0),
    );
    app.thumbs.request(
        snapshot.id,
        &snapshot.path,
        snapshot.kind,
        app.ffmpeg.clone(),
    );
    if let Some(texture) = app.thumbs.texture(snapshot.id).cloned() {
        ui.put(
            thumb,
            egui::Image::new(&texture)
                .max_size(thumb.size())
                .corner_radius(7.0),
        );
    } else {
        painter.rect_filled(thumb, CornerRadius::same(7), palette.surface_alt);
        let galley = painter.layout_no_wrap(
            widgets::kind_icon(snapshot.kind).to_string(),
            FontId::new(22.0, icons::family()),
            palette.text_faint,
        );
        painter.galley(
            egui::pos2(
                thumb.center().x - galley.size().x / 2.0,
                thumb.center().y - galley.size().y / 2.0,
            ),
            galley,
            palette.text_faint,
        );
    }

    let check_rect = Rect::from_min_size(
        egui::pos2(thumb.left() + 6.0, thumb.top() + 6.0),
        Vec2::splat(17.0),
    );
    let mut interactive = false;
    if widgets::checkbox_at(
        ui,
        ("grid-select", snapshot.id),
        check_rect,
        snapshot.selected,
        false,
    )
    .clicked()
    {
        app.toggle_file_selected(snapshot.id);
        interactive = true;
    }

    if let JobStatus::Running { progress, .. } = &snapshot.status {
        let bar = Rect::from_min_size(
            egui::pos2(thumb.left() + 8.0, thumb.bottom() - 9.0),
            Vec2::new(thumb.width() - 16.0, 4.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), palette.elevated);
        painter.rect_filled(
            Rect::from_min_size(
                bar.min,
                Vec2::new(bar.width() * progress.clamp(0.0, 1.0), bar.height()),
            ),
            CornerRadius::same(2),
            palette.accent,
        );
    }

    let name_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, thumb.bottom() + 5.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 5.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(name_rect)
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(
                Label::new(
                    RichText::new(&snapshot.name)
                        .size(11.5)
                        .strong()
                        .color(palette.text),
                )
                .truncate(),
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(util::format_bytes(snapshot.in_size))
                        .family(egui::FontFamily::Monospace)
                        .size(9.5)
                        .color(palette.text_muted),
                );
                if snapshot.edited {
                    ui.label(
                        RichText::new(icons::PENCIL)
                            .family(icons::family())
                            .size(9.5)
                            .color(palette.accent),
                    )
                    .on_hover_text("Edit draft applies at conversion");
                }
                if snapshot.likely_output {
                    ui.label(
                        RichText::new(icons::ALERT)
                            .family(icons::family())
                            .size(9.5)
                            .color(palette.warning),
                    )
                    .on_hover_text(
                        "Matches output naming; excluded from conversion unless explicitly allowed",
                    );
                }
                widgets::aligned_right(ui, |ui| {
                    let _ = status_pill(ui, &snapshot);
                });
            });
        },
    );

    let pointer = ui.input(|input| input.pointer.interact_pos());
    let pointer_down = ui.input(|input| input.pointer.primary_down());
    let dragging = ui.input(|input| input.pointer.is_decidedly_dragging());
    if pointer_down
        && dragging
        && ui.rect_contains_pointer(rect)
        && let Some(pointer) = pointer
        && !check_rect.contains(pointer)
    {
        app.mark_for_drag(snapshot.id);
    }
    if !interactive && response.double_clicked() {
        app.selected_id = Some(snapshot.id);
        app.settings.show_details = true;
    } else if !interactive && response.clicked() {
        app.mark_file(snapshot.id, visible, shift, toggle);
    }
    let response = response.on_hover_text(
        "Checkbox: select for conversion (amber). Bookmark or row click: mark for bulk actions (blue). Double-click: open the inspector.",
    );
    response.context_menu(|ui| {
        ui.set_min_width(200.0);
        if ui
            .button(if snapshot.selected {
                "Deselect"
            } else {
                "Select"
            })
            .clicked()
        {
            app.toggle_file_selected(snapshot.id);
            ui.close();
        }
        if ui.button("Reveal source").clicked() {
            actions.push(RowAction::Reveal(snapshot.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(!app.is_running(), egui::Button::new("Remove from list"))
            .clicked()
        {
            actions.push(RowAction::Remove(snapshot.id));
            ui.close();
        }
    });

    // Keep the grid's horizontal cursor at the true card boundary as well.
    ui.advance_cursor_after_rect(rect);
}

fn snapshot(app: &LelaApp, index: usize) -> Snapshot {
    let file = &app.files[index];
    Snapshot {
        id: file.id,
        name: file.display_name(),
        path: file.path.clone(),
        subtitle: subtitle_for(file.kind, file.meta.as_ref(), &file.rel_parent_label()),
        kind: file.kind,
        in_size: file.in_size,
        status: file.status.clone(),
        out_path: file.out_path.clone(),
        selected: file.selected,
        marked: file.marked,
        edited: app.has_edits(&file.path),
        likely_output: app.looks_like_output(file) && !file.allow_reconvert,
    }
}

fn status_cell(ui: &mut egui::Ui, rect: Rect, snapshot: &Snapshot) {
    let palette = theme::Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    match &snapshot.status {
        JobStatus::Running {
            progress,
            speed,
            pass,
        } => {
            let bar = Rect::from_min_size(
                egui::pos2(rect.left() + 8.0, rect.center().y - 10.0),
                Vec2::new(76.0, 4.0),
            );
            painter.rect_filled(bar, CornerRadius::same(3), palette.elevated);
            painter.rect_filled(
                Rect::from_min_size(
                    bar.min,
                    Vec2::new(bar.width() * progress.clamp(0.0, 1.0), bar.height()),
                ),
                CornerRadius::same(3),
                palette.accent,
            );
            let speed_text = util::format_speed(*speed);
            let detail = if speed_text.is_empty() {
                format!("{:.0}%", progress * 100.0)
            } else {
                format!("{:.0}% · {speed_text}", progress * 100.0)
            };
            let label = if *pass > 1 {
                format!("pass {pass} · {detail}")
            } else {
                detail
            };
            painter.text(
                egui::pos2(bar.left(), bar.bottom() + 2.0),
                egui::Align2::LEFT_TOP,
                label,
                FontId::proportional(9.5),
                palette.text_muted,
            );
        }
        _ => {
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                |ui| {
                    let _ = status_pill(ui, snapshot);
                },
            );
        }
    }
}

fn status_pill(ui: &mut egui::Ui, snapshot: &Snapshot) -> egui::Response {
    match &snapshot.status {
        JobStatus::Pending => widgets::pill(ui, "Ready", widgets::Tone::Neutral),
        JobStatus::Queued => widgets::pill(ui, "Queued", widgets::Tone::Neutral),
        JobStatus::Cancelled => widgets::pill(ui, "Cancelled", widgets::Tone::Neutral),
        JobStatus::Done { out_size } => {
            let percent = util::savings_percent(snapshot.in_size, *out_size);
            if percent > 0.5 {
                widgets::pill_icon(
                    ui,
                    icons::CHECK_CIRCLE,
                    format!("−{percent:.0}%"),
                    widgets::Tone::Success,
                )
            } else {
                widgets::pill_icon(ui, icons::CHECK_CIRCLE, "Done", widgets::Tone::Success)
            }
        }
        JobStatus::Skipped { reason } => {
            widgets::pill_icon(ui, icons::ALERT, "Skipped", widgets::Tone::Warning)
                .on_hover_text(reason)
        }
        JobStatus::Failed { error } => {
            widgets::pill_icon(ui, icons::ALERT_CIRCLE, "Failed", widgets::Tone::Danger)
                .on_hover_text(error)
        }
        JobStatus::Running { progress, .. } => widgets::pill(
            ui,
            format!("{:.0}%", progress * 100.0),
            widgets::Tone::Accent,
        ),
    }
}

fn subtitle_for(kind: MediaKind, meta: Option<&MediaMeta>, parent: &str) -> String {
    let mut parts = Vec::new();
    if !parent.is_empty() {
        parts.push(parent.to_string());
    }
    if let Some(meta) = meta {
        if let Some(resolution) = meta.resolution() {
            parts.push(resolution);
        }
        if let Some(duration) = meta.duration_s {
            parts.push(util::format_duration(duration));
        }
        if let Some(codec) = &meta.video_codec {
            parts.push(codec.clone());
        }
    } else {
        parts.push(kind.label().to_lowercase());
    }
    if parts.is_empty() {
        kind.label().to_lowercase()
    } else {
        parts.join("  ·  ")
    }
}

fn no_matches(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    ui.add_space(32.0);
    ui.vertical_centered(|ui| {
        widgets::centered_icon(ui, icons::MAGNIFY, 26.0, palette.text_faint);
        ui.add_space(8.0);
        ui.label(
            RichText::new("No files match")
                .size(13.0)
                .strong()
                .color(palette.text),
        );
        ui.add_space(8.0);
        if widgets::secondary(ui, Some(icons::CLOSE), "Clear filters", true).clicked() {
            app.search.clear();
            app.clear_list_filters();
        }
    });
}

fn empty_state(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    let dragging = ui.ctx().input(|input| !input.raw.hovered_files.is_empty());
    let size = ui.available_size();
    let (rect, _response) =
        ui.allocate_exact_size(Vec2::new(size.x, size.y.max(320.0)), Sense::drag());
    let painter = ui.painter().clone();
    if dragging {
        painter.rect_filled(rect, CornerRadius::same(12), palette.accent_soft);
    }

    let content_rect = Rect::from_center_size(
        rect.center(),
        Vec2::new(rect.width().min(440.0), rect.height().min(360.0)),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content_rect)
            .layout(Layout::top_down(Align::Center)),
        |ui| {
            ui.add_space((content_rect.height() * 0.16).max(12.0));
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
            ui.painter()
                .circle_filled(icon_rect.center(), 26.0, palette.accent_soft_strong);
            let galley = ui.painter().layout_no_wrap(
                icons::IMAGE_MULTIPLE.to_string(),
                FontId::new(24.0, icons::family()),
                palette.accent_ink,
            );
            ui.painter().galley(
                egui::pos2(
                    icon_rect.center().x - galley.size().x / 2.0,
                    icon_rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                palette.accent_ink,
            );
            ui.add_space(16.0);
            ui.label(
                RichText::new(if dragging {
                    "Drop to add media"
                } else {
                    "Drag media here"
                })
                .size(18.0)
                .strong()
                .color(palette.text),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Compress photos and video in one pass. Everything stays on this Mac.",
                )
                .size(11.0)
                .color(palette.text_muted),
            );
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space((content_rect.width() - 280.0).max(0.0) / 2.0);
                if widgets::primary(ui, Some(icons::FOLDER_OPEN), "Choose folder", true).clicked() {
                    app.pick_folder();
                }
                if widgets::secondary(ui, Some(icons::FILE_PLUS), "Add files", true).clicked() {
                    app.pick_files();
                }
            });
            ui.add_space(20.0);
            ui.label(
                RichText::new("JPG   PNG   WebP   AVIF   GIF   ·   MP4   MOV   MKV   WebM")
                    .size(9.5)
                    .color(palette.text_faint),
            );
        },
    );
}
