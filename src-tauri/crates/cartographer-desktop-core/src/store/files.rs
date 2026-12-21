use super::{
    decode_embedding, encode_embedding, search_words, utc_now, Store, IMPACT_TRANSITIVE_LIMIT,
};
use crate::error::CoreResult;
use crate::models::{
    ExistingSummary, FileDetail, ImpactResult, RiskComponents, SearchResult, SemanticMatch,
    SymbolBrief, TransitiveDependent,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};

fn push_distinct(list: &mut Vec<String>, seen: &mut HashSet<String>, value: String) {
    if seen.insert(value.clone()) {
        list.push(value);
    }
}

fn resolve_repo_for_file(
    conn: &Connection,
    path: &str,
    repo_path: Option<&str>,
) -> CoreResult<Option<String>> {
    if let Some(repo) = repo_path {
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM files WHERE repo_path = ?1 AND path = ?2",
                params![repo, path],
                |row| row.get(0),
            )
            .optional()?;
        return Ok(exists.map(|_| repo.to_string()));
    }
    let found: Option<String> = conn
        .query_row(
            "SELECT f.repo_path FROM files f \
             JOIN repositories r ON r.root_path = f.repo_path \
             WHERE f.path = ?1 ORDER BY r.indexed_at DESC, f.repo_path ASC LIMIT 1",
            params![path],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found)
}

impl Store {
    pub fn file_detail(
        &self,
        path: &str,
        repo_path: Option<&str>,
    ) -> CoreResult<Option<FileDetail>> {
        let conn = self.connect()?;
        let Some(repo) = resolve_repo_for_file(&conn, path, repo_path)? else {
            return Ok(None);
        };

        let row = conn
            .query_row(
                "SELECT path, language, loc, complexity, churn_count, last_modified, \
                        load_bearing_score, architectural_role, is_test_file, test_category, \
                        framework, architecture_layer, semantic_risk_score, risk_category, \
                        is_dead_code, dead_code_category, needs_summary, summary \
                 FROM files WHERE repo_path = ?1 AND path = ?2",
                params![repo, path],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, f64>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, i64>(8)? != 0,
                        row.get::<_, Option<String>>(9)?,
                        row.get::<_, Option<String>>(10)?,
                        row.get::<_, Option<String>>(11)?,
                        row.get::<_, Option<f64>>(12)?,
                        row.get::<_, Option<String>>(13)?,
                        row.get::<_, i64>(14)? != 0,
                        row.get::<_, Option<String>>(15)?,
                        row.get::<_, i64>(16)? != 0,
                        row.get::<_, Option<String>>(17)?,
                    ))
                },
            )
            .optional()?;
        let Some((
            file_path,
            language,
            loc,
            complexity,
            churn_count,
            last_modified,
            load_bearing_score,
            architectural_role,
            is_test_file,
            test_category,
            framework,
            architecture_layer,
            semantic_risk_score,
            risk_category,
            is_dead_code,
            dead_code_category,
            needs_summary,
            summary,
        )) = row
        else {
            return Ok(None);
        };

        let (fan_in, fan_out): (i64, i64) = conn.query_row(
            "SELECT \
             (SELECT COUNT(DISTINCT source_path) FROM imports \
               WHERE repo_path = ?1 AND target_path = ?2), \
             (SELECT COUNT(DISTINCT target_path) FROM imports \
               WHERE repo_path = ?1 AND source_path = ?2)",
            params![repo, path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let (max_c, max_ch): (i64, i64) = conn.query_row(
            "SELECT COALESCE(MAX(complexity), 1), COALESCE(MAX(churn_count), 1) \
             FROM files WHERE repo_path = ?1",
            params![repo],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let max_c = max_c.max(1);
        let max_ch = max_ch.max(1);
        let max_fi: i64 = conn.query_row(
            "SELECT COALESCE(MAX(fan_in), 0) FROM ( \
               SELECT f.path, COUNT(DISTINCT i.source_path) AS fan_in \
               FROM files f LEFT JOIN imports i \
                 ON i.repo_path = f.repo_path AND i.target_path = f.path \
               WHERE f.repo_path = ?1 GROUP BY f.path)",
            params![repo],
            |row| row.get(0),
        )?;
        let max_fi = max_fi.max(1);

        let mut symbols = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT name, kind, signature, start_line, end_line FROM symbols \
                 WHERE repo_path = ?1 AND file_path = ?2 AND name <> '' \
                 ORDER BY start_line ASC, name ASC, id ASC",
            )?;
            let rows = stmt.query_map(params![repo, path], |row| {
                Ok(SymbolBrief {
                    name: row.get(0)?,
                    kind: row.get(1)?,
                    signature: row.get(2)?,
                    start_line: row.get(3)?,
                    end_line: row.get(4)?,
                })
            })?;
            for symbol in rows {
                symbols.push(symbol?);
            }
        }
        let imports = collect_strings(
            &conn,
            "SELECT DISTINCT target_path FROM imports \
             WHERE repo_path = ?1 AND source_path = ?2 ORDER BY target_path ASC",
            &repo,
            path,
        )?;
        let dependents = collect_strings(
            &conn,
            "SELECT DISTINCT source_path FROM imports \
             WHERE repo_path = ?1 AND target_path = ?2 ORDER BY source_path ASC",
            &repo,
            path,
        )?;
        let external_deps = collect_strings(
            &conn,
            "SELECT DISTINCT package_name FROM external_deps \
             WHERE repo_path = ?1 AND file_path = ?2 ORDER BY package_name ASC",
            &repo,
            path,
        )?;

        let raw_fi_norm = fan_in as f64 / max_fi as f64;
        let fan_in_normalized = if loc < 30 && complexity <= 1 {
            raw_fi_norm * 0.3
        } else {
            raw_fi_norm
        };
        let risk_components = RiskComponents {
            fan_in,
            fan_out,
            complexity,
            churn_count,
            fan_in_normalized,
            complexity_normalized: complexity as f64 / max_c as f64,
            churn_normalized: churn_count as f64 / max_ch as f64,
            fan_out_normalized: (fan_out as f64 / 10.0).min(1.0),
        };

        Ok(Some(FileDetail {
            path: file_path,
            language,
            loc,
            complexity,
            churn_count,
            last_modified,
            load_bearing_score,
            architectural_role,
            is_test_file,
            test_category,
            framework,
            architecture_layer,
            semantic_risk_score,
            risk_category,
            is_dead_code,
            dead_code_category,
            needs_summary,
            symbols,
            imports,
            dependents,
            external_deps,
            summary,
            risk_components,
        }))
    }

    pub fn search_files(
        &self,
        query: &str,
        limit: usize,
        repo_path: Option<&str>,
    ) -> CoreResult<Vec<SearchResult>> {
        let words = search_words(query);
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let mut files: Vec<(String, String, String, f64)> = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, path, language, load_bearing_score FROM files \
                 WHERE (?1 IS NULL OR repo_path = ?1)",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            })?;
            for row in rows {
                files.push(row?);
            }
        }

        let mut symbols: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut symbol_seen: HashMap<(String, String), HashSet<String>> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, file_path, name FROM symbols \
                 WHERE (?1 IS NULL OR repo_path = ?1) ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (repo, file_path, name) = row?;
                let key = (repo, file_path);
                let list = symbols.entry(key.clone()).or_default();
                let seen = symbol_seen.entry(key).or_default();
                push_distinct(list, seen, name);
            }
        }

        let mut imports: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut import_seen: HashMap<(String, String), HashSet<String>> = HashMap::new();
        let mut dependents: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut dependent_seen: HashMap<(String, String), HashSet<String>> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, source_path, target_path FROM imports \
                 WHERE (?1 IS NULL OR repo_path = ?1) ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (repo, source, target) = row?;
                let import_key = (repo.clone(), source.clone());
                let import_list = imports.entry(import_key.clone()).or_default();
                let import_set = import_seen.entry(import_key).or_default();
                push_distinct(import_list, import_set, target.clone());
                let dependent_key = (repo, target);
                let dependent_list = dependents.entry(dependent_key.clone()).or_default();
                let dependent_set = dependent_seen.entry(dependent_key).or_default();
                push_distinct(dependent_list, dependent_set, source);
            }
        }

        let mut external_deps: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut external_seen: HashMap<(String, String), HashSet<String>> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT repo_path, file_path, package_name FROM external_deps \
                 WHERE (?1 IS NULL OR repo_path = ?1) ORDER BY rowid ASC",
            )?;
            let rows = stmt.query_map(params![repo_path], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (repo, file_path, package) = row?;
                let key = (repo, file_path);
                let list = external_deps.entry(key.clone()).or_default();
                let seen = external_seen.entry(key).or_default();
                push_distinct(list, seen, package);
            }
        }

        let mut results = Vec::new();
        for (repo, path, language, score) in files {
            let key = (repo, path.clone());
            let file_symbols = symbols.get(&key).cloned().unwrap_or_default();
            let file_imports = imports.get(&key).cloned().unwrap_or_default();
            let file_dependents = dependents.get(&key).cloned().unwrap_or_default();
            let file_external = external_deps.get(&key).cloned().unwrap_or_default();

            let path_lower = path.to_lowercase();
            let symbols_lower: Vec<String> = file_symbols
                .iter()
                .map(|value| value.to_lowercase())
                .collect();
            let imports_lower: Vec<String> = file_imports
                .iter()
                .map(|value| value.to_lowercase())
                .collect();
            let dependents_lower: Vec<String> = file_dependents
                .iter()
                .map(|value| value.to_lowercase())
                .collect();
            let external_lower: Vec<String> = file_external
                .iter()
                .map(|value| value.to_lowercase())
                .collect();

            let matched_words: Vec<String> = words
                .iter()
                .filter(|word| {
                    path_lower.contains(word.as_str())
                        || symbols_lower
                            .iter()
                            .any(|value| value.contains(word.as_str()))
                        || imports_lower
                            .iter()
                            .any(|value| value.contains(word.as_str()))
                        || dependents_lower
                            .iter()
                            .any(|value| value.contains(word.as_str()))
                        || external_lower
                            .iter()
                            .any(|value| value.contains(word.as_str()))
                })
                .cloned()
                .collect();
            if matched_words.is_empty() {
                continue;
            }
            results.push(SearchResult {
                path,
                language,
                symbols: file_symbols.into_iter().take(8).collect(),
                imports: file_imports.into_iter().take(8).collect(),
                dependents: file_dependents.into_iter().take(8).collect(),
                external_deps: file_external.into_iter().take(8).collect(),
                load_bearing_score: score,
                matched_words,
            });
        }

        results.sort_by(|a, b| {
            b.matched_words
                .len()
                .cmp(&a.matched_words.len())
                .then_with(|| b.load_bearing_score.total_cmp(&a.load_bearing_score))
                .then_with(|| a.path.cmp(&b.path))
        });
        results.truncate(limit.max(1));
        Ok(results)
    }

    pub fn impact_for_file(
        &self,
        path: &str,
        depth: i64,
        repo_path: Option<&str>,
    ) -> CoreResult<ImpactResult> {
        let conn = self.connect()?;
        let max_depth = depth.clamp(0, 6);
        let target_repo: Option<String> = match repo_path {
            Some(repo) => Some(repo.to_string()),
            None => resolve_repo_for_file(&conn, path, None)?,
        };

        let mut direct = Vec::new();
        let mut transitive = Vec::new();
        if let Some(repo) = target_repo {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT source_path FROM imports \
                 WHERE repo_path = ?1 AND target_path = ?2 ORDER BY source_path ASC",
            )?;
            let rows = stmt.query_map(params![repo, path], |row| row.get::<_, String>(0))?;
            for row in rows {
                direct.push(row?);
            }

            if max_depth >= 1 {
                let mut stmt = conn.prepare(
                    "WITH RECURSIVE dependents(path, distance) AS ( \
                       SELECT source_path, 1 FROM imports \
                       WHERE repo_path = ?1 AND target_path = ?2 \
                       UNION \
                       SELECT i.source_path, d.distance + 1 FROM imports i \
                       JOIN dependents d ON i.target_path = d.path \
                       WHERE i.repo_path = ?1 AND d.distance < ?3 \
                     ) \
                     SELECT path, MIN(distance) AS distance FROM dependents \
                     GROUP BY path ORDER BY distance ASC, path ASC LIMIT ?4",
                )?;
                let rows = stmt.query_map(
                    params![repo, path, max_depth, IMPACT_TRANSITIVE_LIMIT as i64],
                    |row| {
                        Ok(TransitiveDependent {
                            path: row.get(0)?,
                            distance: row.get(1)?,
                        })
                    },
                )?;
                for row in rows {
                    transitive.push(row?);
                }
            }
        }

        Ok(ImpactResult {
            target: path.to_string(),
            repo_path: repo_path.map(|value| value.to_string()),
            direct_dependents: direct,
            transitive_dependents: transitive,
            refactor_safety: None,
            explanation: None,
        })
    }

    pub fn upsert_file_summary(
        &self,
        repo_path: &str,
        file_path: &str,
        summary_text: &str,
        embedding: Option<&[f32]>,
        model: &str,
        provider: &str,
    ) -> CoreResult<()> {
        let conn = self.connect()?;
        let encoded = embedding.map(encode_embedding);
        let dim = embedding.map(|values| values.len() as i64);
        conn.execute(
            "UPDATE files SET summary = ?1, summary_model = ?2, summary_provider = ?3, \
             summary_updated_at = ?4, embedding = ?5, embedding_dim = ?6 \
             WHERE repo_path = ?7 AND path = ?8",
            params![
                summary_text,
                model,
                provider,
                utc_now(),
                encoded.as_deref(),
                dim,
                repo_path,
                file_path
            ],
        )?;
        Ok(())
    }

    pub fn get_existing_summary(
        &self,
        repo_path: &str,
        file_path: &str,
    ) -> CoreResult<Option<ExistingSummary>> {
        let conn = self.connect()?;
        let found = conn
            .query_row(
                "SELECT summary, path, summary_updated_at FROM files \
                 WHERE repo_path = ?1 AND path = ?2 AND summary IS NOT NULL AND summary <> ''",
                params![repo_path, file_path],
                |row| {
                    Ok(ExistingSummary {
                        text: row.get(0)?,
                        file_path: row.get(1)?,
                        updated_at: row.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(found)
    }

    pub fn semantic_search(
        &self,
        embedding: &[f32],
        limit: usize,
        repo_path: Option<&str>,
    ) -> CoreResult<Vec<SemanticMatch>> {
        if embedding.is_empty() {
            return Ok(Vec::new());
        }
        let query_norm = embedding.iter().map(|v| v * v).sum::<f32>().sqrt();
        if query_norm == 0.0 {
            return Ok(Vec::new());
        }
        let conn = self.connect()?;
        let mut stmt = conn.prepare(
            "SELECT path, summary, embedding, embedding_dim FROM files \
             WHERE summary IS NOT NULL AND embedding IS NOT NULL \
               AND (?1 IS NULL OR repo_path = ?1)",
        )?;
        let rows = stmt.query_map(params![repo_path], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Vec<u8>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })?;
        let mut scored = Vec::new();
        for row in rows {
            let (path, summary, blob, dim) = row?;
            if dim != Some(embedding.len() as i64) {
                continue;
            }
            let values = decode_embedding(&blob);
            if values.len() != embedding.len() {
                continue;
            }
            let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
            if norm == 0.0 {
                continue;
            }
            let dot: f32 = values
                .iter()
                .zip(embedding.iter())
                .map(|(a, b)| a * b)
                .sum();
            let score = (dot / (norm * query_norm)) as f64;
            scored.push(SemanticMatch {
                path,
                summary,
                score,
            });
        }
        scored.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.path.cmp(&b.path))
        });
        scored.truncate(limit.max(1));
        Ok(scored)
    }
}

fn collect_strings(
    conn: &Connection,
    sql: &str,
    repo: &str,
    path: &str,
) -> CoreResult<Vec<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![repo, path], |row| row.get::<_, String>(0))?;
    let mut values = Vec::new();
    for row in rows {
        values.push(row?);
    }
    Ok(values)
}
