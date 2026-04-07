use eframe::egui;

/// Colour constants for the application theme.
pub struct Colors;

impl Colors {
    pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(76, 175, 80);
    pub const WARNING: egui::Color32 = egui::Color32::from_rgb(255, 152, 0);
    pub const ERROR: egui::Color32 = egui::Color32::from_rgb(244, 67, 54);
    pub const INFO: egui::Color32 = egui::Color32::from_rgb(33, 150, 243);
    pub const RUNNING: egui::Color32 = egui::Color32::from_rgb(33, 150, 243);
    pub const NOT_STARTED: egui::Color32 = egui::Color32::from_rgb(158, 158, 158);
    pub const CANCELLED: egui::Color32 = egui::Color32::from_rgb(255, 152, 0);
    pub const VALID_DOC: egui::Color32 = egui::Color32::from_rgb(76, 175, 80);
    pub const INVALID_DOC: egui::Color32 = egui::Color32::from_rgb(244, 67, 54);
    pub const STEP_ACTIVE_BG: egui::Color32 = egui::Color32::from_rgb(66, 66, 66);
    pub const STEP_COMPLETED_BG: egui::Color32 = egui::Color32::from_rgb(46, 125, 50);
    pub const PANEL_BG: egui::Color32 = egui::Color32::from_rgb(30, 30, 30);
}

/// Apply the application theme to the egui context.
pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    // Use slightly larger default spacing
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);

    ctx.set_style(style);

    // Use dark visuals
    ctx.set_visuals(egui::Visuals::dark());
}

/// Status indicator icon character.
pub fn status_icon(status: &super::workflow::StepStatus) -> &'static str {
    match status {
        super::workflow::StepStatus::NotStarted => "\u{25CB}",  // ○
        super::workflow::StepStatus::Running => "\u{25D4}",     // ◔
        super::workflow::StepStatus::Completed => "\u{25CF}",   // ●
        super::workflow::StepStatus::Failed => "\u{2716}",      // ✖
        super::workflow::StepStatus::Cancelled => "\u{25D1}",   // ◑
    }
}

/// Status colour.
pub fn status_color(status: &super::workflow::StepStatus) -> egui::Color32 {
    match status {
        super::workflow::StepStatus::NotStarted => Colors::NOT_STARTED,
        super::workflow::StepStatus::Running => Colors::RUNNING,
        super::workflow::StepStatus::Completed => Colors::SUCCESS,
        super::workflow::StepStatus::Failed => Colors::ERROR,
        super::workflow::StepStatus::Cancelled => Colors::CANCELLED,
    }
}
