// В release-сборке не показываем консольное окно Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod catalog;
mod covers;
mod qr;
mod server;
mod settings;
mod theme;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("QYZYLJAR CREATIVE CENTRE · Цифровая библиотека")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1000.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "QYZYLJAR Library",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
