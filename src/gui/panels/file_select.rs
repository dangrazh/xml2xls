use eframe::egui;
use std::path::PathBuf;

use crate::gui::state::{AppState, GuiLogLevel};
use crate::gui::theme::Colors;
use crate::gui::workflow::StepStatus;

/// Render the file selection panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    ui.heading("Step 1: Select Input File");
    ui.add_space(8.0);

    ui.label("Select an XML or text file to process:");
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        if ui.button("Browse...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("XML/Text files", &["xml", "txt"])
                .pick_file()
            {
                handle_file_selection(state, path);
            }
        }

        if let Some(ref path) = state.input_file_path {
            ui.label(
                egui::RichText::new(path.display().to_string())
                    .monospace(),
            );
        } else {
            ui.label(
                egui::RichText::new("No file selected")
                    .color(Colors::NOT_STARTED)
                    .italics(),
            );
        }
    });

    ui.add_space(12.0);

    // Show file info if selected
    if let Some(ref path) = state.input_file_path {
        ui.group(|ui| {
            ui.label(egui::RichText::new("File Information").strong());
            ui.add_space(4.0);

            if let Ok(metadata) = std::fs::metadata(path) {
                let size = metadata.len();
                let size_str = if size >= 1_073_741_824 {
                    format!("{:.2} GB", size as f64 / 1_073_741_824.0)
                } else if size >= 1_048_576 {
                    format!("{:.2} MB", size as f64 / 1_048_576.0)
                } else if size >= 1024 {
                    format!("{:.2} KB", size as f64 / 1024.0)
                } else {
                    format!("{} bytes", size)
                };

                ui.horizontal(|ui| {
                    ui.label("File name:");
                    ui.label(
                        egui::RichText::new(
                            path.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default(),
                        )
                        .monospace(),
                    );
                });

                ui.horizontal(|ui| {
                    ui.label("File size:");
                    ui.label(egui::RichText::new(size_str).monospace());
                });

                ui.horizontal(|ui| {
                    ui.label("Status:");
                    ui.label(
                        egui::RichText::new("Ready to proceed")
                            .color(Colors::SUCCESS),
                    );
                });
            }
        });
    }

    ui.add_space(16.0);

    // Tabledef source info
    ui.group(|ui| {
        ui.label(egui::RichText::new("Configuration").strong());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("tabledef.yaml source:");
            match &state.tabledef_source {
                crate::gui::state::TabledefSource::External(path) => {
                    ui.label(
                        egui::RichText::new(format!("External: {}", path.display()))
                            .monospace()
                            .color(Colors::INFO),
                    );
                }
                crate::gui::state::TabledefSource::Embedded => {
                    ui.label(
                        egui::RichText::new("Embedded (built-in)")
                            .monospace()
                            .color(Colors::WARNING),
                    );
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Database path:");
            ui.label(egui::RichText::new(&state.db_path).monospace());
        });
    });
}

fn handle_file_selection(state: &mut AppState, path: PathBuf) {
    // Validate extension
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    if extension != "xml" && extension != "txt" {
        state.log(
            GuiLogLevel::Error,
            format!("Invalid file extension '.{}'. Only .xml and .txt files are supported.", extension),
        );
        return;
    }

    // Check UTF-8 validity by reading first bytes
    match validate_utf8(&path) {
        Ok(()) => {
            state.log(
                GuiLogLevel::Info,
                format!("File selected: {}", path.display()),
            );
            // Default the export path to the same directory as the input file
            if let Some(parent) = path.parent() {
                state.export_path = Some(parent.to_path_buf());
            }
            state.input_file_path = Some(path);
            state.workflow.set_status(
                crate::gui::workflow::WorkflowStep::FileSelection,
                StepStatus::Completed,
            );
        }
        Err(err) => {
            state.log(GuiLogLevel::Error, format!("File validation failed: {}", err));
        }
    }
}

fn validate_utf8(path: &PathBuf) -> Result<(), String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("Cannot open file: {}", e))?;

    // Read first 8KB to check UTF-8 validity
    let mut buffer = vec![0u8; 8192];
    let bytes_read = file
        .read(&mut buffer)
        .map_err(|e| format!("Cannot read file: {}", e))?;
    buffer.truncate(bytes_read);

    // Check for BOM and strip it
    let start = if buffer.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3 // UTF-8 BOM
    } else {
        0
    };

    std::str::from_utf8(&buffer[start..])
        .map_err(|e| format!("File is not valid UTF-8: {}", e))?;

    Ok(())
}
