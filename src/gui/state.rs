use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::background::BackgroundMessage;
use super::workflow::{StepStatus, WorkflowManager, WorkflowStep};

/// Filter for document validity in the preview panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DocValidityFilter {
    All,
    ValidOnly,
    InvalidOnly,
}

impl DocValidityFilter {
    pub fn label(self) -> &'static str {
        match self {
            DocValidityFilter::All => "All",
            DocValidityFilter::ValidOnly => "Valid",
            DocValidityFilter::InvalidOnly => "Invalid",
        }
    }
}

/// A preview document for display in the preview panel.
#[derive(Clone, Debug)]
pub struct PreviewDoc {
    pub doc_id: isize,
    pub validity: isize, // 1 = valid, 0 = invalid
    pub raw_xml_truncated: String,
    pub raw_xml_full: Option<String>,
    pub invalid_reason: String,
}

/// Overview of a detected XML type.
#[derive(Clone, Debug)]
pub struct XmlTypeOverview {
    pub type_name: String,
    pub doc_count: usize,
}

/// Field statistics for a single tag within an XML type.
#[derive(Clone, Debug)]
pub struct FieldStat {
    pub tag_name: String,
    pub max_depth: isize,
    pub max_repetitions: isize,
    pub min_repetitions: isize,
    pub avg_repetitions: f64,
    pub sample_value: String,
}

/// Log severity level for the GUI log panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GuiLogLevel {
    Info,
    Warning,
    Error,
}

impl GuiLogLevel {
    pub fn label(self) -> &'static str {
        match self {
            GuiLogLevel::Info => "INFO",
            GuiLogLevel::Warning => "WARN",
            GuiLogLevel::Error => "ERROR",
        }
    }
}

/// Filter for log entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogLevelFilter {
    All,
    Info,
    Warning,
    Error,
}

/// A single log entry for display.
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: GuiLogLevel,
    pub message: String,
}

/// Source of the tabledef.yaml configuration.
#[derive(Clone, Debug)]
pub enum TabledefSource {
    External(PathBuf),
    Embedded,
}

/// Central application state.
pub struct AppState {
    // Workflow
    pub workflow: WorkflowManager,

    // File
    pub input_file_path: Option<PathBuf>,

    // Split config
    pub default_regex: String,
    pub custom_regex: String,
    pub use_custom_regex: bool,
    pub regex_validation_error: Option<String>,

    // Split results
    pub total_documents: usize,
    pub valid_documents: usize,
    pub invalid_documents: usize,

    // Preview
    pub preview_page: usize,
    pub preview_filter: DocValidityFilter,
    pub preview_docs: Vec<PreviewDoc>,
    pub preview_total_pages: usize,
    pub selected_preview_doc: Option<PreviewDoc>,
    /// Cached pretty-printed XML for the currently selected preview document.
    pub xml_popup_formatted: Option<String>,
    /// Search query in the XML popup.
    pub xml_popup_search: String,
    /// Index of the currently active search match (for navigation).
    pub xml_popup_active_match: usize,
    /// Total number of search matches (cached to avoid recomputing each frame).
    pub xml_popup_match_count: usize,
    /// When set, the XML popup scroll area should scroll to this Y offset.
    pub xml_popup_scroll_to: Option<f32>,

    // Minimap state (XML popup)
    /// Cached normalized line widths (0.0–1.0) for the minimap display.
    pub xml_popup_minimap_lines: Option<Vec<f32>>,
    /// Deduplicated, sorted line numbers containing search matches.
    pub xml_popup_minimap_match_lines: Vec<usize>,
    /// Line number of the currently active search match (for minimap highlight).
    pub xml_popup_minimap_active_line: Option<usize>,
    /// Current vertical scroll offset (updated from ScrollArea output each frame).
    pub xml_popup_scroll_offset_y: f32,
    /// Visible viewport height (updated from ScrollArea output each frame).
    pub xml_popup_viewport_height: f32,
    /// Total scrollable content height (updated from ScrollArea output each frame).
    pub xml_popup_content_height: f32,

    // Parse config
    pub top_node_level: u8,
    pub document_type_distance: u8,
    pub attribute_usage: crate::fileprocessor::AttributeUsage,

    // Parse results
    pub xml_types: Vec<XmlTypeOverview>,
    pub selected_type_index: Option<usize>,
    pub type_fields: Vec<FieldStat>,

    // Export config
    pub split_attributes: HashMap<String, HashSet<String>>,
    pub export_path: Option<PathBuf>,
    pub exported_file_path: Option<String>,

    // Export tag cache (populated once, avoids per-frame DB queries)
    pub cached_tags_by_type: HashMap<String, Vec<FieldStat>>,
    pub tags_cache_loaded: bool,

    // Processing
    pub progress: f32,
    pub progress_message: String,
    pub cancel_token: Arc<AtomicBool>,
    pub is_processing: bool,

    // Log
    pub log_entries: Vec<LogEntry>,
    pub log_filter: LogLevelFilter,

    // Database
    pub db_path: String,
    pub config_content: String,
    pub tabledef_source: TabledefSource,

    // Background communication
    pub bg_receiver: Option<std::sync::mpsc::Receiver<BackgroundMessage>>,
}

impl AppState {
    pub fn new(db_path: String, config_content: String, tabledef_source: TabledefSource) -> Self {
        Self {
            workflow: WorkflowManager::new(),
            input_file_path: None,
            default_regex: r"(<\?xml .*?>)".to_string(),
            custom_regex: String::new(),
            use_custom_regex: false,
            regex_validation_error: None,
            total_documents: 0,
            valid_documents: 0,
            invalid_documents: 0,
            preview_page: 0,
            preview_filter: DocValidityFilter::All,
            preview_docs: Vec::new(),
            preview_total_pages: 0,
            selected_preview_doc: None,
            xml_popup_formatted: None,
            xml_popup_search: String::new(),
            xml_popup_active_match: 0,
            xml_popup_match_count: 0,
            xml_popup_scroll_to: None,
            xml_popup_minimap_lines: None,
            xml_popup_minimap_match_lines: Vec::new(),
            xml_popup_minimap_active_line: None,
            xml_popup_scroll_offset_y: 0.0,
            xml_popup_viewport_height: 0.0,
            xml_popup_content_height: 0.0,
            top_node_level: 0,
            document_type_distance: 1,
            attribute_usage: crate::fileprocessor::AttributeUsage::AddSeparateTag,
            xml_types: Vec::new(),
            selected_type_index: None,
            type_fields: Vec::new(),
            split_attributes: HashMap::new(),
            export_path: None,
            exported_file_path: None,
            cached_tags_by_type: HashMap::new(),
            tags_cache_loaded: false,
            progress: 0.0,
            progress_message: String::new(),
            cancel_token: Arc::new(AtomicBool::new(false)),
            is_processing: false,
            log_entries: Vec::new(),
            log_filter: LogLevelFilter::All,
            db_path,
            config_content,
            tabledef_source,
            bg_receiver: None,
        }
    }

    /// Get the active regex pattern.
    pub fn active_regex(&self) -> &str {
        if self.use_custom_regex {
            &self.custom_regex
        } else {
            &self.default_regex
        }
    }

    /// Add a log entry.
    pub fn log(&mut self, level: GuiLogLevel, message: String) {
        let timestamp = chrono::Local::now().format("%H:%M:%S%.3f").to_string();
        self.log_entries.push(LogEntry {
            timestamp,
            level,
            message,
        });
    }

    /// Reset processing state for a new operation.
    pub fn begin_processing(&mut self) -> (std::sync::mpsc::Sender<BackgroundMessage>, Arc<AtomicBool>) {
        self.progress = 0.0;
        self.progress_message = String::new();
        self.is_processing = true;
        self.cancel_token = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        self.bg_receiver = Some(rx);
        (tx, self.cancel_token.clone())
    }

    /// Cancel the current processing operation.
    pub fn cancel_processing(&self) {
        self.cancel_token
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Clear downstream data when navigating backward.
    pub fn clear_downstream(&mut self, from_step: WorkflowStep) {
        match from_step {
            WorkflowStep::FileSelection => {
                self.total_documents = 0;
                self.valid_documents = 0;
                self.invalid_documents = 0;
                self.preview_docs.clear();
                self.preview_page = 0;
                self.preview_total_pages = 0;
                self.selected_preview_doc = None;
                self.xml_popup_formatted = None;
                self.xml_popup_search.clear();
                self.xml_popup_active_match = 0;
                self.xml_popup_match_count = 0;
                self.xml_popup_scroll_to = None;
                self.xml_popup_minimap_lines = None;
                self.xml_popup_minimap_match_lines.clear();
                self.xml_popup_minimap_active_line = None;
                self.xml_popup_scroll_offset_y = 0.0;
                self.xml_popup_viewport_height = 0.0;
                self.xml_popup_content_height = 0.0;
                self.xml_types.clear();
                self.type_fields.clear();
                self.selected_type_index = None;
                self.split_attributes.clear();
                self.cached_tags_by_type.clear();
                self.tags_cache_loaded = false;
                self.exported_file_path = None;
            }
            WorkflowStep::Split => {
                // Clear preview data (downstream of Split)
                self.preview_docs.clear();
                self.preview_page = 0;
                self.preview_total_pages = 0;
                self.selected_preview_doc = None;
                self.xml_popup_formatted = None;
                self.xml_popup_search.clear();
                self.xml_popup_active_match = 0;
                self.xml_popup_match_count = 0;
                self.xml_popup_scroll_to = None;
                self.xml_popup_minimap_lines = None;
                self.xml_popup_minimap_match_lines.clear();
                self.xml_popup_minimap_active_line = None;
                self.xml_popup_scroll_offset_y = 0.0;
                self.xml_popup_viewport_height = 0.0;
                self.xml_popup_content_height = 0.0;
                // Clear parse/export data
                self.xml_types.clear();
                self.type_fields.clear();
                self.selected_type_index = None;
                self.split_attributes.clear();
                self.cached_tags_by_type.clear();
                self.tags_cache_loaded = false;
                self.exported_file_path = None;
            }
            WorkflowStep::Preview => {
                self.xml_types.clear();
                self.type_fields.clear();
                self.selected_type_index = None;
                self.split_attributes.clear();
                self.cached_tags_by_type.clear();
                self.tags_cache_loaded = false;
                self.exported_file_path = None;
            }
            WorkflowStep::Parse | WorkflowStep::TypeReview => {
                self.split_attributes.clear();
                self.cached_tags_by_type.clear();
                self.tags_cache_loaded = false;
                self.exported_file_path = None;
            }
            WorkflowStep::Export => {
                self.exported_file_path = None;
            }
        }
    }

    /// Get the page size for preview pagination.
    pub fn preview_page_size(&self) -> usize {
        500
    }
}
