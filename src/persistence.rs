#![allow(dead_code, unused_imports, unused_variables)]

use rusqlite::{named_params, Connection, Result, ToSql, Transaction};
use serde_json;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use yaml_rust::{yaml, YamlLoader};

use super::xmlparser;

#[derive(Debug, Copy, Clone)]
pub enum IndexGroup {
    ProcessLog = 0,
    DocStore = 1,
    XmlStore = 2,
}

#[derive(Debug, Copy, Clone)]
pub enum LogLevel {
    Info = 0,
    Warning = 1,
    Error = 2,
    All = 4,
}

#[derive(Debug, Copy, Clone)]
pub enum DocValidity {
    Valid = 1,
    Invalid = 0,
}

#[derive(Debug, Copy, Clone)]
pub enum XmlAttribute {
    DocID = 1,
    Type = 2,
    ParsedXml = 3,
    SoupNoOfTags = 4,
    SourceNoOfTags = 5,
    Tags = 6,
    TagsAndValues = 7,
    TopNode = 8,
}

impl fmt::Display for XmlAttribute {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::DocID => write!(f, "DocID"),
            Self::Type => write!(f, "Type"),
            Self::ParsedXml => write!(f, "ParsedXml"),
            Self::SoupNoOfTags => write!(f, "SoupNoOfTags"),
            Self::SourceNoOfTags => write!(f, "SourceNoOfTags"),
            Self::Tags => write!(f, "Tags"),
            Self::TagsAndValues => write!(f, "TagsAndValues"),
            Self::TopNode => write!(f, "TopNode"),
        }
    }
}

#[derive(Debug)]
pub enum SQLDataType {
    Text(String),
    Integer(isize),
}

#[derive(Debug)]
pub struct TableProcessLog {
    pub doc_id: isize,
    pub log_level: isize,
    pub log_entry: String,
}

#[derive(Debug)]
pub struct TableDocList {
    pub doc_id: isize,
    pub doc_validity: isize,
    pub doc_text: String,
    pub doc_invalid_reason: String,
}

#[derive(Debug)]
pub struct TableParsedXmlStore {
    pub doc_id: isize,
    pub doc_type: String,
    pub parsed_xml: String,
    pub soup_no_of_tags: isize,
    pub source_no_of_tags: isize,
    pub tags: String,
    pub topnode: String,
}

#[derive(Debug)]
struct CachedTable {
    data: Vec<Vec<SQLDataType>>,
    fields: Vec<String>,
}

impl CachedTable {
    pub fn new(field_names: Vec<String>) -> Self {
        let cached_table = CachedTable {
            data: Vec::new(),
            fields: field_names,
        };
        cached_table
    }
}

#[derive(Debug)]
pub struct DataBaseTransaction<'a> {
    config_file: String,
    tx: Transaction<'a>,
    cache: HashMap<String, CachedTable>,
    batch_size: usize,
    cache_size: usize,
}

impl<'a> DataBaseTransaction<'a> {
    /// Create a new transaction. `config_file_name` can be either a file path
    /// (read from disk) or the raw YAML content itself (if it contains a newline).
    pub fn new(connection: &'a mut Connection, config_file_name: &str) -> DataBaseTransaction<'a> {
        let tx = connection.transaction().unwrap();
        let mut db_tx = DataBaseTransaction {
            config_file: config_file_name.to_owned(),
            tx,
            cache: HashMap::new(),
            batch_size: 50,
            cache_size: 0,
        };

        db_tx.initialize_cache().unwrap();

        db_tx
    }

    /*
    Database Management
    */

    fn initialize_cache(&mut self) -> Result<()> {
        // Determine if config_file is raw YAML content or a file path.
        // If it contains a newline, treat it as raw content; otherwise read from disk.
        let data = if self.config_file.contains('\n') {
            self.config_file.clone()
        } else {
            fs::read_to_string(&self.config_file).expect("Unable to read database config file")
        };

        let docs = YamlLoader::load_from_str(&data).unwrap();

        // multi document support, doc is a yaml::Yaml
        let doc = &docs[0];

        // process the document
        let my_filter = "tables";
        self.process_config(doc, Some(my_filter), None, 0);

        Ok(())
    }

    fn process_config(
        &mut self,
        doc: &yaml::Yaml,
        filter: Option<&str>,
        current_elem: Option<&str>,
        level: usize,
    ) {
        match *doc {
            yaml::Yaml::Array(ref v) => {
                // this is the list of fields - create the field_list vector
                let mut field_list: Vec<String> = Vec::new();
                for elem in v {
                    let parts = elem.as_str().unwrap().split(':').collect::<Vec<&str>>();
                    field_list.push(parts[0].trim().to_string());
                }

                // create a new cashed table
                if let Some(table_name) = current_elem {
                    let cached_table = CachedTable::new(field_list);
                    self.cache.insert(table_name.to_owned(), cached_table);
                } else {
                    panic!("No table name provided, cached table cannot be added to cache! Field list provided is: {:?}", field_list);
                }
            }
            yaml::Yaml::Hash(ref h) => {
                for (k, v) in h {
                    // thesese are the tables if filtered and on level 2
                    match filter {
                        Some(f) => {
                            if f.eq_ignore_ascii_case(k.as_str().unwrap()) {
                                // remove the filter and process the items in the filtered section
                                self.process_config(v, None, Some(k.as_str().unwrap()), level + 1)
                            }
                        }
                        _ => {
                            // process the single table entries
                            self.process_config(v, filter, Some(k.as_str().unwrap()), level + 1)
                        }
                    };
                }
            }
            _ => {
                println!("process_config: Unhandled 'else case' in match *doc")
            }
        }
    }

    pub fn add_to_cache(&mut self, table_name: &str, record: Vec<SQLDataType>) {
        if let Some(chached_table) = self.cache.get_mut(table_name) {
            chached_table.data.push(record);
            // self.cache_size = chached_table.data.len();
        } else {
            panic!("Cached table '{}' not found in cache!", table_name);
        }

        self.cache_size += 1;

        if self.cache_size == self.batch_size {
            self.commit_writes();
        }
    }

    pub fn commit_writes(&mut self) {
        // collect all keys to then iterate over the cache
        // collecting all keys avoids the "move issue" of iterators
        // over a mutable reference to the 'cache' HashMap
        let mut tables: Vec<String> = Vec::new();
        for key in self.cache.keys() {
            tables.push(key.to_owned());
        }
        // process all cached tables and write to the DB
        for table in &tables {
            // only process cached tables that do contain data
            let no_of_records = self.cache[table].data.len();
            if no_of_records > 0 {
                // create the field list
                let field_list = self.cache[table].fields.join(", ");
                // get the number of elements and create the params part of the SQL
                let no_elems = self.cache[table].fields.len();
                let single_param_string = format!("({}), ", vec!["?"; no_elems].join(", "));
                let mut params_string = single_param_string.repeat(no_of_records);
                let keep_chars = params_string.len() - 2;
                params_string.truncate(keep_chars);
                // create the SQL statement and prepare it
                let sql_ins = format!(
                    "INSERT INTO {} ({}) VALUES {}",
                    table, field_list, params_string
                );
                // println!("SQL: {sql_ins}");
                // let trx = self.conn.transaction().unwrap();
                // let mut stmt = trx.prepare_cached(sql_ins.as_str()).unwrap();
                let mut stmt = self.tx.prepare_cached(sql_ins.as_str()).unwrap();

                // create the param values vector
                let mut param_values: Vec<rusqlite::types::Value> = Vec::new();
                for record in self.cache[table].data.iter() {
                    for item_value in record.iter() {
                        match item_value {
                            SQLDataType::Integer(v) => {
                                param_values.push((*v).into());
                            }
                            SQLDataType::Text(v) => {
                                param_values.push(v.clone().into());
                            }
                        }
                    }
                }

                // fianlly executed the batch of inserts
                stmt.execute(rusqlite::params_from_iter(param_values))
                    .unwrap();
                // drop(stmt);
                // trx.commit().unwrap();

                // now clear the cached table's data
                self.cache.get_mut(table).unwrap().data.clear();
            }
        }
        // reset the cach_size
        self.cache_size = 0;
    }

    /// Commit the database transaction
    pub fn commit_transaction(self) -> Result<(), Box<dyn std::error::Error>> {
        self.tx.commit()?;
        Ok(())
    }

    /// Log an event (Success, Warning, Error) into the ProcessLog table of the database.
    pub fn log_event(&mut self, doc_id: isize, log_entry_text: &str, log_level: LogLevel) {
        let record: Vec<SQLDataType> = vec![
            SQLDataType::Integer(doc_id),
            SQLDataType::Integer(log_level as isize),
            SQLDataType::Text(log_entry_text.to_string()),
        ];
        self.add_to_cache("ProcessLog", record);
    }

    /*
    Document Management
    */

    /// Store a raw xml document string to the database
    pub fn store_doc(
        &mut self,
        doc_id: isize,
        doc_validity: DocValidity,
        doc_text: &str,
        doc_invalid_reason: &str,
    ) {
        let record: Vec<SQLDataType> = vec![
            SQLDataType::Integer(doc_id),
            SQLDataType::Integer(doc_validity as isize),
            SQLDataType::Text(doc_text.to_string()),
            SQLDataType::Text(doc_invalid_reason.to_string()),
        ];
        self.add_to_cache("DocList", record);
    }

    /*
    XML Management
     */

    /// Store the parsed xml document to the database
    pub fn store_xml_parsed(&mut self, doc_id: isize, parsed_xml: &xmlparser::XmlDoc) {
        // unused attributes - needed for backwards compatibility with DB structure
        let soup_no_of_tags: isize = 0;
        let source_no_of_tags: isize = 0;
        let top_node = "".to_string();
        let tags = "".to_string();

        // used attributes
        let doc_type = &parsed_xml.doc_type;
        let tags_and_values = serde_json::to_string(&parsed_xml.xml_parsed).unwrap();

        // write the xml data to the cache
        let record: Vec<SQLDataType> = vec![
            SQLDataType::Integer(doc_id),
            SQLDataType::Text(doc_type.to_owned()),
            SQLDataType::Text(tags_and_values),
            SQLDataType::Integer(soup_no_of_tags),
            SQLDataType::Integer(source_no_of_tags),
            SQLDataType::Text(tags),
            SQLDataType::Text(top_node),
        ];
        self.add_to_cache("ParsedXmlStore", record);

        // write the forward star data to the cache
        let first_link = serde_json::to_string(parsed_xml.fstar.get_first_links()).unwrap();
        let to_node = serde_json::to_string(parsed_xml.fstar.get_to_nodes()).unwrap();
        let node_caption = serde_json::to_string(parsed_xml.fstar.get_node_captions()).unwrap();

        let record: Vec<SQLDataType> = vec![
            SQLDataType::Integer(doc_id),
            SQLDataType::Integer(parsed_xml.fstar.num_links as isize),
            SQLDataType::Integer(parsed_xml.fstar.num_nodes as isize),
            SQLDataType::Integer(parsed_xml.fstar.selected_node as isize),
            SQLDataType::Text(first_link),
            SQLDataType::Text(to_node),
            SQLDataType::Text(node_caption),
        ];
        self.add_to_cache("XmlFStarAttributes", record);

        // write the tags and value data to the cache
        let mut tag_idx: isize = 0;

        for map_entry in parsed_xml.xml_parsed.iter() {
            tag_idx += 1;
            let tag_name = map_entry.0;
            let tag_value = map_entry.1;

            for (idx, value_entry) in tag_value.iter().enumerate() {
                let tag_id = value_entry.0;
                let depth = value_entry.1;
                let tag_value = &value_entry.2;
                let tag_type = value_entry.3;

                let record: Vec<SQLDataType> = vec![
                    SQLDataType::Integer(doc_id),
                    SQLDataType::Text(doc_type.to_owned()),
                    SQLDataType::Integer(tag_idx),
                    SQLDataType::Text(tag_name.to_owned()),
                    SQLDataType::Integer(tag_type as isize),
                    SQLDataType::Integer(depth as isize),
                    SQLDataType::Integer(tag_id as isize),
                    SQLDataType::Integer(idx as isize),
                    SQLDataType::Text(tag_value.to_owned()),
                ];
                self.add_to_cache("XmlTagsAndValues", record);
            }
        }
    }
}

#[derive(Debug)]
pub struct DataBase {
    pub name: String,
    pub config_file: String,
    pub conn: Connection,
}

impl DataBase {
    /// Create a new database connection. `config_file_name` can be either a file path
    /// or the raw YAML content itself (detected by the presence of a newline).
    pub fn new(db_name: &str, config_file_name: &str) -> Self {
        let db_conn = Connection::open(db_name).unwrap();
        let db = DataBase {
            name: db_name.to_owned(),
            config_file: config_file_name.to_owned(),
            conn: db_conn,
        };

        db.conn
            .execute_batch(
                "PRAGMA journal_mode = OFF;
                  PRAGMA synchronous = OFF;
                  PRAGMA temp_store = MEMORY;
                  PRAGMA cache_size = 1000000;
                  PRAGMA locking_mode = EXCLUSIVE;",
            )
            .expect("PRAGMA");

        db
    }

    /*
    Database Management
    */

    /// Ensure all required tables exist, creating them if necessary.
    /// Uses the YAML config to determine table names and columns.
    pub fn ensure_tables(&self) {
        // Determine config content
        let data = if self.config_file.contains('\n') {
            self.config_file.clone()
        } else {
            fs::read_to_string(&self.config_file)
                .expect("Unable to read database config file for table creation")
        };

        let docs = YamlLoader::load_from_str(&data).unwrap();
        let doc = &docs[0];

        if let yaml::Yaml::Hash(h) = doc {
            if let Some(tables) = h.get(&yaml::Yaml::String("tables".to_string())) {
                if let yaml::Yaml::Hash(table_defs) = tables {
                    for (table_name_yaml, columns_yaml) in table_defs {
                        let table_name = table_name_yaml.as_str().unwrap();
                        if let yaml::Yaml::Array(cols) = columns_yaml {
                            let col_defs: Vec<String> = cols
                                .iter()
                                .map(|c| {
                                    let col_definition = c.as_str().unwrap();
                                    // determine the data type and column name
                                    let parts: Vec<&str> = col_definition.split(':').collect();
                                    let col_name = parts[0].trim();
                                    let data_type = if parts.len() > 1 {
                                        parts[1].trim()
                                    } else {
                                        "TEXT"
                                    };
                                    format!("[{}] {}", col_name, data_type)
                                })
                                .collect();
                            let sql = format!(
                                "CREATE TABLE IF NOT EXISTS {} ({})",
                                table_name,
                                col_defs.join(", ")
                            );
                            self.conn.execute(&sql, []).unwrap();
                        }
                    }
                }
            }
        }
    }

    pub fn truncate_process_log(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM ProcessLog", [])?;
        Ok(())
    }

    /*
    Document Management
    */

    /// Get a single document by its document id
    pub fn get_single_doc(&mut self, doc_id: isize) -> TableDocList {
        // create the SQL statement and prepare it
        let sql = "SELECT * FROM DocList where DocID=:id";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row: TableDocList = stmt
            .query_row(named_params! { ":name": doc_id }, |r| {
                Ok(TableDocList {
                    doc_id: r.get(0).unwrap(),
                    doc_validity: r.get(1).unwrap(),
                    doc_text: r.get(2).unwrap(),
                    doc_invalid_reason: r.get(3).unwrap(),
                })
            })
            .unwrap();

        row
    }

    pub fn get_all_docs(&self, doc_validity: DocValidity) -> Vec<TableDocList> {
        // create the SQL statement and prepare it
        let sql = "SELECT * FROM DocList where DocValidity=:doc_validity";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map(
                named_params! { ":doc_validity": doc_validity as isize },
                |row| {
                    Ok(TableDocList {
                        doc_id: row.get(0).unwrap_or_default(),
                        doc_validity: row.get(1).unwrap_or_default(),
                        doc_text: row.get(2).unwrap_or_default(),
                        doc_invalid_reason: row.get(3).unwrap_or_default(),
                    })
                },
            )
            .unwrap();

        let mut rows: Vec<TableDocList> = Vec::new();
        for table_row in row_iter {
            rows.push(table_row.unwrap());
        }
        rows
    }

    pub fn get_doc_count(&self, doc_validity: DocValidity) -> usize {
        //add condition to handle DocValidity::All
        // create the SQL statement and prepare it
        let sql = "SELECT COUNT(*) AS NoOfDocs FROM DocList where DocValidity=:doc_validity";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let doc_count: usize = stmt
            .query_row(
                named_params! { ":doc_validity": doc_validity as isize },
                |r| Ok(r.get(0).unwrap()),
            )
            .unwrap();

        doc_count
    }

    pub fn truncate_doc_store(&self) -> Result<()> {
        self.conn.execute("DELETE FROM DocList", [])?;
        Ok(())
    }

    /*
    XML Management
     */
    pub fn get_xml_count(&self) -> usize {
        //add condition to handle DocValidity::All
        // create the SQL statement and prepare it
        let sql = "SELECT COUNT(*) AS NoOfXMLs FROM ParsedXmlStore";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let xml_count: usize = stmt.query_row([], |r| Ok(r.get(0).unwrap())).unwrap();

        xml_count
    }

    pub fn truncate_xml_store(&self) -> Result<()> {
        self.conn.execute("DELETE FROM ParsedXmlStore", [])?;
        self.conn.execute("DELETE FROM XmlTagsAndValues", [])?;
        self.conn.execute("DELETE FROM XmlFStarAttributes", [])?;
        Ok(())
    }

    /*
    Process Log Management
    */

    pub fn get_process_log(
        &self,
        log_level: LogLevel,
        doc_id: Option<isize>,
    ) -> Vec<TableProcessLog> {
        let mut rows: Vec<TableProcessLog> = Vec::new();

        match (log_level, doc_id) {
            (LogLevel::All, Some(id)) => {
                let sql = "SELECT * FROM ProcessLog WHERE DocID=:doc_id";
                let mut stmt = self.conn.prepare_cached(sql).unwrap();
                let row_iter = stmt
                    .query_map(named_params! { ":doc_id": id }, |row| {
                        Ok(TableProcessLog {
                            doc_id: row.get(0).unwrap(),
                            log_level: row.get(1).unwrap(),
                            log_entry: row.get(2).unwrap(),
                        })
                    })
                    .unwrap();
                for r in row_iter {
                    rows.push(r.unwrap());
                }
            }
            (LogLevel::All, None) => {
                let sql = "SELECT * FROM ProcessLog";
                let mut stmt = self.conn.prepare_cached(sql).unwrap();
                let row_iter = stmt
                    .query_map([], |row| {
                        Ok(TableProcessLog {
                            doc_id: row.get(0).unwrap(),
                            log_level: row.get(1).unwrap(),
                            log_entry: row.get(2).unwrap(),
                        })
                    })
                    .unwrap();
                for r in row_iter {
                    rows.push(r.unwrap());
                }
            }
            (level, Some(id)) => {
                let sql =
                    "SELECT * FROM ProcessLog WHERE LogLevel=:log_level AND DocID=:doc_id";
                let mut stmt = self.conn.prepare_cached(sql).unwrap();
                let row_iter = stmt
                    .query_map(
                        named_params! { ":log_level": level as isize, ":doc_id": id },
                        |row| {
                            Ok(TableProcessLog {
                                doc_id: row.get(0).unwrap(),
                                log_level: row.get(1).unwrap(),
                                log_entry: row.get(2).unwrap(),
                            })
                        },
                    )
                    .unwrap();
                for r in row_iter {
                    rows.push(r.unwrap());
                }
            }
            (level, None) => {
                let sql = "SELECT * FROM ProcessLog WHERE LogLevel=:log_level";
                let mut stmt = self.conn.prepare_cached(sql).unwrap();
                let row_iter = stmt
                    .query_map(named_params! { ":log_level": level as isize }, |row| {
                        Ok(TableProcessLog {
                            doc_id: row.get(0).unwrap(),
                            log_level: row.get(1).unwrap(),
                            log_entry: row.get(2).unwrap(),
                        })
                    })
                    .unwrap();
                for r in row_iter {
                    rows.push(r.unwrap());
                }
            }
        }

        rows
    }

    pub fn get_process_log_count(&self) -> usize {
        let sql = "SELECT COUNT(*) AS NoOfLogs FROM ProcessLog";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let count: usize = stmt.query_row([], |r| Ok(r.get(0).unwrap())).unwrap();
        count
    }

    /*
    XML Query Management
    */

    pub fn get_xml_types(&self) -> Vec<String> {
        let sql = "SELECT DISTINCT Type FROM ParsedXmlStore ORDER BY DocID";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map([], |row| Ok(row.get::<_, String>(0).unwrap()))
            .unwrap();
        let mut types: Vec<String> = Vec::new();
        for r in row_iter {
            types.push(r.unwrap());
        }
        types
    }

    pub fn get_xml_doc_id_by_type(&self, doc_type: &str) -> Vec<(String, isize)> {
        let sql =
            "SELECT Type, DocID FROM ParsedXmlStore WHERE Type=:doc_type ORDER BY DocID";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map(named_params! { ":doc_type": doc_type }, |row| {
                Ok((
                    row.get::<_, String>(0).unwrap(),
                    row.get::<_, isize>(1).unwrap(),
                ))
            })
            .unwrap();
        let mut results: Vec<(String, isize)> = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    pub fn get_xml_doc_parsed(&self, doc_id: isize, attribute: XmlAttribute) -> String {
        let sql = format!(
            "SELECT {} FROM ParsedXmlStore WHERE DocID=:id",
            attribute
        );
        let mut stmt = self.conn.prepare_cached(&sql).unwrap();
        let value: String = stmt
            .query_row(named_params! { ":id": doc_id }, |r| {
                Ok(r.get::<_, String>(0).unwrap())
            })
            .unwrap();
        value
    }

    pub fn get_xml_types_overview(&self) -> Vec<(String, usize)> {
        let sql = "SELECT Type, count(DocID) AS NoOfDocs FROM ParsedXmlStore GROUP BY Type";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0).unwrap(),
                    row.get::<_, usize>(1).unwrap(),
                ))
            })
            .unwrap();
        let mut results: Vec<(String, usize)> = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    pub fn get_xml_tags_by_type(&self, doc_type: &str) -> Vec<String> {
        let sql = "SELECT DISTINCT Tag FROM XmlTagsAndValues WHERE Type=:doc_type AND TagType=:tag_type ORDER BY TagOrder";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let tag_type_data = xmlparser::TagType::DataTag as isize;
        let row_iter = stmt
            .query_map(
                named_params! { ":doc_type": doc_type, ":tag_type": tag_type_data },
                |row| Ok(row.get::<_, String>(0).unwrap()),
            )
            .unwrap();
        let mut tags: Vec<String> = Vec::new();
        for r in row_iter {
            tags.push(r.unwrap());
        }
        tags
    }

    pub fn get_single_xml_type_stats(
        &self,
        doc_type: &str,
    ) -> Vec<(String, isize, isize, isize, f64)> {
        let tag_type_data = xmlparser::TagType::DataTag as isize;
        let tmp_table = format!("temp_{}_xmlTypeStats", doc_type);

        // drop the temp table if it already exists
        let sql_drop = format!("DROP TABLE IF EXISTS {}", tmp_table);
        self.conn.execute(&sql_drop, []).unwrap();

        let sql_cre = format!(
            "CREATE TEMP TABLE {} AS SELECT TagOrder, Tag, DocID, max(TagDepth) as maxDepth, max(TagRepetition) AS maxRepetition FROM XmlTagsAndValues WHERE Type=:doc_type AND TagType=:tag_type GROUP BY TagOrder, Tag, DocID",
            tmp_table
        );
        self.conn
            .execute(
                &sql_cre,
                named_params! { ":doc_type": doc_type, ":tag_type": tag_type_data },
            )
            .unwrap();

        let sql_sel = format!(
            "SELECT Tag, max(maxDepth) as maxDepth, max(maxRepetition) AS maxRep, min(maxRepetition) AS minRep, avg(maxRepetition) AS avgRep FROM {} GROUP BY TagOrder ORDER BY TagOrder",
            tmp_table
        );
        let mut stmt = self.conn.prepare(&sql_sel).unwrap();
        let row_iter = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0).unwrap(),
                    row.get::<_, isize>(1).unwrap(),
                    row.get::<_, isize>(2).unwrap(),
                    row.get::<_, isize>(3).unwrap(),
                    row.get::<_, f64>(4).unwrap(),
                ))
            })
            .unwrap();
        let mut results = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    /// Get sample values from the first document of a given type.
    /// Returns a map of tag_name -> value, concatenating multiple repetitions with " | ".
    pub fn get_first_doc_sample_values(
        &self,
        doc_type: &str,
    ) -> std::collections::HashMap<String, String> {
        let sql = "SELECT Tag, Value FROM XmlTagsAndValues \
                   WHERE DocID = (SELECT MIN(DocID) FROM ParsedXmlStore WHERE Type = :doc_type) \
                   AND Type = :doc_type \
                   ORDER BY TagOrder, TagRepetition";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map(
                named_params! { ":doc_type": doc_type },
                |row| {
                    Ok((
                        row.get::<_, String>(0).unwrap(),
                        row.get::<_, String>(1).unwrap(),
                    ))
                },
            )
            .unwrap();
        let mut map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for r in row_iter {
            let (tag, value) = r.unwrap();
            map.entry(tag)
                .and_modify(|existing| {
                    existing.push_str(" | ");
                    existing.push_str(&value);
                })
                .or_insert(value);
        }
        map
    }

    pub fn get_xml_tags_and_values_by_doc_id(
        &self,
        doc_id: isize,
    ) -> Vec<(isize, String, isize, String)> {
        let sql = "SELECT TagID, Tag, TagType, Value FROM XmlTagsAndValues WHERE DocID=:doc_id ORDER BY TagID";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map(named_params! { ":doc_id": doc_id }, |row| {
                Ok((
                    row.get::<_, isize>(0).unwrap(),
                    row.get::<_, String>(1).unwrap(),
                    row.get::<_, isize>(2).unwrap(),
                    row.get::<_, String>(3).unwrap(),
                ))
            })
            .unwrap();
        let mut results = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    pub fn get_xml_tag_stats_by_doc_id(
        &self,
        doc_id: isize,
    ) -> Vec<(String, isize, isize)> {
        let sql = "SELECT Tag, MAX(TagDepth), MAX(TagRepetition) FROM XmlTagsAndValues WHERE DocID=:doc_id GROUP BY Tag";
        let mut stmt = self.conn.prepare_cached(sql).unwrap();
        let row_iter = stmt
            .query_map(named_params! { ":doc_id": doc_id }, |row| {
                Ok((
                    row.get::<_, String>(0).unwrap(),
                    row.get::<_, isize>(1).unwrap(),
                    row.get::<_, isize>(2).unwrap(),
                ))
            })
            .unwrap();
        let mut results = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    /// Create the final output table for a given XML type.
    /// If `create_record_on` is None, each document produces one row (simple mode).
    /// If `create_record_on` is Some, repetitive tags are used to create multiple rows per document.
    pub fn create_output_by_xml_type(
        &self,
        doc_type: &str,
        create_record_on: Option<&std::collections::HashSet<String>>,
    ) {
        let tags = self.get_xml_tags_by_type(doc_type);
        if tags.is_empty() {
            return;
        }

        // build the fieldlist for the output table
        let fieldlist: String = tags
            .iter()
            .map(|t| format!("[{}] text", t))
            .collect::<Vec<_>>()
            .join(", ");

        let table_name = format!("{}FinalOutput", doc_type);
        let sql_drop = format!("DROP TABLE IF EXISTS {}", table_name);
        let sql_cre = format!("CREATE TABLE {} ({})", table_name, fieldlist);
        self.conn.execute(&sql_drop, []).unwrap();
        self.conn.execute(&sql_cre, []).unwrap();

        let doc_ids = self.get_xml_doc_id_by_type(doc_type);

        if create_record_on.is_none() {
            // simple mode: one row per document
            for (_doc_type, doc_id) in &doc_ids {
                let parsed_json = self.get_xml_doc_parsed(*doc_id, XmlAttribute::ParsedXml);
                let parsed: indexmap::IndexMap<String, serde_json::Value> =
                    serde_json::from_str(&parsed_json).unwrap();

                // build a simple key->value map (data tags only, join multiple values)
                let tag_type_data = xmlparser::TagType::DataTag as usize;
                let mut record: indexmap::IndexMap<String, String> = indexmap::IndexMap::new();
                for (key, val) in &parsed {
                    if let Some(entries) = val.as_array() {
                        // entries are [tag_id, depth, value, tag_type] tuples
                        let mut values: Vec<String> = Vec::new();
                        for entry in entries {
                            if let Some(arr) = entry.as_array() {
                                let tt = arr[3].as_u64().unwrap_or(0) as usize;
                                if tt == tag_type_data {
                                    let v = arr[2].as_str().unwrap_or("");
                                    values.push(v.to_string());
                                }
                            }
                        }
                        if !values.is_empty() {
                            record.insert(key.clone(), values.join(" | "));
                        }
                    }
                }

                self.create_single_record_output(&record, &table_name, &tags);
            }
        } else {
            let split_tags = create_record_on.unwrap();
            let tag_type_data = xmlparser::TagType::DataTag as isize;

            for (_doc_type, doc_id) in &doc_ids {
                // Query split (repetitive) tags — only DataTags, ordered by repetition
                let rep_sql = Self::build_in_clause_sql(
                    "SELECT Tag, TagRepetition, Value FROM XmlTagsAndValues \
                     WHERE DocID=:doc_id AND TagType=:tag_type AND Tag IN",
                    split_tags,
                    "ORDER BY TagRepetition, TagOrder",
                );
                let mut rep_stmt = self.conn.prepare(&rep_sql).unwrap();
                let rep_rows: Vec<(String, isize, String)> = rep_stmt
                    .query_map(
                        named_params! { ":doc_id": doc_id, ":tag_type": tag_type_data },
                        |row| {
                            Ok((
                                row.get::<_, String>(0).unwrap(),
                                row.get::<_, isize>(1).unwrap(),
                                row.get::<_, String>(2).unwrap(),
                            ))
                        },
                    )
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect();

                // Query non-split tags — only DataTags; join multiple repetitions with " | "
                let non_rep_sql = Self::build_in_clause_sql(
                    "SELECT Tag, Value FROM XmlTagsAndValues \
                     WHERE DocID=:doc_id AND TagType=:tag_type AND Tag NOT IN",
                    split_tags,
                    "ORDER BY TagOrder, TagRepetition",
                );
                let mut non_rep_stmt = self.conn.prepare(&non_rep_sql).unwrap();
                let non_rep_rows: Vec<(String, String)> = non_rep_stmt
                    .query_map(
                        named_params! { ":doc_id": doc_id, ":tag_type": tag_type_data },
                        |row| {
                            Ok((
                                row.get::<_, String>(0).unwrap(),
                                row.get::<_, String>(1).unwrap(),
                            ))
                        },
                    )
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect();

                // Build non-split values: join multiple repetitions with " | "
                let mut non_rep_values: indexmap::IndexMap<String, String> =
                    indexmap::IndexMap::new();
                for (tag, value) in &non_rep_rows {
                    non_rep_values
                        .entry(tag.clone())
                        .and_modify(|v| {
                            v.push_str(" | ");
                            v.push_str(value);
                        })
                        .or_insert_with(|| value.clone());
                }

                // Build base record with non-split tag values pre-populated
                let base_record: indexmap::IndexMap<String, String> = tags
                    .iter()
                    .map(|t| {
                        let val = non_rep_values.get(t).cloned().unwrap_or_default();
                        (t.clone(), val)
                    })
                    .collect();

                // Group split tag values by repetition number
                let mut records: Vec<indexmap::IndexMap<String, String>> = Vec::new();
                let mut curr_record = base_record.clone();
                let mut prev_rep: isize = -1;

                for (tag, rep, value) in &rep_rows {
                    if *rep != prev_rep {
                        if prev_rep >= 0 {
                            // Save the completed previous record, start a new one
                            records.push(curr_record);
                            curr_record = base_record.clone();
                        }
                        prev_rep = *rep;
                    }
                    curr_record
                        .entry(tag.clone())
                        .and_modify(|v| *v = value.clone());
                }
                // Push the last record
                if prev_rep >= 0 {
                    records.push(curr_record);
                }

                for rec in &records {
                    self.create_single_record_output(rec, &table_name, &tags);
                }
            }
        }
    }

    pub fn get_output_by_xml_type(&self, doc_type: &str) -> Vec<Vec<String>> {
        let table_name = format!("{}FinalOutput", doc_type);
        let sql = format!("SELECT * FROM {}", table_name);
        let mut stmt = self.conn.prepare(&sql).unwrap();
        let col_count = stmt.column_count();
        let row_iter = stmt
            .query_map([], |row| {
                let mut vals: Vec<String> = Vec::new();
                for i in 0..col_count {
                    vals.push(row.get::<_, String>(i).unwrap_or_default());
                }
                Ok(vals)
            })
            .unwrap();
        let mut results = Vec::new();
        for r in row_iter {
            results.push(r.unwrap());
        }
        results
    }

    fn create_single_record_output(
        &self,
        record: &indexmap::IndexMap<String, String>,
        table_name: &str,
        tags: &[String],
    ) {
        let fields: String = tags
            .iter()
            .map(|t| format!("[{}]", t))
            .collect::<Vec<_>>()
            .join(", ");
        let placeholders: String = tags.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            table_name, fields, placeholders
        );
        let params: Vec<String> = tags
            .iter()
            .map(|t| record.get(t).cloned().unwrap_or_default())
            .collect();
        let param_refs: Vec<&dyn ToSql> = params.iter().map(|s| s as &dyn ToSql).collect();
        self.conn.execute(&sql, param_refs.as_slice()).unwrap();
    }

    fn build_in_clause_sql(
        prefix: &str,
        tags: &std::collections::HashSet<String>,
        suffix: &str,
    ) -> String {
        let quoted: Vec<String> = tags.iter().map(|t| format!("'{}'", t)).collect();
        format!("{} ({}) {}", prefix, quoted.join(", "), suffix)
    }

    /*
    Index Management
    */
    pub fn create_indices(&self, index_group: IndexGroup) -> Result<()> {
        match index_group {
            IndexGroup::ProcessLog => {
                // the ProcessLog index
                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxProcessLogDocID ON ProcessLog (DocID)",
                    [],
                )?;

                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxProcessLogLogLevel ON ProcessLog (LogLevel)",
                    [],
                )?;
            }
            IndexGroup::DocStore => {
                // the DocList indices
                self.conn.execute(
                    "CREATE UNIQUE INDEX IF NOT EXISTS IdxDocListDocID ON DocList (DocID)",
                    [],
                )?;

                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxDocListDocValidity ON DocList (DocValidity)",
                    [],
                )?;
            }
            IndexGroup::XmlStore => {
                // the ParsedXmlStore indices
                self.conn.execute(
                    "CREATE UNIQUE INDEX IF NOT EXISTS IdxParsedXmlStoreDocID ON ParsedXmlStore (DocID)",
                    [],
                )?;

                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxParsedXmlStoreType ON ParsedXmlStore (Type)",
                    [],
                )?;

                // the XmlTagsAndValues indices
                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxXmlTagsAndValuesDocID ON XmlTagsAndValues (DocID)",
                    [],
                )?;

                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxXmlTagsAndValuesTag ON XmlTagsAndValues (Tag)",
                    [],
                )?;

                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxXmlTagsAndValuesType ON XmlTagsAndValues (Type)",
                    [],
                )?;

                // the XmlFStarAttributes index
                self.conn.execute(
                    "CREATE INDEX IF NOT EXISTS IdxXmlFStarAttributes ON XmlFStarAttributes (DocID)",
                    [],
                )?;
            }
        }

        Ok(())
    }

    pub fn drop_indices(&self, index_group: IndexGroup) -> Result<()> {
        match index_group {
            IndexGroup::ProcessLog => {
                // the ProcessLog index
                self.conn
                    .execute("DROP INDEX IF EXISTS IdxProcessLogDocID", [])?;

                self.conn
                    .execute("DROP INDEX IF EXISTS IdxProcessLogLogLevel", [])?;
            }
            IndexGroup::DocStore => {
                // the DocList indices
                self.conn
                    .execute("DROP INDEX IF EXISTS IdxDocListDocID", [])?;

                self.conn
                    .execute("DROP INDEX IF EXISTS IdxDocListDocValidity", [])?;
            }
            IndexGroup::XmlStore => {
                // the ParsedXmlStore indices
                self.conn
                    .execute("DROP INDEX IF EXISTS IdxParsedXmlStoreDocID", [])?;

                self.conn
                    .execute("DROP INDEX IF EXISTS IdxParsedXmlStoreType", [])?;

                // the XmlTagsAndValues indices
                self.conn
                    .execute("DROP INDEX IF EXISTS IdxXmlTagsAndValuesDocID", [])?;

                self.conn
                    .execute("DROP INDEX IF EXISTS IdxXmlTagsAndValuesTag", [])?;

                self.conn
                    .execute("DROP INDEX IF EXISTS IdxXmlTagsAndValuesType", [])?;

                // the XmlFStarAttributes index
                self.conn
                    .execute("DROP INDEX IF EXISTS IdxXmlFStarAttributes", [])?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn create_db() {
        let mut db = DataBase::new("test.db", "tabledef.yaml");

        // create user table
        db.conn
            .execute(
                "create table if not exists user (
                    name text,
                    age integer,
                    gender text
                )",
                [],
            )
            .unwrap();

        // Create scores table
        db.conn
            .execute(
                "create table if not exists scores (
                    user_name text,
                    score integer
                )",
                [],
            )
            .unwrap();

        // Deleting data from both tables
        db.conn.execute("delete from user", []).unwrap();
        db.conn.execute("delete from scores", []).unwrap();

        // println!("Database tables created / cleaned!");

        let mut dbtx =
            DataBaseTransaction::new(&mut db.conn, "tabledef.yaml");

        let record: Vec<SQLDataType> = vec![
            SQLDataType::Text("John Doe".to_string()),
            SQLDataType::Integer(35),
            SQLDataType::Text("male".to_string()),
        ];
        dbtx.add_to_cache("user", record);

        let record_1: Vec<SQLDataType> = vec![
            SQLDataType::Text("Peter Parker".to_string()),
            SQLDataType::Integer(20),
            SQLDataType::Text("male".to_string()),
        ];
        dbtx.add_to_cache("user", record_1);

        let record_2: Vec<SQLDataType> = vec![
            SQLDataType::Text("Lois Lane".to_string()),
            SQLDataType::Integer(30),
            SQLDataType::Text("female".to_string()),
        ];
        dbtx.add_to_cache("user", record_2);

        let record_scores: Vec<SQLDataType> = vec![
            SQLDataType::Text("Peter Parker".to_string()),
            SQLDataType::Integer(8),
        ];
        dbtx.add_to_cache("scores", record_scores);

        dbtx.commit_writes();
        dbtx.commit_transaction().unwrap();

        // println!("-- Records inserted into database --");
    }
}
