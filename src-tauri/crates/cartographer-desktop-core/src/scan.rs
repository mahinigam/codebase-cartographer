use crate::ai::services::AiServices;
use crate::analysis::generate_summaries_for_repo;
use crate::enrichment::enrich_graph_with_decisions;
use crate::error::{CoreError, CoreResult};
use crate::models::{CodeFile, CodeSymbol, ImportEdge, RepositoryGraph, ScanResponse};
use crate::paths::canonicalize_repo_path;
use crate::store::Store;
use cartographer_core::models::{CachedFileInput, IndexedFile, IndexedImport, IndexedSymbol};
use cartographer_core::scanner::{scan_repo_with_progress, ScanError};
use rustc_hash::FxHashMap;
use std::sync::Arc;

fn cached_input(entry: &crate::models::CachedFile) -> CachedFileInput {
    let file = &entry.file;
    CachedFileInput {
        path: file.path.clone(),
        file: IndexedFile {
            path: file.path.clone(),
            language: file.language.clone(),
            loc: file.loc,
            size_bytes: file.size_bytes,
            mtime_ns: file.mtime_ns,
            content_hash: file.content_hash.clone().unwrap_or_default(),
            churn_count: file.churn_count,
            last_modified: file.last_modified.clone(),
            complexity: file.complexity,
            load_bearing_score: file.load_bearing_score,
        },
        symbols: entry
            .symbols
            .iter()
            .map(|symbol| IndexedSymbol {
                id: symbol.id.clone(),
                file_path: symbol.file_path.clone(),
                name: symbol.name.clone(),
                kind: symbol.kind.clone(),
                signature: symbol.signature.clone(),
                start_line: symbol.start_line,
                end_line: symbol.end_line,
                complexity: symbol.complexity,
            })
            .collect(),
        imports: entry
            .imports
            .iter()
            .map(|edge| IndexedImport {
                source_path: edge.source_path.clone(),
                target: edge.target.clone(),
                target_path: edge.target_path.clone(),
                line_number: edge.line_number,
            })
            .collect(),
    }
}

/// Scan a repository, enrich it with optional decision bonds, persist the
/// graph, and optionally generate AI summaries.
///
/// Progress events use the desktop stage names: `validating`, `git_history`,
/// `discovery`, `parsing`, `resolving`, `ai_enrichment`, `storing`,
/// `summarizing`, `done`.
pub async fn scan_repository<F>(
    store: &Store,
    services: &AiServices,
    path_text: &str,
    summarize: bool,
    incremental: bool,
    progress: F,
) -> CoreResult<ScanResponse>
where
    F: Fn(&str, usize, usize) + Send + Sync + 'static,
{
    let progress = Arc::new(progress);
    progress("validating", 0, 1);
    let root = canonicalize_repo_path(path_text)?;
    let root_str = root.to_string_lossy().into_owned();
    store.check_repository_cap(&root_str, services.config.scan_max_repositories)?;

    let previous_files: FxHashMap<String, CachedFileInput> = if incremental {
        store
            .scan_cache(&root_str)?
            .iter()
            .map(|(path, entry)| (path.clone(), cached_input(entry)))
            .collect()
    } else {
        FxHashMap::default()
    };

    let max_files = services.config.scan_max_files;
    let max_file_bytes = services.config.scan_max_file_bytes;
    let scan_root = root.clone();
    let scan_progress = Arc::clone(&progress);
    let native_graph = tokio::task::spawn_blocking(move || {
        scan_repo_with_progress(
            &scan_root,
            &previous_files,
            max_files,
            max_file_bytes,
            |event| scan_progress(event.stage, event.current, event.total),
        )
    })
    .await
    .map_err(|exc| CoreError::Scan(format!("scan task failed: {exc}")))?
    .map_err(|error| match error {
        ScanError::RepositoryTooLarge { found, limit } => CoreError::RepositoryTooLarge(format!(
            "Repository has {found} supported source files; limit is {limit}."
        )),
    })?;

    let mut graph = RepositoryGraph {
        root_path: native_graph.root_path,
        name: native_graph.name,
        files: native_graph
            .files
            .into_iter()
            .map(CodeFile::from_indexed)
            .collect(),
        symbols: native_graph
            .symbols
            .into_iter()
            .map(CodeSymbol::from)
            .collect(),
        imports: native_graph
            .imports
            .into_iter()
            .map(ImportEdge::from)
            .collect(),
    };

    services.decisions.reset_call_budget();
    progress("ai_enrichment", 0, 1);
    enrich_graph_with_decisions(&mut graph, &root, &services.decisions, &services.config).await;

    progress("storing", 0, 1);
    store.replace_repository_graph(&graph)?;
    let overview = store.overview(Some(&graph.root_path))?;

    let summaries = if summarize {
        progress("summarizing", 0, 1);
        match generate_summaries_for_repo(store, services, &graph.root_path, None).await {
            Ok(status) => Some(status),
            Err(exc) => {
                log::warn!("Summary generation failed after scan: {exc}");
                None
            }
        }
    } else {
        None
    };

    progress("done", 0, 1);
    Ok(ScanResponse {
        repository: graph.name,
        root_path: graph.root_path,
        files: graph.files.len(),
        symbols: graph.symbols.len(),
        imports: graph.imports.len(),
        overview,
        summaries,
    })
}
