use crate::ai::llm::LlmProvider;
use crate::ai::services::AiServices;
use crate::error::{CoreError, CoreResult};
use crate::models::{
    AskResponse, ImpactResult, RefactorSafety, SearchResult, SemanticMatch, SummaryStatus,
    TransitiveDependent,
};
use crate::store::Store;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Semaphore;

fn format_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

fn py_str(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

fn py_opt_str(value: Option<&str>) -> String {
    match value {
        Some(text) => py_str(text),
        None => "None".to_string(),
    }
}

fn py_list(values: &[String]) -> String {
    let items: Vec<String> = values.iter().map(|value| py_str(value)).collect();
    format!("[{}]", items.join(", "))
}

fn py_bool(value: Option<bool>) -> String {
    match value {
        Some(true) => "True".to_string(),
        Some(false) => "False".to_string(),
        None => "None".to_string(),
    }
}

fn py_opt_float(value: Option<f64>) -> String {
    match value {
        Some(number) => format_float(number),
        None => "None".to_string(),
    }
}

fn round_to(value: f64, decimals: i32) -> f64 {
    let factor = 10f64.powi(decimals);
    (value * factor).round() / factor
}

/// Mirrors `backend/app/services/analysis.py::_asks_about_risk`.
pub fn asks_about_risk(question: &str) -> bool {
    let cleaned: String = question
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() {
                ch.to_lowercase().next().unwrap_or(ch)
            } else {
                ' '
            }
        })
        .collect();
    const RISK_WORDS: &[&str] = &[
        "risk",
        "risks",
        "risky",
        "riskiest",
        "load",
        "bearing",
        "loadbearing",
        "critical",
        "fragile",
        "impact",
    ];
    cleaned
        .split_whitespace()
        .any(|word| RISK_WORDS.contains(&word))
}

/// Mirrors `backend/app/services/analysis.py::_evidence_summary`.
pub fn evidence_summary(question: &str, matches: &[SearchResult]) -> String {
    if matches.is_empty() {
        return format!(
            "No graph evidence matched the question: {question}\n\nTry asking about a file name, symbol name, import, dependency, or architectural area."
        );
    }
    let mut lines = vec![
        format!("Graph evidence for: {question}"),
        String::new(),
        "The strongest matches are:".to_string(),
    ];
    for item in matches.iter().take(6) {
        let symbols = if item.symbols.is_empty() {
            "none".to_string()
        } else {
            item.symbols
                .iter()
                .take(6)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let imports = if item.imports.is_empty() {
            "none".to_string()
        } else {
            item.imports
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let dependents = if item.dependents.is_empty() {
            "none".to_string()
        } else {
            item.dependents
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        let external_deps = if item.external_deps.is_empty() {
            "none".to_string()
        } else {
            item.external_deps
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };
        lines.extend([
            format!(
                "- {} ({}, risk {})",
                item.path,
                item.language,
                format_float(item.load_bearing_score)
            ),
            format!("  Symbols: {symbols}"),
            format!("  Imports: {imports}"),
            format!("  Dependents: {dependents}"),
            format!("  External deps: {external_deps}"),
        ]);
    }
    lines.join("\n")
}

/// Mirrors `backend/app/services/analysis.py::_format_impact_as_markdown`.
pub fn format_impact_as_markdown(impact: &ImpactResult) -> String {
    let mut lines = vec![
        format!("### Impact Analysis for `{}`\n", impact.target),
        format!(
            "**{}** direct dependents, **{}** transitive.\n",
            impact.direct_dependents.len(),
            impact.transitive_dependents.len()
        ),
    ];
    if !impact.direct_dependents.is_empty() {
        lines.push("#### Direct Dependents".to_string());
        for dependent in &impact.direct_dependents {
            lines.push(format!("- `{dependent}`"));
        }
    }
    if !impact.transitive_dependents.is_empty() {
        lines.push("\n#### Transitive Dependents".to_string());
        for item in impact.transitive_dependents.iter().take(20) {
            lines.push(format!("- `{}` (depth {})", item.path, item.distance));
        }
    }
    lines.join("\n")
}

/// Mirrors `_load_bearing_matches`: synthetic search rows for the riskiest files.
pub fn load_bearing_matches(
    store: &Store,
    repo_path: Option<&str>,
) -> CoreResult<Vec<SearchResult>> {
    let rows = store.top_load_bearing_files(10, repo_path)?;
    Ok(rows
        .into_iter()
        .map(|item| SearchResult {
            path: item.path,
            language: item.language,
            symbols: Vec::new(),
            imports: Vec::new(),
            dependents: Vec::new(),
            external_deps: Vec::new(),
            load_bearing_score: item.load_bearing_score,
            matched_words: vec!["load-bearing".to_string(), "risk".to_string()],
        })
        .collect())
}

fn format_impact_prompt_data(impact: &ImpactResult) -> String {
    let direct = py_list(&impact.direct_dependents);
    let transitive_items: Vec<String> = impact
        .transitive_dependents
        .iter()
        .map(|item| {
            format!(
                "{{'path': {}, 'distance': {}}}",
                py_str(&item.path),
                item.distance
            )
        })
        .collect();
    let transitive = format!("[{}]", transitive_items.join(", "));
    let mut parts = vec![
        format!("'target': {}", py_str(&impact.target)),
        format!("'repo_path': {}", py_opt_str(impact.repo_path.as_deref())),
        format!("'direct_dependents': {direct}"),
        format!("'transitive_dependents': {transitive}"),
    ];
    if let Some(safety) = &impact.refactor_safety {
        parts.push(format!(
            "'refactor_safety': {{'safe_to_refactor': {}, 'safe_probability': {}, 'recommended_strategy': {}, 'blast_radius': {}}}",
            py_bool(safety.safe_to_refactor),
            py_opt_float(safety.safe_probability),
            py_opt_str(safety.recommended_strategy.as_deref()),
            py_opt_float(safety.blast_radius),
        ));
    }
    format!("{{{}}}", parts.join(", "))
}

fn impact_prompt(path: &str, impact: &ImpactResult) -> String {
    let impact_data = format_impact_prompt_data(impact);
    format!(
        "\nYou are Codebase Cartographer, a structural forensics AI assistant.\n\
Explain the change impact for the file `{path}` based on the dependency results below.\n\
\n\
Please format your response in pristine Markdown:\n\
- Use clear headings (e.g., `### Direct Dependents`, `### Transitive Dependents`,\n  `### Risk Assessment`).\n\
- Use bullet points to list affected files and modules.\n\
- Use inline code formatting (`like this`) for file paths.\n\
- Provide a concise but comprehensive risk assessment for a refactor.\n\
\n\
Impact data:\n\
{impact_data}\n"
    )
}

async fn generate_impact_narrative(
    llm: &dyn LlmProvider,
    impact: &ImpactResult,
    target: &str,
) -> String {
    let prompt = impact_prompt(target, impact);
    match llm.complete(&prompt).await {
        Ok(answer)
            if !answer.trim().is_empty() && !answer.starts_with("AI provider unavailable") =>
        {
            answer
        }
        _ => format_impact_as_markdown(impact),
    }
}

/// Answer a developer architecture question using graph retrieval, optional
/// semantic search, Jev/Gemini-Decision routing, and optional LLM generation.
pub async fn answer_architecture_question(
    store: &Store,
    services: &AiServices,
    question: &str,
    repo_path: Option<&str>,
) -> CoreResult<AskResponse> {
    // Bond 4: Smart query routing.
    if let Some(route_result) = services.decisions.route_query(question, false).await {
        let intent_name = route_result
            .get("intent")
            .and_then(|decision| decision.answer())
            .unwrap_or("general-ai-question")
            .to_string();
        let needs_ai = route_result
            .get("needs_ai_generation")
            .and_then(|decision| decision.probability());
        let skip_gemini = needs_ai
            .map(|probability| probability < 0.4)
            .unwrap_or(false);

        if intent_name == "navigate-to-file" || (intent_name == "symbol-lookup" && skip_gemini) {
            let matches = store.search_files(question, 8, repo_path)?;
            return Ok(AskResponse {
                answer: evidence_summary(question, &matches),
                evidence: matches,
                semantic_matches: Vec::new(),
                routed_intent: Some(intent_name),
            });
        }

        if intent_name == "risk-assessment" && skip_gemini {
            let load_bearing = load_bearing_matches(store, repo_path)?;
            let mut lines = vec!["### Riskiest Files\n".to_string()];
            for item in load_bearing.iter().take(10) {
                lines.push(format!(
                    "- `{}` — risk score **{}**",
                    item.path,
                    format_float(item.load_bearing_score)
                ));
            }
            return Ok(AskResponse {
                answer: lines.join("\n"),
                evidence: load_bearing,
                semantic_matches: Vec::new(),
                routed_intent: Some(intent_name),
            });
        }

        if intent_name == "dependency-trace-forward" || intent_name == "dependency-trace-reverse" {
            let matches = store.search_files(question, 1, repo_path)?;
            if let Some(first) = matches.first() {
                let target = first.path.clone();
                let impact = store.impact_for_file(&target, 3, repo_path)?;
                let explanation = if skip_gemini {
                    format_impact_as_markdown(&impact)
                } else {
                    generate_impact_narrative(services.llm.as_ref(), &impact, &target).await
                };
                return Ok(AskResponse {
                    answer: explanation,
                    evidence: matches,
                    semantic_matches: Vec::new(),
                    routed_intent: Some(intent_name),
                });
            }
        }
    }

    // Full pipeline.
    let mut matches = store.search_files(question, 8, repo_path)?;
    if matches.is_empty() && asks_about_risk(question) {
        matches = load_bearing_matches(store, repo_path)?;
    }
    let embedding = services.llm.embed(question, "RETRIEVAL_QUERY").await;
    let semantic_matches: Vec<SemanticMatch> = if embedding.is_empty() {
        Vec::new()
    } else {
        store.semantic_search(&embedding, 6, repo_path)?
    };

    let context = matches
        .iter()
        .map(|item| {
            format!(
                "- {} ({}), symbols={}, imports={}, dependents={}, external_deps={}, risk={}, matched={}",
                item.path,
                item.language,
                py_list(&item.symbols),
                py_list(&item.imports),
                py_list(&item.dependents),
                py_list(&item.external_deps),
                format_float(item.load_bearing_score),
                py_list(&item.matched_words),
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let semantic_context = semantic_matches
        .iter()
        .map(|item| {
            format!(
                "- {} (score={:.3})\n  {}",
                item.path, item.score, item.summary
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let repo_scope = repo_path.unwrap_or("all indexed repositories");
    let context_or_default = if context.is_empty() {
        "No direct path matches were found."
    } else {
        context.as_str()
    };
    let semantic_or_default = if semantic_context.is_empty() {
        "No semantic summaries were retrieved."
    } else {
        semantic_context.as_str()
    };
    let prompt = format!(
        "\nYou are Codebase Cartographer, a structural forensics AI assistant.\n\
Answer the developer's architecture question using the retrieved graph and summary context.\n\
\n\
Please format your response in pristine Markdown:\n\
- Use clear headings (`###`) to structure your answer.\n\
- Use bullet points for lists of files, symbols, or dependencies.\n\
- Use inline code formatting (`like this`) for file paths, variable names, and code symbols.\n\
- Be precise and insightful. Cite file paths explicitly.\n\
- Clearly state if the provided evidence is incomplete or if you are inferring relationships\n  not present in the context.\n\
\n\
Question:\n\
{question}\n\
\n\
Repository scope:\n\
{repo_scope}\n\
\n\
Retrieved graph context:\n\
{context_or_default}\n\
\n\
Semantic summary context:\n\
{semantic_or_default}\n"
    );
    let answer = match services.llm.complete(&prompt).await {
        Ok(answer) if !answer.starts_with("AI provider unavailable") => answer,
        _ => evidence_summary(question, &matches),
    };
    Ok(AskResponse {
        answer,
        evidence: matches,
        semantic_matches,
        routed_intent: None,
    })
}

/// Explain change impact for a file, optionally adding decision-based refactor
/// safety signals and an LLM narrative (with deterministic Markdown fallback).
pub async fn explain_impact(
    store: &Store,
    services: &AiServices,
    path: &str,
    depth: i64,
    repo_path: Option<&str>,
) -> CoreResult<ImpactResult> {
    let mut impact = store.impact_for_file(path, depth, repo_path)?;
    let file_detail = store.file_detail(path, repo_path)?;
    let risk_score = file_detail
        .as_ref()
        .map(|detail| detail.load_bearing_score)
        .unwrap_or(0.0);
    let complexity = file_detail
        .as_ref()
        .map(|detail| detail.complexity)
        .unwrap_or(0);
    let loc = file_detail.as_ref().map(|detail| detail.loc).unwrap_or(0);

    let transitive_pairs: Vec<(String, i64)> = impact
        .transitive_dependents
        .iter()
        .map(|item| (item.path.clone(), item.distance))
        .collect();
    if let Some(safety_result) = services
        .decisions
        .evaluate_refactor_safety(
            path,
            &impact.direct_dependents,
            &transitive_pairs,
            risk_score,
            complexity,
            loc,
        )
        .await
    {
        let safe_dec = safety_result.get("safe_to_refactor");
        let strat_dec = safety_result.get("recommended_strategy");
        let blast_dec = safety_result.get("estimated_blast_radius");
        let safe_probability = safe_dec.and_then(|decision| decision.probability());
        impact.refactor_safety = Some(RefactorSafety {
            safe_to_refactor: safe_probability.map(|probability| probability > 0.6),
            safe_probability: safe_probability.map(|probability| round_to(probability, 3)),
            recommended_strategy: strat_dec
                .and_then(|decision| decision.answer())
                .map(ToString::to_string),
            blast_radius: blast_dec
                .and_then(|decision| decision.value())
                .map(|value| round_to(value, 1)),
        });
    }

    let prompt = impact_prompt(path, &impact);
    let explanation = match services.llm.complete(&prompt).await {
        Ok(answer)
            if !answer.trim().is_empty() && !answer.starts_with("AI provider unavailable") =>
        {
            answer
        }
        _ => format_impact_as_markdown(&impact),
    };
    impact.explanation = Some(explanation);
    Ok(impact)
}

/// Build the summarization prompt and call the LLM. Returns an empty string if
/// the file is missing, escapes the repository root, or the LLM is unavailable.
pub async fn summarize_file(
    llm: &dyn LlmProvider,
    root: &Path,
    relative_path: &str,
    max_chars: usize,
) -> String {
    let Ok(repo_root) = dunce::canonicalize(root) else {
        return String::new();
    };
    let Ok(path) = dunce::canonicalize(root.join(relative_path)) else {
        return String::new();
    };
    if !path.starts_with(&repo_root) || !path.is_file() {
        return String::new();
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => return String::new(),
    };
    let source = String::from_utf8_lossy(&bytes);
    let snippet: String = source.chars().take(max_chars).collect();
    let prompt = format!(
        "\nYou are Codebase Cartographer. Summarize the file for architectural context.\n\
\n\
Please format your summary as a pristine, concise Markdown paragraph.\n\
Mention primary responsibilities, key symbols, and dependencies.\n\
Use inline code formatting (`like this`) for symbols and file paths.\n\
Use plain language and avoid speculation.\n\
\n\
File: {relative_path}\n\
\n\
Source (truncated):\n\
{snippet}\n"
    );
    match llm.complete(&prompt).await {
        Ok(summary) => summary.trim().to_string(),
        Err(_) => String::new(),
    }
}

enum SummaryOutcome {
    Created,
    Skipped,
}

/// Generate AI summaries for a repository with optional decision-based triage
/// and re-summarization checks. Mirrors
/// `backend/app/services/analysis.py::generate_summaries_for_repo`.
pub async fn generate_summaries_for_repo(
    store: &Store,
    services: &AiServices,
    repo_path: &str,
    max_files: Option<usize>,
) -> CoreResult<SummaryStatus> {
    services.decisions.reset_call_budget();
    let root = PathBuf::from(repo_path);
    let file_paths = store.file_paths(repo_path)?;
    if file_paths.is_empty() {
        return Ok(SummaryStatus::default());
    }

    let limit = match max_files {
        Some(value) if value > 0 => value,
        _ => services.config.summary_max_files,
    };
    let all_files = store.files_list(Some(repo_path))?;
    let file_meta: HashMap<String, crate::models::FileSummaryRow> = all_files
        .into_iter()
        .map(|row| (row.path.clone(), row))
        .collect();
    let file_meta = Arc::new(file_meta);

    let mut triaged_out = 0usize;
    let target_paths: Vec<String> = if services.decisions.enabled() {
        let fan_in_map = Arc::new(store.compute_fan_in(repo_path)?);
        let concurrency = services.config.jev_batch_concurrency.clamp(1, 32);
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let root = Arc::new(root.clone());
        let decisions = services.decisions.clone();
        let futures: Vec<_> = file_paths
            .iter()
            .map(|path| {
                let path = path.clone();
                let root = Arc::clone(&root);
                let file_meta = Arc::clone(&file_meta);
                let fan_in_map = Arc::clone(&fan_in_map);
                let semaphore = Arc::clone(&semaphore);
                let decisions = decisions.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await;
                    let meta = file_meta.get(&path);
                    let language = meta.map(|row| row.language.as_str()).unwrap_or("");
                    let loc = meta.map(|row| row.loc.max(0) as usize).unwrap_or(0);
                    let complexity = meta.map(|row| row.complexity.max(0) as usize).unwrap_or(0);
                    let fan_in = fan_in_map.get(&path).copied().unwrap_or(0).max(0) as usize;
                    let snippet = cartographer_core::discovery::safe_snippet(&root, &path, 1000);
                    let result = decisions
                        .triage_for_summary(
                            &path,
                            language,
                            loc,
                            complexity,
                            fan_in,
                            0,
                            &[],
                            &snippet,
                        )
                        .await;
                    match result {
                        Some(result) => {
                            let should_summarize = result
                                .get("needs_summary")
                                .and_then(|decision| decision.probability())
                                .map(|probability| probability > 0.5)
                                .unwrap_or(true);
                            let priority = result
                                .get("summary_priority")
                                .and_then(|decision| decision.value())
                                .unwrap_or(5.0);
                            (path, priority, should_summarize)
                        }
                        None => (path, 5.0, true),
                    }
                }
            })
            .collect();
        let triage_results = futures::future::join_all(futures).await;
        let mut triaged: Vec<(String, f64)> = Vec::new();
        for (path, priority, should_summarize) in triage_results {
            if should_summarize {
                triaged.push((path, priority));
            } else {
                triaged_out += 1;
            }
        }
        triaged.sort_by(|a, b| b.1.total_cmp(&a.1));
        triaged
            .into_iter()
            .take(limit)
            .map(|(path, _)| path)
            .collect()
    } else {
        file_paths.into_iter().take(limit).collect()
    };

    let requested = target_paths.len();
    let semaphore = Arc::new(Semaphore::new(3));
    let max_chars = services.config.summary_max_chars;
    let decisions_enabled = services.decisions.enabled();
    let futures: Vec<_> = target_paths
        .iter()
        .map(|path| {
            let path = path.clone();
            let root = root.clone();
            let file_meta = Arc::clone(&file_meta);
            let semaphore = Arc::clone(&semaphore);
            let services = services.clone();
            async move {
                let _permit = semaphore.acquire_owned().await;
                if decisions_enabled {
                    if let Some(existing) = store.get_existing_summary(repo_path, &path)? {
                        if !existing.text.is_empty() {
                            let meta = file_meta.get(&path);
                            let language = meta.map(|row| row.language.as_str()).unwrap_or("");
                            let loc = meta.map(|row| row.loc).unwrap_or(0);
                            let complexity = meta.map(|row| row.complexity).unwrap_or(0);
                            let content_hash = meta
                                .and_then(|row| row.content_hash.as_deref())
                                .unwrap_or("");
                            let result = services
                                .decisions
                                .should_resummarize(
                                    &path,
                                    language,
                                    loc,
                                    loc,
                                    complexity,
                                    complexity,
                                    "",
                                    content_hash,
                                    &existing.text,
                                )
                                .await;
                            if let Some(result) = result {
                                let skip = result
                                    .get("needs_resummarize")
                                    .and_then(|decision| decision.probability())
                                    .map(|probability| probability < 0.4)
                                    .unwrap_or(false);
                                if skip {
                                    return Ok::<SummaryOutcome, CoreError>(
                                        SummaryOutcome::Skipped,
                                    );
                                }
                            }
                        }
                    }
                }
                let summary = summarize_file(services.llm.as_ref(), &root, &path, max_chars).await;
                if summary.is_empty() {
                    return Ok::<SummaryOutcome, CoreError>(SummaryOutcome::Skipped);
                }
                let embedding = services.llm.embed(&summary, "RETRIEVAL_DOCUMENT").await;
                let embedding_ref = if embedding.is_empty() {
                    None
                } else {
                    Some(embedding.as_slice())
                };
                store.upsert_file_summary(
                    repo_path,
                    &path,
                    &summary,
                    embedding_ref,
                    &services.llm.active_model(),
                    &services.llm.active_provider(),
                )?;
                Ok::<SummaryOutcome, CoreError>(SummaryOutcome::Created)
            }
        })
        .collect();
    let outcomes = futures::future::join_all(futures).await;
    let mut created = 0usize;
    let mut skipped = 0usize;
    for outcome in outcomes {
        match outcome? {
            SummaryOutcome::Created => created += 1,
            SummaryOutcome::Skipped => skipped += 1,
        }
    }
    Ok(SummaryStatus {
        requested,
        created,
        skipped,
        triaged_out,
    })
}

/// Re-exported for tests that need to inspect transitive rows directly.
pub fn transitive_pairs(items: &[TransitiveDependent]) -> Vec<(String, i64)> {
    items
        .iter()
        .map(|item| (item.path.clone(), item.distance))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_about_risk_matches_python_words() {
        assert!(asks_about_risk("risk"));
        assert!(asks_about_risk(
            "What are the riskiest parts of this codebase?"
        ));
        assert!(asks_about_risk("load bearing files"));
        assert!(!asks_about_risk("hello"));
        assert!(!asks_about_risk("What does scanner do?"));
    }

    #[test]
    fn evidence_summary_empty_and_populated() {
        assert!(evidence_summary("q", &[]).contains("No graph evidence matched"));
        let item = SearchResult {
            path: "a.py".to_string(),
            language: "python".to_string(),
            symbols: vec!["run".to_string()],
            imports: vec![],
            dependents: vec![],
            external_deps: vec!["requests".to_string()],
            load_bearing_score: 50.0,
            matched_words: vec!["run".to_string()],
        };
        let text = evidence_summary("q", &[item]);
        assert!(text.contains("- a.py (python, risk 50.0)"));
        assert!(text.contains("  Symbols: run"));
        assert!(text.contains("  Imports: none"));
        assert!(text.contains("  External deps: requests"));
    }

    #[test]
    fn formats_impact_markdown_like_python() {
        let impact = ImpactResult {
            target: "a.py".to_string(),
            repo_path: Some("/repo".to_string()),
            direct_dependents: vec!["b.py".to_string()],
            transitive_dependents: vec![TransitiveDependent {
                path: "c.py".to_string(),
                distance: 2,
            }],
            refactor_safety: None,
            explanation: None,
        };
        let markdown = format_impact_as_markdown(&impact);
        assert!(markdown.starts_with("### Impact Analysis for `a.py`\n"));
        assert!(markdown.contains("**1** direct dependents, **1** transitive."));
        assert!(markdown.contains("#### Direct Dependents\n- `b.py`"));
        assert!(markdown.contains("\n#### Transitive Dependents\n- `c.py` (depth 2)"));
    }

    #[test]
    fn impact_prompt_data_orders_and_formats_fields() {
        let impact = ImpactResult {
            target: "a.py".to_string(),
            repo_path: Some("/repo".to_string()),
            direct_dependents: vec!["b.py".to_string()],
            transitive_dependents: vec![TransitiveDependent {
                path: "c.py".to_string(),
                distance: 2,
            }],
            refactor_safety: Some(RefactorSafety {
                safe_to_refactor: Some(true),
                safe_probability: Some(0.8),
                recommended_strategy: Some("safe-direct-refactor".to_string()),
                blast_radius: Some(5.0),
            }),
            explanation: None,
        };
        let data = format_impact_prompt_data(&impact);
        assert!(data.starts_with("{'target': 'a.py', 'repo_path': '/repo', 'direct_dependents': ['b.py'], 'transitive_dependents': [{'path': 'c.py', 'distance': 2}], 'refactor_safety': "));
        assert!(data.contains("'safe_to_refactor': True, 'safe_probability': 0.8"));
        assert!(data.contains("'blast_radius': 5.0"));
    }
}
