use eframe::egui;
use std::collections::{HashMap, HashSet};

use crate::gui::background;
use crate::gui::state::{AppState, FieldStat, GuiLogLevel};
use crate::gui::theme::Colors;
use crate::gui::workflow::StepStatus;

/// Render the export panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState, ctx: &egui::Context) {
    ui.heading("Step 6: Export to Excel");
    ui.add_space(8.0);

    if state.xml_types.is_empty() {
        ui.label(
            egui::RichText::new("No XML types available. Complete the parse step first.")
                .color(Colors::NOT_STARTED)
                .italics(),
        );
        return;
    }

    // Attribute selection for row-splitting
    ui.label(egui::RichText::new("Row-Splitting Attributes (optional)").strong());
    ui.label(
        egui::RichText::new(
            "Select attributes whose repetitions should create separate rows in the output.\n\
             Leave unchecked for one row per document."
        )
        .weak()
        .size(11.0),
    );
    ui.add_space(4.0);

    // Populate the tag cache once (avoids per-frame DB queries)
    if !state.tags_cache_loaded {
        let db = crate::fileprocessor::DataBase::new(&state.db_path, &state.config_content);
        for xml_type in &state.xml_types.clone() {
            let stats = db.get_single_xml_type_stats(&xml_type.type_name);
            let sample_values = db.get_first_doc_sample_values(&xml_type.type_name);
            let field_stats: Vec<FieldStat> = stats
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
            state.cached_tags_by_type.insert(xml_type.type_name.clone(), field_stats);
        }
        state.tags_cache_loaded = true;
    }

    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 150.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let xml_types = state.xml_types.clone();
            for xml_type in &xml_types {
                let type_name = &xml_type.type_name;

                egui::CollapsingHeader::new(
                    egui::RichText::new(format!(
                        "{} ({} docs)",
                        type_name, xml_type.doc_count
                    ))
                    .strong(),
                )
                .default_open(xml_types.len() == 1)
                .show(ui, |ui| {
                    let fields = match state.cached_tags_by_type.get(type_name) {
                        Some(fields) => fields.clone(),
                        None => Vec::new(),
                    };
                    if fields.is_empty() {
                        ui.label(
                            egui::RichText::new("No data tags found.")
                                .color(Colors::NOT_STARTED)
                                .italics(),
                        );
                        return;
                    }

                    // Ensure we have an entry in split_attributes for this type
                    if !state.split_attributes.contains_key(type_name) {
                        state
                            .split_attributes
                            .insert(type_name.clone(), HashSet::new());
                    }

                    let type_name_owned = type_name.clone();
                    egui_extras::TableBuilder::new(ui)
                        .striped(true)
                        .resizable(true)
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(egui_extras::Column::initial(30.0).at_least(30.0).resizable(false))  // Checkbox
                        .column(egui_extras::Column::initial(270.0).at_least(100.0))  // Tag Name
                        .column(egui_extras::Column::initial(80.0).at_least(50.0))    // Tree Depth
                        .column(egui_extras::Column::initial(80.0).at_least(50.0))    // Max Reps
                        .column(egui_extras::Column::initial(80.0).at_least(50.0))    // Min Reps
                        .column(egui_extras::Column::initial(90.0).at_least(50.0))    // Avg Reps
                        .column(egui_extras::Column::initial(200.0).at_least(80.0).clip(true))  // Sample Value
                        .header(22.0, |mut header| {
                            header.col(|ui| { ui.label(""); });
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
                                        let selected = state
                                            .split_attributes
                                            .get(&type_name_owned)
                                            .map(|s| s.contains(&field.tag_name))
                                            .unwrap_or(false);
                                        let mut checked = selected;
                                        if ui.checkbox(&mut checked, "").changed() {
                                            if let Some(set) = state.split_attributes.get_mut(&type_name_owned) {
                                                if checked {
                                                    set.insert(field.tag_name.clone());
                                                } else {
                                                    set.remove(&field.tag_name);
                                                }
                                            }
                                        }
                                    });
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
        });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);

    // Export controls area with minimum height to ensure all elements are visible
    let min_controls_height: f32 = 350.0;
    // println!("Available height for controls: {}, min_controls_height: {}", ui.available_height(), min_controls_height);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), min_controls_height.max(ui.available_height())),
        egui::Layout::left_to_right(egui::Align::TOP),
        |ui| {
            // Export destination
            ui.horizontal(|ui| {
                ui.label("Export directory:");
                if ui.button("Browse...").clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        state.export_path = Some(path);
                    }
                }
                if let Some(ref path) = state.export_path {
                    ui.label(egui::RichText::new(path.display().to_string()).monospace());
                } else {
                    ui.label(
                        egui::RichText::new("No directory selected")
                            .color(Colors::NOT_STARTED)
                            .italics(),
                    );
                }
            });

            ui.add_space(8.0);

            // Export button
            let can_export = !state.is_processing;

            ui.horizontal(|ui| {
                if state.is_processing {
                    if ui.button("Cancel").clicked() {
                        state.cancel_processing();
                    }
                } else {
                    let export_btn = ui.add_enabled(can_export, egui::Button::new("Export to Excel"));
                    if export_btn.clicked() {
                        start_export(state, ctx);
                    }
                }
            });

            // Progress
            if state.is_processing {
                ui.add_space(8.0);
                let progress_bar = egui::ProgressBar::new(state.progress)
                    .show_percentage()
                    .animate(true);
                ui.add(progress_bar);
                if !state.progress_message.is_empty() {
                    ui.label(&state.progress_message);
                }
            }

            // Export result
            let step_status = state.workflow.status(crate::gui::workflow::WorkflowStep::Export);
            if step_status == StepStatus::Completed {
                let output_file = state.exported_file_path.clone();
                if let Some(ref file_path) = output_file {
                    ui.add_space(12.0);
                    ui.group(|ui| {
                        ui.label(egui::RichText::new("Export Complete").strong().color(Colors::SUCCESS));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Output file:");
                            ui.label(egui::RichText::new(file_path).monospace());
                        });

                        ui.add_space(4.0);
                        if ui.button("Open in Excel").clicked() {
                            if let Err(e) = opener::open(file_path) {
                                state.log(
                                    GuiLogLevel::Error,
                                    format!("Failed to open file: {}", e),
                                );
                            }
                        }
                    });
                }
            }

            if step_status == StepStatus::Failed {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Export failed. Check the log for details.")
                        .color(Colors::ERROR),
                );
            }
        },
    );
}

fn start_export(state: &mut AppState, ctx: &egui::Context) {
    state.workflow.set_status(
        crate::gui::workflow::WorkflowStep::Export,
        StepStatus::Running,
    );

    let file_name_root = state
        .input_file_path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "export".to_string());

    let out_path = state.export_path.as_ref().map(|p| p.to_string_lossy().to_string());

    // Build attrs_to_split_on: only include types that have at least one attribute selected
    let attrs: Option<HashMap<String, HashSet<String>>> = {
        let non_empty: HashMap<String, HashSet<String>> = state
            .split_attributes
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if non_empty.is_empty() {
            None
        } else {
            Some(non_empty)
        }
    };

    let (tx, cancel_token) = state.begin_processing();

    background::spawn_export(
        tx,
        cancel_token,
        state.db_path.clone(),
        state.config_content.clone(),
        out_path,
        file_name_root,
        attrs,
        ctx.clone(),
    );
}
