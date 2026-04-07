use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use super::state::{GuiLogLevel, LogEntry};

/// Messages sent from background threads to the GUI.
#[derive(Debug)]
pub enum BackgroundMessage {
    Progress(f32, String),
    LogEntry(LogEntry),
    SplitComplete(SplitResult),
    ParseComplete(ParseResult),
    ExportComplete(ExportResult),
    Error(String),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct SplitResult {
    pub total_documents: usize,
    pub valid_documents: usize,
    pub invalid_documents: usize,
}

#[derive(Debug, Clone)]
pub struct ParseResult {
    pub documents_parsed: usize,
    pub documents_errored: usize,
}

#[derive(Debug, Clone)]
pub struct ExportResult {
    pub output_file: String,
}

/// Send a log entry through the background channel.
fn send_log(tx: &Sender<BackgroundMessage>, level: GuiLogLevel, message: String) {
    let timestamp = chrono::Local::now().format("%H:%M:%S%.3f").to_string();
    let _ = tx.send(BackgroundMessage::LogEntry(LogEntry {
        timestamp,
        level,
        message,
    }));
}

/// Run the split operation on a background thread.
pub fn spawn_split(
    tx: Sender<BackgroundMessage>,
    cancel_token: Arc<AtomicBool>,
    db_path: String,
    config_content: String,
    file_path: String,
    regex: String,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_split(&tx, &cancel_token, &db_path, &config_content, &file_path, &regex, &ctx)
        }));

        match result {
            Ok(Ok(())) => {} // Message already sent from run_split
            Ok(Err(e)) => {
                let _ = tx.send(BackgroundMessage::Error(format!("Split error: {}", e)));
                ctx.request_repaint();
            }
            Err(panic_info) => {
                let msg = if let Some(s) = panic_info.downcast_ref::<String>() {
                    s.clone()
                } else if let Some(s) = panic_info.downcast_ref::<&str>() {
                    s.to_string()
                } else {
                    "Unknown panic during split".to_string()
                };
                let _ = tx.send(BackgroundMessage::Error(format!("Split panicked: {}", msg)));
                ctx.request_repaint();
            }
        }
    });
}

fn run_split(
    tx: &Sender<BackgroundMessage>,
    cancel_token: &Arc<AtomicBool>,
    db_path: &str,
    config_content: &str,
    file_path: &str,
    regex: &str,
    ctx: &egui::Context,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::fileprocessor;

    send_log(tx, GuiLogLevel::Info, format!("Starting split of: {}", file_path));
    let _ = tx.send(BackgroundMessage::Progress(0.0, "Reading file...".to_string()));
    ctx.request_repaint();

    // Split using regex (also reads the file)
    let documents = crate::fileprocessor::filesplit::split_file(file_path, regex)?;

    let byte_count: usize = documents.iter().map(|d| d.len()).sum();
    send_log(tx, GuiLogLevel::Info, format!("File read ({} bytes), split into {} documents", byte_count, documents.len()));

    if cancel_token.load(Ordering::Relaxed) {
        let _ = tx.send(BackgroundMessage::Cancelled);
        ctx.request_repaint();
        return Ok(());
    }

    let total_documents = documents.len();
    send_log(tx, GuiLogLevel::Info, format!("Found {} documents, storing to database...", total_documents));

    // Create database and store documents
    let mut db = fileprocessor::DataBase::new(db_path, config_content);
    db.truncate_doc_store()?;
    db.truncate_process_log()?;
    db.drop_indices(fileprocessor::IndexGroup::DocStore)?;
    db.drop_indices(fileprocessor::IndexGroup::ProcessLog)?;

    let mut dbtx = fileprocessor::DataBaseTransaction::new(&mut db.conn, config_content);

    let mut valid_count = 0usize;
    let mut invalid_count = 0usize;

    for (idx, doc) in documents.into_iter().enumerate() {
        if cancel_token.load(Ordering::Relaxed) {
            dbtx.commit_writes();
            let _ = dbtx.commit_transaction();
            let _ = tx.send(BackgroundMessage::Cancelled);
            ctx.request_repaint();
            return Ok(());
        }

        // Check XML validity using quick-xml
        let (validity, invalid_reason) = check_xml_validity(&doc);

        match validity {
            fileprocessor::DocValidity::Valid => valid_count += 1,
            fileprocessor::DocValidity::Invalid => invalid_count += 1,
        }

        dbtx.store_doc(idx as isize, validity, &doc, &invalid_reason);

        // Report progress periodically
        if idx % 100 == 0 || idx == total_documents - 1 {
            let pct = (idx + 1) as f32 / total_documents as f32;
            let _ = tx.send(BackgroundMessage::Progress(
                pct,
                format!("Storing document {} of {}", idx + 1, total_documents),
            ));
            ctx.request_repaint();
        }
    }

    dbtx.commit_writes();
    dbtx.commit_transaction()?;

    // Create indices
    db.create_indices(fileprocessor::IndexGroup::DocStore)?;
    db.create_indices(fileprocessor::IndexGroup::ProcessLog)?;

    // Log final status
    let mut dbtx = fileprocessor::DataBaseTransaction::new(&mut db.conn, config_content);
    if invalid_count > 0 {
        dbtx.log_event(
            0,
            &format!("File split into {} documents ({} valid, {} invalid).", total_documents, valid_count, invalid_count),
            fileprocessor::LogLevel::Warning,
        );
    } else {
        dbtx.log_event(
            0,
            &format!("File successfully split into {} documents.", total_documents),
            fileprocessor::LogLevel::Info,
        );
    }
    dbtx.commit_writes();
    dbtx.commit_transaction()?;

    send_log(
        tx,
        GuiLogLevel::Info,
        format!("Split complete: {} total, {} valid, {} invalid", total_documents, valid_count, invalid_count),
    );

    let _ = tx.send(BackgroundMessage::SplitComplete(SplitResult {
        total_documents,
        valid_documents: valid_count,
        invalid_documents: invalid_count,
    }));
    ctx.request_repaint();

    Ok(())
}

/// Check XML well-formedness using quick-xml.
fn check_xml_validity(doc: &str) -> (crate::fileprocessor::DocValidity, String) {
    use crate::fileprocessor::xmlvalidator;

    let mut cursor = doc.as_bytes();
    match xmlvalidator::check_xml_reader(&mut cursor) {
        Ok(_) => (crate::fileprocessor::DocValidity::Valid, String::new()),
        Err(xmlvalidator::CheckError::Xml { message, .. }) => {
            (crate::fileprocessor::DocValidity::Invalid, message)
        }
        Err(xmlvalidator::CheckError::Io(e)) => {
            (crate::fileprocessor::DocValidity::Invalid, format!("I/O error: {e}"))
        }
    }
}

/// Run the parse operation on a background thread.
pub fn spawn_parse(
    tx: Sender<BackgroundMessage>,
    cancel_token: Arc<AtomicBool>,
    db_path: String,
    config_content: String,
    top_node_level: Option<usize>,
    doc_type_distance: Option<usize>,
    attribute_usage: crate::fileprocessor::AttributeUsage,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_parse(&tx, &cancel_token, &db_path, &config_content, top_node_level, doc_type_distance, attribute_usage, &ctx)
        }));

        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = tx.send(BackgroundMessage::Error(format!("Parse error: {}", e)));
                ctx.request_repaint();
            }
            Err(panic_info) => {
                let msg = if let Some(s) = panic_info.downcast_ref::<String>() {
                    s.clone()
                } else if let Some(s) = panic_info.downcast_ref::<&str>() {
                    s.to_string()
                } else {
                    "Unknown panic during parse".to_string()
                };
                let _ = tx.send(BackgroundMessage::Error(format!("Parse panicked: {}", msg)));
                ctx.request_repaint();
            }
        }
    });
}

fn run_parse(
    tx: &Sender<BackgroundMessage>,
    cancel_token: &Arc<AtomicBool>,
    db_path: &str,
    config_content: &str,
    top_node_level: Option<usize>,
    doc_type_distance: Option<usize>,
    attribute_usage: crate::fileprocessor::AttributeUsage,
    ctx: &egui::Context,
) -> Result<(), Box<dyn std::error::Error>> {
    use crate::fileprocessor;

    send_log(tx, GuiLogLevel::Info, "Starting XML parsing...".to_string());
    let _ = tx.send(BackgroundMessage::Progress(0.0, "Preparing...".to_string()));
    ctx.request_repaint();

    let mut db = fileprocessor::DataBase::new(db_path, config_content);

    // Truncate existing parse results
    db.drop_indices(fileprocessor::IndexGroup::ProcessLog)?;
    db.truncate_process_log()?;
    if db.get_xml_count() > 0 {
        db.drop_indices(fileprocessor::IndexGroup::XmlStore)?;
        db.truncate_xml_store()?;
    }

    let docs_to_process = db.get_doc_count(fileprocessor::DocValidity::Valid);
    send_log(tx, GuiLogLevel::Info, format!("{} valid documents to parse", docs_to_process));

    let documents = db.get_all_docs(fileprocessor::DocValidity::Valid);
    let mut dbtx = fileprocessor::DataBaseTransaction::new(&mut db.conn, config_content);

    let mut parsed_count = 0usize;
    let mut error_count = 0usize;

    for (idx, doc) in documents.iter().enumerate() {
        if cancel_token.load(Ordering::Relaxed) {
            dbtx.commit_writes();
            let _ = dbtx.commit_transaction();
            let _ = tx.send(BackgroundMessage::Cancelled);
            ctx.request_repaint();
            return Ok(());
        }

        match crate::fileprocessor::XmlDoc::new(
            doc.doc_id as usize,
            &doc.doc_text,
            attribute_usage,
            top_node_level,
            doc_type_distance,
        ) {
            Ok(xml_parsed) => {
                dbtx.store_xml_parsed(doc.doc_id, &xml_parsed);
                dbtx.log_event(doc.doc_id, "Document successfully loaded", fileprocessor::LogLevel::Info);
                parsed_count += 1;
            }
            Err(err) => {
                let log_text = format!("Error parsing document {}: {}", doc.doc_id, err);
                dbtx.log_event(doc.doc_id, &log_text, fileprocessor::LogLevel::Error);
                error_count += 1;
            }
        }

        // Report progress
        if idx % 50 == 0 || idx == documents.len() - 1 {
            let pct = (idx + 1) as f32 / documents.len() as f32;
            let _ = tx.send(BackgroundMessage::Progress(
                pct,
                format!("Parsing document {} of {}", idx + 1, documents.len()),
            ));
            ctx.request_repaint();
        }
    }

    dbtx.commit_writes();
    dbtx.commit_transaction()?;

    // Create indices
    db.create_indices(fileprocessor::IndexGroup::ProcessLog)?;
    db.create_indices(fileprocessor::IndexGroup::XmlStore)?;

    send_log(
        tx,
        GuiLogLevel::Info,
        format!("Parse complete: {} parsed, {} errors", parsed_count, error_count),
    );

    let _ = tx.send(BackgroundMessage::ParseComplete(ParseResult {
        documents_parsed: parsed_count,
        documents_errored: error_count,
    }));
    ctx.request_repaint();

    Ok(())
}

/// Run the export operation on a background thread.
pub fn spawn_export(
    tx: Sender<BackgroundMessage>,
    cancel_token: Arc<AtomicBool>,
    db_path: String,
    config_content: String,
    out_path: Option<String>,
    file_name_root: String,
    attrs_to_split_on: Option<HashMap<String, HashSet<String>>>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_export(&tx, &db_path, &config_content, out_path.as_deref(), &file_name_root, attrs_to_split_on.as_ref(), &ctx)
        }));

        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                let _ = tx.send(BackgroundMessage::Error(format!("Export error: {}", e)));
                ctx.request_repaint();
            }
            Err(panic_info) => {
                let msg = if let Some(s) = panic_info.downcast_ref::<String>() {
                    s.clone()
                } else if let Some(s) = panic_info.downcast_ref::<&str>() {
                    s.to_string()
                } else {
                    "Unknown panic during export".to_string()
                };
                let _ = tx.send(BackgroundMessage::Error(format!("Export panicked: {}", msg)));
                ctx.request_repaint();
            }
        }
    });
}

fn run_export(
    tx: &Sender<BackgroundMessage>,
    db_path: &str,
    config_content: &str,
    out_path: Option<&str>,
    file_name_root: &str,
    attrs_to_split_on: Option<&HashMap<String, HashSet<String>>>,
    ctx: &egui::Context,
) -> Result<(), Box<dyn std::error::Error>> {
    send_log(tx, GuiLogLevel::Info, "Starting Excel export...".to_string());
    let _ = tx.send(BackgroundMessage::Progress(0.0, "Exporting...".to_string()));
    ctx.request_repaint();

    let output_file = crate::fileprocessor::to_excel(
        db_path,
        config_content,
        out_path,
        file_name_root,
        attrs_to_split_on,
    )?;

    // Construct full path for display
    let full_path = match out_path {
        Some(p) => {
            let path = std::path::Path::new(p).join(&output_file);
            path.to_string_lossy().to_string()
        }
        None => output_file.clone(),
    };

    send_log(tx, GuiLogLevel::Info, format!("Export complete: {}", full_path));

    let _ = tx.send(BackgroundMessage::ExportComplete(ExportResult {
        output_file: full_path,
    }));
    ctx.request_repaint();

    Ok(())
}
