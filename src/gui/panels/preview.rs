use eframe::egui;

use crate::gui::state::{AppState, DocValidityFilter, GuiLogLevel, PreviewDoc};
use crate::gui::theme::Colors;
use crate::gui::xml_display;

/// Render the document preview panel.
pub fn render(ui: &mut egui::Ui, state: &mut AppState) {
    ui.heading("Step 3: Preview Documents");
    ui.add_space(8.0);

    // Summary bar
    ui.horizontal(|ui| {
        ui.label(format!(
            "Total: {} | Valid: {} | Invalid: {}",
            state.total_documents, state.valid_documents, state.invalid_documents
        ));
    });

    ui.add_space(4.0);

    // Filter and pagination controls
    ui.horizontal(|ui| {
        ui.label("Filter:");
        let filters = [
            DocValidityFilter::All,
            DocValidityFilter::ValidOnly,
            DocValidityFilter::InvalidOnly,
        ];
        for filter in &filters {
            if ui
                .selectable_label(state.preview_filter == *filter, filter.label())
                .clicked()
            {
                state.preview_filter = *filter;
                state.preview_page = 0;
                load_preview_page(state);
            }
        }

        ui.separator();

        // Page navigation
        let total_pages = state.preview_total_pages.max(1);
        let current_page = state.preview_page + 1;

        ui.add_enabled_ui(state.preview_page > 0, |ui| {
            if ui.button("<< First").clicked() {
                state.preview_page = 0;
                load_preview_page(state);
            }
            if ui.button("< Prev").clicked() {
                state.preview_page = state.preview_page.saturating_sub(1);
                load_preview_page(state);
            }
        });

        ui.label(format!("Page {} of {}", current_page, total_pages));

        ui.add_enabled_ui(current_page < total_pages, |ui| {
            if ui.button("Next >").clicked() {
                state.preview_page += 1;
                load_preview_page(state);
            }
            if ui.button("Last >>").clicked() {
                state.preview_page = total_pages.saturating_sub(1);
                load_preview_page(state);
            }
        });
    });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);

    // Load initial data if empty
    if state.preview_docs.is_empty() && state.total_documents > 0 {
        load_preview_page(state);
    }

    // Collect the doc to select (deferred to avoid borrow conflicts with the table)
    let mut clicked_doc: Option<PreviewDoc> = None;

    // Document list
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if state.preview_docs.is_empty() {
                ui.label(
                    egui::RichText::new("No documents to display.")
                        .color(Colors::NOT_STARTED)
                        .italics(),
                );
                return;
            }

            // Snapshot docs for rendering
            let docs = state.preview_docs.clone();

            // Use a simple table layout
            egui_extras::TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(egui_extras::Column::exact(60.0))  // Doc ID
                .column(egui_extras::Column::exact(60.0))  // Validity
                .column(egui_extras::Column::remainder())   // XML Content
                .header(20.0, |mut header| {
                    header.col(|ui| { ui.strong("Doc ID"); });
                    header.col(|ui| { ui.strong("Valid"); });
                    header.col(|ui| { ui.strong("XML Content (click row to view full XML)"); });
                })
                .body(|body| {
                    body.rows(20.0, docs.len(), |mut row| {
                        let idx = row.index();
                        if let Some(doc) = docs.get(idx) {
                            row.col(|ui| {
                                ui.label(doc.doc_id.to_string());
                            });
                            row.col(|ui| {
                                if doc.validity == 1 {
                                    ui.label(egui::RichText::new("Yes").color(Colors::VALID_DOC));
                                } else {
                                    ui.label(egui::RichText::new("No").color(Colors::INVALID_DOC));
                                }
                            });
                            row.col(|ui| {
                                let response = ui.label(
                                    egui::RichText::new(&doc.raw_xml_truncated)
                                        .monospace()
                                        .size(11.0),
                                ).on_hover_text("Click to view full XML");

                                if response.clicked() {
                                    clicked_doc = Some(doc.clone());
                                }

                                if doc.validity == 0 && !doc.invalid_reason.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&doc.invalid_reason)
                                            .color(Colors::ERROR)
                                            .size(10.0),
                                    );
                                }
                            });
                        }
                    });
                });
        });

    // Apply deferred selection
    if let Some(doc) = clicked_doc {
        state.selected_preview_doc = Some(doc);
        // Clear cached popup state for the new document.
        state.xml_popup_formatted = None;
        state.xml_popup_search.clear();
        state.xml_popup_active_match = 0;
        state.xml_popup_match_count = 0;
        state.xml_popup_scroll_to = None;
        state.xml_popup_minimap_lines = None;
        state.xml_popup_minimap_match_lines.clear();
        state.xml_popup_minimap_active_line = None;
        state.xml_popup_scroll_offset_y = 0.0;
        state.xml_popup_viewport_height = 0.0;
        state.xml_popup_content_height = 0.0;
    }

    // Render the popup window if a document is selected
    render_xml_popup(ui.ctx(), state);

    // Mark preview as completed (it's a view-only step)
    if state.total_documents > 0 {
        state.workflow.set_status(
            crate::gui::workflow::WorkflowStep::Preview,
            crate::gui::workflow::StepStatus::Completed,
        );
    }
}

/// Render a popup window showing the full XML content of the selected document
/// with pretty-printing, syntax highlighting, and text search.
fn render_xml_popup(ctx: &egui::Context, state: &mut AppState) {
    let doc = match &state.selected_preview_doc {
        Some(doc) => doc.clone(),
        None => return,
    };

    // Lazily compute the pretty-printed XML once per document selection.
    if state.xml_popup_formatted.is_none() {
        let raw = doc
            .raw_xml_full
            .as_deref()
            .unwrap_or(&doc.raw_xml_truncated);
        let formatted = xml_display::pretty_print_xml(raw);
        state.xml_popup_minimap_lines = Some(compute_minimap_lines(&formatted));
        state.xml_popup_formatted = Some(formatted);
    }

    let formatted_xml = state.xml_popup_formatted.clone().unwrap_or_default();

    let title = format!("Document #{} — Full XML", doc.doc_id);
    let mut open = true;

    egui::Window::new(&title)
        .open(&mut open)
        .resizable(true)
        .collapsible(false)
        .default_size([700.0, 500.0])
        .show(ctx, |ui| {
            // -- Validity header --
            ui.horizontal(|ui| {
                ui.label("Validity:");
                if doc.validity == 1 {
                    ui.label(egui::RichText::new("Valid").color(Colors::VALID_DOC));
                } else {
                    ui.label(egui::RichText::new("Invalid").color(Colors::INVALID_DOC));
                    if !doc.invalid_reason.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(&doc.invalid_reason)
                                .color(Colors::ERROR)
                                .size(11.0),
                        );
                    }
                }
            });

            ui.separator();

            // -- Search bar --
            let mut search_changed = false;
            let mut navigate: Option<i32> = None; // -1 = prev, +1 = next
            ui.horizontal(|ui| {
                ui.label("Search:");
                let re = ui.add(
                    egui::TextEdit::singleline(&mut state.xml_popup_search)
                        .hint_text("Search XML...")
                        .desired_width(250.0),
                );
                if re.changed() {
                    search_changed = true;
                }

                if state.xml_popup_match_count > 0 {
                    ui.label(format!(
                        "{} / {}",
                        state.xml_popup_active_match + 1,
                        state.xml_popup_match_count
                    ));

                    if ui.button("Prev").on_hover_text("Previous match (Shift+Enter)").clicked()
                        || (re.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.shift))
                    {
                        navigate = Some(-1);
                    }
                    if ui.button("Next").on_hover_text("Next match (Enter)").clicked()
                        || (re.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift))
                    {
                        navigate = Some(1);
                    }
                } else if !state.xml_popup_search.is_empty() {
                    ui.label(
                        egui::RichText::new("No matches")
                            .color(Colors::NOT_STARTED)
                            .italics(),
                    );
                }

                if ui.button("Clear").on_hover_text("Clear search").clicked() {
                    state.xml_popup_search.clear();
                    search_changed = true;
                }
            });

            // Recompute match count when search text changes.
            if search_changed {
                let matches = xml_display::find_all_matches(&formatted_xml, &state.xml_popup_search);
                state.xml_popup_match_count = matches.len();
                state.xml_popup_active_match = 0;
                // Compute minimap match line positions.
                let mut match_lines: Vec<usize> = matches
                    .iter()
                    .map(|&(start, _)| formatted_xml[..start].matches('\n').count())
                    .collect();
                match_lines.sort_unstable();
                match_lines.dedup();
                state.xml_popup_minimap_match_lines = match_lines;
                // Scroll to first match if there is one.
                if !matches.is_empty() {
                    let line = formatted_xml[..matches[0].0].matches('\n').count();
                    state.xml_popup_scroll_to = Some(compute_scroll_y(line));
                    state.xml_popup_minimap_active_line = Some(line);
                } else {
                    state.xml_popup_minimap_active_line = None;
                }
            }

            // Handle navigation (after search_changed, so initial match is correct).
            if let Some(dir) = navigate {
                if dir < 0 {
                    if state.xml_popup_active_match == 0 {
                        state.xml_popup_active_match = state.xml_popup_match_count.saturating_sub(1);
                    } else {
                        state.xml_popup_active_match -= 1;
                    }
                } else {
                    state.xml_popup_active_match =
                        (state.xml_popup_active_match + 1) % state.xml_popup_match_count;
                }
                // Compute scroll target for the new active match.
                let matches = xml_display::find_all_matches(&formatted_xml, &state.xml_popup_search);
                if let Some(&(byte_start, _)) = matches.get(state.xml_popup_active_match) {
                    let line = formatted_xml[..byte_start].matches('\n').count();
                    state.xml_popup_scroll_to = Some(compute_scroll_y(line));
                    state.xml_popup_minimap_active_line = Some(line);
                }
            }

            ui.separator();

            // -- Minimap + Syntax-highlighted XML content --
            let search_term = state.xml_popup_search.clone();
            let active = if state.xml_popup_match_count > 0 {
                Some(state.xml_popup_active_match)
            } else {
                None
            };

            let font = egui::FontId::monospace(13.0);
            let font_for_layouter = font.clone();
            let search_for_layouter = search_term.clone();

            // Build the layout job (cached by egui when text + parameters don't change).
            let mut layouter =
                move |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
                    let job = xml_display::highlight_xml(
                        text.as_str(),
                        font_for_layouter.clone(),
                        &search_for_layouter,
                        active,
                    );
                    ui.fonts(|f| f.layout_job(job))
                };

            // Split the remaining space: text on the left, minimap on the right.
            // We use child_ui to create bounded sub-regions so the TextEdit
            // cannot expand the popup beyond the window.
            let content_rect = ui.available_rect_before_wrap();
            let gap = 4.0;

            let text_rect = egui::Rect::from_min_max(
                content_rect.min,
                egui::pos2(content_rect.max.x - MINIMAP_WIDTH - gap, content_rect.max.y),
            );
            let minimap_rect = egui::Rect::from_min_max(
                egui::pos2(content_rect.max.x - MINIMAP_WIDTH, content_rect.min.y),
                content_rect.max,
            );

            // -- Scroll area with XML text (left) --
            {
                let mut text_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(text_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );

                let scroll_id = egui::Id::new("xml_popup_scroll");
                let mut scroll_area = egui::ScrollArea::vertical()
                    .id_salt(scroll_id)
                    .auto_shrink([false, false]);

                if let Some(target_y) = state.xml_popup_scroll_to.take() {
                    scroll_area = scroll_area.vertical_scroll_offset(target_y);
                }

                let output = scroll_area.show(&mut text_ui, |ui| {
                    let mut text = formatted_xml.clone();
                    egui::TextEdit::multiline(&mut text)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .layouter(&mut layouter)
                        .show(ui);
                });

                // Update scroll tracking for the minimap viewport indicator.
                state.xml_popup_scroll_offset_y = output.state.offset.y;
                state.xml_popup_viewport_height = output.inner_rect.height();
                state.xml_popup_content_height = output.content_size.y;
            }

            // -- Minimap (right) --
            {
                let mut minimap_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(minimap_rect)
                        .layout(egui::Layout::top_down(egui::Align::LEFT)),
                );
                render_minimap(&mut minimap_ui, state, minimap_rect.height());
            }

            // Claim the full content area in the parent layout.
            ui.allocate_rect(content_rect, egui::Sense::hover());
        });

    if !open {
        state.selected_preview_doc = None;
        state.xml_popup_formatted = None;
        state.xml_popup_search.clear();
        state.xml_popup_active_match = 0;
        state.xml_popup_match_count = 0;
        state.xml_popup_scroll_to = None;
        state.xml_popup_minimap_lines = None;
        state.xml_popup_minimap_match_lines.clear();
        state.xml_popup_minimap_active_line = None;
        state.xml_popup_scroll_offset_y = 0.0;
        state.xml_popup_viewport_height = 0.0;
        state.xml_popup_content_height = 0.0;
    }
}

/// Estimate the Y pixel offset for a given line number in the XML text.
///
/// Uses the monospace font size (13.0) plus egui's default line spacing to
/// approximate the vertical position.  Subtracts a small margin so the match
/// line doesn't sit at the very top of the visible area.
fn compute_scroll_y(line: usize) -> f32 {
    // Row height ≈ font size + spacing.  egui's default item_spacing.y is 6.0,
    // and TextEdit rows are typically font_size * 1.3 – 1.4.
    let row_height: f32 = 10.3 * 1.35 + 1.0; // ~13.15 px per line
    let margin_lines = 3; // keep a few lines of context above
    let target_line = line.saturating_sub(margin_lines);
    target_line as f32 * row_height
}

// ---------------------------------------------------------------------------
// Minimap
// ---------------------------------------------------------------------------

/// Width of the minimap strip in pixels.
const MINIMAP_WIDTH: f32 = 76.0;

/// Render the document minimap: a condensed overview of the full XML text
/// showing line density, search-match positions, and the current viewport.
fn render_minimap(ui: &mut egui::Ui, state: &mut AppState, height: f32) {
    let (response, painter) = ui.allocate_painter(
        egui::vec2(MINIMAP_WIDTH, height),
        egui::Sense::click_and_drag(),
    );
    let rect = response.rect;

    // Background
    painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(28, 30, 36));

    let line_widths = match state.xml_popup_minimap_lines.as_ref() {
        Some(lw) if !lw.is_empty() => lw,
        _ => return,
    };

    let total_lines = line_widths.len();
    let pad = 3.0_f32;
    let usable_width = rect.width() - 2.0 * pad;
    let left = rect.left() + pad;
    let line_color = egui::Color32::from_rgba_premultiplied(85, 125, 175, 90);

    // -- Draw document lines --
    let px_per_line = rect.height() / total_lines as f32;
    if px_per_line >= 1.5 {
        // Enough room for individual lines.
        let bar_h = (px_per_line - 0.5).clamp(0.5, 3.0);
        for (i, &w) in line_widths.iter().enumerate() {
            if w < 0.01 {
                continue;
            }
            let y = rect.top() + i as f32 * px_per_line;
            painter.rect_filled(
                egui::Rect::from_min_size(egui::pos2(left, y), egui::vec2(w * usable_width, bar_h)),
                0.0,
                line_color,
            );
        }
    } else {
        // Too many lines — bucket into pixel rows for performance.
        let num_rows = (rect.height() as usize).max(1);
        let lines_per_row = total_lines as f32 / num_rows as f32;
        for row in 0..num_rows {
            let start = (row as f32 * lines_per_row) as usize;
            let end = (((row + 1) as f32 * lines_per_row) as usize).min(total_lines);
            let max_w = line_widths[start..end]
                .iter()
                .copied()
                .fold(0.0_f32, f32::max);
            if max_w < 0.01 {
                continue;
            }
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(left, rect.top() + row as f32),
                    egui::vec2(max_w * usable_width, 1.0),
                ),
                0.0,
                line_color,
            );
        }
    }

    // -- Search match markers (full-width coloured bars) --
    if !state.xml_popup_minimap_match_lines.is_empty() {
        let match_color = egui::Color32::from_rgba_premultiplied(255, 200, 0, 180);
        let active_color = egui::Color32::from_rgba_premultiplied(255, 120, 0, 220);
        let marker_h = px_per_line.clamp(2.0, 4.0);

        for &line in &state.xml_popup_minimap_match_lines {
            let y = rect.top() + (line as f32 / total_lines as f32) * rect.height();
            let is_active = state.xml_popup_minimap_active_line == Some(line);
            let color = if is_active { active_color } else { match_color };
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 1.0, y),
                    egui::vec2(rect.width() - 2.0, marker_h),
                ),
                0.0,
                color,
            );
        }
    }

    // -- Viewport indicator --
    let content_h = state.xml_popup_content_height;
    if content_h > 1.0 {
        let vp_frac_top = state.xml_popup_scroll_offset_y / content_h;
        let vp_frac_h = (state.xml_popup_viewport_height / content_h).min(1.0);

        let vp_top = rect.top() + vp_frac_top * rect.height();
        let vp_h = (vp_frac_h * rect.height()).max(8.0);

        let vp_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), vp_top),
            egui::vec2(rect.width(), vp_h),
        )
        .intersect(rect);

        painter.rect_filled(
            vp_rect,
            2.0,
            egui::Color32::from_rgba_premultiplied(200, 210, 230, 204),
        );
        painter.rect_stroke(
            vp_rect,
            2.0,
            egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(230, 235, 245, 230)),
            egui::epaint::StrokeKind::Inside,
        );
    }

    // -- Click / drag interaction: scroll to the clicked position --
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let frac = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
            let target =
                frac * state.xml_popup_content_height - state.xml_popup_viewport_height / 2.0;
            state.xml_popup_scroll_to = Some(target.max(0.0));
        }
    }

    // Show pointing-hand cursor on hover to hint interactivity.
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Compute normalised line widths (0.0–1.0) for the minimap from the
/// pretty-printed XML text.  Uses the 95th-percentile line length as the
/// normalisation base so that a few very long lines don't squash the rest.
fn compute_minimap_lines(formatted: &str) -> Vec<f32> {
    let lengths: Vec<usize> = formatted.lines().map(|l| l.len()).collect();
    if lengths.is_empty() {
        return Vec::new();
    }
    let mut sorted = lengths.clone();
    sorted.sort_unstable();
    let p95_idx = ((sorted.len() as f32 * 0.95) as usize).min(sorted.len() - 1);
    let norm = sorted[p95_idx].max(1) as f32;
    lengths
        .iter()
        .map(|&l| (l as f32 / norm).min(1.0))
        .collect()
}

/// Load a page of preview documents from the database.
pub fn load_preview_page(state: &mut AppState) {
    let db = crate::fileprocessor::DataBase::new(&state.db_path, &state.config_content);

    let page_size = state.preview_page_size();

    // Get total count for pagination
    let total_count = match state.preview_filter {
        DocValidityFilter::All => {
            db.get_doc_count(crate::fileprocessor::DocValidity::Valid)
                + db.get_doc_count(crate::fileprocessor::DocValidity::Invalid)
        }
        DocValidityFilter::ValidOnly => {
            db.get_doc_count(crate::fileprocessor::DocValidity::Valid)
        }
        DocValidityFilter::InvalidOnly => {
            db.get_doc_count(crate::fileprocessor::DocValidity::Invalid)
        }
    };

    state.preview_total_pages = (total_count + page_size - 1) / page_size.max(1);

    // Query documents with LIMIT/OFFSET
    let offset = state.preview_page * page_size;

    let validity_clause = match state.preview_filter {
        DocValidityFilter::All => String::new(),
        DocValidityFilter::ValidOnly => " WHERE DocValidity=1".to_string(),
        DocValidityFilter::InvalidOnly => " WHERE DocValidity=0".to_string(),
    };

    let sql = format!(
        "SELECT DocID, DocValidity, DocText, DocInvalidReason FROM DocList{} ORDER BY DocID LIMIT {} OFFSET {}",
        validity_clause, page_size, offset
    );

    let mut stmt = db.conn.prepare(&sql).unwrap();
    let row_iter = stmt
        .query_map([], |row| {
            Ok(crate::fileprocessor::TableDocList {
                doc_id: row.get(0).unwrap(),
                doc_validity: row.get(1).unwrap(),
                doc_text: row.get(2).unwrap(),
                doc_invalid_reason: row.get(3).unwrap(),
            })
        })
        .unwrap();


    state.preview_docs.clear();
    for row in row_iter {
        if let Ok(doc) = row {
            let truncated = if doc.doc_text.len() > 200 {
                format!("{}...", &doc.doc_text[..200])
            } else {
                doc.doc_text.clone()
            };

            state.preview_docs.push(PreviewDoc {
                doc_id: doc.doc_id,
                validity: doc.doc_validity,
                raw_xml_truncated: truncated,
                raw_xml_full: Some(doc.doc_text),
                invalid_reason: doc.doc_invalid_reason,
            });
        }
    }
}
