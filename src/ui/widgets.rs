use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Response, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};

use crate::core::model::MediaKind;
use crate::ui::icons;
use crate::ui::theme::{self, Palette, RADIUS_SM};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

impl Tone {
    fn colors(self, p: Palette) -> (Color32, Color32) {
        match self {
            Self::Neutral => (p.elevated, p.text_muted),
            Self::Accent => (p.accent_soft, p.accent_ink),
            Self::Success => (p.success_soft, p.success),
            Self::Warning => (p.warning_soft, p.warning),
            Self::Danger => (p.danger_soft, p.danger),
            Self::Info => (p.surface_alt, p.info),
        }
    }
}

pub fn button(
    ui: &mut Ui,
    kind: ButtonKind,
    glyph: Option<&str>,
    label: impl Into<String>,
    enabled: bool,
) -> Response {
    let p = Palette::get(ui.ctx());
    let label = label.into();
    let painter = ui.painter().clone();
    let font = FontId::proportional(12.0);
    let icon_font = FontId::new(14.0, icons::family());
    let text_color = if !enabled {
        p.text_faint
    } else {
        match kind {
            ButtonKind::Primary => p.accent_text,
            ButtonKind::Danger => Color32::WHITE,
            ButtonKind::DangerGhost => p.danger,
            ButtonKind::Secondary | ButtonKind::Ghost => p.text,
        }
    };
    let label_galley = painter.layout_no_wrap(label, font.clone(), text_color);
    let icon_galley =
        glyph.map(|glyph| painter.layout_no_wrap(glyph.to_string(), icon_font.clone(), text_color));

    let pad_x = 10.0;
    let icon_w = icon_galley
        .as_ref()
        .map(|galley| galley.size().x + 6.0)
        .unwrap_or(0.0);
    let width = (pad_x * 2.0 + icon_w + label_galley.size().x).max(38.0);
    let height = 30.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    let hover = if enabled {
        ui.ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.12)
    } else {
        0.0
    };
    let pressed = enabled && response.is_pointer_button_down_on();

    let (bg, fg, border) = match kind {
        ButtonKind::Primary => (p.accent, p.accent_text, p.accent),
        ButtonKind::Secondary => (p.surface_alt, p.text, p.border),
        ButtonKind::Ghost => (Color32::TRANSPARENT, p.text, Color32::TRANSPARENT),
        ButtonKind::Danger => (p.danger, Color32::WHITE, p.danger),
        ButtonKind::DangerGhost => (Color32::TRANSPARENT, p.danger, Color32::TRANSPARENT),
    };
    let hover_bg = match kind {
        ButtonKind::Primary => theme::mix(p.accent, Color32::WHITE, 0.12),
        ButtonKind::Secondary => p.elevated,
        ButtonKind::Ghost => p.elevated,
        ButtonKind::Danger => theme::mix(p.danger, Color32::BLACK, 0.1),
        ButtonKind::DangerGhost => p.danger_soft,
    };

    let mut fill = if hover > 0.0 {
        theme::mix(bg, hover_bg, hover)
    } else {
        bg
    };
    let fg = if !enabled { p.text_faint } else { fg };
    if !enabled {
        fill = theme::mix(fill, p.bg, 0.55);
    } else if pressed {
        fill = theme::mix(fill, Color32::BLACK, 0.1);
    }

    let radius = CornerRadius::same(RADIUS_SM);
    if fill.a() > 0 {
        painter.rect_filled(rect, radius, fill);
    }
    if border.a() > 0 && enabled {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    }
    if enabled && response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(RADIUS_SM + 2),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }

    let content_w = icon_w + label_galley.size().x;
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(icon_galley) = icon_galley {
        let y = rect.center().y - icon_galley.size().y / 2.0;
        painter.galley(egui::pos2(x, y), icon_galley.clone(), fg);
        x += icon_galley.size().x + 6.0;
    }
    let y = rect.center().y - label_galley.size().y / 2.0;
    painter.galley(egui::pos2(x, y), label_galley, fg);

    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn primary(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: impl Into<String>,
    enabled: bool,
) -> Response {
    button(ui, ButtonKind::Primary, glyph, label, enabled)
}

pub fn secondary(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: impl Into<String>,
    enabled: bool,
) -> Response {
    button(ui, ButtonKind::Secondary, glyph, label, enabled)
}

pub fn ghost(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: impl Into<String>,
    enabled: bool,
) -> Response {
    button(ui, ButtonKind::Ghost, glyph, label, enabled)
}

pub fn danger_ghost(
    ui: &mut Ui,
    glyph: Option<&str>,
    label: impl Into<String>,
    enabled: bool,
) -> Response {
    button(ui, ButtonKind::DangerGhost, glyph, label, enabled)
}

pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str) -> Response {
    icon_button_tinted(ui, glyph, tooltip, None, true, 26.0)
}

pub fn icon_button_enabled(ui: &mut Ui, glyph: &str, tooltip: &str, enabled: bool) -> Response {
    icon_button_tinted(ui, glyph, tooltip, None, enabled, 26.0)
}

pub fn icon_button_sized(ui: &mut Ui, glyph: &str, tooltip: &str, size: f32) -> Response {
    icon_button_tinted(ui, glyph, tooltip, None, true, size)
}

pub fn icon_button_tinted(
    ui: &mut Ui,
    glyph: &str,
    tooltip: &str,
    tint: Option<Color32>,
    enabled: bool,
    size: f32,
) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let hover = if enabled {
        ui.ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.1)
    } else {
        0.0
    };
    let alpha = (hover * 255.0) as u8;
    let hover_fill =
        Color32::from_rgba_unmultiplied(p.elevated.r(), p.elevated.g(), p.elevated.b(), alpha);
    if alpha > 0 {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), hover_fill);
    }
    if enabled && response.has_focus() {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(RADIUS_SM + 1),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }
    let color = if !enabled {
        p.text_faint
    } else {
        tint.unwrap_or(if response.hovered() {
            p.text
        } else {
            p.text_muted
        })
    };
    let galley = painter.layout_no_wrap(
        glyph.to_string(),
        FontId::new((size * 0.54).max(13.5), icons::family()),
        color,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    let response = response.on_hover_text(tooltip);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn chip(ui: &mut Ui, glyph: Option<&str>, label: &str, selected: bool) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let font = FontId::proportional(11.0);
    let icon_font = FontId::new(12.5, icons::family());
    let fg = if selected {
        p.accent_text
    } else {
        p.text_muted
    };
    let label_galley = painter.layout_no_wrap(label.to_string(), font, fg);
    let icon_galley =
        glyph.map(|glyph| painter.layout_no_wrap(glyph.to_string(), icon_font.clone(), fg));
    let icon_w = icon_galley
        .as_ref()
        .map(|galley| galley.size().x + 4.0)
        .unwrap_or(0.0);
    let padding = 8.0;
    let width = padding * 2.0 + icon_w + label_galley.size().x;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.1);

    let fill = if selected {
        p.accent
    } else {
        theme::mix(p.surface_alt, p.elevated, hover)
    };
    let radius = CornerRadius::same(RADIUS_SM);
    painter.rect_filled(rect, radius, fill);
    if !selected {
        painter.rect_stroke(rect, radius, Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(RADIUS_SM + 2),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }

    let content_w = icon_w + label_galley.size().x;
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(icon_galley) = icon_galley {
        painter.galley(
            egui::pos2(x, rect.center().y - icon_galley.size().y / 2.0),
            icon_galley.clone(),
            fg,
        );
        x += icon_galley.size().x + 4.0;
    }
    painter.galley(
        egui::pos2(x, rect.center().y - label_galley.size().y / 2.0),
        label_galley,
        fg,
    );

    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &str, Option<&str>)],
) -> bool {
    if options.is_empty() {
        return false;
    }
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let radius = CornerRadius::same(RADIUS_SM);
    painter.rect_filled(rect, radius, p.surface_alt);
    painter.rect_stroke(rect, radius, Stroke::new(1.0, p.border), StrokeKind::Inside);

    let inner = rect.shrink(2.5);
    let segment_width = inner.width() / options.len() as f32;
    let mut changed = false;

    for (index, (option, label, glyph)) in options.iter().enumerate() {
        let segment = egui::Rect::from_min_size(
            egui::pos2(inner.left() + segment_width * index as f32, inner.top()),
            Vec2::new(segment_width, inner.height()),
        );
        let response = ui.interact(
            segment,
            ui.scope_id().with(("segmented", index)),
            Sense::click(),
        );
        let selected = *value == *option;
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.1);

        let fill = if selected {
            p.accent
        } else {
            theme::mix(Color32::TRANSPARENT, p.elevated, hover)
        };
        if fill.a() > 0 {
            painter.rect_filled(segment, CornerRadius::same(RADIUS_SM - 1), fill);
        }
        let fg = if selected {
            p.accent_text
        } else {
            p.text_muted
        };
        let icon_font = FontId::new(12.5, icons::family());
        let label_font = FontId::proportional(11.0);
        let icon_galley =
            glyph.map(|glyph| painter.layout_no_wrap(glyph.to_string(), icon_font.clone(), fg));
        let label_galley = painter.layout_no_wrap(label.to_string(), label_font, fg);
        let icon_w = icon_galley
            .as_ref()
            .map(|galley| galley.size().x + 4.0)
            .unwrap_or(0.0);
        let content_w = icon_w + label_galley.size().x;
        let fits = content_w + 9.0 <= segment.width();
        let mut x = segment.center().x
            - if fits {
                content_w / 2.0
            } else {
                icon_galley
                    .as_ref()
                    .map(|g| g.size().x / 2.0)
                    .unwrap_or(0.0)
            };
        if let Some(icon_galley) = icon_galley {
            if fits || *glyph == Some("") {
                painter.galley(
                    egui::pos2(x, segment.center().y - icon_galley.size().y / 2.0),
                    icon_galley.clone(),
                    fg,
                );
                x += icon_galley.size().x + 4.0;
            } else {
                painter.galley(
                    egui::pos2(
                        segment.center().x - icon_galley.size().x / 2.0,
                        segment.center().y - icon_galley.size().y / 2.0,
                    ),
                    icon_galley.clone(),
                    fg,
                );
            }
        }
        if fits {
            painter.galley(
                egui::pos2(x, segment.center().y - label_galley.size().y / 2.0),
                label_galley,
                fg,
            );
        } else {
            response.clone().on_hover_text(*label);
        }

        if response.clicked() && !selected {
            *value = *option;
            changed = true;
        }
        let _ = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    changed
}

pub fn switch(ui: &mut Ui, value: &mut bool) -> bool {
    switch_colored(ui, value, Palette::get(ui.ctx()).accent)
}

pub fn switch_colored(ui: &mut Ui, value: &mut bool, on_color: Color32) -> bool {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(34.0, 20.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let t = ui.ctx().animate_bool_with_time(response.id, *value, 0.14);
    let track = if enabled {
        theme::mix(p.border_strong, on_color, t)
    } else {
        p.surface_alt
    };
    painter.rect_filled(rect, CornerRadius::same(10), track);
    if enabled && response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(12),
            Stroke::new(2.0, on_color),
            StrokeKind::Outside,
        );
    }
    let knob_radius = 7.0;
    let knob_x = rect.left() + 3.0 + knob_radius + t * (rect.width() - 20.0);
    painter.circle_filled(
        egui::pos2(knob_x, rect.center().y),
        knob_radius,
        if enabled {
            Color32::WHITE
        } else {
            p.text_faint
        },
    );
    let before = *value;
    if enabled && response.clicked() {
        *value = !*value;
    }
    if enabled {
        let _ = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    *value != before
}

pub fn pill(ui: &mut Ui, text: impl Into<String>, tone: Tone) -> Response {
    pill_inner(ui, None, text.into(), tone)
}

pub fn pill_icon(ui: &mut Ui, glyph: &str, text: impl Into<String>, tone: Tone) -> Response {
    pill_inner(ui, Some(glyph), text.into(), tone)
}

fn pill_inner(ui: &mut Ui, glyph: Option<&str>, text: String, tone: Tone) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (bg, fg) = tone.colors(p);
    let font = FontId::proportional(10.5);
    let icon_font = FontId::new(12.0, icons::family());
    let label_galley = painter.layout_no_wrap(text, font, fg);
    let icon_galley =
        glyph.map(|glyph| painter.layout_no_wrap(glyph.to_string(), icon_font.clone(), fg));
    let icon_w = icon_galley
        .as_ref()
        .map(|galley| galley.size().x + 5.0)
        .unwrap_or(0.0);
    let padding = 9.0;
    let width = padding * 2.0 + icon_w + label_galley.size().x;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 21.0), Sense::hover());
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    let mut x = rect.center().x - (icon_w + label_galley.size().x) / 2.0;
    if let Some(icon_galley) = icon_galley {
        painter.galley(
            egui::pos2(x, rect.center().y - icon_galley.size().y / 2.0),
            icon_galley.clone(),
            fg,
        );
        x += icon_galley.size().x + 5.0;
    }
    painter.galley(
        egui::pos2(x, rect.center().y - label_galley.size().y / 2.0),
        label_galley,
        fg,
    );
    response
}

pub fn alert(
    ui: &mut Ui,
    glyph: &str,
    title: impl Into<String>,
    body: impl Into<String>,
    tone: Tone,
) {
    let p = Palette::get(ui.ctx());
    let (bg, fg) = tone.colors(p);
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 70),
        ))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.label(icons::icon_sized(glyph, 15.0).color(fg));
                ui.vertical(|ui| {
                    ui.label(RichText::new(title.into()).size(11.5).strong().color(fg));
                    ui.label(RichText::new(body.into()).size(10.5).color(p.text_muted));
                });
            });
        });
}

pub fn progress_bar(ui: &mut Ui, fraction: f32, width: f32) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    painter.rect_filled(rect, CornerRadius::same(3), p.elevated);
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let fill =
            egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
        painter.rect_filled(fill, CornerRadius::same(3), p.accent);
    }
    response
}

pub fn kind_icon(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => icons::IMAGE,
        MediaKind::Video => icons::MOVIE,
    }
}

pub fn centered_icon(ui: &mut Ui, glyph: &str, size: f32, color: Color32) {
    ui.label(
        RichText::new(glyph)
            .family(icons::family())
            .size(size)
            .color(color),
    );
}

pub fn badge_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

pub fn separator_vertical(ui: &mut Ui) {
    let p = Palette::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.border);
}

pub fn separator_horizontal(ui: &mut Ui) {
    let p = Palette::get(ui.ctx());
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.border);
}

pub fn key_value(ui: &mut Ui, label: &str, value: &str) {
    let p = Palette::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(104.0, 18.0),
            egui::Label::new(RichText::new(label).size(10.5).color(p.text_faint)),
        );
        ui.add(egui::Label::new(RichText::new(value).size(11.0).color(p.text)).wrap());
    });
}

pub fn aligned_right(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
}

pub fn checkbox_at(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    rect: egui::Rect,
    checked: bool,
    partial: bool,
) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let response = ui.interact(rect, ui.scope_id().with(id_salt), Sense::click());
    let size = 15.0;
    let box_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(size));
    let radius = CornerRadius::same(4);

    if checked || partial {
        painter.rect_filled(box_rect, radius, p.accent);
    } else {
        painter.rect_filled(box_rect, radius, p.surface_alt);
        painter.rect_stroke(
            box_rect,
            radius,
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Inside,
        );
    }
    if checked {
        let glyph = painter.layout_no_wrap(
            icons::CHECK.to_string(),
            FontId::new(11.0, icons::family()),
            p.accent_text,
        );
        painter.galley(
            egui::pos2(
                box_rect.center().x - glyph.size().x / 2.0,
                box_rect.center().y - glyph.size().y / 2.0,
            ),
            glyph,
            p.accent_text,
        );
    } else if partial {
        let bar = egui::Rect::from_center_size(box_rect.center(), Vec2::new(8.0, 2.0));
        painter.rect_filled(bar, CornerRadius::same(1), p.accent_text);
    }
    if response.has_focus() {
        painter.rect_stroke(
            box_rect.expand(2.0),
            CornerRadius::same(6),
            Stroke::new(2.0, p.accent),
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn sort_label(
    ui: &mut Ui,
    rect: egui::Rect,
    label: &str,
    active: bool,
    ascending: bool,
) -> Response {
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let glyph = if !active {
        ""
    } else if ascending {
        icons::CHEVRON_UP
    } else {
        icons::CHEVRON_DOWN
    };
    let color = if active { p.text } else { p.text_muted };
    let galley = painter.layout_no_wrap(
        if glyph.is_empty() {
            label.to_string()
        } else {
            format!("{label}  {glyph}")
        },
        FontId::proportional(10.0),
        color,
    );
    let hit = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 8.0),
        Vec2::new(galley.size().x + 10.0, 16.0),
    );
    let response = ui.interact(hit, ui.scope_id().with(("sort", label)), Sense::click());
    if response.hovered() {
        painter.rect_filled(hit, CornerRadius::same(5), p.elevated);
    }
    painter.galley(
        egui::pos2(hit.left() + 4.0, hit.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut value: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        value.push('…');
        value
    }
}

pub fn icon_family_text(glyph: &str, size: f32, color: Color32) -> RichText {
    RichText::new(glyph)
        .family(icons::family())
        .size(size)
        .color(color)
}

pub fn slider<T>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    width: f32,
) -> Response
where
    T: egui::emath::Numeric,
{
    let p = Palette::get(ui.ctx());
    let painter = ui.painter().clone();
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(width.max(60.0), 24.0), Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let minf = min.to_f64();
    let maxf = max.to_f64();
    let span = (maxf - minf).max(f64::EPSILON);
    let fraction = (((*value).to_f64() - minf) / span).clamp(0.0, 1.0) as f32;

    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, rect.center().y - 2.0),
        egui::pos2(rect.right() - 8.0, rect.center().y + 2.0),
    );
    painter.rect_filled(track, CornerRadius::same(2), p.border_strong);
    if fraction > 0.0 {
        let fill = egui::Rect::from_min_size(
            track.min,
            Vec2::new(track.width() * fraction, track.height()),
        );
        painter.rect_filled(fill, CornerRadius::same(2), p.accent);
    }
    let hover = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.dragged(),
        0.12,
    );
    let knob = egui::pos2(track.left() + track.width() * fraction, rect.center().y);
    let radius = 6.5 + hover * 1.5;
    painter.circle_filled(knob, radius, p.surface);
    painter.circle_stroke(knob, radius, Stroke::new(1.0, p.border_strong));
    if response.has_focus() {
        painter.circle_stroke(knob, radius + 3.0, Stroke::new(2.0, p.accent));
    }

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let fraction = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
        let raw = minf + fraction * span;
        let raw = if T::INTEGRAL { raw.round() } else { raw };
        let new_value = T::from_f64(raw);
        if new_value != *value {
            *value = new_value;
            response.mark_changed();
        }
    }

    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn label_help(ui: &mut Ui, label: &str, help: &str) {
    let p = Palette::get(ui.ctx());
    label_help_colored(ui, label, help, p.text, p.text_faint);
}

pub fn label_help_colored(
    ui: &mut Ui,
    label: &str,
    help: &str,
    color: Color32,
    info_color: Color32,
) {
    ui.label(RichText::new(label).size(11.5).color(color))
        .on_hover_text(help);
    ui.label(
        RichText::new(icons::INFO)
            .family(icons::family())
            .size(10.0)
            .color(info_color),
    )
    .on_hover_text(help);
}

pub fn combo<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    options: &[(T, &str)],
    width: f32,
) -> bool {
    let mut changed = false;
    let selected = options
        .iter()
        .find(|(option, _)| *option == *value)
        .map(|(_, label)| *label)
        .unwrap_or("");
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(RichText::new(selected).size(11.5))
        .show_ui(ui, |ui| {
            for (option, label) in options {
                if ui.selectable_label(*value == *option, *label).clicked() {
                    *value = *option;
                    changed = true;
                    ui.close();
                }
            }
        });
    changed
}

pub fn combo_row<T: PartialEq + Copy>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    id: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        label_help(ui, label, help);
        aligned_right(ui, |ui| {
            changed = combo(ui, id, value, options, 136.0);
        });
    })
    .response
    .on_hover_text(help);
    changed
}

pub fn switch_row(ui: &mut Ui, label: &str, help: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        label_help(ui, label, help);
        aligned_right(ui, |ui| {
            changed = switch(ui, value);
        });
    })
    .response
    .on_hover_text(help);
    changed
}

pub fn switch_row_danger(ui: &mut Ui, label: &str, help: &str, value: &mut bool) -> bool {
    let p = Palette::get(ui.ctx());
    let mut changed = false;
    ui.horizontal(|ui| {
        label_help_colored(ui, label, help, p.danger, p.danger);
        aligned_right(ui, |ui| {
            changed = switch_colored(ui, value, p.danger);
        });
    })
    .response
    .on_hover_text(help);
    changed
}

pub fn slider_field<T>(
    ui: &mut Ui,
    label: &str,
    help: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
) where
    T: egui::emath::Numeric,
{
    ui.horizontal(|ui| {
        label_help(ui, label, help);
        aligned_right(ui, |ui| {
            let _ = pill(
                ui,
                format!("{}{suffix}", value.to_f64() as i64),
                Tone::Accent,
            );
        });
    })
    .response
    .on_hover_text(help);
    let width = ui.available_width();
    slider(ui, value, range, width).on_hover_text(help);
}
