use eframe::egui;

use crate::gui::state::{AppState, GuiLogLevel, LogLevelFilter};
use crate::gui::theme::Colors;

/// Render the always-visible log panel at the bottom.
pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Log").strong());

        ui.separator();

        // Filter buttons
        let filters = [
            (LogLevelFilter::All, "All"),
            (LogLevelFilter::Info, "Info"),
            (LogLevelFilter::Warning, "Warn"),
            (LogLevelFilter::Error, "Error"),
        ];

        for (filter, label) in &filters {
            if ui
                .selectable_label(state.log_filter == *filter, *label)
                .clicked()
            {
                state.log_filter = *filter;
            }
        }

        ui.separator();

        ui.label(format!("{} entries", state.log_entries.len()));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Clear").clicked() {
                state.log_entries.clear();
            }

            if ui.button("Save Log...").clicked() {
                save_log(state);
            }
        });
    });

    ui.separator();

    // Scrollable log area
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            let filtered_entries: Vec<_> = state
                .log_entries
                .iter()
                .filter(|entry| match state.log_filter {
                    LogLevelFilter::All => true,
                    LogLevelFilter::Info => entry.level == GuiLogLevel::Info,
                    LogLevelFilter::Warning => entry.level == GuiLogLevel::Warning,
                    LogLevelFilter::Error => entry.level == GuiLogLevel::Error,
                })
                .collect();

            if filtered_entries.is_empty() {
                ui.label(
                    egui::RichText::new("No log entries.")
                        .color(Colors::NOT_STARTED)
                        .italics(),
                );
            } else {
                for entry in &filtered_entries {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(&entry.timestamp)
                                .monospace()
                                .size(11.0)
                                .color(Colors::NOT_STARTED),
                        );

                        let (level_text, level_color) = match entry.level {
                            GuiLogLevel::Info => ("INFO", Colors::INFO),
                            GuiLogLevel::Warning => ("WARN", Colors::WARNING),
                            GuiLogLevel::Error => ("ERROR", Colors::ERROR),
                        };

                        ui.label(
                            egui::RichText::new(format!("[{}]", level_text))
                                .monospace()
                                .size(11.0)
                                .color(level_color),
                        );

                        ui.label(
                            egui::RichText::new(&entry.message)
                                .size(11.0),
                        );
                    });
                }
            }
        });
}

fn save_log(state: &AppState) {
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("Text files", &["txt"])
        .set_file_name("log_export.txt")
        .save_file()
    {
        let mut content = String::new();
        for entry in &state.log_entries {
            content.push_str(&format!(
                "{} [{}] {}\n",
                entry.timestamp,
                entry.level.label(),
                entry.message
            ));
        }

        if let Err(e) = std::fs::write(&path, &content) {
            eprintln!("Failed to save log: {}", e);
        }
    }
}
