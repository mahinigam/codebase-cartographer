use cartographer_desktop_core::ai::config::{AiConfig, DecisionProviderSetting, SecretKeys};
use cartographer_desktop_core::ai::decision::{
    Decision, DecisionProvider, DecisionResult, DecisionService,
};
use cartographer_desktop_core::ai::llm::LlmProvider;
use cartographer_desktop_core::ai::services::AiServices;
use cartographer_desktop_core::error::{CoreError, CoreResult};
use cartographer_desktop_core::scan::scan_repository;
use cartographer_desktop_core::store::Store;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn offline_config() -> AiConfig {
    AiConfig {
        llm_provider: "none".to_string(),
        fallback_llm_provider: "none".to_string(),
        embedding_provider: "none".to_string(),
        fallback_embedding_provider: "none".to_string(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    }
}

fn write_fixture_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("a.py"),
        "from b import helper\n\n\ndef run():\n    return helper()\n",
    )
    .unwrap();
    std::fs::write(root.join("b.py"), "def helper():\n    return 1\n").unwrap();
    (dir, root)
}

type ProgressLog = Arc<Mutex<Vec<(String, usize, usize)>>>;

#[tokio::test]
async fn offline_scan_persists_graph_and_emits_progress() {
    let (dir, root) = write_fixture_repo();
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let services = AiServices::from_config(offline_config(), SecretKeys::default());
    let events: ProgressLog = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let response = scan_repository(
        &store,
        &services,
        &root_str,
        false,
        true,
        move |stage, current, total| {
            sink.lock()
                .unwrap()
                .push((stage.to_string(), current, total));
        },
    )
    .await
    .unwrap();

    assert_eq!(response.repository, "repo");
    assert_eq!(response.root_path, root_str);
    assert_eq!(response.files, 2);
    assert!(response.symbols >= 2);
    assert!(response.imports >= 1);
    assert_eq!(response.overview.files, 2);
    assert_eq!(response.overview.symbols, response.symbols as i64);
    assert!(response.summaries.is_none());

    let events = events.lock().unwrap().clone();
    let stages: Vec<&str> = events.iter().map(|(stage, _, _)| stage.as_str()).collect();
    assert_eq!(stages.first(), Some(&"validating"));
    assert!(stages.contains(&"git_history"));
    assert!(stages.contains(&"discovery"));
    assert!(stages.contains(&"parsing"));
    assert!(stages.contains(&"resolving"));
    assert!(stages.contains(&"ai_enrichment"));
    assert!(stages.contains(&"storing"));
    assert!(!stages.contains(&"summarizing"));
    assert_eq!(stages.last(), Some(&"done"));

    let repos = store.repositories().unwrap();
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].root_path, root_str);
    assert_eq!(repos[0].files, 2);
    let detail = store.file_detail("a.py", Some(&root_str)).unwrap().unwrap();
    assert!(detail.load_bearing_score >= 0.0);
    assert!(store.delete_repository(&root_str).unwrap());
    assert!(store.repositories().unwrap().is_empty());
}

#[tokio::test]
async fn incremental_scan_picks_up_modified_files() {
    let (dir, root) = write_fixture_repo();
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let services = AiServices::from_config(offline_config(), SecretKeys::default());

    let first = scan_repository(&store, &services, &root_str, false, true, |_, _, _| {})
        .await
        .unwrap();
    let second = scan_repository(&store, &services, &root_str, false, true, |_, _, _| {})
        .await
        .unwrap();
    assert_eq!(first.files, second.files);
    assert_eq!(first.symbols, second.symbols);

    std::fs::write(
        root.join("b.py"),
        "def helper():\n    return 1\n\n\ndef extra():\n    return 2\n",
    )
    .unwrap();
    let third = scan_repository(&store, &services, &root_str, false, true, |_, _, _| {})
        .await
        .unwrap();
    assert_eq!(third.files, 2);
    assert!(third.symbols > second.symbols);
    assert_eq!(store.repositories().unwrap().len(), 1);
}

#[tokio::test]
async fn scan_with_summarize_reports_skipped_when_ai_unavailable() {
    let (dir, root) = write_fixture_repo();
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let services = AiServices::from_config(offline_config(), SecretKeys::default());
    let events: ProgressLog = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let response = scan_repository(
        &store,
        &services,
        &root_str,
        true,
        true,
        move |stage, current, total| {
            sink.lock()
                .unwrap()
                .push((stage.to_string(), current, total));
        },
    )
    .await
    .unwrap();
    let summaries = response.summaries.expect("summary status");
    assert_eq!(summaries.requested, 2);
    assert_eq!(summaries.created, 0);
    assert_eq!(summaries.skipped, 2);
    assert_eq!(summaries.triaged_out, 0);
    let stages: Vec<String> = events
        .lock()
        .unwrap()
        .iter()
        .map(|(stage, _, _)| stage.clone())
        .collect();
    assert!(stages.contains(&"summarizing".to_string()));
    assert_eq!(stages.last().map(String::as_str), Some("done"));
}

#[tokio::test]
async fn scan_rejects_missing_repository_path() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let services = AiServices::from_config(offline_config(), SecretKeys::default());
    let missing = dir.path().join("does-not-exist");
    let error = scan_repository(
        &store,
        &services,
        &missing.to_string_lossy(),
        false,
        true,
        |_, _, _| {},
    )
    .await
    .unwrap_err();
    assert!(matches!(error, CoreError::InvalidInput(_)));
    assert!(store.repositories().unwrap().is_empty());
}

struct FakeLlm {
    answer: String,
    embedding: Vec<f32>,
    prompts: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl LlmProvider for FakeLlm {
    async fn complete(&self, prompt: &str) -> CoreResult<String> {
        self.prompts.lock().unwrap().push(prompt.to_string());
        Ok(self.answer.clone())
    }

    async fn embed(&self, _text: &str, _task: &str) -> Vec<f32> {
        self.embedding.clone()
    }

    fn active_model(&self) -> String {
        "fake-model".to_string()
    }

    fn active_provider(&self) -> String {
        "fake".to_string()
    }
}

struct FakeDecisions;

#[async_trait::async_trait]
impl DecisionProvider for FakeDecisions {
    fn enabled(&self) -> bool {
        true
    }

    async fn decide(
        &self,
        state: &Value,
        questions: &Value,
        _timeout: Duration,
    ) -> Option<DecisionResult> {
        let path = state
            .get("file_path")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut answers = HashMap::new();
        for key in questions.as_object()?.keys() {
            let decision = match key.as_str() {
                "architectural_role" => Decision {
                    answer: Some("entrypoint-main".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "semantic_risk" => Decision {
                    value: Some(5.0),
                    confidence: 0.8,
                    ..Decision::default()
                },
                "is_test" => Decision {
                    probability: Some(0.05),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "framework" => Decision {
                    answer: Some("generic-python".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "layer" => Decision {
                    answer: Some("domain-business".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "is_dead_code" => Decision {
                    probability: Some(if path == "a.py" { 0.8 } else { 0.1 }),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "needs_summary" => Decision {
                    probability: Some(0.9),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "summary_priority" => Decision {
                    value: Some(7.0),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "needs_resummarize" => Decision {
                    probability: Some(0.9),
                    confidence: 0.9,
                    ..Decision::default()
                },
                _ => Decision {
                    answer: Some("not-dead-code".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
            };
            answers.insert(key.clone(), decision);
        }
        Some(DecisionResult::new(answers))
    }
}

#[tokio::test]
async fn scan_with_fake_ai_enriches_and_summarizes_end_to_end() {
    let (dir, root) = write_fixture_repo();
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let llm = Arc::new(FakeLlm {
        answer: "  Summary of a.py  ".to_string(),
        embedding: vec![0.5, 0.5],
        prompts: Mutex::new(Vec::new()),
    });
    let services = AiServices::with_fakes(
        offline_config(),
        llm.clone(),
        DecisionService::new(Arc::new(FakeDecisions)),
    );
    let events: ProgressLog = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let response = scan_repository(
        &store,
        &services,
        &root_str,
        true,
        true,
        move |stage, current, total| {
            sink.lock()
                .unwrap()
                .push((stage.to_string(), current, total));
        },
    )
    .await
    .unwrap();
    assert_eq!(response.files, 2);
    let summaries = response.summaries.expect("summary status");
    assert_eq!(summaries.requested, 2);
    assert_eq!(summaries.created, 2);
    assert_eq!(summaries.skipped, 0);
    assert_eq!(summaries.triaged_out, 0);
    assert_eq!(llm.prompts.lock().unwrap().len(), 2);

    let detail_a = store.file_detail("a.py", Some(&root_str)).unwrap().unwrap();
    assert_eq!(
        detail_a.architectural_role.as_deref(),
        Some("entrypoint-main")
    );
    assert_eq!(detail_a.framework.as_deref(), Some("generic-python"));
    assert_eq!(
        detail_a.architecture_layer.as_deref(),
        Some("domain-business")
    );
    assert_eq!(detail_a.summary.as_deref(), Some("Summary of a.py"));
    assert_eq!(detail_a.semantic_risk_score, Some(5.0));
    // a.py has fan-in 0 and the fake dead-code probability is 0.8.
    assert!(detail_a.is_dead_code);
    let matches = store
        .semantic_search(&[0.5, 0.5], 5, Some(&root_str))
        .unwrap();
    assert_eq!(matches.len(), 2);

    let stages: Vec<String> = events
        .lock()
        .unwrap()
        .iter()
        .map(|(stage, _, _)| stage.clone())
        .collect();
    assert!(stages.contains(&"ai_enrichment".to_string()));
    assert!(stages.contains(&"summarizing".to_string()));
    assert_eq!(stages.last().map(String::as_str), Some("done"));
}

#[tokio::test]
async fn scans_this_repository_offline_and_persists_across_reopen() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap()
        .to_path_buf();
    assert!(repo_root.join("backend").is_dir());
    assert!(repo_root.join("frontend").is_dir());
    let root_str = dunce::canonicalize(&repo_root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("real.db");
    let services = AiServices::from_config(offline_config(), SecretKeys::default());

    let first = {
        let store = Store::open(&db_path).unwrap();
        let response = scan_repository(&store, &services, &root_str, false, true, |_, _, _| {})
            .await
            .unwrap();
        assert!(response.files > 20, "files: {}", response.files);
        assert!(response.symbols > 20, "symbols: {}", response.symbols);
        assert!(response.imports > 5, "imports: {}", response.imports);
        let search = store
            .search_files("cartographer", 5, Some(&root_str))
            .unwrap();
        assert!(!search.is_empty());
        response
    };

    // A fresh process/store handle sees the persisted graph.
    let store = Store::open(&db_path).unwrap();
    let repos = store.repositories().unwrap();
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].root_path, root_str);
    assert_eq!(repos[0].files, first.files as i64);
    let overview = store.overview(Some(&root_str)).unwrap();
    assert_eq!(overview.files, first.files as i64);
    // Persisted symbols are keyed by (repo_path, id); minified build artifacts
    // in this workspace can emit colliding ids that the store de-duplicates.
    assert!(overview.symbols > 0);
    assert!(overview.symbols <= first.symbols as i64);
    let graph = store.graph_slice(50, 100, Some(&root_str), None).unwrap();
    assert!(!graph.nodes.is_empty());
    assert!(graph.total_files as usize >= first.files.min(50));

    let second = scan_repository(&store, &services, &root_str, false, true, |_, _, _| {})
        .await
        .unwrap();
    assert_eq!(second.files, first.files);
    assert_eq!(store.repositories().unwrap().len(), 1);

    assert!(store.delete_repository(&root_str).unwrap());
    assert!(store.repositories().unwrap().is_empty());
}
