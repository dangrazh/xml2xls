use eframe::egui;

use crate::gui::state::{AppState, FieldStat, XmlTypeOverview};
use crate::gui::theme::Colors;

/// Render the type review panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    ui.heading("Step 5: Review XML Types and Fields");
    ui.add_space(8.0);

    if state.xml_types.is_empty() {
        ui.label(
            egui::RichText::new("No XML types detected. Run the parse step first.")
                .color(Colors::NOT_STARTED)
                .italics(),
        );
        return;
    }

    // Load type overview if needed
    if state.xml_types.is_empty() {
        load_type_overview(state);
    }

    // Type selector
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Select XML Type:").strong());

        let current_label = state
            .selected_type_index
            .and_then(|idx| state.xml_types.get(idx))
            .map(|t| format!("{} ({} docs)", t.type_name, t.doc_count))
            .unwrap_or_else(|| "Select a type...".to_string());

        // Clone type names for the combo box to avoid borrow issues
        let type_entries: Vec<(usize, String, usize)> = state
            .xml_types
            .iter()
            .enumerate()
            .map(|(idx, t)| (idx, t.type_name.clone(), t.doc_count))
            .collect();

        let mut new_selection = state.selected_type_index;

        egui::ComboBox::from_id_salt("xml_type_selector")
            .selected_text(&current_label)
            .show_ui(ui, |ui| {
                for (idx, type_name, doc_count) in &type_entries {
                    let label = format!("{} ({} docs)", type_name, doc_count);
                    if ui
                        .selectable_value(&mut new_selection, Some(*idx), &label)
                        .clicked()
                    {
                        // Selection changed — will load stats below
                    }
                }
            });

        // Handle selection change outside the closure
        if new_selection != state.selected_type_index {
            state.selected_type_index = new_selection;
            if let Some(idx) = new_selection {
                if let Some(type_name) = type_entries.get(idx).map(|(_, name, _)| name.clone()) {
                    load_field_stats(state, &type_name);
                }
            }
        }
    });

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    // Field statistics table
    if state.type_fields.is_empty() {
        if state.selected_type_index.is_some() {
            ui.label(
                egui::RichText::new("No fields found for this type.")
                    .color(Colors::NOT_STARTED)
                    .italics(),
            );
        } else {
            ui.label(
                egui::RichText::new("Select a type above to view field statistics.")
                    .color(Colors::NOT_STARTED)
                    .italics(),
            );
        }
    } else {
        ui.label(
            egui::RichText::new(format!(
                "Fields for type '{}' ({} fields):",
                state
                    .selected_type_index
                    .and_then(|idx| state.xml_types.get(idx))
                    .map(|t| t.type_name.as_str())
                    .unwrap_or(""),
                state.type_fields.len()
            ))
            .strong(),
        );
        ui.add_space(4.0);

        let fields = state.type_fields.clone();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui_extras::TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(egui_extras::Column::initial(300.0).at_least(100.0))  // Tag Name
                    .column(egui_extras::Column::initial(80.0).at_least(50.0))   // Max Depth
                    .column(egui_extras::Column::initial(80.0).at_least(50.0))   // Max Reps
                    .column(egui_extras::Column::initial(80.0).at_least(50.0))   // Min Reps
                    .column(egui_extras::Column::initial(90.0).at_least(50.0))   // Avg Reps
                    .column(egui_extras::Column::initial(200.0).at_least(80.0).clip(true))  // Sample Value
                    .header(22.0, |mut header| {
                        header.col(|ui| { ui.strong("Tag Name"); });
                        header.col(|ui| { ui.strong("Tree Depth"); });
                        header.col(|ui| { ui.strong("Max Reps"); });
                        header.col(|ui| { ui.strong("Min Reps"); });
                        header.col(|ui| { ui.strong("Avg Reps"); });
                        header.col(|ui| { ui.strong("Sample Value"); });
                    })
                    .body(|body| {
                        body.rows(20.0, fields.len(), |mut row| {
                            let idx = row.index();
                            if let Some(field) = fields.get(idx) {
                                row.col(|ui| {
                                    ui.label(
                                        egui::RichText::new(&field.tag_name)
                                            .monospace()
                                            .size(11.0),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(field.max_depth.to_string());
                                });
                                row.col(|ui| {
                                    let color = if field.max_repetitions > 1 {
                                        Colors::WARNING
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.label(
                                        egui::RichText::new(field.max_repetitions.to_string())
                                            .color(color),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(field.min_repetitions.to_string());
                                });
                                row.col(|ui| {
                                    ui.label(format!("{:.2}", field.avg_repetitions));
                                });
                                row.col(|ui| {
                                    ui.label(
                                        egui::RichText::new(&field.sample_value)
                                            .monospace()
                                            .size(11.0),
                                    );
                                });
                            }
                        });
                    });
            });
    }

    // Auto-complete this step when types are loaded
    if !state.xml_types.is_empty() {
        state.workflow.set_status(
            crate::gui::workflow::WorkflowStep::TypeReview,
            crate::gui::workflow::StepStatus::Completed,
        );
    }
}

/// Load XML type overview from the database.
pub fn load_type_overview(state: &mut AppState) {
    
    
    let db = crate::fileprocessor::DataBase::new(&state.db_path, &state.config_content);
    let types_overview = db.get_xml_types_overview();
    

    state.xml_types = types_overview
        .into_iter()
        .map(|(type_name, doc_count)| XmlTypeOverview {
            type_name,
            doc_count,
        })
        .collect();

    // Auto-select first type if available
    if !state.xml_types.is_empty() && state.selected_type_index.is_none() {
        state.selected_type_index = Some(0);
        let type_name = state.xml_types[0].type_name.clone();
        load_field_stats(state, &type_name);
    }
}

/// Load field statistics for a specific XML type.
fn load_field_stats(state: &mut AppState, type_name: &str) {
    let db = crate::fileprocessor::DataBase::new(&state.db_path, &state.config_content);
    let stats = db.get_single_xml_type_stats(type_name);
    let sample_values = db.get_first_doc_sample_values(type_name);
    

    state.type_fields = stats
        .into_iter()
        .map(|(tag_name, max_depth, max_reps, min_reps, avg_reps)| {
            let sample_value = sample_values
                .get(&tag_name)
                .cloned()
                .unwrap_or_default();
            FieldStat {
                tag_name,
                max_depth,
                max_repetitions: max_reps,
                min_repetitions: min_reps,
                avg_repetitions: avg_reps,
                sample_value,
            }
        })
        .collect();
}
