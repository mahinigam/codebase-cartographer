use cartographer_desktop_core::models::{CodeFile, CodeSymbol, ImportEdge, RepositoryGraph};
use cartographer_desktop_core::store::{
    clamp_graph_limits, decode_embedding, encode_embedding, search_words, Store,
    GRAPH_MAX_EDGE_LIMIT, GRAPH_MAX_NODE_LIMIT,
};
use tempfile::TempDir;

fn mk_file(path: &str, loc: usize, complexity: usize, churn: i64, score: f64) -> CodeFile {
    CodeFile {
        path: path.to_string(),
        language: "typescript".to_string(),
        loc,
        size_bytes: 100,
        mtime_ns: 1,
        content_hash: Some(format!("hash-{path}")),
        churn_count: churn,
        last_modified: None,
        complexity,
        load_bearing_score: score,
        architectural_role: None,
        architectural_role_confidence: 0.0,
        is_test_file: false,
        is_test_probability: 0.0,
        test_category: None,
        framework: None,
        framework_confidence: 0.0,
        architecture_layer: None,
        semantic_risk_score: None,
        risk_category: None,
        is_dead_code: false,
        is_dead_code_probability: 0.0,
        dead_code_category: None,
        needs_summary: true,
        summary_priority: 5.0,
    }
}

fn mk_symbol(file: &str, name: &str, line: usize) -> CodeSymbol {
    CodeSymbol {
        id: format!("{file}:{name}:{line}"),
        file_path: file.to_string(),
        name: name.to_string(),
        kind: "function".to_string(),
        signature: Some(format!("function {name}()")),
        start_line: line,
        end_line: line + 3,
        complexity: 1,
    }
}

fn mk_edge(source: &str, target: &str, target_path: Option<&str>) -> ImportEdge {
    ImportEdge {
        source_path: source.to_string(),
        target: target.to_string(),
        target_path: target_path.map(|value| value.to_string()),
        line_number: Some(1),
    }
}

fn sample_graph(root: &str) -> RepositoryGraph {
    RepositoryGraph {
        root_path: root.to_string(),
        name: "demo".to_string(),
        files: vec![
            mk_file("src/a.ts", 40, 5, 3, 80.0),
            mk_file("src/b.ts", 50, 3, 1, 50.0),
            mk_file("src/lib/c.ts", 10, 1, 0, 16.0),
            mk_file("root.ts", 5, 1, 0, 0.0),
        ],
        symbols: vec![
            mk_symbol("src/a.ts", "run", 1),
            mk_symbol("src/a.ts", "helper", 12),
            mk_symbol("src/b.ts", "compute", 4),
            mk_symbol("src/lib/c.ts", "tiny", 1),
            mk_symbol("root.ts", "main", 1),
        ],
        imports: vec![
            mk_edge("src/a.ts", "./b", Some("src/b.ts")),
            mk_edge("src/a.ts", "react", None),
            mk_edge("src/b.ts", "./lib/c", Some("src/lib/c.ts")),
            mk_edge("root.ts", "./src/b", Some("src/b.ts")),
        ],
    }
}

fn store_with_sample() -> (TempDir, Store, RepositoryGraph) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let graph = sample_graph("/repo/demo");
    store.replace_repository_graph(&graph).unwrap();
    (dir, store, graph)
}

#[test]
fn persists_graph_and_returns_repository_overview() {
    let (_dir, store, _graph) = store_with_sample();

    let repos = store.repositories().unwrap();
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].name, "demo");
    assert_eq!(repos[0].root_path, "/repo/demo");
    assert_eq!(repos[0].files, 4);
    assert!(!repos[0].indexed_at.is_empty());

    let overview = store.overview(Some("/repo/demo")).unwrap();
    assert_eq!(overview.repos, 1);
    assert_eq!(overview.files, 4);
    assert_eq!(overview.symbols, 5);
    // (80 + 50 + 16 + 0) / 4 = 36.5
    assert_eq!(overview.avg_score, 36.5);

    let top = store.top_load_bearing_files(2, Some("/repo/demo")).unwrap();
    assert_eq!(top.len(), 2);
    assert_eq!(top[0].path, "src/a.ts");
    assert_eq!(top[1].path, "src/b.ts");

    let files = store.files_list(Some("/repo/demo")).unwrap();
    assert_eq!(files.len(), 4);
    assert_eq!(files[0].path, "root.ts");
    assert_eq!(
        store.file_paths("/repo/demo").unwrap(),
        vec!["src/a.ts", "src/b.ts", "src/lib/c.ts", "root.ts"]
    );
}

#[test]
fn replaces_graph_preserving_summaries_and_dropping_stale_files() {
    let (_dir, store, mut graph) = store_with_sample();

    store
        .upsert_file_summary(
            "/repo/demo",
            "src/a.ts",
            "Runs the core workflow.",
            Some(&[1.0, 0.0, 0.0]),
            "test-model",
            "test-provider",
        )
        .unwrap();

    graph.files.retain(|file| file.path != "root.ts");
    graph.symbols.retain(|symbol| symbol.file_path != "root.ts");
    graph.imports.retain(|edge| edge.source_path != "root.ts");
    graph.files[0].load_bearing_score = 75.0;
    store.replace_repository_graph(&graph).unwrap();

    assert_eq!(store.files_list(Some("/repo/demo")).unwrap().len(), 3);
    let detail = store
        .file_detail("src/a.ts", Some("/repo/demo"))
        .unwrap()
        .unwrap();
    assert_eq!(detail.load_bearing_score, 75.0);
    assert_eq!(detail.summary.as_deref(), Some("Runs the core workflow."));
    assert!(store
        .file_detail("root.ts", Some("/repo/demo"))
        .unwrap()
        .is_none());

    let matches = store
        .semantic_search(&[1.0, 0.0, 0.0], 6, Some("/repo/demo"))
        .unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, "src/a.ts");
    assert!((matches[0].score - 1.0).abs() < 1e-5);
}

#[test]
fn scan_cache_round_trips_files_symbols_and_imports() {
    let (_dir, store, _graph) = store_with_sample();
    let cache = store.scan_cache("/repo/demo").unwrap();
    assert_eq!(cache.len(), 4);

    let a = &cache["src/a.ts"];
    assert_eq!(a.file.language, "typescript");
    assert_eq!(a.file.loc, 40);
    assert_eq!(a.symbols.len(), 2);
    assert_eq!(a.symbols[0].name, "run");
    assert_eq!(a.imports.len(), 2);
    assert!(a
        .imports
        .iter()
        .any(|edge| edge.target == "react" && edge.target_path.is_none()));
    assert!(a
        .imports
        .iter()
        .any(|edge| edge.target == "./b" && edge.target_path.as_deref() == Some("src/b.ts")));

    let root = &cache["root.ts"];
    assert_eq!(root.imports.len(), 1);
}

#[test]
fn deleting_repository_cascades_and_returns_false_when_missing() {
    let (_dir, store, _graph) = store_with_sample();
    assert!(store.delete_repository("/repo/demo").unwrap());
    assert!(!store.delete_repository("/repo/demo").unwrap());
    assert!(store.repositories().unwrap().is_empty());
    assert_eq!(store.overview(None).unwrap().files, 0);
    assert!(store.scan_cache("/repo/demo").unwrap().is_empty());
    assert!(store.search_files("run", 8, None).unwrap().is_empty());
    assert!(store.file_detail("src/a.ts", None).unwrap().is_none());
}

#[test]
fn enforces_repository_cap_but_allows_existing_root() {
    let (_dir, store, _graph) = store_with_sample();
    store.check_repository_cap("/repo/demo", 1).unwrap();
    let err = store.check_repository_cap("/repo/other", 1).unwrap_err();
    assert!(err.to_string().contains("scan_max_repositories"));
    store.check_repository_cap("/repo/other", 0).unwrap();
}

#[test]
fn file_detail_computes_risk_components_with_trivial_damping() {
    let (_dir, store, _graph) = store_with_sample();
    let detail = store
        .file_detail("src/lib/c.ts", Some("/repo/demo"))
        .unwrap()
        .unwrap();
    assert_eq!(detail.path, "src/lib/c.ts");
    assert_eq!(detail.symbols.len(), 1);
    assert_eq!(detail.symbols[0].name, "tiny");
    assert_eq!(detail.dependents, vec!["src/b.ts"]);
    assert!(detail.imports.is_empty());
    assert!(detail.summary.is_none());

    let rc = detail.risk_components;
    assert_eq!(rc.fan_in, 1);
    assert_eq!(rc.fan_out, 0);
    // max fan-in is src/b.ts with 2 dependents; trivial file damping x0.3
    assert!((rc.fan_in_normalized - 0.15).abs() < 1e-9);
    // max complexity 5, max churn 3
    assert!((rc.complexity_normalized - 0.2).abs() < 1e-9);
    assert!((rc.churn_normalized - 0.0).abs() < 1e-9);
    assert!((rc.fan_out_normalized - 0.0).abs() < 1e-9);

    let a = store
        .file_detail("src/a.ts", Some("/repo/demo"))
        .unwrap()
        .unwrap();
    assert_eq!(a.external_deps, vec!["react"]);
    assert_eq!(a.dependents, Vec::<String>::new());
    assert_eq!(a.imports, vec!["src/b.ts"]);
}

#[test]
fn search_matches_path_symbols_imports_dependents_and_external_deps() {
    let (_dir, store, _graph) = store_with_sample();
    assert!(store
        .search_files("the and with", 8, None)
        .unwrap()
        .is_empty());
    assert!(store.search_files("ab", 8, None).unwrap().is_empty());

    let by_symbol = store.search_files("run", 8, None).unwrap();
    assert_eq!(by_symbol[0].path, "src/a.ts");
    assert!(by_symbol[0].matched_words.contains(&"run".to_string()));

    let by_external = store.search_files("react", 8, None).unwrap();
    assert_eq!(by_external.len(), 1);
    assert_eq!(by_external[0].path, "src/a.ts");

    let by_symbol_main = store.search_files("main", 8, None).unwrap();
    assert_eq!(by_symbol_main[0].path, "root.ts");
    let by_path = store.search_files("root", 8, None).unwrap();
    assert!(by_path.iter().any(|item| item.path == "root.ts"));

    // "compute" is a symbol in b.ts; a.ts and root.ts import b.ts so they match via imports.
    let by_import = store.search_files("src/b.ts", 8, None).unwrap();
    let paths: Vec<&str> = by_import.iter().map(|item| item.path.as_str()).collect();
    assert!(paths.contains(&"src/a.ts"));
    assert!(paths.contains(&"root.ts"));
    assert!(paths.contains(&"src/b.ts"));

    let limited = store.search_files("src", 1, None).unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].path, "src/a.ts");

    let scoped = store.search_files("run", 8, Some("/other")).unwrap();
    assert!(scoped.is_empty());
}

#[test]
fn search_ranks_more_matched_words_first() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let mut graph = sample_graph("/repo/rank");
    graph.files.push(mk_file("src/run.ts", 20, 1, 0, 10.0));
    graph.symbols.push(mk_symbol("src/run.ts", "run", 1));
    graph
        .files
        .push(mk_file("src/run_helper.ts", 20, 1, 0, 99.0));
    graph
        .symbols
        .push(mk_symbol("src/run_helper.ts", "helper", 1));
    store.replace_repository_graph(&graph).unwrap();

    let results = store
        .search_files("run helper", 8, Some("/repo/rank"))
        .unwrap();
    // run_helper matches both words (via path and symbol).
    assert_eq!(results[0].path, "src/run_helper.ts");
    assert_eq!(results[0].matched_words.len(), 2);
    // Single-word matches rank by load-bearing score: a.ts (80) before run.ts (10).
    let paths: Vec<&str> = results.iter().map(|item| item.path.as_str()).collect();
    assert!(paths.contains(&"src/a.ts"));
    assert!(paths.contains(&"src/run.ts"));
    assert_eq!(results[1].path, "src/a.ts");
    assert_eq!(results[2].path, "src/run.ts");
}

#[test]
fn impact_traverses_transitive_dependents_with_depth_cap_and_cycles() {
    let (_dir, store, _graph) = store_with_sample();

    let impact = store
        .impact_for_file("src/lib/c.ts", 3, Some("/repo/demo"))
        .unwrap();
    assert_eq!(impact.target, "src/lib/c.ts");
    assert_eq!(impact.repo_path.as_deref(), Some("/repo/demo"));
    assert_eq!(impact.direct_dependents, vec!["src/b.ts"]);

    let inferred = store.impact_for_file("src/lib/c.ts", 3, None).unwrap();
    assert_eq!(inferred.repo_path.as_deref(), Some("/repo/demo"));
    assert_eq!(inferred.direct_dependents, vec!["src/b.ts"]);
    let transitive: Vec<(String, i64)> = impact
        .transitive_dependents
        .iter()
        .map(|item| (item.path.clone(), item.distance))
        .collect();
    assert_eq!(
        transitive,
        vec![
            ("src/b.ts".to_string(), 1),
            ("root.ts".to_string(), 2),
            ("src/a.ts".to_string(), 2),
        ]
    );

    let depth_one = store
        .impact_for_file("src/lib/c.ts", 1, Some("/repo/demo"))
        .unwrap();
    assert_eq!(depth_one.transitive_dependents.len(), 1);
    assert_eq!(depth_one.transitive_dependents[0].path, "src/b.ts");

    let depth_zero = store
        .impact_for_file("src/lib/c.ts", 0, Some("/repo/demo"))
        .unwrap();
    assert_eq!(depth_zero.direct_dependents, vec!["src/b.ts"]);
    assert!(depth_zero.transitive_dependents.is_empty());

    // Cycle a <-> b must terminate and report the minimum distance.
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("cycle.db")).unwrap();
    let graph = RepositoryGraph {
        root_path: "/repo/cycle".to_string(),
        name: "cycle".to_string(),
        files: vec![
            mk_file("a.py", 10, 1, 0, 1.0),
            mk_file("b.py", 10, 1, 0, 1.0),
        ],
        symbols: vec![],
        imports: vec![
            mk_edge("a.py", "b", Some("b.py")),
            mk_edge("b.py", "a", Some("a.py")),
        ],
    };
    store.replace_repository_graph(&graph).unwrap();
    let cycle = store
        .impact_for_file("a.py", 6, Some("/repo/cycle"))
        .unwrap();
    assert_eq!(cycle.direct_dependents, vec!["b.py"]);
    assert_eq!(
        cycle
            .transitive_dependents
            .iter()
            .map(|item| (item.path.as_str(), item.distance))
            .collect::<Vec<_>>(),
        vec![("b.py", 1), ("a.py", 2)]
    );
}

#[test]
fn semantic_search_skips_dim_mismatch_and_zero_vectors() {
    let (_dir, store, _graph) = store_with_sample();
    store
        .upsert_file_summary(
            "/repo/demo",
            "src/a.ts",
            "alpha",
            Some(&[1.0, 0.0, 0.0]),
            "m",
            "p",
        )
        .unwrap();
    store
        .upsert_file_summary(
            "/repo/demo",
            "src/b.ts",
            "beta",
            Some(&[0.0, 1.0, 0.0]),
            "m",
            "p",
        )
        .unwrap();
    store
        .upsert_file_summary(
            "/repo/demo",
            "src/lib/c.ts",
            "zero",
            Some(&[0.0, 0.0, 0.0]),
            "m",
            "p",
        )
        .unwrap();

    let results = store
        .semantic_search(&[0.8, 0.6, 0.0], 6, Some("/repo/demo"))
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].path, "src/a.ts");
    assert!((results[0].score - 0.8).abs() < 1e-5);
    assert_eq!(results[1].path, "src/b.ts");
    assert!((results[1].score - 0.6).abs() < 1e-5);

    // Mismatched dimensions are ignored.
    let wrong_dim = store
        .semantic_search(&[1.0, 0.0], 6, Some("/repo/demo"))
        .unwrap();
    assert!(wrong_dim.is_empty());
    // Empty or zero query vectors return nothing.
    assert!(store
        .semantic_search(&[], 6, Some("/repo/demo"))
        .unwrap()
        .is_empty());
    assert!(store
        .semantic_search(&[0.0, 0.0, 0.0], 6, Some("/repo/demo"))
        .unwrap()
        .is_empty());
}

#[test]
fn graph_slice_respects_limits_prefix_and_reports_selected_edge_count() {
    let (_dir, store, _graph) = store_with_sample();

    let full = store
        .graph_slice(80, 200, Some("/repo/demo"), None)
        .unwrap();
    assert_eq!(full.nodes.len(), 4);
    assert_eq!(full.edges.len(), 3);
    assert_eq!(full.total_files, 4);
    assert_eq!(full.total_edges, 3);
    assert!(!full.truncated);
    assert_eq!(full.node_limit, 80);
    assert_eq!(full.edge_limit, 200);
    assert_eq!(full.nodes[0].id, "/repo/demo:src/a.ts");
    assert_eq!(full.nodes[0].label, "src/a.ts");
    assert_eq!(full.nodes[0].labels, vec!["File".to_string()]);
    assert_eq!(full.nodes[0].fan_in, 0);
    assert_eq!(full.nodes[0].fan_out, 1);
    let b = full
        .nodes
        .iter()
        .find(|node| node.label == "src/b.ts")
        .unwrap();
    assert_eq!(b.fan_in, 2);
    assert_eq!(b.fan_out, 1);
    assert!(full.edges.iter().all(|edge| edge.edge_type == "IMPORTS"));
    assert!(full.edges.iter().any(|edge| {
        edge.source == "/repo/demo:src/a.ts" && edge.target == "/repo/demo:src/b.ts"
    }));

    let truncated = store.graph_slice(2, 200, Some("/repo/demo"), None).unwrap();
    assert_eq!(truncated.nodes.len(), 2);
    assert_eq!(truncated.nodes[0].label, "src/a.ts");
    assert_eq!(truncated.nodes[1].label, "src/b.ts");
    // Only the a -> b edge is among the selected nodes.
    assert_eq!(truncated.total_edges, 1);
    assert_eq!(truncated.edges.len(), 1);
    assert!(truncated.truncated);

    let edge_capped = store.graph_slice(80, 1, Some("/repo/demo"), None).unwrap();
    assert_eq!(edge_capped.edges.len(), 1);
    assert_eq!(edge_capped.total_edges, 3);
    assert!(edge_capped.truncated);

    let prefix = store
        .graph_slice(80, 200, Some("/repo/demo"), Some("src/lib"))
        .unwrap();
    assert_eq!(prefix.total_files, 1);
    assert_eq!(prefix.nodes.len(), 1);
    assert_eq!(prefix.nodes[0].label, "src/lib/c.ts");
    assert_eq!(prefix.total_edges, 0);
    // Clusters always cover the full repo scope.
    assert_eq!(prefix.clusters.len(), 2);

    let other = store.graph_slice(80, 200, Some("/missing"), None).unwrap();
    assert_eq!(other.total_files, 0);
    assert!(other.nodes.is_empty());
    assert!(other.edges.is_empty());
    assert!(other.clusters.is_empty());
}

#[test]
fn graph_slice_builds_clusters_and_cluster_edge_counts() {
    let (_dir, store, _graph) = store_with_sample();
    let slice = store
        .graph_slice(80, 200, Some("/repo/demo"), None)
        .unwrap();
    assert_eq!(slice.clusters.len(), 2);
    assert_eq!(slice.clusters[0].name, "src");
    assert_eq!(slice.clusters[0].files, 3);
    assert!((slice.clusters[0].avg_score - 48.67).abs() < 1e-9);
    assert_eq!(slice.clusters[0].max_score, 80.0);
    assert_eq!(slice.clusters[1].name, "(root)");
    assert_eq!(slice.clusters[1].files, 1);
    assert_eq!(slice.clusters[1].max_score, 0.0);

    let counts = store.cluster_edge_counts(Some("/repo/demo")).unwrap();
    let src = &counts["src"];
    assert_eq!(src.internal_edges, 2);
    assert_eq!(src.external_in, 1);
    assert_eq!(src.external_out, 0);
    let root = &counts["(root)"];
    assert_eq!(root.internal_edges, 0);
    assert_eq!(root.external_in, 0);
    assert_eq!(root.external_out, 1);
}

#[test]
fn helpers_match_python_contracts() {
    assert_eq!(
        clamp_graph_limits(9999, 9999),
        (GRAPH_MAX_NODE_LIMIT, GRAPH_MAX_EDGE_LIMIT)
    );
    assert_eq!(clamp_graph_limits(0, 0), (1, 1));
    assert_eq!(clamp_graph_limits(80, 200), (80, 200));
    assert_eq!(search_words("Test"), vec!["test".to_string()]);
    assert_eq!(search_words("the and with"), Vec::<String>::new());
    assert_eq!(
        search_words("What files mention run_helper?"),
        vec!["helper".to_string(), "run".to_string()]
    );
    let encoded = encode_embedding(&[1.5, -2.25, 0.0]);
    assert_eq!(decode_embedding(&encoded), vec![1.5, -2.25, 0.0]);
}

#[test]
fn existing_summary_round_trips() {
    let (_dir, store, _graph) = store_with_sample();
    assert!(store
        .get_existing_summary("/repo/demo", "src/a.ts")
        .unwrap()
        .is_none());
    store
        .upsert_file_summary("/repo/demo", "src/a.ts", "summary", None, "m", "p")
        .unwrap();
    let existing = store
        .get_existing_summary("/repo/demo", "src/a.ts")
        .unwrap()
        .unwrap();
    assert_eq!(existing.text, "summary");
    assert_eq!(existing.file_path, "src/a.ts");
    assert!(existing.updated_at.is_some());
    // Unknown files are silently ignored.
    store
        .upsert_file_summary("/repo/demo", "missing.ts", "summary", None, "m", "p")
        .unwrap();
}

#[test]
fn fan_in_map_counts_dependents() {
    let (_dir, store, _graph) = store_with_sample();
    let fan_in = store.compute_fan_in("/repo/demo").unwrap();
    assert_eq!(fan_in["src/b.ts"], 2);
    assert_eq!(fan_in["src/lib/c.ts"], 1);
    assert_eq!(fan_in["src/a.ts"], 0);
}

#[test]
fn reopening_preserves_data_and_rejects_newer_schema() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("persist.db");
    {
        let store = Store::open(&db_path).unwrap();
        store
            .replace_repository_graph(&sample_graph("/repo/demo"))
            .unwrap();
    }
    let reopened = Store::open(&db_path).unwrap();
    assert_eq!(reopened.repositories().unwrap().len(), 1);
    assert_eq!(reopened.files_list(None).unwrap().len(), 4);

    // Simulate a database written by a newer app version.
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute_batch("PRAGMA user_version = 999;").unwrap();
    drop(conn);
    let err = Store::open(&db_path).unwrap_err();
    assert!(err.to_string().contains("newer than this app supports"));
}

#[test]
fn repository_exists_checks_roots() {
    let (_dir, store, _graph) = store_with_sample();
    assert!(store.repository_exists("/repo/demo").unwrap());
    assert!(!store.repository_exists("/repo/other").unwrap());
}
