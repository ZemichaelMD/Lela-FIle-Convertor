use lela_file_convertor::app::LelaApp;
use lela_file_convertor::core::model::ThemeMode;
use lela_file_convertor::ui;

fn frame(app: &mut LelaApp, ctx: &eframe::egui::Context) {
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1280.0, 820.0),
        )),
        ..Default::default()
    };
    let mut shown = false;
    let output = ctx.run_pass(input, |ctx| {
        ui::dialogs::show(app, ctx);
        shown = true;
    });
    assert!(shown, "dialog pass must run");
    output.drop_without_applying_deltas();
}

#[test]
fn about_dialog_renders_without_panicking() {
    let ctx = eframe::egui::Context::default();
    ui::icons::install(&ctx);
    ui::theme::apply(&ctx, ThemeMode::Dark);

    let mut app = LelaApp::initialize(&ctx);
    assert!(!app.dialogs.about_open, "about should start closed");

    app.open_about();
    assert!(app.dialogs.about_open);

    for _ in 0..3 {
        frame(&mut app, &ctx);
    }
    assert!(
        app.dialogs.about_open,
        "about must stay open until Close is pressed"
    );

    let area = ctx.memory(|memory| memory.area_rect(eframe::egui::Id::unique("about")));
    let area = area.expect("about modal should allocate an area");
    assert!(
        area.height() < 780.0,
        "about dialog is too tall for the 820px window: {}",
        area.height()
    );
    assert!(
        area.width() > 400.0 && area.width() < 500.0,
        "about dialog width drifted: {}",
        area.width()
    );

    app.dialogs.about_open = false;
    frame(&mut app, &ctx);
}
