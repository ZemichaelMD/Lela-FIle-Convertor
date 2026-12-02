//! Material Design Icons (Pictogrammers) integration.
//!
//! The font is bundled from the egui_icons crate (MIT/Apache-2.0 assets,
//! MDI is licensed under SIL OFL 1.1). Only codepoints are re-exported here,
//! which keeps the icons independent of the crate's egui version.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, RichText};

pub const FAMILY: &str = "mdi";

pub const FOLDER_OPEN: &str = "\u{f0770}";
pub const FOLDER: &str = "\u{f024b}";
pub const FOLDER_OUTLINE: &str = "\u{f0256}";
pub const FOLDER_MOVE: &str = "\u{f0252}";
pub const FILE_PLUS: &str = "\u{f0752}";
pub const FILE_IMAGE: &str = "\u{f021f}";
pub const FILE_VIDEO: &str = "\u{f022b}";
pub const REFRESH: &str = "\u{f0450}";
pub const MAGNIFY: &str = "\u{f0349}";
pub const TRASH: &str = "\u{f0a79}";
pub const CLOSE: &str = "\u{f0156}";
pub const CHECK: &str = "\u{f012c}";
pub const BOOKMARK: &str = "\u{f00c0}";
pub const BOOKMARK_OUTLINE: &str = "\u{f00c3}";
pub const CHECK_CIRCLE: &str = "\u{f05e0}";
pub const ALERT: &str = "\u{f0026}";
pub const ALERT_CIRCLE: &str = "\u{f0028}";
pub const INFO: &str = "\u{f02fd}";
pub const CHEVRON_DOWN: &str = "\u{f0140}";
pub const CHEVRON_UP: &str = "\u{f0143}";
pub const CHEVRON_RIGHT: &str = "\u{f0142}";
pub const ARROW_RIGHT: &str = "\u{f0054}";
pub const PLAY: &str = "\u{f040a}";
pub const PAUSE: &str = "\u{f03e4}";
pub const STEP_BACKWARD: &str = "\u{f04d5}";
pub const STEP_FORWARD: &str = "\u{f04d7}";
pub const REPEAT: &str = "\u{f0456}";
pub const REPEAT_OFF: &str = "\u{f0457}";
pub const PENCIL: &str = "\u{f03eb}";
pub const CROP: &str = "\u{f019e}";
pub const ROTATE_RIGHT: &str = "\u{f0467}";
pub const ROTATE_LEFT: &str = "\u{f0465}";
pub const RESTORE: &str = "\u{f099b}";
pub const STOP: &str = "\u{f04db}";
pub const IMAGE: &str = "\u{f02e9}";
pub const IMAGE_MULTIPLE: &str = "\u{f02f9}";
pub const IMAGE_OUTLINE: &str = "\u{f0976}";
pub const MOVIE: &str = "\u{f0381}";
pub const MOVIE_OPEN: &str = "\u{f0fce}";
pub const FILMSTRIP: &str = "\u{f0230}";
pub const COG: &str = "\u{f0493}";
pub const TUNE: &str = "\u{f062e}";
pub const PALETTE: &str = "\u{f03d8}";
pub const SUN: &str = "\u{f0599}";
pub const MOON: &str = "\u{f0594}";
pub const OPEN_IN_NEW: &str = "\u{f03cc}";
pub const SELECT_ALL: &str = "\u{f0486}";
pub const CHECK_ALL: &str = "\u{f012d}";
pub const CHECKBOX_BLANK: &str = "\u{f0131}";
pub const CHECKBOX_MARKED: &str = "\u{f0132}";
pub const SWAP_HORIZONTAL: &str = "\u{f04e1}";
pub const SELECT_OFF: &str = "\u{f0488}";
pub const SELECT_INVERSE: &str = "\u{f0487}";
pub const EXPORT: &str = "\u{f0207}";
pub const TRAY_DOWN: &str = "\u{f0120}";
pub const DOWNLOAD: &str = "\u{f01da}";
pub const UPLOAD: &str = "\u{f0552}";
pub const HARDDISK: &str = "\u{f02ca}";
pub const CLOCK: &str = "\u{f0954}";
pub const DOTS_HORIZONTAL: &str = "\u{f01d8}";
pub const ARROW_DOWN_BOLD: &str = "\u{f072e}";
pub const CAMERA: &str = "\u{f0100}";
pub const STAR: &str = "\u{f04ce}";
pub const STAR_OUTLINE: &str = "\u{f04d2}";
pub const EYE: &str = "\u{f0208}";
pub const EYE_OFF: &str = "\u{f0209}";
pub const FILTER: &str = "\u{f0232}";
pub const SPEEDOMETER: &str = "\u{f04c5}";
pub const LIGHTNING: &str = "\u{f140b}";
pub const PLUS: &str = "\u{f0415}";
pub const MINUS: &str = "\u{f0374}";
pub const WINDOW_CLOSE: &str = "\u{f05ad}";
pub const WINDOW_MINIMIZE: &str = "\u{f05b0}";
pub const WINDOW_MAXIMIZE: &str = "\u{f05af}";
pub const CONTENT_COPY: &str = "\u{f018f}";
pub const DELETE_OUTLINE: &str = "\u{f09e7}";
pub const PLAYLIST_CHECK: &str = "\u{f05c7}";
pub const VIEW_DASHBOARD: &str = "\u{f056e}";
pub const VIEW_LIST: &str = "\u{f0572}";
pub const VIEW_GRID: &str = "\u{f0570}";
pub const SIDEBAR_RIGHT: &str = "\u{f06fe}";
pub const ZIP_BOX: &str = "\u{f05c4}";
pub const FILE_DOCUMENT: &str = "\u{f0219}";
pub const GITHUB: &str = "\u{f02a4}";
pub const ACCOUNT_CIRCLE: &str = "\u{f0009}";
pub const HEART: &str = "\u{f02d1}";
pub const LICENSE: &str = "\u{f0fc3}";
pub const LANGUAGE_RUST: &str = "\u{f1617}";

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        FAMILY.to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../assets/fonts/mdi.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Name(FAMILY.into()))
        .or_default()
        .push(FAMILY.to_owned());
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(FAMILY.to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push(FAMILY.to_owned());
    ctx.set_fonts(fonts);
}

pub fn family() -> FontFamily {
    FontFamily::Name(FAMILY.into())
}

pub fn icon(glyph: &str) -> RichText {
    RichText::new(glyph).family(family())
}

pub fn icon_sized(glyph: &str, size: f32) -> RichText {
    icon(glyph).size(size)
}
