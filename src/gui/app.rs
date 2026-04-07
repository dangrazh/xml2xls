use eframe::egui;

use super::background::BackgroundMessage;
use super::panels;
use super::state::{AppState, GuiLogLevel};
use super::theme;
use super::workflow::{StepStatus, WorkflowStep};

pub struct XmlBatchProcessorApp {
    pub state: AppState,
    theme_applied: bool,
}

impl XmlBatchProcessorApp {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            theme_applied: false,
        }
    }

    /// Poll background message channel for updates.
    fn poll_background_messages(&mut self) {
        // Take the receiver out to avoid borrow conflicts
        let rx = match self.state.bg_receiver.take() {
            Some(rx) => rx,
            None => return,
        };

        // Collect all pending messages
        let mut messages = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            messages.push(msg);
        }

        // Put the receiver back
        self.state.bg_receiver = Some(rx);

        // Process collected messages
        for msg in messages {
            match msg {
                BackgroundMessage::Progress(pct, message) => {
                    self.state.progress = pct;
                    self.state.progress_message = message;
                }
                BackgroundMessage::LogEntry(entry) => {
                    self.state.log_entries.push(entry);
                }
                BackgroundMessage::SplitComplete(result) => {
                    self.state.is_processing = false;
                    self.state.progress = 1.0;
                    self.state.total_documents = result.total_documents;
                    self.state.valid_documents = result.valid_documents;
                    self.state.invalid_documents = result.invalid_documents;
                    self.state.workflow.set_status(WorkflowStep::Split, StepStatus::Completed);
                    // Auto-complete Preview (view-only step)
                    self.state.workflow.set_status(WorkflowStep::Preview, StepStatus::Completed);
                }
                BackgroundMessage::ParseComplete(result) => {
                    self.state.is_processing = false;
                    self.state.progress = 1.0;
                    self.state.workflow.set_status(WorkflowStep::Parse, StepStatus::Completed);
                    self.state.log(
                        GuiLogLevel::Info,
                        format!(
                            "Parse complete: {} parsed, {} errors",
                            result.documents_parsed, result.documents_errored
                        ),
                    );
                    // Load type overview
                    panels::type_review::load_type_overview(&mut self.state);
                }
                BackgroundMessage::ExportComplete(result) => {
                    self.state.is_processing = false;
                    self.state.progress = 1.0;
                    self.state.exported_file_path = Some(result.output_file);
                    self.state.workflow.set_status(WorkflowStep::Export, StepStatus::Completed);
                }
                BackgroundMessage::Error(msg) => {
                    self.state.is_processing = false;
                    self.state.log(GuiLogLevel::Error, msg);

                    // Mark current running step as failed
                    let current = self.state.workflow.current_step;
                    if self.state.workflow.status(current) == StepStatus::Running {
                        self.state.workflow.set_status(current, StepStatus::Failed);
                    }
                }
                BackgroundMessage::Cancelled => {
                    self.state.is_processing = false;
                    self.state.log(GuiLogLevel::Warning, "Operation cancelled.".to_string());

                    let current = self.state.workflow.current_step;
                    if self.state.workflow.status(current) == StepStatus::Running {
                        self.state.workflow.set_status(current, StepStatus::Cancelled);
                    }
                }
            }
        }
    }

    /// Render the workflow step bar at the top.
    fn render_step_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for step in WorkflowStep::ALL {
                let status = self.state.workflow.status(*step);
                let is_current = self.state.workflow.current_step == *step;

                let icon = theme::status_icon(&status);
                let color = theme::status_color(&status);

                let text = format!("{} {}", icon, step);

                let button = if is_current {
                    egui::Button::new(
                        egui::RichText::new(&text)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(theme::Colors::STEP_ACTIVE_BG)
                } else if status == StepStatus::Completed {
                    egui::Button::new(
                        egui::RichText::new(&text)
                            .color(egui::Color32::WHITE),
                    )
                    .fill(theme::Colors::STEP_COMPLETED_BG)
                } else {
                    egui::Button::new(
                        egui::RichText::new(&text)
                            .color(color),
                    )
                };

                if ui.add(button).clicked() && !self.state.is_processing {
                    let target = *step;
                    self.state.clear_downstream(target);
                    self.state.workflow.go_to_step(target);
                }

                if step.index() < WorkflowStep::ALL.len() - 1 {
                    ui.label(
                        egui::RichText::new("\u{25B6}")
                            .color(theme::Colors::NOT_STARTED)
                            .size(10.0),
                    );
                }
            }
        });
    }

    /// Render navigation buttons.
    fn render_navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let can_back = self.state.workflow.can_go_backward() && !self.state.is_processing;
            let can_forward = self.state.workflow.can_go_forward() && !self.state.is_processing;

            if ui
                .add_enabled(can_back, egui::Button::new("\u{25C0} Back"))
                .clicked()
            {
                let target_step = WorkflowStep::from_index(
                    self.state.workflow.current_step.index().saturating_sub(1),
                )
                .unwrap_or(WorkflowStep::FileSelection);
                self.state.clear_downstream(target_step);
                self.state.workflow.go_backward();
                self.state.progress = 0.0;
                self.state.progress_message = String::new();
            }

            if ui
                .add_enabled(can_forward, egui::Button::new("Next \u{25B6}"))
                .clicked()
            {
                self.state.workflow.go_forward();
                self.state.progress = 0.0;
                self.state.progress_message = String::new();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let current = self.state.workflow.current_step;
                let status = self.state.workflow.status(current);
                ui.label(
                    egui::RichText::new(format!("{}: {}", current, status))
                        .color(theme::status_color(&status)),
                );
            });
        });
    }
}

impl eframe::App for XmlBatchProcessorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Apply theme once
        if !self.theme_applied {
            theme::apply_theme(ctx);
            self.theme_applied = true;
        }

        // Poll background messages
        self.poll_background_messages();

        // Top panel: step bar + navigation
        egui::TopBottomPanel::top("step_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            self.render_step_bar(ui);
            ui.add_space(2.0);
            self.render_navigation(ui);
            ui.add_space(4.0);
        });

        // Bottom panel: log
        egui::TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .default_height(150.0)
            .min_height(80.0)
            .show(ctx, |ui| {
                panels::log_panel::render(ui, &mut self.state);
            });

        // Central panel: current workflow step
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    match self.state.workflow.current_step {
                        WorkflowStep::FileSelection => {
                            panels::file_select::render(ui, &mut self.state);
                        }
                        WorkflowStep::Split => {
                            panels::split::render(ui, &mut self.state, ctx);
                        }
                        WorkflowStep::Preview => {
                            panels::preview::render(ui, &mut self.state);
                        }
                        WorkflowStep::Parse => {
                            panels::parse::render(ui, &mut self.state, ctx);
                        }
                        WorkflowStep::TypeReview => {
                            panels::type_review::render(ui, &mut self.state);
                        }
                        WorkflowStep::Export => {
                            panels::export::render(ui, &mut self.state, ctx);
                        }
                    }
                });
        });

        // Request repaint if processing (to keep progress bar animated)
        if self.state.is_processing {
            ctx.request_repaint();
        }
    }
}
