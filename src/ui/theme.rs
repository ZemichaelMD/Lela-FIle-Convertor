use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, Vec2, Visuals,
    style::WidgetVisuals,
};

use crate::core::model::ThemeMode;

pub const RADIUS: u8 = 8;
pub const RADIUS_SM: u8 = 6;
pub const RADIUS_LG: u8 = 12;
pub const TITLEBAR_HEIGHT: f32 = 28.0;
pub const TOOLBAR_HEIGHT: f32 = 50.0;
pub const BATCHBAR_HEIGHT: f32 = 72.0;
pub const ROW_HEIGHT: f32 = 50.0;
pub const PANEL_WIDTH: f32 = 300.0;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub accent_soft_strong: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub info: Color32,
    pub overlay: Color32,
    pub shadow: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: Color32::from_rgb(10, 11, 14),
            surface: Color32::from_rgb(17, 19, 24),
            surface_alt: Color32::from_rgb(23, 26, 32),
            elevated: Color32::from_rgb(30, 34, 42),
            border: Color32::from_rgb(39, 44, 53),
            border_strong: Color32::from_rgb(57, 64, 77),
            text: Color32::from_rgb(238, 240, 245),
            text_muted: Color32::from_rgb(154, 162, 177),
            text_faint: Color32::from_rgb(110, 118, 133),
            accent: Color32::from_rgb(233, 174, 85),
            accent_ink: Color32::from_rgb(233, 174, 85),
            accent_text: Color32::from_rgb(26, 18, 6),
            accent_soft: Color32::from_rgba_unmultiplied(233, 174, 85, 30),
            accent_soft_strong: Color32::from_rgba_unmultiplied(233, 174, 85, 74),
            success: Color32::from_rgb(106, 213, 166),
            success_soft: Color32::from_rgba_unmultiplied(106, 213, 166, 30),
            warning: Color32::from_rgb(234, 192, 106),
            warning_soft: Color32::from_rgba_unmultiplied(234, 192, 106, 30),
            danger: Color32::from_rgb(240, 124, 124),
            danger_soft: Color32::from_rgba_unmultiplied(240, 124, 124, 30),
            info: Color32::from_rgb(127, 183, 245),
            overlay: Color32::from_rgba_unmultiplied(5, 6, 8, 190),
            shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            bg: Color32::from_rgb(232, 235, 241),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(242, 244, 247),
            elevated: Color32::from_rgb(228, 232, 239),
            border: Color32::from_rgb(206, 212, 223),
            border_strong: Color32::from_rgb(164, 173, 188),
            text: Color32::from_rgb(16, 19, 24),
            text_muted: Color32::from_rgb(60, 68, 82),
            text_faint: Color32::from_rgb(92, 101, 117),
            accent: Color32::from_rgb(201, 130, 31),
            accent_ink: Color32::from_rgb(118, 72, 10),
            accent_text: Color32::from_rgb(24, 16, 5),
            accent_soft: Color32::from_rgba_unmultiplied(201, 130, 31, 38),
            accent_soft_strong: Color32::from_rgba_unmultiplied(201, 130, 31, 92),
            success: Color32::from_rgb(19, 122, 84),
            success_soft: Color32::from_rgba_unmultiplied(19, 122, 84, 30),
            warning: Color32::from_rgb(138, 88, 12),
            warning_soft: Color32::from_rgba_unmultiplied(138, 88, 12, 30),
            danger: Color32::from_rgb(184, 54, 54),
            danger_soft: Color32::from_rgba_unmultiplied(184, 54, 54, 30),
            info: Color32::from_rgb(31, 95, 166),
            overlay: Color32::from_rgba_unmultiplied(17, 20, 24, 100),
            shadow: Color32::from_rgba_unmultiplied(17, 20, 24, 48),
        }
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub fn get(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp::<Palette>(egui::Id::unique("lela.palette")))
            .unwrap_or_else(|| {
                Self::for_mode(if ctx.theme() == egui::Theme::Dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                })
            })
    }
}

pub fn mode(ctx: &egui::Context) -> ThemeMode {
    ctx.data(|data| data.get_temp::<ThemeMode>(egui::Id::unique("lela.theme-mode")))
        .unwrap_or(ThemeMode::Dark)
}

pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    let dark = Palette::dark();
    let light = Palette::light();
    let active = if mode == ThemeMode::Dark { dark } else { light };

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(9.0, 4.0);
    style.spacing.interact_size = Vec2::new(28.0, 26.0);
    style.spacing.slider_width = 145.0;
    style.spacing.indent = 14.0;
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.spacing.scroll.bar_width = 4.0;
    style.spacing.scroll.floating_width = 4.0;
    style.spacing.scroll.floating_allocated_width = 4.0;
    style.spacing.scroll.handle_min_length = 24.0;
    style.spacing.scroll.foreground_color = true;
    style.spacing.scroll.dormant_handle_opacity = 0.22;
    style.spacing.scroll.active_handle_opacity = 0.42;
    style.spacing.scroll.interact_handle_opacity = 0.7;
    style.spacing.scroll.dormant_background_opacity = 0.0;
    style.spacing.scroll.active_background_opacity = 0.0;
    style.spacing.scroll.interact_background_opacity = 0.15;
    style.spacing.scroll.kinetic.rubber_band = true;
    style.spacing.scroll.kinetic.decay_time = 0.5;
    style.spacing.scroll.kinetic.stop_distance = 0.5;
    style.interaction.tooltip_delay = 0.16;
    style.interaction.show_tooltips_only_when_still = false;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(15.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(10.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(11.0, FontFamily::Monospace),
    );
    ctx.set_global_style(style);

    ctx.set_visuals_of(egui::Theme::Dark, visuals_for(dark));
    ctx.set_visuals_of(egui::Theme::Light, visuals_for(light));
    ctx.set_theme(match mode {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
    });

    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique("lela.palette"), active);
        data.insert_temp(egui::Id::unique("lela.theme-mode"), mode);
    });
    ctx.request_repaint();
}

fn visuals_for(palette: Palette) -> Visuals {
    let mut visuals = if palette.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.override_text_color = Some(palette.text);
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.surface;
    visuals.extreme_bg_color = palette.surface_alt;
    visuals.faint_bg_color = palette.surface_alt;
    visuals.code_bg_color = palette.surface_alt;
    visuals.selection.bg_fill = palette.accent_soft_strong;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.hyperlink_color = palette.accent_ink;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LG);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS);
    visuals.window_shadow = Shadow {
        offset: [0, 12],
        blur: 42,
        spread: 0,
        color: palette.shadow,
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: palette.shadow,
    };
    visuals.striped = false;

    let base = |fill: Color32, stroke: Color32, fg: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: CornerRadius::same(RADIUS_SM),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    };

    visuals.widgets.noninteractive = base(palette.surface, palette.border, palette.text);
    visuals.widgets.inactive = base(palette.surface_alt, palette.border, palette.text);
    visuals.widgets.hovered = base(palette.elevated, palette.border_strong, palette.text);
    visuals.widgets.active = base(palette.accent_soft, palette.accent, palette.text);
    visuals.widgets.open = base(palette.elevated, palette.border_strong, palette.text);

    visuals
}

pub fn muted_frame(palette: Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.surface_alt)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(egui::Margin::symmetric(10, 7))
}

pub fn section_label(ui: &mut egui::Ui, icon: Option<&str>, text: &str) {
    let palette = Palette::get(ui.ctx());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            ui.label(
                egui::RichText::new(icon)
                    .family(FontFamily::Name(crate::ui::icons::FAMILY.into()))
                    .size(12.0)
                    .color(palette.text_faint),
            );
        }
        ui.label(
            egui::RichText::new(text.to_uppercase())
                .size(9.5)
                .strong()
                .color(palette.text_muted),
        );
    });
    ui.add_space(1.0);
}

pub fn helper(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .size(10.0)
            .color(Palette::get(ui.ctx()).text_faint),
    );
}

pub fn divider(ui: &mut egui::Ui) {
    let palette = Palette::get(ui.ctx());
    ui.add_space(6.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette.border);
    ui.add_space(6.0);
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 * (1.0 - t) + y as f32 * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}
