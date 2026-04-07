#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // hide console window on Windows in release

use eframe::egui;

use xml2xls::gui::app::XmlBatchProcessorApp;
use xml2xls::gui::state::{AppState, GuiLogLevel, TabledefSource};

/// Embedded application icon (256x256 PNG).
const EMBEDDED_ICON: &[u8] = include_bytes!("../app_icon_new.ico");

/// Load the application icon from the embedded ICO file.
/// Falls back to None if decoding fails.
fn load_icon() -> Option<egui::IconData> {
    // ICO header: 6 bytes (reserved + type + count)
    // Each entry: 16 bytes. Pick the largest image.
    if EMBEDDED_ICON.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([EMBEDDED_ICON[4], EMBEDDED_ICON[5]]) as usize;
    let mut best_size = 0u32;
    let mut best_offset = 0usize;
    let mut best_len = 0usize;
    for i in 0..count {
        let base = 6 + i * 16;
        if base + 16 > EMBEDDED_ICON.len() {
            break;
        }
        let w = if EMBEDDED_ICON[base] == 0 { 256u32 } else { EMBEDDED_ICON[base] as u32 };
        let data_len = u32::from_le_bytes([
            EMBEDDED_ICON[base + 8], EMBEDDED_ICON[base + 9],
            EMBEDDED_ICON[base + 10], EMBEDDED_ICON[base + 11],
        ]) as usize;
        let data_offset = u32::from_le_bytes([
            EMBEDDED_ICON[base + 12], EMBEDDED_ICON[base + 13],
            EMBEDDED_ICON[base + 14], EMBEDDED_ICON[base + 15],
        ]) as usize;
        if w >= best_size {
            best_size = w;
            best_offset = data_offset;
            best_len = data_len;
        }
    }
    let png_data = EMBEDDED_ICON.get(best_offset..best_offset + best_len)?;
    let img = image::load_from_memory(png_data).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Embedded fallback for `tabledef.yaml`.
const EMBEDDED_TABLEDEF: &str = include_str!("../tabledef.yaml");

/// Resolve the tabledef configuration content.
/// Prefers an external file next to the executable; falls back to the embedded copy.
fn resolve_tabledef() -> (String, TabledefSource) {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            let external_path = parent.join("tabledef.yaml");
            if external_path.exists() {
                if let Ok(content) = std::fs::read_to_string(&external_path) {
                    return (content, TabledefSource::External(external_path));
                }
            }
        }
    }
    (EMBEDDED_TABLEDEF.to_string(), TabledefSource::Embedded)
}

/// Determine the database path in the system temp directory.
fn resolve_db_path() -> String {
    let temp_dir = std::env::temp_dir();
    let db_path = temp_dir.join("xml_batch_processor.db");
    db_path.to_string_lossy().to_string()
}

fn main() -> eframe::Result<()> {
    // Resolve configuration
    let (config_content, tabledef_source) = resolve_tabledef();
    let db_path = resolve_db_path();

    // Initialize application state
    let mut state = AppState::new(db_path.clone(), config_content.clone(), tabledef_source.clone());

    // Log startup info
    state.log(
        GuiLogLevel::Info,
        format!("Application started. Database: {}", db_path),
    );

    match &tabledef_source {
        TabledefSource::External(path) => {
            state.log(
                GuiLogLevel::Info,
                format!("Using external tabledef.yaml: {}", path.display()),
            );
        }
        TabledefSource::Embedded => {
            state.log(
                GuiLogLevel::Info,
                "Using embedded tabledef.yaml (no external file found).".to_string(),
            );
        }
    }

    // Ensure database tables exist
    {
        let db = xml2xls::fileprocessor::DataBase::new(&db_path, &config_content);
        db.ensure_tables();
        drop(db);
    }

    // Configure and launch the GUI
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1380.0, 920.0])
        .with_min_inner_size([920.0, 690.0])
        .with_title("XML Batch Processor");

    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "XML Batch Processor",
        options,
        Box::new(|_cc| {
            Ok(Box::new(XmlBatchProcessorApp::new(state)))
        }),
    )
}
