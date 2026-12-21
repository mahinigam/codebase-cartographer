use crate::ai::config::AiConfig;
use crate::ai::decision::DecisionService;
use crate::models::{CodeFile, RepositoryGraph};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Default)]
struct GraphMaps {
    fan_in: HashMap<String, usize>,
    fan_out: HashMap<String, usize>,
    symbols: HashMap<String, Vec<String>>,
    imports: HashMap<String, Vec<String>>,
    dependents: HashMap<String, Vec<String>>,
    external_deps: HashMap<String, Vec<String>>,
}

fn build_maps(graph: &RepositoryGraph) -> GraphMaps {
    let mut maps = GraphMaps::default();
    for file in &graph.files {
        maps.fan_in.entry(file.path.clone()).or_insert(0);
        maps.fan_out.entry(file.path.clone()).or_insert(0);
    }
    for symbol in &graph.symbols {
        maps.symbols
            .entry(symbol.file_path.clone())
            .or_default()
            .push(symbol.name.clone());
    }
    for edge in &graph.imports {
        *maps.fan_out.entry(edge.source_path.clone()).or_insert(0) += 1;
        match &edge.target_path {
            Some(target_path) => {
                *maps.fan_in.entry(target_path.clone()).or_insert(0) += 1;
                maps.imports
                    .entry(edge.source_path.clone())
                    .or_default()
                    .push(target_path.clone());
                maps.dependents
                    .entry(target_path.clone())
                    .or_default()
                    .push(edge.source_path.clone());
            }
            None => {
                maps.external_deps
                    .entry(edge.source_path.clone())
                    .or_default()
                    .push(edge.target.clone());
            }
        }
    }
    maps
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn strings_for<'a>(map: &'a HashMap<String, Vec<String>>, key: &str) -> &'a [String] {
    map.get(key).map(Vec::as_slice).unwrap_or(&[])
}

/// Apply all scan-time decision bonds (1, 2, 3, 8, 10) to a freshly scanned
/// graph, mirroring `backend/app/indexing/scanner.py`.
///
/// The order matches the Python backend: classify roles, detect tests, detect
/// frameworks, detect dead code, then blend semantic risk.
pub async fn enrich_graph_with_decisions(
    graph: &mut RepositoryGraph,
    root: &Path,
    decisions: &DecisionService,
    config: &AiConfig,
) {
    if !decisions.enabled() {
        return;
    }
    let concurrency = config.jev_batch_concurrency.clamp(1, 32);
    let maps = Arc::new(build_maps(graph));

    // Bond 1: architectural role.
    {
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let futures: Vec<_> = graph
            .files
            .iter()
            .map(|file| {
                let semaphore = Arc::clone(&semaphore);
                let maps = Arc::clone(&maps);
                let decisions = decisions.clone();
                let file = file.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await;
                    let snippet =
                        cartographer_core::discovery::safe_snippet(root, &file.path, 2000);
                    let symbols = strings_for(&maps.symbols, &file.path);
                    let imports = strings_for(&maps.imports, &file.path);
                    let external = strings_for(&maps.external_deps, &file.path);
                    let result = decisions
                        .classify_file(
                            &file.path,
                            &file.language,
                            file.loc,
                            file.complexity,
                            maps.fan_in.get(&file.path).copied().unwrap_or(0),
                            maps.fan_out.get(&file.path).copied().unwrap_or(0),
                            symbols,
                            imports,
                            external,
                            &snippet,
                        )
                        .await;
                    result.map(|result| {
                        let role = result.get("architectural_role").cloned();
                        (file.path, role)
                    })
                }
            })
            .collect();
        let updates = futures::future::join_all(futures).await;
        let by_path: HashMap<String, _> = updates.into_iter().flatten().collect();
        for file in &mut graph.files {
            if let Some(role) = by_path.get(&file.path).and_then(|value| value.as_ref()) {
                file.architectural_role = role.answer.clone();
                file.architectural_role_confidence = role.confidence;
            }
        }
    }

    // Bond 3: test file detection.
    {
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let futures: Vec<_> = graph
            .files
            .iter()
            .map(|file| {
                let semaphore = Arc::clone(&semaphore);
                let maps = Arc::clone(&maps);
                let decisions = decisions.clone();
                let file = file.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await;
                    let snippet =
                        cartographer_core::discovery::safe_snippet(root, &file.path, 1500);
                    let symbols = strings_for(&maps.symbols, &file.path);
                    let imports = strings_for(&maps.imports, &file.path);
                    let external = strings_for(&maps.external_deps, &file.path);
                    let result = decisions
                        .detect_test_file(
                            &file.path,
                            &file.language,
                            symbols,
                            imports,
                            external,
                            &snippet,
                        )
                        .await;
                    result.map(|result| {
                        (
                            file.path,
                            result.get("is_test").cloned(),
                            result.get("test_category").cloned(),
                        )
                    })
                }
            })
            .collect();
        let updates = futures::future::join_all(futures).await;
        let by_path: HashMap<String, _> = updates
            .into_iter()
            .flatten()
            .map(|(path, test, category)| (path, (test, category)))
            .collect();
        for file in &mut graph.files {
            if let Some((test_dec, cat_dec)) = by_path.get(&file.path) {
                if let Some(test_dec) = test_dec {
                    let probability = test_dec.probability.unwrap_or(0.0);
                    file.is_test_probability = probability;
                    file.is_test_file = probability > 0.6;
                }
                if let Some(cat_dec) = cat_dec {
                    file.test_category = cat_dec.answer.clone();
                }
            }
        }
    }

    // Bond 8: framework and architecture layer.
    {
        let semaphore = Arc::new(Semaphore::new(concurrency));
        let futures: Vec<_> = graph
            .files
            .iter()
            .map(|file| {
                let semaphore = Arc::clone(&semaphore);
                let maps = Arc::clone(&maps);
                let decisions = decisions.clone();
                let file = file.clone();
                async move {
                    let _permit = semaphore.acquire_owned().await;
                    let snippet =
                        cartographer_core::discovery::safe_snippet(root, &file.path, 1500);
                    let symbols = strings_for(&maps.symbols, &file.path);
                    let imports = strings_for(&maps.imports, &file.path);
                    let external = strings_for(&maps.external_deps, &file.path);
                    let result = decisions
                        .detect_framework(
                            &file.path,
                            &file.language,
                            imports,
                            external,
                            symbols,
                            &snippet,
                        )
                        .await;
                    result.map(|result| {
                        (
                            file.path,
                            result.get("framework").cloned(),
                            result.get("layer").cloned(),
                        )
                    })
                }
            })
            .collect();
        let updates = futures::future::join_all(futures).await;
        let by_path: HashMap<String, _> = updates
            .into_iter()
            .flatten()
            .map(|(path, framework, layer)| (path, (framework, layer)))
            .collect();
        for file in &mut graph.files {
            if let Some((framework, layer)) = by_path.get(&file.path) {
                if let Some(framework) = framework {
                    file.framework = framework.answer.clone();
                    file.framework_confidence = framework.confidence;
                }
                if let Some(layer) = layer {
                    file.architecture_layer = layer.answer.clone();
                }
            }
        }
    }

    // Bond 10: dead code detection (zero fan-in candidates only).
    {
        let candidates: Vec<CodeFile> = graph
            .files
            .iter()
            .filter(|file| maps.fan_in.get(&file.path).copied().unwrap_or(0) == 0)
            .cloned()
            .collect();
        if !candidates.is_empty() {
            let semaphore = Arc::new(Semaphore::new(concurrency));
            let futures: Vec<_> = candidates
                .iter()
                .map(|file| {
                    let semaphore = Arc::clone(&semaphore);
                    let maps = Arc::clone(&maps);
                    let decisions = decisions.clone();
                    let file = file.clone();
                    async move {
                        let _permit = semaphore.acquire_owned().await;
                        let snippet =
                            cartographer_core::discovery::safe_snippet(root, &file.path, 1000);
                        let symbols = strings_for(&maps.symbols, &file.path);
                        let external = strings_for(&maps.external_deps, &file.path);
                        let result = decisions
                            .detect_dead_code(
                                &file.path,
                                &file.language,
                                file.loc,
                                0,
                                maps.fan_out.get(&file.path).copied().unwrap_or(0),
                                file.churn_count,
                                file.last_modified.as_deref(),
                                symbols,
                                external,
                                &snippet,
                            )
                            .await;
                        result.map(|result| {
                            (
                                file.path,
                                result.get("is_dead_code").cloned(),
                                result.get("dead_code_category").cloned(),
                            )
                        })
                    }
                })
                .collect();
            let updates = futures::future::join_all(futures).await;
            let by_path: HashMap<String, _> = updates
                .into_iter()
                .flatten()
                .map(|(path, dead, category)| (path, (dead, category)))
                .collect();
            for file in &mut graph.files {
                if let Some((dead_dec, cat_dec)) = by_path.get(&file.path) {
                    if let Some(dead_dec) = dead_dec {
                        let probability = dead_dec.probability.unwrap_or(0.0);
                        file.is_dead_code_probability = probability;
                        file.is_dead_code = probability > 0.65;
                    }
                    if let Some(cat_dec) = cat_dec {
                        file.dead_code_category = cat_dec.answer.clone();
                    }
                }
            }
        }
    }

    // Bond 2: semantic risk blending (deterministic score > 20 only).
    {
        let candidates: Vec<CodeFile> = graph
            .files
            .iter()
            .filter(|file| file.load_bearing_score > 20.0)
            .cloned()
            .collect();
        if !candidates.is_empty() {
            let semaphore = Arc::new(Semaphore::new(concurrency));
            let futures: Vec<_> = candidates
                .iter()
                .map(|file| {
                    let semaphore = Arc::clone(&semaphore);
                    let maps = Arc::clone(&maps);
                    let decisions = decisions.clone();
                    let file = file.clone();
                    async move {
                        let _permit = semaphore.acquire_owned().await;
                        let symbols = strings_for(&maps.symbols, &file.path);
                        let imports = strings_for(&maps.imports, &file.path);
                        let dependents = strings_for(&maps.dependents, &file.path);
                        let external = strings_for(&maps.external_deps, &file.path);
                        let result = decisions
                            .score_semantic_risk(
                                &file.path,
                                &file.language,
                                file.loc,
                                file.complexity,
                                maps.fan_in.get(&file.path).copied().unwrap_or(0),
                                maps.fan_out.get(&file.path).copied().unwrap_or(0),
                                file.churn_count,
                                symbols,
                                imports,
                                dependents,
                                external,
                                "",
                                file.load_bearing_score,
                            )
                            .await;
                        result.map(|result| {
                            (
                                file.path,
                                result.get("semantic_risk").cloned(),
                                result.get("risk_category").cloned(),
                            )
                        })
                    }
                })
                .collect();
            let updates = futures::future::join_all(futures).await;
            let by_path: HashMap<String, _> = updates
                .into_iter()
                .flatten()
                .map(|(path, risk, category)| (path, (risk, category)))
                .collect();
            for file in &mut graph.files {
                if let Some((risk_dec, cat_dec)) = by_path.get(&file.path) {
                    if let Some(risk_dec) = risk_dec {
                        if let Some(value) = risk_dec.value {
                            let jev_normalized = (value - 1.0) / 9.0 * 100.0;
                            file.load_bearing_score =
                                round2(0.7 * file.load_bearing_score + 0.3 * jev_normalized);
                            file.semantic_risk_score = Some(round2(value));
                        }
                    }
                    if let Some(cat_dec) = cat_dec {
                        file.risk_category = cat_dec.answer.clone();
                    }
                }
            }
        }
    }
}
