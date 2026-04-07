use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WorkflowStep {
    FileSelection,
    Split,
    Preview,
    Parse,
    TypeReview,
    Export,
}

impl WorkflowStep {
    pub const ALL: &'static [WorkflowStep] = &[
        WorkflowStep::FileSelection,
        WorkflowStep::Split,
        WorkflowStep::Preview,
        WorkflowStep::Parse,
        WorkflowStep::TypeReview,
        WorkflowStep::Export,
    ];

    pub fn index(self) -> usize {
        match self {
            WorkflowStep::FileSelection => 0,
            WorkflowStep::Split => 1,
            WorkflowStep::Preview => 2,
            WorkflowStep::Parse => 3,
            WorkflowStep::TypeReview => 4,
            WorkflowStep::Export => 5,
        }
    }

    pub fn from_index(idx: usize) -> Option<WorkflowStep> {
        WorkflowStep::ALL.get(idx).copied()
    }

    /// Steps that should be cleared when navigating back to this step.
    pub fn downstream_steps(self) -> &'static [WorkflowStep] {
        match self {
            WorkflowStep::FileSelection => &[
                WorkflowStep::Split,
                WorkflowStep::Preview,
                WorkflowStep::Parse,
                WorkflowStep::TypeReview,
                WorkflowStep::Export,
            ],
            WorkflowStep::Split => &[
                WorkflowStep::Preview,
                WorkflowStep::Parse,
                WorkflowStep::TypeReview,
                WorkflowStep::Export,
            ],
            WorkflowStep::Preview => &[
                WorkflowStep::Parse,
                WorkflowStep::TypeReview,
                WorkflowStep::Export,
            ],
            WorkflowStep::Parse => &[WorkflowStep::TypeReview, WorkflowStep::Export],
            WorkflowStep::TypeReview => &[WorkflowStep::Export],
            WorkflowStep::Export => &[],
        }
    }
}

impl fmt::Display for WorkflowStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorkflowStep::FileSelection => write!(f, "File Selection"),
            WorkflowStep::Split => write!(f, "Split"),
            WorkflowStep::Preview => write!(f, "Preview"),
            WorkflowStep::Parse => write!(f, "Parse"),
            WorkflowStep::TypeReview => write!(f, "Type Review"),
            WorkflowStep::Export => write!(f, "Export"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StepStatus {
    NotStarted,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl Default for StepStatus {
    fn default() -> Self {
        StepStatus::NotStarted
    }
}

impl fmt::Display for StepStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StepStatus::NotStarted => write!(f, "Not Started"),
            StepStatus::Running => write!(f, "Running"),
            StepStatus::Completed => write!(f, "Completed"),
            StepStatus::Failed => write!(f, "Failed"),
            StepStatus::Cancelled => write!(f, "Cancelled"),
        }
    }
}

/// Manages workflow navigation and step status tracking.
pub struct WorkflowManager {
    pub current_step: WorkflowStep,
    pub step_status: HashMap<WorkflowStep, StepStatus>,
}

impl WorkflowManager {
    pub fn new() -> Self {
        let mut step_status = HashMap::new();
        for step in WorkflowStep::ALL {
            step_status.insert(*step, StepStatus::NotStarted);
        }
        Self {
            current_step: WorkflowStep::FileSelection,
            step_status,
        }
    }

    pub fn status(&self, step: WorkflowStep) -> StepStatus {
        self.step_status
            .get(&step)
            .copied()
            .unwrap_or(StepStatus::NotStarted)
    }

    pub fn set_status(&mut self, step: WorkflowStep, status: StepStatus) {
        self.step_status.insert(step, status);
    }

    /// Navigate forward if the current step is completed.
    pub fn can_go_forward(&self) -> bool {
        self.status(self.current_step) == StepStatus::Completed
            && self.current_step.index() < WorkflowStep::ALL.len() - 1
    }

    pub fn go_forward(&mut self) {
        if self.can_go_forward() {
            if let Some(next) = WorkflowStep::from_index(self.current_step.index() + 1) {
                self.current_step = next;
            }
        }
    }

    /// Navigate backward is always allowed.
    pub fn can_go_backward(&self) -> bool {
        self.current_step.index() > 0
    }

    /// Navigate backward and clear all downstream step statuses.
    pub fn go_backward(&mut self) {
        if self.can_go_backward() {
            if let Some(prev) = WorkflowStep::from_index(self.current_step.index() - 1) {
                // Clear downstream statuses
                for downstream in prev.downstream_steps() {
                    self.step_status.insert(*downstream, StepStatus::NotStarted);
                }
                self.current_step = prev;
            }
        }
    }

    /// Navigate to a specific step (clicking on step indicator).
    /// Only allowed if the target is the current step, or a previous step,
    /// or the next step when current is completed.
    pub fn go_to_step(&mut self, target: WorkflowStep) {
        let target_idx = target.index();
        let current_idx = self.current_step.index();

        if target_idx == current_idx {
            return;
        }

        if target_idx < current_idx {
            // Going backward: clear all downstream from target
            for downstream in target.downstream_steps() {
                self.step_status.insert(*downstream, StepStatus::NotStarted);
            }
            self.current_step = target;
        } else if target_idx == current_idx + 1 && self.can_go_forward() {
            self.current_step = target;
        }
    }

    /// Returns which DB tables need clearing when navigating backward to a step.
    pub fn tables_to_clear(step: WorkflowStep) -> ClearAction {
        match step {
            WorkflowStep::FileSelection => ClearAction::ClearAll,
            WorkflowStep::Split => ClearAction::ClearXmlStore,
            WorkflowStep::Preview => ClearAction::ClearXmlStore,
            WorkflowStep::Parse => ClearAction::ClearXmlStore,
            WorkflowStep::TypeReview => ClearAction::Nothing,
            WorkflowStep::Export => ClearAction::Nothing,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ClearAction {
    ClearAll,
    ClearXmlStore,
    Nothing,
}
