use eframe::egui;

use crate::gui::background;
use crate::gui::state::{AppState, GuiLogLevel};
use crate::gui::theme::Colors;
use crate::gui::workflow::StepStatus;

/// Render the parse configuration and execution panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState, ctx: &egui::Context) {
    ui.heading("Step 4: Parse XML Documents");
    ui.add_space(8.0);

    ui.label(format!(
        "{} valid documents available for parsing.",
        state.valid_documents
    ));

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    // Parse configuration
    ui.label(egui::RichText::new("Parse Settings").strong());
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        ui.label("Top Node Level (0-15):");
        let mut level = state.top_node_level as i32;
        if ui.add(egui::Slider::new(&mut level, 0..=15)).changed() {
            state.top_node_level = level as u8;
        }
    });

    ui.add_space(2.0);

    ui.horizontal(|ui| {
        ui.label("Document Type Distance (0-15):");
        let mut distance = state.document_type_distance as i32;
        if ui.add(egui::Slider::new(&mut distance, 0..=15)).changed() {
            state.document_type_distance = distance as u8;
        }
    });

    ui.add_space(4.0);

    // Attribute Usage radio buttons
    ui.horizontal(|ui| {
        ui.label("Attribute Usage:");
        use crate::fileprocessor::AttributeUsage;
        ui.radio_value(&mut state.attribute_usage, AttributeUsage::AddToTagName, "Add To Tag Name");
        ui.radio_value(&mut state.attribute_usage, AttributeUsage::AddToTagValue, "Add To Tag Value");
        ui.radio_value(&mut state.attribute_usage, AttributeUsage::AddSeparateTag, "Add Separate Tag");
        ui.radio_value(&mut state.attribute_usage, AttributeUsage::Ignore, "Ignore");
    });

    ui.add_space(4.0);

    ui.label(
        egui::RichText::new(
            "Top Node Level: depth at which to start parsing the tree.\n\
             Document Type Distance: depth from top node to the type-identifying tag.\n\
             Attribute Usage: how XML attributes are handled during parsing."
        )
        .weak()
        .size(11.0),
    );

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    // Action buttons
    let can_start = !state.is_processing && state.valid_documents > 0;

    ui.horizontal(|ui| {
        if state.is_processing {
            if ui.button("Cancel").clicked() {
                state.cancel_processing();
            }
        } else {
            let start_btn = ui.add_enabled(can_start, egui::Button::new("Start Parse"));
            if start_btn.clicked() {
                start_parse(state, ctx);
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

    // Results
    let step_status = state.workflow.status(crate::gui::workflow::WorkflowStep::Parse);
    if step_status == StepStatus::Completed {
        ui.add_space(12.0);
        ui.group(|ui| {
            ui.label(egui::RichText::new("Parse Results").strong());
            ui.add_space(4.0);
            ui.label(format!(
                "Detected {} XML type(s):",
                state.xml_types.len()
            ));
            for xml_type in &state.xml_types {
                ui.horizontal(|ui| {
                    ui.label("  \u{2022}");
                    ui.label(
                        egui::RichText::new(&xml_type.type_name)
                            .monospace()
                            .strong(),
                    );
                    ui.label(format!("({} documents)", xml_type.doc_count));
                });
            }
        });
    }

    if step_status == StepStatus::Failed {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Parse failed. Check the log for details.")
                .color(Colors::ERROR),
        );
    }

    if step_status == StepStatus::Cancelled {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Parse was cancelled.")
                .color(Colors::CANCELLED),
        );
    }
}

fn start_parse(state: &mut AppState, ctx: &egui::Context) {
    state.workflow.set_status(
        crate::gui::workflow::WorkflowStep::Parse,
        StepStatus::Running,
    );

    // Clear downstream
    state.xml_types.clear();
    state.type_fields.clear();
    state.selected_type_index = None;
    state.split_attributes.clear();
    state.exported_file_path = None;

    let top_node = if state.top_node_level == 0 {
        None
    } else {
        Some(state.top_node_level as usize)
    };

    let doc_type_dist = if state.document_type_distance == 0 {
        None
    } else {
        Some(state.document_type_distance as usize)
    };

    let (tx, cancel_token) = state.begin_processing();

    background::spawn_parse(
        tx,
        cancel_token,
        state.db_path.clone(),
        state.config_content.clone(),
        top_node,
        doc_type_dist,
        state.attribute_usage,
        ctx.clone(),
    );
}
