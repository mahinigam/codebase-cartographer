mod files;
mod graph;
mod repo;
pub mod schema;

use crate::error::{CoreError, CoreResult};
use crate::models::CodeFile;
use rusqlite::{Connection, Row};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const GRAPH_DEFAULT_NODE_LIMIT: usize = 80;
pub const GRAPH_MAX_NODE_LIMIT: usize = 400;
pub const GRAPH_DEFAULT_EDGE_LIMIT: usize = 200;
pub const GRAPH_MAX_EDGE_LIMIT: usize = 2000;
pub const IMPACT_TRANSITIVE_LIMIT: usize = 100;

/// SQLite-backed graph store. Connections are opened per operation so the WAL
/// writer does not block concurrent readers.
#[derive(Clone, Debug)]
pub struct Store {
    db_path: PathBuf,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let store = Self {
            db_path: path.to_path_buf(),
        };
        store.init()?;
        Ok(store)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub(crate) fn connect(&self) -> CoreResult<Connection> {
        let conn = Connection::open(&self.db_path)?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        Ok(conn)
    }

    fn init(&self) -> CoreResult<()> {
        let mut conn = self.connect()?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > schema::SCHEMA_VERSION {
            return Err(CoreError::InvalidInput(format!(
                "Database schema version {version} is newer than this app supports ({}).",
                schema::SCHEMA_VERSION
            )));
        }
        if version == 0 {
            let tx = conn.transaction()?;
            tx.execute_batch(schema::SCHEMA_SQL)?;
            tx.execute_batch(&format!(
                "PRAGMA user_version = {};",
                schema::SCHEMA_VERSION
            ))?;
            tx.commit()?;
        }
        Ok(())
    }
}

pub fn clamp_graph_limits(node_limit: usize, edge_limit: usize) -> (usize, usize) {
    (
        node_limit.clamp(1, GRAPH_MAX_NODE_LIMIT),
        edge_limit.clamp(1, GRAPH_MAX_EDGE_LIMIT),
    )
}

const STOP_WORDS: &[&str] = &[
    "the", "and", "are", "what", "which", "where", "files", "file", "this", "that", "codebase",
    "mention", "mentions", "with", "from",
];

/// Mirrors `backend/app/services/neo4j_store.py::_search_words`.
pub fn search_words(query: &str) -> Vec<String> {
    let mut cleaned = String::with_capacity(query.len());
    for ch in query.chars() {
        if ch.is_alphanumeric() {
            cleaned.extend(ch.to_lowercase());
        } else {
            cleaned.push(' ');
        }
    }
    let mut words: BTreeSet<String> = BTreeSet::new();
    for word in cleaned.split_whitespace() {
        if word.chars().count() > 2 && !STOP_WORDS.contains(&word) {
            words.insert(word.to_string());
        }
    }
    words.into_iter().collect()
}

pub fn encode_embedding(embedding: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(embedding.len() * 4);
    for value in embedding {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

pub fn decode_embedding(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

pub(crate) const FILE_COLUMNS: &str =
    "repo_path, path, language, loc, size_bytes, mtime_ns, content_hash, \
churn_count, last_modified, complexity, load_bearing_score, architectural_role, \
architectural_role_confidence, is_test_file, is_test_probability, test_category, \
framework, framework_confidence, architecture_layer, semantic_risk_score, \
risk_category, is_dead_code, is_dead_code_probability, dead_code_category, \
needs_summary, summary_priority";

pub(crate) fn code_file_from_row(row: &Row<'_>) -> rusqlite::Result<CodeFile> {
    Ok(CodeFile {
        path: row.get("path")?,
        language: row.get("language")?,
        loc: row.get::<_, i64>("loc")? as usize,
        size_bytes: row.get::<_, i64>("size_bytes")? as u64,
        mtime_ns: row.get("mtime_ns")?,
        content_hash: Some(row.get::<_, String>("content_hash")?),
        churn_count: row.get("churn_count")?,
        last_modified: row.get("last_modified")?,
        complexity: row.get::<_, i64>("complexity")? as usize,
        load_bearing_score: row.get("load_bearing_score")?,
        architectural_role: row.get("architectural_role")?,
        architectural_role_confidence: row.get("architectural_role_confidence")?,
        is_test_file: row.get::<_, i64>("is_test_file")? != 0,
        is_test_probability: row.get("is_test_probability")?,
        test_category: row.get("test_category")?,
        framework: row.get("framework")?,
        framework_confidence: row.get("framework_confidence")?,
        architecture_layer: row.get("architecture_layer")?,
        semantic_risk_score: row.get("semantic_risk_score")?,
        risk_category: row.get("risk_category")?,
        is_dead_code: row.get::<_, i64>("is_dead_code")? != 0,
        is_dead_code_probability: row.get("is_dead_code_probability")?,
        dead_code_category: row.get("dead_code_category")?,
        needs_summary: row.get::<_, i64>("needs_summary")? != 0,
        summary_priority: row.get("summary_priority")?,
    })
}

pub(crate) fn utc_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(crate) fn bool_to_int(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

pub(crate) fn file_row_values<'a>(
    repo_path: &'a str,
    file: &'a CodeFile,
) -> [rusqlite::types::Value; 26] {
    use rusqlite::types::Value;
    [
        Value::Text(repo_path.to_string()),
        Value::Text(file.path.clone()),
        Value::Text(file.language.clone()),
        Value::Integer(file.loc as i64),
        Value::Integer(file.size_bytes as i64),
        Value::Integer(file.mtime_ns),
        Value::Text(file.content_hash.clone().unwrap_or_default()),
        Value::Integer(file.churn_count),
        file.last_modified
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        Value::Integer(file.complexity as i64),
        Value::Real(file.load_bearing_score),
        file.architectural_role
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        Value::Real(file.architectural_role_confidence),
        Value::Integer(bool_to_int(file.is_test_file)),
        Value::Real(file.is_test_probability),
        file.test_category
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        file.framework
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        Value::Real(file.framework_confidence),
        file.architecture_layer
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        file.semantic_risk_score
            .map(Value::Real)
            .unwrap_or(Value::Null),
        file.risk_category
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        Value::Integer(bool_to_int(file.is_dead_code)),
        Value::Real(file.is_dead_code_probability),
        file.dead_code_category
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Null),
        Value::Integer(bool_to_int(file.needs_summary)),
        Value::Real(file.summary_priority),
    ]
}
