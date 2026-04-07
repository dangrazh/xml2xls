# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

XML Batch Processor — a Rust desktop GUI application (egui/eframe) that splits large XML files into individual documents, parses them, stores results in SQLite, and exports to Excel. Targets Windows 10+ as a single portable executable.

## Build & Run

```bash
# Build (requires nightly Rust — see rust-toolchain.toml)
cargo build --release

# Run the GUI application
cargo run

# Run the backend test binary (integration test pipeline: split → parse → export)
cargo run --bin maintest
```

Nightly is required because the `regex` crate's `pattern` feature is used.

## Architecture

**Two-layer design:** GUI layer (egui) + backend processing pipeline, connected via message-passing threads.

### Backend Pipeline

`filesplit` → `xmlparser` → `persistence` (SQLite) → `fileprocessor` (orchestrator/export)

- **filesplit.rs** — Regex-based splitting of a single large XML file into individual documents
- **xmlparser.rs** — Event-based XML parsing (quick-xml) producing `Tag` trees with `XmlDoc` structures
- **forwardstar.rs** — Forward-star graph data structure used for XML tree representation
- **persistence.rs** — SQLite interface (`DataBase`, `DataBaseTransaction`) with schema from `tabledef.yaml`
- **fileprocessor.rs** — Orchestration: `split_file()`, `process_file()`, `to_excel()`

### GUI Layer (`src/gui/`)

- **app.rs** — `eframe::App` impl; polls `mpsc` receiver each frame for background messages
- **state.rs** — `AppState` struct: central mutable state shared across all panels
- **workflow.rs** — 6-step state machine: FileSelection → Split → Preview → Parse → TypeReview → Export
- **background.rs** — Spawns processing threads; sends `BackgroundMessage` variants back to GUI; cancellation via `Arc<AtomicBool>`
- **panels/** — One module per workflow step, plus `log_panel.rs` (always visible)

### Communication Pattern

GUI thread polls `std::sync::mpsc` channel each frame. Background threads send `BackgroundMessage` enum (Progress, LogEntry, SplitComplete, ParseComplete, ExportComplete, Error, Cancelled). No blocking on the main thread.

## Key Configuration

- **tabledef.yaml** — SQLite schema (5 tables, indices, performance pragmas). Loaded from file next to executable, with fallback to `include_str!()` embedded copy.
- **rust-toolchain.toml** — Pins to nightly channel
- **Database** — Created in `std::env::temp_dir()` as `xml_batch_processor.db`

## Test Data

`xml_testdata/` contains XML files from 8.9K to 1.6GB in various formats (SEPA, CAMT053, with/without prologs). The test binary `src/bin/maintest.rs` runs the full pipeline against these files.
