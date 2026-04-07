use quick_xml::events::Event;
// use quick_xml::name::QName;
use quick_xml::reader::Reader;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlCheckOk {
    pub bytes_read: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlCheckError {
    pub byte_offset: u64,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

#[derive(Debug, Error)]
pub enum CheckError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("XML is not well-formed at byte {byte_offset}, line {line}, column {column}: {message}")]
    Xml {
        byte_offset: u64,
        line: usize,
        column: usize,
        message: String,
    },
}

pub fn check_xml_file<P: AsRef<Path>>(path: P) -> Result<XmlCheckOk, CheckError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    check_xml_reader(&mut reader)
}

pub fn check_xml_reader<R: Read>(input: &mut R) -> Result<XmlCheckOk, CheckError> {
    let mut data = Vec::new();
    input.read_to_end(&mut data)?;
    let bytes_read = data.len() as u64;

    let mut reader = Reader::from_reader(data.as_slice());

    // Important: enable well-formedness checks.
    reader.config_mut().enable_all_checks(true);

    // Keep parser behavior minimal and deterministic for validity checking.
    reader.config_mut().trim_text_start = false;
    reader.config_mut().trim_text_end = false;
    reader.config_mut().expand_empty_elements = false;

    let mut buf = Vec::with_capacity(8 * 1024);

    // Manual element stack for explicit start/end tag matching.
    let mut element_stack: Vec<Vec<u8>> = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                element_stack.push(e.name().as_ref().to_vec());
            }

            Ok(Event::End(e)) => {
                let end_name_qname = e.name();
                let end_name = end_name_qname.as_ref();

                match element_stack.pop() {
                    Some(start_name) => {
                        if start_name.as_slice() != end_name {
                            let byte_offset = reader.error_position();
                            let (line, column) =
                                byte_offset_to_line_col(&data, byte_offset as usize);

                            return Err(CheckError::Xml {
                                byte_offset,
                                line,
                                column,
                                message: format!(
                                    "mismatched closing tag: expected </{}> but found </{}>",
                                    qname_to_display(&start_name),
                                    qname_to_display(end_name)
                                ),
                            });
                        }
                    }
                    None => {
                        let byte_offset = reader.error_position();
                        let (line, column) =
                            byte_offset_to_line_col(&data, byte_offset as usize);

                        return Err(CheckError::Xml {
                            byte_offset,
                            line,
                            column,
                            message: format!(
                                "unmatched closing tag </{}>",
                                qname_to_display(end_name)
                            ),
                        });
                    }
                }
            }

            // Self-closing tags are already closed by definition.
            Ok(Event::Empty(_)) => {}

            Ok(Event::Eof) => {
                if let Some(unclosed) = element_stack.last() {
                    let byte_offset = bytes_read;
                    let (line, column) = byte_offset_to_line_col(&data, byte_offset as usize);

                    return Err(CheckError::Xml {
                        byte_offset,
                        line,
                        column,
                        message: format!(
                            "unclosed tag <{}>: missing closing tag before end of document",
                            qname_to_display(unclosed)
                        ),
                    });
                }

                return Ok(XmlCheckOk { bytes_read });
            }

            Ok(_) => {}

            Err(err) => {
                let byte_offset = reader.error_position();
                let (line, column) = byte_offset_to_line_col(&data, byte_offset as usize);

                return Err(CheckError::Xml {
                    byte_offset,
                    line,
                    column,
                    message: err.to_string(),
                });
            }
        }

        buf.clear();
    }
}

fn qname_to_display(name: &[u8]) -> String {
    String::from_utf8_lossy(name).into_owned()
}

fn byte_offset_to_line_col(data: &[u8], offset: usize) -> (usize, usize) {
    let end = offset.min(data.len());
    let prefix = &data[..end];

    let mut line = 1usize;
    let mut last_line_start = 0usize;

    for (i, &b) in prefix.iter().enumerate() {
        if b == b'\n' {
            line += 1;
            last_line_start = i + 1;
        }
    }

    let column = end.saturating_sub(last_line_start) + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_well_formed_xml() {
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<root>
    <item id="1">ok</item>
    <item id="2"><nested /></item>
</root>"#;

        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn rejects_missing_closing_tag() {
        let xml = br#"<root><item></root>"#;
        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);

        match result {
            Err(CheckError::Xml { message, .. }) => {
                assert!(
                        message.contains("mismatched closing tag") || message.contains("unclosed tag") || message.contains("ill-formed document")
                );
            }
            other => panic!("expected XML error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unclosed_final_tag() {
        let xml = br#"<root><item>"#;
        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);

        match result {
            Err(CheckError::Xml { message, .. }) => {
                assert!(message.contains("unclosed tag"));
            }
            other => panic!("expected XML error, got {other:?}"),
        }
    }

    #[test]
    fn accepts_self_closing_tags() {
        let xml = br#"<root><item /><other/></root>"#;
        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn rejects_unmatched_closing_tag() {
        let xml = br#"<root></item></root>"#;
        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);

        match result {
            Err(CheckError::Xml { message, .. }) => {
                assert!(message.contains("unmatched closing tag") || message.contains("mismatched") || message.contains("ill-formed document"));
            }
            other => panic!("expected XML error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_incomplete_xml() {
        let xml = br#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.008.001.02" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#;
        let mut input = &xml[..];
        let result = check_xml_reader(&mut input);

        match result {
            Err(CheckError::Xml { message, .. }) => {
                assert!(message.contains("missing closing tag") );
            }
            other => panic!("expected XML error, got {other:?}"),
        }
    }

    
}