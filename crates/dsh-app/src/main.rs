#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1600.0, 960.0])
            .with_min_inner_size([1100.0, 700.0])
            .with_decorations(false)
            .with_maximized(true)
            .with_title("DSH Native"),
        ..Default::default()
    };

    eframe::run_native(
        "DSH Native",
        options,
        Box::new(|cc| Ok(Box::new(app::DshApp::new(cc)))),
    )
}
