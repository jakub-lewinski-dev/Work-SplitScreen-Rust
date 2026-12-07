// W wydaniu na Windows nie otwieramy okna konsoli.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use splitscreen::{app::App, server};
use std::sync::Arc;

fn icon() -> Option<egui::IconData> {
    let img = image::load_from_memory_with_format(include_bytes!("../assets/icon.ico"), image::ImageFormat::Ico).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

fn main() -> eframe::Result {
    let rt = Arc::new(tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime"));
    let cfg = server::ServerConfig::from_env();

    // `splitscreen-workspace --server` = sam serwer sesji bez okna (jak `node server.js`)
    if std::env::args().any(|a| a == "--server") {
        rt.block_on(async {
            match server::start(cfg).await {
                Ok(h) => {
                    let _ = tokio::signal::ctrl_c().await;
                    h.save_now();
                }
                Err(e) => eprintln!("Nie udało się uruchomić serwera: {e}"),
            }
        });
        return Ok(());
    }

    // Serwer działa w tle aplikacji (jak w Electronie); gdy port jest zajęty, aplikacja
    // działa jako klient serwera, który już tam stoi.
    let server = match rt.block_on(server::start(cfg)) {
        Ok(h) => Some(h),
        Err(e) => { eprintln!("Serwer nie wystartował ({e}) – łączę się z istniejącym na porcie 3000"); None }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([640.0, 400.0])
        .with_title("Work SplitScreen - LAN Notepad");
    if let Some(i) = icon() { viewport = viewport.with_icon(i); }

    eframe::run_native(
        "Splitscreen Workspace",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(move |cc| Ok(Box::new(App::new(cc, rt, server)))),
    )
}
