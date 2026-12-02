#![forbid(unsafe_code)]

use lela_file_convertor::app::LelaApp;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([1080.0, 700.0])
        .with_title("Lela File Convertor")
        .with_resizable(true);

    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_titlebar_buttons_shown(true);
    }

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    #[cfg(feature = "screenshot")]
    let options = {
        let mut options = options;
        options.renderer = eframe::Renderer::Glow;
        options
    };

    eframe::run_native(
        "Lela File Convertor",
        options,
        Box::new(|cc| Ok(Box::new(LelaApp::new(cc)))),
    )
}
