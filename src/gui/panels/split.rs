use eframe::egui;

use crate::gui::background;
use crate::gui::state::{AppState, GuiLogLevel};
use crate::gui::theme::Colors;
use crate::gui::workflow::StepStatus;

/// Render the split configuration and execution panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState, ctx: &egui::Context) {
    ui.heading("Step 2: Split File into Documents");
    ui.add_space(8.0);

    if let Some(ref path) = state.input_file_path {
        ui.label(format!("Input file: {}", path.display()));
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    // Regex configuration
    ui.label(egui::RichText::new("Split Pattern (Regex)").strong());
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.radio_value(&mut state.use_custom_regex, false, "Default regex:");
        ui.label(
            egui::RichText::new(&state.default_regex)
                .monospace()
                .color(if !state.use_custom_regex {
                    Colors::INFO
                } else {
                    Colors::NOT_STARTED
                }),
        );
    });

    ui.horizontal(|ui| {
        ui.radio_value(&mut state.use_custom_regex, true, "Custom regex:");
    });

    if state.use_custom_regex {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut state.custom_regex)
                    .desired_width(400.0)
                    .hint_text("Enter custom regex pattern")
                    .font(egui::TextStyle::Monospace),
            );

            // Validate regex on change
            if response.changed() {
                validate_regex(state);
            }
        });

        if let Some(ref error) = state.regex_validation_error {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new(error).color(Colors::ERROR));
            });
        }
    }

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    // Action buttons
    let can_start = !state.is_processing
        && state.input_file_path.is_some()
        && state.regex_validation_error.is_none()
        && (!state.use_custom_regex || !state.custom_regex.is_empty());

    ui.horizontal(|ui| {
        if state.is_processing {
            if ui.button("Cancel").clicked() {
                state.cancel_processing();
            }
        } else {
            let start_btn = ui.add_enabled(can_start, egui::Button::new("Start Split"));
            if start_btn.clicked() {
                start_split(state, ctx);
            }
        }
    });

    // Progress bar
    if state.is_processing || state.progress > 0.0 {
        ui.add_space(8.0);
        let progress_bar = egui::ProgressBar::new(state.progress)
            .show_percentage()
            .animate(state.is_processing);
        ui.add(progress_bar);

        if !state.progress_message.is_empty() {
            ui.label(&state.progress_message);
        }
    }

    // Results summary
    let step_status = state.workflow.status(crate::gui::workflow::WorkflowStep::Split);
    if step_status == StepStatus::Completed {
        ui.add_space(12.0);
        ui.group(|ui| {
            ui.label(egui::RichText::new("Split Results").strong());
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label("Total documents:");
                ui.label(
                    egui::RichText::new(state.total_documents.to_string())
                        .strong()
                        .monospace(),
                );
            });

            ui.horizontal(|ui| {
                ui.label("Valid:");
                ui.label(
                    egui::RichText::new(state.valid_documents.to_string())
                        .color(Colors::VALID_DOC)
                        .strong()
                        .monospace(),
                );
            });

            ui.horizontal(|ui| {
                ui.label("Invalid:");
                ui.label(
                    egui::RichText::new(state.invalid_documents.to_string())
                        .color(if state.invalid_documents > 0 {
                            Colors::INVALID_DOC
                        } else {
                            Colors::VALID_DOC
                        })
                        .strong()
                        .monospace(),
                );
            });
        });
    }

    if step_status == StepStatus::Failed {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Split failed. Check the log for details.")
                .color(Colors::ERROR),
        );
    }

    if step_status == StepStatus::Cancelled {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Split was cancelled.")
                .color(Colors::CANCELLED),
        );
    }
}

fn validate_regex(state: &mut AppState) {
    if state.custom_regex.is_empty() {
        state.regex_validation_error = Some("Regex pattern cannot be empty.".to_string());
        return;
    }

    match regex::Regex::new(&state.custom_regex) {
        Ok(_) => {
            state.regex_validation_error = None;
        }
        Err(e) => {
            state.regex_validation_error = Some(format!("Invalid regex: {}", e));
        }
    }
}

fn start_split(state: &mut AppState, ctx: &egui::Context) {
    let file_path = match &state.input_file_path {
        Some(p) => p.to_string_lossy().to_string(),
        None => return,
    };

    let regex = state.active_regex().to_string();

    // Validate regex before starting
    if let Err(e) = regex::Regex::new(&regex) {
        state.log(GuiLogLevel::Error, format!("Invalid regex: {}", e));
        return;
    }

    state.workflow.set_status(
        crate::gui::workflow::WorkflowStep::Split,
        StepStatus::Running,
    );

    let (tx, cancel_token) = state.begin_processing();

    background::spawn_split(
        tx,
        cancel_token,
        state.db_path.clone(),
        state.config_content.clone(),
        file_path,
        regex,
        ctx.clone(),
    );
}
