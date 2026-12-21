use super::{code_file_from_row, file_row_values, utc_now, Store, FILE_COLUMNS};
use crate::error::{CoreError, CoreResult};
use crate::models::{
    CachedFile, CodeSymbol, FileSummaryRow, ImportEdge, LoadBearingFile, OverviewCounts,
    RepositoryGraph, RepositoryInfo,
};
use rusqlite::{params, params_from_iter, OptionalExtension};
use std::collections::{HashMap, HashSet};

const FILE_UPSERT_SQL: &str = "INSERT INTO files (\
repo_path, path, language, loc, size_bytes, mtime_ns, content_hash, churn_count, \
last_modified, complexity, load_bearing_score, architectural_role, \
architectural_role_confidence, is_test_file, is_test_probability, test_category, \
framework, framework_confidence, architecture_layer, semantic_risk_score, \
risk_category, is_dead_code, is_dead_code_probability, dead_code_category, \
needs_summary, summary_priority) \
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26) \
ON CONFLICT(repo_path, path) DO UPDATE SET \
language = excluded.language, \
loc = excluded.loc, \
size_bytes = excluded.size_bytes, \
mtime_ns = excluded.mtime_ns, \
content_hash = excluded.content_hash, \
churn_count = excluded.churn_count, \
last_modified = excluded.last_modified, \
complexity = excluded.complexity, \
load_bearing_score = excluded.load_bearing_score, \
architectural_role = excluded.architectural_role, \
architectural_role_confidence = excluded.architectural_role_confidence, \
is_test_file = excluded.is_test_file, \
is_test_probability = excluded.is_test_probability, \
test_category = excluded.test_category, \
framework = excluded.framework, \
framework_confidence = excluded.framework_confidence, \
architecture_layer = excluded.architecture_layer, \
semantic_risk_score = excluded.semantic_risk_score, \
risk_category = excluded.risk_category, \
is_dead_code = excluded.is_dead_code, \
is_dead_code_probability = excluded.is_dead_code_probability, \
dead_code_category = excluded.dead_code_category, \
needs_summary = excluded.needs_summary, \
summary_priority = excluded.summary_priority";

impl Store {
    /// Replace a repository's graph in a single transaction, preserving AI
    /// summaries and embeddings for files that still exist.
    pub fn replace_repository_graph(&self, graph: &RepositoryGraph) -> CoreResult<()> {
        let mut conn = self.connect()?;
        let tx = conn.transaction()?;
        let now = utc_now();

        tx.execute(
            "INSERT INTO repositories (root_path, name, indexed_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(root_path) DO UPDATE SET name = excluded.name, \
             indexed_at = excluded.indexed_at",
            params![graph.root_path, graph.name, now],
        )?;

        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS seen_paths (path TEXT PRIMARY KEY); \
             DELETE FROM seen_paths;",
        )?;
        {
            let mut stmt = tx.prepare("INSERT OR IGNORE INTO seen_paths (path) VALUES (?1)")?;
            for file in &graph.files {
                stmt.execute(params![file.path])?;
            }
        }

        tx.execute(
            "DELETE FROM files WHERE repo_path = ?1 \
             AND path NOT IN (SELECT path FROM seen_paths)",
            params![graph.root_path],
        )?;
        tx.execute(
            "DELETE FROM symbols WHERE repo_path = ?1",
            params![graph.root_path],
        )?;
        tx.execute(
            "DELETE FROM imports WHERE repo_path = ?1",
            params![graph.root_path],
        )?;
        tx.execute(
            "DELETE FROM external_deps WHERE repo_path = ?1",
            params![graph.root_path],
        )?;

        {
            let mut stmt = tx.prepare(FILE_UPSERT_SQL)?;
            for file in &graph.files {
                let values = file_row_values(&graph.root_path, file);
                stmt.execute(params_from_iter(values))?;
            }
        }

        let seen: HashSet<&str> = graph.files.iter().map(|file| file.path.as_str()).collect();
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO symbols \
                 (repo_path, file_path, id, name, kind, signature, start_line, end_line, complexity) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for symbol in &graph.symbols {
                if !seen.contains(symbol.file_path.as_str()) {
                    continue;
                }
                stmt.execute(params![
                    graph.root_path,
                    symbol.file_path,
                    symbol.id,
                    symbol.name,
                    symbol.kind,
                    symbol.signature,
                    symbol.start_line as i64,
                    symbol.end_line as i64,
                    symbol.complexity as i64,
                ])?;
            }
        }
        {
            let mut import_stmt = tx.prepare(
                "INSERT INTO imports (repo_path, source_path, target_path, target, line_number) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(repo_path, source_path, target_path) DO UPDATE SET \
                 target = excluded.target, line_number = excluded.line_number",
            )?;
            let mut dep_stmt = tx.prepare(
                "INSERT OR IGNORE INTO external_deps (repo_path, file_path, package_name) \
                 VALUES (?1, ?2, ?3)",
            )?;
            for edge in &graph.imports {
                if !seen.contains(edge.source_path.as_str()) {
                    continue;
                }
                match &edge.target_path {
                    Some(target_path) if seen.contains(target_path.as_str()) => {
                        import_stmt.execute(params![
                            graph.root_path,
                            edge.source_path,
                            target_path,
                            edge.target,
                            edge.line_number.map(|value| value as i64),
                        ])?;
                    }
                    Some(_) => {
                        // Resolver pointed at a file that is not part of this scan;
                        // Neo4j's MATCH silently drops this edge too.
                    }
                    None => {
                        dep_stmt.execute(params![
                            graph.root_path,
                            edge.source_path,
                            edge.target
                        ])?;
                    }
                }
            }
        }

        tx.execute_batch("DROP TABLE IF EXISTS temp.seen_paths;")?;
        tx.commit()?;
        Ok(())
    }

    /// Reject indexing a new repository once the store cap is reached.
    /// Re-indexing an existing root is always allowed; `cap <= 0` disables it.
    pub fn check_repository_cap(&self, root_path: &str, cap: i64) -> CoreResult<()> {
        if cap <= 0 {
            return Ok(());
        }
        let conn = self.connect()?;
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM repositories WHERE root_path = ?1",
            params![root_path],
            |row| row.get(0),
        )?;
        if exists > 0 {
            return Ok(());
        }
        let total: i64 =
            conn.query_row("SELECT COUNT(*) FROM repositories", [], |row| row.get(0))?;
        if total >= cap {
            return Err(CoreError::RepositoryTooLarge(format!(
                "Store already holds {total} repositories; scan_max_repositories is {cap}. \
                 Delete one or raise the limit in Settings."
            )));
        }
        Ok(())
    }

    /// Purge a repository and everything that belongs to it.
    pub fn delete_repository(&self, root_path: &str) -> CoreResult<bool> {
        let conn = self.connect()?;
        let changed = conn.execute(
            "DELETE FROM repositories WHERE root_path = ?1",
            params![root_path],
        )?;
        Ok(changed > 0)
    }

    pub fn repositories(&self) -> CoreResult<Vec<RepositoryInfo>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT r.name, r.root_path, COUNT(f.path) AS files, r.indexed_at \
             FROM repositories r LEFT JOIN files f ON f.repo_path = r.root_path \
             GROUP BY r.root_path, r.name, r.indexed_at \
             ORDER BY r.indexed_at DESC, r.root_path ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(RepositoryInfo {
                name: row.get(0)?,
                root_path: row.get(1)?,
                files: row.get(2)?,
                indexed_at: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn overview(&self, repo_path: Option<&str>) -> CoreResult<OverviewCounts> {
        let conn = self.connect()?;
        let repos: i64 = conn.query_row(
            "SELECT COUNT(*) FROM repositories WHERE (?1 IS NULL OR root_path = ?1)",
            params![repo_path],
            |row| row.get(0),
        )?;
        let (files, symbols): (i64, i64) = conn.query_row(
            "SELECT \
             (SELECT COUNT(*) FROM files f WHERE (?1 IS NULL OR f.repo_path = ?1)), \
             (SELECT COUNT(*) FROM symbols s WHERE (?1 IS NULL OR s.repo_path = ?1))",
            params![repo_path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let avg_score: f64 = conn.query_row(
            "SELECT CAST(COALESCE(ROUND(AVG(load_bearing_score), 2), 0) AS REAL) \
             FROM files WHERE (?1 IS NULL OR repo_path = ?1)",
            params![repo_path],
            |row| row.get(0),
        )?;
        Ok(OverviewCounts {
            repos,
            files,
            symbols,
            avg_score,
        })
    }

    pub fn top_load_bearing_files(
        &self,
        limit: usize,
        repo_path: Option<&str>,
    ) -> CoreResult<Vec<LoadBearingFile>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT path, language, loc, complexity, churn_count, load_bearing_score, \
                    architectural_role, semantic_risk_score, is_test_file \
             FROM files WHERE (?1 IS NULL OR repo_path = ?1) \
             ORDER BY load_bearing_score DESC, path ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![repo_path, limit as i64], |row| {
            Ok(LoadBearingFile {
                path: row.get(0)?,
                language: row.get(1)?,
                loc: row.get(2)?,
                complexity: row.get(3)?,
                churn_count: row.get(4)?,
                load_bearing_score: row.get(5)?,
                architectural_role: row.get(6)?,
                semantic_risk_score: row.get(7)?,
                is_test_file: row.get::<_, i64>(8)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn files_list(&self, repo_path: Option<&str>) -> CoreResult<Vec<FileSummaryRow>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT path, language, loc, complexity, churn_count, load_bearing_score, \
                    architectural_role, semantic_risk_score, is_test_file, content_hash \
             FROM files WHERE (?1 IS NULL OR repo_path = ?1) ORDER BY path ASC",
        )?;
        let rows = stmt.query_map(params![repo_path], |row| {
            Ok(FileSummaryRow {
                path: row.get(0)?,
                language: row.get(1)?,
                loc: row.get(2)?,
                complexity: row.get(3)?,
                churn_count: row.get(4)?,
                load_bearing_score: row.get(5)?,
                architectural_role: row.get(6)?,
                semantic_risk_score: row.get(7)?,
                is_test_file: row.get::<_, i64>(8)? != 0,
                content_hash: row.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn file_paths(&self, repo_path: &str) -> CoreResult<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT path FROM files WHERE repo_path = ?1 \
             ORDER BY load_bearing_score DESC, path ASC",
        )?;
        let rows = stmt.query_map(params![repo_path], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Rebuild the incremental-scan cache for a repository.
    pub fn scan_cache(&self, repo_path: &str) -> CoreResult<HashMap<String, CachedFile>> {
        let conn = self.connect()?;
        let mut cache: HashMap<String, CachedFile> = HashMap::new();
        {
            let sql =
                format!("SELECT {FILE_COLUMNS} FROM files WHERE repo_path = ?1 ORDER BY path");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((row.get::<_, String>("path")?, code_file_from_row(row)?))
            })?;
            for row in rows {
                let (path, file) = row?;
                cache.insert(
                    path,
                    CachedFile {
                        file,
                        symbols: Vec::new(),
                        imports: Vec::new(),
                    },
                );
            }
        }
        if cache.is_empty() {
            return Ok(cache);
        }
        {
            let mut stmt = conn.prepare(
                "SELECT file_path, id, name, kind, signature, start_line, end_line, complexity \
                 FROM symbols WHERE repo_path = ?1 ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok(CodeSymbol {
                    file_path: row.get(0)?,
                    id: row.get(1)?,
                    name: row.get(2)?,
                    kind: row.get(3)?,
                    signature: row.get(4)?,
                    start_line: row.get::<_, i64>(5)? as usize,
                    end_line: row.get::<_, i64>(6)? as usize,
                    complexity: row.get::<_, i64>(7)? as usize,
                })
            })?;
            for symbol in rows {
                let symbol = symbol?;
                if let Some(entry) = cache.get_mut(&symbol.file_path) {
                    entry.symbols.push(symbol);
                }
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT source_path, target, target_path, line_number FROM imports \
                 WHERE repo_path = ?1 ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok(ImportEdge {
                    source_path: row.get(0)?,
                    target: row.get(1)?,
                    target_path: row.get(2)?,
                    line_number: row.get::<_, Option<i64>>(3)?.map(|value| value as usize),
                })
            })?;
            for edge in rows {
                let edge = edge?;
                if let Some(entry) = cache.get_mut(&edge.source_path) {
                    entry.imports.push(edge);
                }
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT file_path, package_name FROM external_deps \
                 WHERE repo_path = ?1 ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (file_path, package_name) = row?;
                if let Some(entry) = cache.get_mut(&file_path) {
                    entry.imports.push(ImportEdge {
                        source_path: file_path.clone(),
                        target: package_name,
                        target_path: None,
                        line_number: None,
                    });
                }
            }
        }
        Ok(cache)
    }

    /// Fan-in counts per file, used by summary triage.
    pub fn compute_fan_in(&self, repo_path: &str) -> CoreResult<HashMap<String, i64>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT f.path, COUNT(DISTINCT i.source_path) \
             FROM files f LEFT JOIN imports i \
               ON i.repo_path = f.repo_path AND i.target_path = f.path \
             WHERE f.repo_path = ?1 GROUP BY f.path",
        )?;
        let rows = stmt.query_map(params![repo_path], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
    }

    /// Check whether a repository exists.
    pub fn repository_exists(&self, root_path: &str) -> CoreResult<bool> {
        let conn = self.connect()?;
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM repositories WHERE root_path = ?1",
                params![root_path],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }
}
