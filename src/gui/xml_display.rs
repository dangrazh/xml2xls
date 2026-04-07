//! XML pretty-printing, syntax highlighting, and search highlighting for the
//! document preview popup.

use eframe::egui;
use eframe::egui::text::LayoutJob;

// ---------------------------------------------------------------------------
// Syntax-highlighting colour palette (designed for dark backgrounds)
// ---------------------------------------------------------------------------

/// Colours used for XML syntax highlighting.
struct XmlColors;

impl XmlColors {
    /// `<`, `</`, `>`, `/>`, `<?`, `?>`
    const BRACKET: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);
    /// Element / tag names
    const TAG_NAME: egui::Color32 = egui::Color32::from_rgb(86, 156, 214);
    /// Attribute names
    const ATTR_NAME: egui::Color32 = egui::Color32::from_rgb(156, 220, 254);
    /// Attribute values (including quotes)
    const ATTR_VALUE: egui::Color32 = egui::Color32::from_rgb(206, 145, 120);
    /// `=` between attr name and value
    const EQUALS: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);
    /// `<!-- ... -->` comments
    const COMMENT: egui::Color32 = egui::Color32::from_rgb(106, 153, 85);
    /// `<![CDATA[ ... ]]>`
    const CDATA: egui::Color32 = egui::Color32::from_rgb(181, 137, 0);
    /// Text content between tags
    const TEXT: egui::Color32 = egui::Color32::from_rgb(212, 212, 212);
    /// `<?xml ... ?>` processing instructions
    const PROCESSING: egui::Color32 = egui::Color32::from_rgb(128, 128, 128);
    /// Search-match highlight background
    const SEARCH_BG: egui::Color32 = egui::Color32::from_rgb(255, 210, 0);
    /// Current/active search-match highlight background
    const SEARCH_ACTIVE_BG: egui::Color32 = egui::Color32::from_rgb(255, 127, 0);
    /// Text colour on top of the search-match background
    const SEARCH_FG: egui::Color32 = egui::Color32::from_rgb(0, 0, 0);
}

// ---------------------------------------------------------------------------
// Pretty-printing
// ---------------------------------------------------------------------------

/// Pretty-print raw XML with proper indentation.
///
/// Uses `quick_xml` to read events and re-emit them with indentation.  Falls
/// back to the original string if parsing fails at any point.
pub fn pretty_print_xml(raw: &str) -> String {
    use quick_xml::events::Event;
    use quick_xml::Reader;
    use std::fmt::Write;

    let mut reader = Reader::from_str(raw);

    let mut out = String::with_capacity(raw.len() + raw.len() / 4);
    let mut indent: usize = 0;
    let indent_str = "  "; // 2-space indent

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push_str(indent_str);
                }
                let _ = write!(out, "<{}", bytes_to_str(e.name().as_ref()));
                for attr in e.attributes().flatten() {
                    let key = bytes_to_str(attr.key.as_ref());
                    let val = bytes_to_str(&attr.value);
                    let _ = write!(out, " {}=\"{}\"", key, val);
                }
                out.push('>');
                indent += 1;
            }
            Ok(Event::End(ref e)) => {
                indent = indent.saturating_sub(1);
                // Only add indent if last char is a newline (i.e. there was
                // nested content, not inline text).
                if out.ends_with('\n') {
                    for _ in 0..indent {
                        out.push_str(indent_str);
                    }
                }
                let _ = write!(out, "</{}>", bytes_to_str(e.name().as_ref()));
                out.push('\n');
            }
            Ok(Event::Empty(ref e)) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push_str(indent_str);
                }
                let _ = write!(out, "<{}", bytes_to_str(e.name().as_ref()));
                for attr in e.attributes().flatten() {
                    let key = bytes_to_str(attr.key.as_ref());
                    let val = bytes_to_str(&attr.value);
                    let _ = write!(out, " {}=\"{}\"", key, val);
                }
                out.push_str("/>\n");
            }
            Ok(Event::Text(ref e)) => {
                let text = bytes_to_str(e.as_ref()).to_string();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    // If the text follows a newline, indent it; otherwise
                    // keep it inline (e.g. <tag>value</tag>).
                    if out.ends_with('\n') {
                        for _ in 0..indent {
                            out.push_str(indent_str);
                        }
                    }
                    out.push_str(trimmed);
                }
            }
            Ok(Event::Comment(ref e)) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push_str(indent_str);
                }
                let _ = write!(out, "<!--{}-->", bytes_to_str(e.as_ref()));
                out.push('\n');
            }
            Ok(Event::CData(ref e)) => {
                let _ = write!(out, "<![CDATA[{}]]>", bytes_to_str(e.as_ref()));
            }
            Ok(Event::Decl(ref e)) => {
                let raw_decl = bytes_to_str(e.as_ref());
                let _ = write!(out, "<?xml{}?>\n", raw_decl);
            }
            Ok(Event::PI(ref e)) => {
                let _ = write!(out, "<?{}?>\n", bytes_to_str(e.as_ref()));
            }
            Ok(Event::Eof) => break,
            Err(_) => {
                // Parsing failed — fall back to original text.
                return raw.to_owned();
            }
            _ => {}
        }
    }

    // Trim trailing whitespace
    while out.ends_with('\n') || out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
    out
}

fn bytes_to_str(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap_or("???")
}

// ---------------------------------------------------------------------------
// Syntax highlighting + search highlighting
// ---------------------------------------------------------------------------

/// Build a `LayoutJob` with XML syntax colours, and optionally overlay
/// search-match highlights.
///
/// `search` should be non-empty to enable search highlighting.
/// `active_match` is the 0-based index of the "current" match to highlight
/// with a different colour.
pub fn highlight_xml(
    text: &str,
    font: egui::FontId,
    search: &str,
    active_match: Option<usize>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    // Pre-compute search match byte-offsets so we can overlay them.
    let search_ranges = if search.is_empty() {
        Vec::new()
    } else {
        find_all_matches(text, search)
    };

    // We walk the XML character-by-character with a simple state machine.
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut pos: usize = 0; // char index

    while pos < len {
        if chars[pos] == '<' {
            // Determine what kind of tag this is.
            if starts_with_at(&chars, pos, "<!--") {
                // Comment
                let end = find_str(&chars, pos, "-->").unwrap_or(len);
                let slice = slice_chars(&chars, pos, end);
                append_with_search(&mut job, &slice, XmlColors::COMMENT, &font, &search_ranges, active_match, char_byte_offset(&chars, pos));
                pos = end;
            } else if starts_with_at(&chars, pos, "<![CDATA[") {
                let end = find_str(&chars, pos, "]]>").unwrap_or(len);
                let slice = slice_chars(&chars, pos, end);
                append_with_search(&mut job, &slice, XmlColors::CDATA, &font, &search_ranges, active_match, char_byte_offset(&chars, pos));
                pos = end;
            } else if starts_with_at(&chars, pos, "<?") {
                // Processing instruction
                let end = find_str(&chars, pos, "?>").unwrap_or(len);
                let slice = slice_chars(&chars, pos, end);
                append_with_search(&mut job, &slice, XmlColors::PROCESSING, &font, &search_ranges, active_match, char_byte_offset(&chars, pos));
                pos = end;
            } else {
                // Regular start/end/empty tag
                pos = highlight_tag(&chars, pos, &mut job, &font, &search_ranges, active_match);
            }
        } else {
            // Text content
            let start = pos;
            while pos < len && chars[pos] != '<' {
                pos += 1;
            }
            let slice = slice_chars(&chars, start, pos);
            let byte_off = char_byte_offset(&chars, start);
            append_with_search(&mut job, &slice, XmlColors::TEXT, &font, &search_ranges, active_match, byte_off);
        }
    }

    job
}

/// Highlight a single XML tag (everything from `<` to the matching `>`).
fn highlight_tag(
    chars: &[char],
    start: usize,
    job: &mut LayoutJob,
    font: &egui::FontId,
    search_ranges: &[(usize, usize)],
    active_match: Option<usize>,
) -> usize {
    let len = chars.len();
    let mut pos = start;

    // Determine bracket prefix: `</` or `<`
    let is_closing = pos + 1 < len && chars[pos + 1] == '/';
    let bracket_end = if is_closing { pos + 2 } else { pos + 1 };
    let bracket = slice_chars(chars, pos, bracket_end);
    append_with_search(job, &bracket, XmlColors::BRACKET, font, search_ranges, active_match, char_byte_offset(chars, pos));
    pos = bracket_end;

    // Tag name
    let name_start = pos;
    while pos < len && !chars[pos].is_whitespace() && chars[pos] != '>' && chars[pos] != '/' {
        pos += 1;
    }
    if pos > name_start {
        let name = slice_chars(chars, name_start, pos);
        append_with_search(job, &name, XmlColors::TAG_NAME, font, search_ranges, active_match, char_byte_offset(chars, name_start));
    }

    // Attributes and closing bracket
    while pos < len && chars[pos] != '>' {
        if chars[pos].is_whitespace() {
            // Whitespace
            let ws_start = pos;
            while pos < len && chars[pos].is_whitespace() {
                pos += 1;
            }
            let ws = slice_chars(chars, ws_start, pos);
            append_with_search(job, &ws, XmlColors::TEXT, font, search_ranges, active_match, char_byte_offset(chars, ws_start));
        } else if chars[pos] == '/' {
            // Self-closing `/>`
            let sc = slice_chars(chars, pos, (pos + 2).min(len));
            append_with_search(job, &sc, XmlColors::BRACKET, font, search_ranges, active_match, char_byte_offset(chars, pos));
            pos = (pos + 2).min(len);
            return pos;
        } else if chars[pos] == '=' {
            append_with_search(job, "=", XmlColors::EQUALS, font, search_ranges, active_match, char_byte_offset(chars, pos));
            pos += 1;
        } else if chars[pos] == '"' || chars[pos] == '\'' {
            // Attribute value
            let quote = chars[pos];
            let val_start = pos;
            pos += 1;
            while pos < len && chars[pos] != quote {
                pos += 1;
            }
            if pos < len {
                pos += 1; // consume closing quote
            }
            let val = slice_chars(chars, val_start, pos);
            append_with_search(job, &val, XmlColors::ATTR_VALUE, font, search_ranges, active_match, char_byte_offset(chars, val_start));
        } else {
            // Attribute name or other chars
            let attr_start = pos;
            while pos < len
                && !chars[pos].is_whitespace()
                && chars[pos] != '='
                && chars[pos] != '>'
                && chars[pos] != '/'
            {
                pos += 1;
            }
            if pos > attr_start {
                let attr = slice_chars(chars, attr_start, pos);
                append_with_search(job, &attr, XmlColors::ATTR_NAME, font, search_ranges, active_match, char_byte_offset(chars, attr_start));
            }
        }
    }

    // Closing `>`
    if pos < len && chars[pos] == '>' {
        append_with_search(job, ">", XmlColors::BRACKET, font, search_ranges, active_match, char_byte_offset(chars, pos));
        pos += 1;
    }

    pos
}

// ---------------------------------------------------------------------------
// Search helpers
// ---------------------------------------------------------------------------

/// Find all byte-offset ranges of case-insensitive occurrences of `needle` in
/// `haystack`.  Returns `(start_byte, end_byte)` pairs.
pub fn find_all_matches(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let lower_haystack = haystack.to_lowercase();
    let lower_needle = needle.to_lowercase();
    let mut results = Vec::new();
    let mut start = 0;
    while let Some(idx) = lower_haystack[start..].find(&lower_needle) {
        let abs = start + idx;
        results.push((abs, abs + lower_needle.len()));
        start = abs + 1; // allow overlapping matches
    }
    results
}

/// Append `fragment` to `job`, splitting it into sub-spans wherever a search
/// match overlaps so the match region gets a highlight background.
fn append_with_search(
    job: &mut LayoutJob,
    fragment: &str,
    base_color: egui::Color32,
    font: &egui::FontId,
    search_ranges: &[(usize, usize)],
    active_match: Option<usize>,
    byte_offset_in_full_text: usize,
) {
    if search_ranges.is_empty() || fragment.is_empty() {
        // Fast path — no search, just append with base colour.
        job.append(fragment, 0.0, egui::TextFormat {
            font_id: font.clone(),
            color: base_color,
            ..Default::default()
        });
        return;
    }

    let frag_start = byte_offset_in_full_text;
    let frag_end = frag_start + fragment.len();

    // Collect sub-ranges within this fragment that are highlighted.
    // Each entry: (local_start, local_end, is_active)
    let mut highlights: Vec<(usize, usize, bool)> = Vec::new();
    for (match_idx, &(ms, me)) in search_ranges.iter().enumerate() {
        if ms >= frag_end || me <= frag_start {
            continue; // no overlap
        }
        let local_start = ms.saturating_sub(frag_start);
        let local_end = (me - frag_start).min(fragment.len());
        let is_active = active_match == Some(match_idx);
        highlights.push((local_start, local_end, is_active));
    }

    if highlights.is_empty() {
        job.append(fragment, 0.0, egui::TextFormat {
            font_id: font.clone(),
            color: base_color,
            ..Default::default()
        });
        return;
    }

    // Sort and emit interleaved normal / highlighted spans.
    highlights.sort_by_key(|h| h.0);
    let mut cursor = 0usize;
    for (hl_start, hl_end, is_active) in &highlights {
        // Normal text before this highlight
        if *hl_start > cursor {
            let normal = &fragment[cursor..*hl_start];
            job.append(normal, 0.0, egui::TextFormat {
                font_id: font.clone(),
                color: base_color,
                ..Default::default()
            });
        }
        // Highlighted text
        let hl_text = &fragment[*hl_start..*hl_end];
        let bg = if *is_active { XmlColors::SEARCH_ACTIVE_BG } else { XmlColors::SEARCH_BG };
        job.append(hl_text, 0.0, egui::TextFormat {
            font_id: font.clone(),
            color: XmlColors::SEARCH_FG,
            background: bg,
            ..Default::default()
        });
        cursor = *hl_end;
    }
    // Remaining normal text
    if cursor < fragment.len() {
        let rest = &fragment[cursor..];
        job.append(rest, 0.0, egui::TextFormat {
            font_id: font.clone(),
            color: base_color,
            ..Default::default()
        });
    }
}

// ---------------------------------------------------------------------------
// Char-level utility helpers
// ---------------------------------------------------------------------------

fn starts_with_at(chars: &[char], pos: usize, s: &str) -> bool {
    let s_chars: Vec<char> = s.chars().collect();
    if pos + s_chars.len() > chars.len() {
        return false;
    }
    chars[pos..pos + s_chars.len()] == s_chars[..]
}

fn find_str(chars: &[char], from: usize, needle: &str) -> Option<usize> {
    let needle_chars: Vec<char> = needle.chars().collect();
    let nlen = needle_chars.len();
    if nlen == 0 || from + nlen > chars.len() {
        return None;
    }
    for i in from..=chars.len() - nlen {
        if chars[i..i + nlen] == needle_chars[..] {
            return Some(i + nlen);
        }
    }
    None
}

fn slice_chars(chars: &[char], start: usize, end: usize) -> String {
    chars[start..end].iter().collect()
}

/// Compute the byte offset of `chars[char_index]` in the original UTF-8 string.
fn char_byte_offset(chars: &[char], char_index: usize) -> usize {
    chars[..char_index].iter().map(|c| c.len_utf8()).sum()
}
