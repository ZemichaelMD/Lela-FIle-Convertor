use eframe::egui::{
    self, Align, Layout, Rect, RichText, Sense, Stroke, UiBuilder, Vec2, ViewportCommand,
};

use crate::app::LelaApp;
use crate::ui::theme;

pub fn show(app: &mut LelaApp, ui: &mut egui::Ui) {
    let palette = theme::Palette::get(ui.ctx());
    let macos = cfg!(target_os = "macos");
    let width = ui.available_width();
    let (rect, bar) = ui.allocate_exact_size(
        Vec2::new(width, theme::TITLEBAR_HEIGHT),
        Sense::click_and_drag(),
    );
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, palette.surface);
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, palette.border),
    );

    if bar.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if bar.double_clicked() {
        let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }

    let left = rect.left() + if macos { 82.0 } else { 14.0 };
    let left_rect = Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2(rect.center().x + 40.0, rect.bottom()),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            if let Some(icon) = &app.app_icon {
                ui.add(
                    egui::Image::new(icon)
                        .fit_to_exact_size(Vec2::splat(18.0))
                        .corner_radius(5.0),
                );
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("Lela")
                    .size(12.0)
                    .strong()
                    .color(palette.text),
            );
            ui.add_space(1.0);
            ui.label(
                RichText::new("File Convertor")
                    .size(9.5)
                    .color(palette.text_faint),
            );
        },
    );
}
