#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use browser_storage::StorageManager;
use browser_ui::SparrowApp;
use eframe::egui;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let incognito = std::env::args().any(|a| a == "--incognito");
    let storage = if incognito {
        StorageManager::open_in_memory()?
    } else {
        StorageManager::open_default()?
    };

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 480.0])
            .with_decorations(false)
            .with_title("Sparrow Browser"),
        ..Default::default()
    };

    eframe::run_native(
        "Sparrow Browser",
        native_options,
        Box::new(move |_cc| Ok(Box::new(SparrowApp::new(storage, incognito)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {}", e))?;

    Ok(())
}
