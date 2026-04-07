#![allow(dead_code, unused_imports, unused_variables)]
use chrono;
use rust_xlsxwriter::Workbook;
use rusqlite::{Connection, Result, Transaction};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

#[path = "filesplit.rs"]
pub(crate) mod filesplit;
pub use filesplit::*;

#[path = "xmlparser.rs"]
mod xmlparser;
pub use xmlparser::*;

#[path = "xmlvalidator.rs"]
pub(crate) mod xmlvalidator;
pub use xmlvalidator::*;

#[path = "persistence.rs"]
pub(crate) mod persistence;
pub use persistence::*;

pub fn split_file(
    databasename: &str,
    configfilename: &str,
    filetoprocess: &str,
    reg_ex: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut out: bool = true;

    let mut db = DataBase::new(databasename, configfilename);
    let mut dbtx = DataBaseTransaction::new(&mut db.conn, configfilename);

    let documents = filesplit::split_file(filetoprocess, reg_ex)?;

    let docs_to_process = documents.len();
    for (idx, doc) in documents.into_iter().enumerate() {
        // status update
        // calculate the pct and then round to 2 decimal places
        let mut progress_pct: f32 = (idx as f32 * 100f32) / docs_to_process as f32;
        progress_pct = (progress_pct * 100.0).round() / 100.0;
        // display update if new progress is an integer value
        if progress_pct.fract() == 0.0 {
            print!("\rProcessing split file is at {:.0}%...", progress_pct);
        }
        // Validate XML well-formedness before storing
        let (validity, invalid_reason) = {
            let mut cursor = doc.as_bytes();
            match xmlvalidator::check_xml_reader(&mut cursor) {
                Ok(_) => (persistence::DocValidity::Valid, String::new()),
                Err(xmlvalidator::CheckError::Xml { message, .. }) => {
                    (persistence::DocValidity::Invalid, message)
                }
                Err(xmlvalidator::CheckError::Io(e)) => {
                    (persistence::DocValidity::Invalid, format!("I/O error: {e}"))
                }
            }
        };

        if matches!(validity, persistence::DocValidity::Invalid) {
            out = false;
        }

        dbtx.store_doc(idx as isize, validity, &doc, &invalid_reason);
        // db.commit_writes();
    }

    dbtx.commit_writes();
    dbtx.commit_transaction().unwrap();

    db.create_indices(persistence::IndexGroup::ProcessLog)?;
    db.create_indices(persistence::IndexGroup::DocStore)?;

    let mut dbtx = DataBaseTransaction::new(&mut db.conn, configfilename);

    println!("writes committed and indices created. value of out is: {out}");
    match out {
        false => dbtx.log_event(
            0,
            "File successfully split into single documents with invalid documents found.",
            persistence::LogLevel::Warning,
        ),
        true => dbtx.log_event(
            0,
            "File successfully split into single documents without any errors.",
            persistence::LogLevel::Info,
        ),
    }
    dbtx.commit_writes();
    dbtx.commit_transaction().unwrap();
    Ok(out)
}

pub fn process_file(
    databasename: &str,
    configfilename: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut out = "success".to_string();

    let mut db = DataBase::new(databasename, configfilename);

    // truncate the process log and remove indices
    db.drop_indices(persistence::IndexGroup::ProcessLog)?;
    db.truncate_process_log()?;

    // check if file has already been processed
    // if yes, truncate all xlm related tables and remove indices
    if db.get_xml_count() > 0 {
        db.drop_indices(persistence::IndexGroup::XmlStore)?;
        db.truncate_xml_store()?;
    }

    // get a db transaction object

    // process the data
    let docs_to_process = db.get_doc_count(persistence::DocValidity::Valid);
    println!("No of docs to process: {}", docs_to_process);

    println!("{:?}: Start processing...", chrono::offset::Local::now());

    let documents = db.get_all_docs(persistence::DocValidity::Valid);
    let mut dbtx = DataBaseTransaction::new(&mut db.conn, configfilename);
    for doc in documents {
        // status update
        // calculate the pct and then round to 2 decimal places
        let mut progress_pct: f32 = (doc.doc_id as f32 * 100f32) / docs_to_process as f32;
        progress_pct = (progress_pct * 100.0).round() / 100.0;
        // display update if new progress is an integer value
        if progress_pct.fract() == 0.0 {
            print!("\rProcessing documents is at {:.0}%...", progress_pct);
        }

        match xmlparser::XmlDoc::new(
            doc.doc_id as usize,
            &doc.doc_text,
            xmlparser::AttributeUsage::AddSeparateTag,
            None,
            None,
        ) {
            Ok(xml_parsed) => {
                dbtx.store_xml_parsed(doc.doc_id, &xml_parsed);
                let log_text = format!("Document successfully loaded");
                dbtx.log_event(doc.doc_id, &log_text, persistence::LogLevel::Info);
            }
            Err(err) => {
                let log_text = format!(
                    "The following error occurred while parsing the xml document: {}",
                    err
                );
                dbtx.log_event(doc.doc_id, &log_text, persistence::LogLevel::Error);
                out = "error".to_string();
            }
        }
    }
    println!();
    println!(
        "{:?}: done with the processing...",
        chrono::offset::Local::now()
    );

    println!("{:?}: the final commit...", chrono::offset::Local::now());
    // final commit of changes to the database
    dbtx.commit_writes();
    dbtx.commit_transaction().unwrap();
    println!(
        "{:?}: done with the final commit...",
        chrono::offset::Local::now()
    );

    println!("{:?}: creating indices...", chrono::offset::Local::now());
    // once all data is processed and stored, create the indices
    db.create_indices(persistence::IndexGroup::ProcessLog)?;
    db.create_indices(persistence::IndexGroup::XmlStore)?;
    println!(
        "{:?}: done with creating indices...",
        chrono::offset::Local::now()
    );

    Ok(out)
}

pub fn process_single_document(
    doc_content: &str,
) -> Result<Vec<xmlparser::Tag>, Box<dyn std::error::Error>> {
    let parsed_xml = xmlparser::XmlDoc::new(
        1,
        doc_content,
        xmlparser::AttributeUsage::AddSeparateTag,
        None,
        None,
    )?;
    let doc_tags_n_values: Vec<Tag> = parsed_xml.tags_n_values.unwrap();
    Ok(doc_tags_n_values)
}

/// Export the processed XML data to an Excel file.
/// Each distinct XML type gets its own worksheet.
/// If `attrs_to_split_on` is provided, repetitive tags create multiple rows per document.
/// Returns the output file name on success.
pub fn to_excel(
    databasename: &str,
    configfilename: &str,
    out_path: Option<&str>,
    file_name_root: &str,
    attrs_to_split_on: Option<&HashMap<String, HashSet<String>>>,
) -> Result<String, Box<dyn std::error::Error>> {
    let db = DataBase::new(databasename, configfilename);

    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let file_out_name = format!("{}_{}.xlsx", file_name_root, timestamp);

    let file_out = match out_path {
        Some(path) => {
            let p = Path::new(path).join(&file_out_name);
            p.to_string_lossy().to_string()
        }
        None => file_out_name.clone(),
    };

    let mut workbook = Workbook::new();

    for doc_type in db.get_xml_types() {
        // sheet names in excel can have up to 31 chars
        let sheet_name = if doc_type.len() > 31 {
            &doc_type[..31]
        } else {
            &doc_type
        };

        let worksheet = workbook.add_worksheet();
        worksheet.set_name(sheet_name)?;

        // create the output table
        let split_on = attrs_to_split_on.and_then(|m| m.get(&doc_type));
        db.create_output_by_xml_type(&doc_type, split_on);

        // write the header row
        let tags = db.get_xml_tags_by_type(&doc_type);
        for (col, tag) in tags.iter().enumerate() {
            worksheet.write_string(0, col as u16, tag)?;
        }

        // write the data rows
        for (row_num, row_data) in db.get_output_by_xml_type(&doc_type).iter().enumerate() {
            for (col, value) in row_data.iter().enumerate() {
                worksheet.write_string((row_num + 1) as u32, col as u16, value)?;
            }
        }
    }

    workbook.save(&file_out)?;
    Ok(file_out_name)
}

/// Get the process log entries, optionally filtered by log level and doc_id.
pub fn get_process_log(
    databasename: &str,
    configfilename: &str,
    log_level: persistence::LogLevel,
    doc_id: Option<isize>,
) -> Vec<persistence::TableProcessLog> {
    let db = DataBase::new(databasename, configfilename);
    db.get_process_log(log_level, doc_id)
}

/// Return a sample parsed XML document for each distinct XML type.
/// Returns a map of type -> parsed XML JSON string.
pub fn inspect_samples(
    databasename: &str,
    configfilename: &str,
) -> HashMap<String, String> {
    let db = DataBase::new(databasename, configfilename);
    let mut samples: HashMap<String, String> = HashMap::new();

    for doc_type in db.get_xml_types() {
        let doc_ids = db.get_xml_doc_id_by_type(&doc_type);
        if let Some((_type, doc_id)) = doc_ids.first() {
            let parsed = db.get_xml_doc_parsed(*doc_id, persistence::XmlAttribute::ParsedXml);
            samples.insert(doc_type, parsed);
        }
    }

    samples
}

/// Return an overview of processed file: for each XML type, the number of documents
/// and per-tag statistics (tag, max_depth, max_reps, min_reps, avg_reps).
pub fn get_processed_file_overview(
    databasename: &str,
    configfilename: &str,
) -> HashMap<String, (usize, Vec<(String, isize, isize, isize, f64)>)> {
    let db = DataBase::new(databasename, configfilename);
    let mut result: HashMap<String, (usize, Vec<(String, isize, isize, isize, f64)>)> =
        HashMap::new();

    for (xml_type, no_of_docs) in db.get_xml_types_overview() {
        let stats = db.get_single_xml_type_stats(&xml_type);
        result.insert(xml_type, (no_of_docs, stats));
    }

    result
}

/// Return the processed file overview combined with sample data for each type.
pub fn get_processed_file_overview_with_samples(
    databasename: &str,
    configfilename: &str,
) -> HashMap<String, (String, usize, Vec<(String, isize, isize, isize, f64)>)> {
    let db = DataBase::new(databasename, configfilename);
    let samples = inspect_samples(databasename, configfilename);
    let overview = get_processed_file_overview(databasename, configfilename);

    let mut result: HashMap<String, (String, usize, Vec<(String, isize, isize, isize, f64)>)> =
        HashMap::new();

    for (doc_type, (no_of_docs, stats)) in overview {
        let sample = samples.get(&doc_type).cloned().unwrap_or_default();
        result.insert(doc_type, (sample, no_of_docs, stats));
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn parse_and_store_xml() {
        let mut db = DataBase::new("xml_parser_test.db", "tabledef.yaml");
        db.ensure_tables();

        db.truncate_doc_store().unwrap();
        db.truncate_process_log().unwrap();
        db.truncate_xml_store().unwrap();
        db.drop_indices(persistence::IndexGroup::DocStore).unwrap();
        db.drop_indices(persistence::IndexGroup::ProcessLog)
            .unwrap();
        db.drop_indices(persistence::IndexGroup::XmlStore).unwrap();
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:pain.008.001.02" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><CstmrDrctDbtInitn><GrpHdr><MsgId>yd5oBwTm19W2rZG3</MsgId><CreDtTm>2013-10-08T12:57:52</CreDtTm><NbOfTxs>2</NbOfTxs><CtrlSum>56465384.0</CtrlSum><InitgPty><Nm>PILOTFORETAG B</Nm><Id><OrgId><Othr><Id>7158637412</Id><SchmeNm><Cd>BANK</Cd></SchmeNm></Othr></OrgId></Id></InitgPty></GrpHdr><PmtInf><PmtInfId>SEND PAYMENT VER 009</PmtInfId><PmtMtd>DD</PmtMtd><BtchBookg>true</BtchBookg><NbOfTxs>2</NbOfTxs><CtrlSum>56465384.0</CtrlSum><PmtTpInf><SvcLvl><Cd>SEPA</Cd></SvcLvl><LclInstrm><Cd>B2B</Cd></LclInstrm><SeqTp>RCUR</SeqTp></PmtTpInf><ReqdColltnDt>2013-11-08</ReqdColltnDt><Cdtr><Nm>PILOTFORETAG B</Nm><PstlAdr><Ctry>DE</Ctry></PstlAdr></Cdtr><CdtrAcct><Id><IBAN>CH23885378935554937471</IBAN></Id></CdtrAcct><CdtrAgt><FinInstnId><BIC>HANDNL2A</BIC></FinInstnId></CdtrAgt><CdtrSchmeId><Id><PrvtId><Othr><Id>CH13546501204560291467</Id><SchmeNm><Prtry>SEPA</Prtry></SchmeNm></Othr></PrvtId></Id></CdtrSchmeId><DrctDbtTxInf><PmtId><EndToEndId>BMO1 SEND PROD VER 10 1106</EndToEndId></PmtId><InstdAmt Ccy="EUR">49975405.0</InstdAmt><ChrgBr>SLEV</ChrgBr><DrctDbtTx><MndtRltdInf><MndtId>PRODVER8</MndtId><DtOfSgntr>2011-10-01</DtOfSgntr></MndtRltdInf></DrctDbtTx><DbtrAgt><FinInstnId><BIC>HANDDEFF</BIC></FinInstnId></DbtrAgt><Dbtr><Nm>Pilot B</Nm><PstlAdr><Ctry>NL</Ctry></PstlAdr><Id><OrgId><Othr><Id>5497683033</Id><SchmeNm><Cd>CUST</Cd></SchmeNm></Othr></OrgId></Id></Dbtr><DbtrAcct><Id><IBAN>CH89549400409945581319</IBAN></Id></DbtrAcct><RmtInf><Ustrd>Invoice 1</Ustrd></RmtInf></DrctDbtTxInf><DrctDbtTxInf><PmtId><EndToEndId>BMO2 SEND PROD VER 11 1106</EndToEndId></PmtId><InstdAmt Ccy="EUR">6489979.0</InstdAmt><ChrgBr>SLEV</ChrgBr><DrctDbtTx><MndtRltdInf><MndtId>PRODVER9</MndtId><DtOfSgntr>2011-10-01</DtOfSgntr></MndtRltdInf></DrctDbtTx><DbtrAgt><FinInstnId><BIC>HANDDEFF</BIC></FinInstnId></DbtrAgt><Dbtr><Nm>PILOT B</Nm><PstlAdr><Ctry>DE</Ctry></PstlAdr><Id><OrgId><Othr><Id>7159672956</Id><SchmeNm><Cd>CUST</Cd></SchmeNm></Othr></OrgId></Id></Dbtr><DbtrAcct><Id><IBAN>CH89549400409945581319</IBAN></Id></DbtrAcct><RmtInf><Ustrd>Invoice 2</Ustrd></RmtInf></DrctDbtTxInf></PmtInf></CstmrDrctDbtInitn></Document>"#;
        let parsed_xml = XmlDoc::new(1, xml, AttributeUsage::AddSeparateTag, None, None).unwrap();

        let mut dbtx = DataBaseTransaction::new(&mut db.conn, "tabledef.yaml");
        dbtx.store_xml_parsed(1, &parsed_xml);
        dbtx.commit_writes();
        dbtx.commit_transaction().unwrap();
    }
    #[test]
    #[ignore]
    fn split_and_process_file() {
        let mut db = DataBase::new("xml_parser_test.db", "tabledef.yaml");
        db.ensure_tables();
        // let mut dbtx = DataBaseTransaction::new("xml_parser_test.db", "tabledef.yaml");
        db.truncate_doc_store().unwrap();
        db.truncate_process_log().unwrap();
        db.truncate_xml_store().unwrap();
        db.drop_indices(persistence::IndexGroup::DocStore).unwrap();
        db.drop_indices(persistence::IndexGroup::ProcessLog)
            .unwrap();
        db.drop_indices(persistence::IndexGroup::XmlStore).unwrap();
        drop(db);

        // Start the timer
        let mut start = Instant::now();

        let file_to_process = "xml_testdata/xml_test_data_medium.xml";
        let reg_ex = r"(<\?xml .*?>)";

        let res = split_file(
            "xml_parser_test.db",
            "tabledef.yaml",
            file_to_process,
            reg_ex,
        )
        .unwrap();
        assert_eq!(res, true);

        // Stop the timer
        let mut duration = start.elapsed();

        println!("file split and stored to DB in {:?} ", duration);

        start = Instant::now();

        let res1 = process_file("xml_parser_test.db", "tabledef.yaml").unwrap();
        assert_eq!(res1, "success".to_string());

        // Stop the timer
        duration = start.elapsed();

        println!("file content parsed and stored to DB in {:?} ", duration);
    }

    #[test]
    #[ignore]
    fn purge_database() {
        let mut db = DataBase::new("xml_parser_test.db", "tabledef.yaml");
        db.ensure_tables();
        db.truncate_doc_store().unwrap();
        db.truncate_process_log().unwrap();
        db.truncate_xml_store().unwrap();
        db.drop_indices(persistence::IndexGroup::DocStore).unwrap();
        db.drop_indices(persistence::IndexGroup::ProcessLog)
            .unwrap();
        db.drop_indices(persistence::IndexGroup::XmlStore).unwrap();
        drop(db);
    }
}
