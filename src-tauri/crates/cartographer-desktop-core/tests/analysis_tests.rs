use cartographer_desktop_core::ai::config::AiConfig;
use cartographer_desktop_core::ai::decision::{
    Decision, DecisionProvider, DecisionResult, DecisionService,
};
use cartographer_desktop_core::ai::llm::LlmProvider;
use cartographer_desktop_core::ai::services::AiServices;
use cartographer_desktop_core::analysis::{
    answer_architecture_question, explain_impact, generate_summaries_for_repo, summarize_file,
};
use cartographer_desktop_core::error::{CoreError, CoreResult};
use cartographer_desktop_core::models::{CodeFile, CodeSymbol, ImportEdge, RepositoryGraph};
use cartographer_desktop_core::store::Store;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type DecisionFn = Box<dyn Fn(&Value, &Value) -> Option<DecisionResult> + Send + Sync>;

struct FnProvider {
    f: DecisionFn,
    calls: Mutex<Vec<(Value, Value)>>,
}

#[async_trait::async_trait]
impl DecisionProvider for FnProvider {
    fn enabled(&self) -> bool {
        true
    }

    async fn decide(
        &self,
        state: &Value,
        questions: &Value,
        _timeout: Duration,
    ) -> Option<DecisionResult> {
        self.calls
            .lock()
            .unwrap()
            .push((state.clone(), questions.clone()));
        (self.f)(state, questions)
    }
}

fn make_decisions(
    f: impl Fn(&Value, &Value) -> Option<DecisionResult> + Send + Sync + 'static,
) -> (DecisionService, Arc<FnProvider>) {
    let provider = Arc::new(FnProvider {
        f: Box::new(f),
        calls: Mutex::new(Vec::new()),
    });
    let service = DecisionService::new(provider.clone());
    (service, provider)
}

fn result_from(decisions: HashMap<String, Decision>) -> DecisionResult {
    DecisionResult::new(decisions)
}

fn answers_for(questions: &Value, answers: &[(&str, Decision)]) -> Option<DecisionResult> {
    let keys: Vec<&str> = questions.as_object()?.keys().map(String::as_str).collect();
    let mut out = HashMap::new();
    for (name, decision) in answers {
        if keys.contains(name) {
            out.insert((*name).to_string(), decision.clone());
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(result_from(out))
    }
}

fn choice_decision(answer: &str, confidence: f64) -> Decision {
    Decision {
        answer: Some(answer.to_string()),
        confidence,
        ..Decision::default()
    }
}

fn noul_decision(probability: f64, confidence: f64) -> Decision {
    Decision {
        probability: Some(probability),
        confidence,
        ..Decision::default()
    }
}

fn score_decision(value: f64, confidence: f64) -> Decision {
    Decision {
        value: Some(value),
        confidence,
        ..Decision::default()
    }
}

struct FakeLlm {
    completion: Mutex<Result<String, String>>,
    embedding: Vec<f32>,
    prompts: Mutex<Vec<String>>,
    embed_inputs: Mutex<Vec<(String, String)>>,
}

impl FakeLlm {
    fn ok(answer: &str) -> Self {
        Self {
            completion: Mutex::new(Ok(answer.to_string())),
            embedding: Vec::new(),
            prompts: Mutex::new(Vec::new()),
            embed_inputs: Mutex::new(Vec::new()),
        }
    }

    fn err(message: &str) -> Self {
        Self {
            completion: Mutex::new(Err(message.to_string())),
            embedding: Vec::new(),
            prompts: Mutex::new(Vec::new()),
            embed_inputs: Mutex::new(Vec::new()),
        }
    }

    fn with_embedding(mut self, embedding: Vec<f32>) -> Self {
        self.embedding = embedding;
        self
    }

    fn prompts(&self) -> Vec<String> {
        self.prompts.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl LlmProvider for FakeLlm {
    async fn complete(&self, prompt: &str) -> CoreResult<String> {
        self.prompts.lock().unwrap().push(prompt.to_string());
        match self.completion.lock().unwrap().clone() {
            Ok(text) => Ok(text),
            Err(message) => Err(CoreError::Http(message)),
        }
    }

    async fn embed(&self, text: &str, task: &str) -> Vec<f32> {
        self.embed_inputs
            .lock()
            .unwrap()
            .push((text.to_string(), task.to_string()));
        self.embedding.clone()
    }

    fn active_model(&self) -> String {
        "fake-model".to_string()
    }

    fn active_provider(&self) -> String {
        "fake".to_string()
    }
}

fn services_with(llm: Arc<FakeLlm>, decisions: DecisionService, config: AiConfig) -> AiServices {
    AiServices::with_fakes(config, llm, decisions)
}

fn mk_file(path: &str, loc: usize, complexity: usize, churn: i64, score: f64) -> CodeFile {
    CodeFile {
        path: path.to_string(),
        language: "python".to_string(),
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
        signature: Some(format!("def {name}()")),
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
            mk_file("src/a.py", 40, 5, 3, 80.0),
            mk_file("src/b.py", 50, 3, 1, 50.0),
            mk_file("src/lib/c.py", 10, 1, 0, 16.0),
            mk_file("root.py", 5, 1, 0, 0.0),
        ],
        symbols: vec![
            mk_symbol("src/a.py", "run", 1),
            mk_symbol("src/a.py", "helper", 12),
            mk_symbol("src/b.py", "compute", 4),
            mk_symbol("src/lib/c.py", "tiny", 1),
            mk_symbol("root.py", "main", 1),
        ],
        imports: vec![
            mk_edge("src/a.py", "./b", Some("src/b.py")),
            mk_edge("src/a.py", "requests", None),
            mk_edge("src/b.py", "./lib/c", Some("src/lib/c.py")),
            mk_edge("root.py", "./src/b", Some("src/b.py")),
        ],
    }
}

fn store_with_sample() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    store
        .replace_repository_graph(&sample_graph("/repo/demo"))
        .unwrap();
    (dir, store)
}

fn offline_config() -> AiConfig {
    AiConfig {
        llm_provider: "none".to_string(),
        fallback_llm_provider: "none".to_string(),
        embedding_provider: "none".to_string(),
        fallback_embedding_provider: "none".to_string(),
        decision_provider: cartographer_desktop_core::ai::config::DecisionProviderSetting::None,
        ..AiConfig::default()
    }
}

#[tokio::test]
async fn offline_ask_falls_back_to_evidence_summary() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let services = services_with(llm.clone(), DecisionService::disabled(), offline_config());
    let response = answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
        .await
        .unwrap();
    assert!(response.answer.starts_with("Graph evidence for: compute"));
    assert_eq!(response.evidence[0].path, "src/b.py");
    assert!(response.semantic_matches.is_empty());
    assert!(response.routed_intent.is_none());
    assert_eq!(llm.prompts().len(), 1);
}

#[tokio::test]
async fn risk_question_without_matches_uses_load_bearing_files() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let services = services_with(llm, DecisionService::disabled(), offline_config());
    let response = answer_architecture_question(&store, &services, "what is risky?", None)
        .await
        .unwrap();
    assert!(response.answer.starts_with("Graph evidence for:"));
    assert_eq!(response.evidence[0].path, "src/a.py");
    assert!(response.evidence[0]
        .matched_words
        .contains(&"load-bearing".to_string()));
}

#[tokio::test]
async fn routed_navigate_intent_skips_llm() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::ok("should not be used"));
    let (decisions, provider) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("intent", choice_decision("navigate-to-file", 0.9)),
                ("needs_ai_generation", noul_decision(0.1, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let response = answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
        .await
        .unwrap();
    assert_eq!(response.routed_intent.as_deref(), Some("navigate-to-file"));
    assert!(response.answer.starts_with("Graph evidence for: compute"));
    assert!(llm.prompts().is_empty());
    assert_eq!(provider.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn routed_symbol_lookup_skips_llm_only_when_low_ai_probability() {
    let (_dir, store) = store_with_sample();
    for (probability, expect_skip) in [(0.2, true), (0.8, false)] {
        let llm = Arc::new(FakeLlm::ok("### AI answer"));
        let (decisions, _) = make_decisions(move |_state, questions| {
            answers_for(
                questions,
                &[
                    ("intent", choice_decision("symbol-lookup", 0.9)),
                    ("needs_ai_generation", noul_decision(probability, 0.9)),
                ],
            )
        });
        let services = services_with(llm.clone(), decisions, offline_config());
        let response =
            answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
                .await
                .unwrap();
        if expect_skip {
            assert!(response.answer.starts_with("Graph evidence for:"));
            assert!(llm.prompts().is_empty());
        } else {
            assert_eq!(response.answer, "### AI answer");
            assert_eq!(llm.prompts().len(), 1);
        }
    }
}

#[tokio::test]
async fn routed_risk_assessment_returns_ranked_files_without_llm() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::ok("unused"));
    let (decisions, _) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("intent", choice_decision("risk-assessment", 0.9)),
                ("needs_ai_generation", noul_decision(0.1, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let response = answer_architecture_question(&store, &services, "risk", Some("/repo/demo"))
        .await
        .unwrap();
    assert_eq!(response.routed_intent.as_deref(), Some("risk-assessment"));
    assert!(response.answer.contains("### Riskiest Files"));
    assert!(response
        .answer
        .contains("- `src/a.py` — risk score **80.0**"));
    assert_eq!(response.evidence.len(), 4);
    assert!(llm.prompts().is_empty());
}

#[tokio::test]
async fn routed_dependency_trace_uses_impact_and_llm() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::ok("### Narrative"));
    let (decisions, _) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("intent", choice_decision("dependency-trace-reverse", 0.9)),
                ("needs_ai_generation", noul_decision(0.9, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let response = answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
        .await
        .unwrap();
    assert_eq!(
        response.routed_intent.as_deref(),
        Some("dependency-trace-reverse")
    );
    assert_eq!(response.answer, "### Narrative");
    let prompts = llm.prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("src/b.py"));
    assert!(prompts[0].contains("direct_dependents"));

    // Low AI probability takes the deterministic Markdown path.
    let offline_llm = Arc::new(FakeLlm::ok("unused"));
    let (decisions, _) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("intent", choice_decision("dependency-trace-forward", 0.9)),
                ("needs_ai_generation", noul_decision(0.1, 0.9)),
            ],
        )
    });
    let services = services_with(offline_llm.clone(), decisions, offline_config());
    let response = answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
        .await
        .unwrap();
    assert!(response
        .answer
        .starts_with("### Impact Analysis for `src/b.py`"));
    assert!(offline_llm.prompts().is_empty());
}

#[tokio::test]
async fn full_ask_pipeline_includes_graph_context_and_semantic_matches() {
    let (_dir, store) = store_with_sample();
    store
        .upsert_file_summary(
            "/repo/demo",
            "src/b.py",
            "Computes values.",
            Some(&[0.6, 0.8]),
            "fake-model",
            "fake",
        )
        .unwrap();
    let llm = Arc::new(FakeLlm::ok("### Answer").with_embedding(vec![0.6, 0.8]));
    let services = services_with(llm.clone(), DecisionService::disabled(), offline_config());
    let response = answer_architecture_question(&store, &services, "compute", Some("/repo/demo"))
        .await
        .unwrap();
    assert_eq!(response.answer, "### Answer");
    assert_eq!(response.evidence[0].path, "src/b.py");
    assert_eq!(response.semantic_matches.len(), 1);
    assert_eq!(response.semantic_matches[0].path, "src/b.py");
    assert!(response.semantic_matches[0].score > 0.99);
    let prompts = llm.prompts();
    assert!(prompts[0].contains("Question:\ncompute"));
    assert!(prompts[0].contains("src/b.py"));
    assert!(prompts[0].contains("Computes values."));
    let embed_inputs = llm.embed_inputs.lock().unwrap().clone();
    assert_eq!(
        embed_inputs,
        vec![("compute".to_string(), "RETRIEVAL_QUERY".to_string())]
    );
}

#[tokio::test]
async fn full_ask_pipeline_handles_empty_evidence_with_offline_fallback() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let services = services_with(llm.clone(), DecisionService::disabled(), offline_config());
    let response = answer_architecture_question(&store, &services, "zzz", None)
        .await
        .unwrap();
    assert!(response
        .answer
        .starts_with("No graph evidence matched the question: zzz"));
    assert!(response.evidence.is_empty());
    let prompts = llm.prompts();
    assert!(prompts[0].contains("No direct path matches were found."));
    assert!(prompts[0].contains("No semantic summaries were retrieved."));
}

#[tokio::test]
async fn explain_impact_offline_produces_markdown_fallback() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let services = services_with(llm, DecisionService::disabled(), offline_config());
    let impact = explain_impact(&store, &services, "src/b.py", 3, Some("/repo/demo"))
        .await
        .unwrap();
    assert_eq!(impact.target, "src/b.py");
    assert!(impact.refactor_safety.is_none());
    let explanation = impact.explanation.unwrap();
    assert!(explanation.starts_with("### Impact Analysis for `src/b.py`"));
    assert!(explanation.contains("`src/a.py`"));
}

#[tokio::test]
async fn explain_impact_uses_decision_safety_and_llm_narrative() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::ok("### Narrative"));
    let (decisions, provider) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("safe_to_refactor", noul_decision(0.8, 0.9)),
                (
                    "recommended_strategy",
                    choice_decision("safe-direct-refactor", 0.8),
                ),
                ("estimated_blast_radius", score_decision(4.2, 0.7)),
            ],
        )
    });
    let services = services_with(llm, decisions, offline_config());
    let impact = explain_impact(&store, &services, "src/b.py", 3, Some("/repo/demo"))
        .await
        .unwrap();
    let safety = impact.refactor_safety.unwrap();
    assert_eq!(safety.safe_to_refactor, Some(true));
    assert_eq!(safety.safe_probability, Some(0.8));
    assert_eq!(
        safety.recommended_strategy.as_deref(),
        Some("safe-direct-refactor")
    );
    assert_eq!(safety.blast_radius, Some(4.2));
    assert_eq!(impact.explanation.as_deref(), Some("### Narrative"));
    let calls = provider.calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    let state = &calls[0].0;
    assert_eq!(state["target_file"], "src/b.py");
    assert_eq!(state["target_risk_score"], 50.0);
    assert_eq!(state["direct_dependent_count"], 2);
    assert_eq!(state["transitive_dependent_count"], 2);
}

#[tokio::test]
async fn explain_impact_falls_back_to_markdown_when_llm_fails_with_safety() {
    let (_dir, store) = store_with_sample();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let (decisions, _) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("safe_to_refactor", noul_decision(0.3, 0.9)),
                (
                    "recommended_strategy",
                    choice_decision("do-not-refactor-too-risky", 0.9),
                ),
                ("estimated_blast_radius", score_decision(8.0, 0.9)),
            ],
        )
    });
    let services = services_with(llm, decisions, offline_config());
    let impact = explain_impact(&store, &services, "src/b.py", 3, Some("/repo/demo"))
        .await
        .unwrap();
    let safety = impact.refactor_safety.unwrap();
    assert_eq!(safety.safe_to_refactor, Some(false));
    assert!(impact
        .explanation
        .unwrap()
        .starts_with("### Impact Analysis for `src/b.py`"));
}

#[tokio::test]
async fn summarize_file_reads_within_root_and_truncates_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.py"), "0123456789abcdef").unwrap();
    std::fs::write(dir.path().join("secret.py"), "top secret").unwrap();
    let llm = FakeLlm::ok("  A concise summary.  ");
    let summary = summarize_file(&llm, &root, "a.py", 4).await;
    assert_eq!(summary, "A concise summary.");
    let prompts = llm.prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("File: a.py"));
    assert!(prompts[0].contains("Source (truncated):\n0123\n"));
    assert!(!prompts[0].contains("456789"));

    assert_eq!(summarize_file(&llm, &root, "../secret.py", 100).await, "");
    assert_eq!(summarize_file(&llm, &root, "missing.py", 100).await, "");
    assert_eq!(llm.prompts().len(), 1);
}

#[tokio::test]
async fn summarize_file_returns_empty_when_llm_fails() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.py"), "print('hi')").unwrap();
    let llm = FakeLlm::err("AI provider unavailable");
    assert_eq!(summarize_file(&llm, dir.path(), "a.py", 100).await, "");
}

fn write_repo_files(root: &std::path::Path, paths: &[&str]) {
    for path in paths {
        let full = root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, format!("# content for {path}\n")).unwrap();
    }
}

#[tokio::test]
async fn summaries_offline_are_created_with_embeddings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    write_repo_files(&root, &["a.py", "b.py"]);
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let graph = RepositoryGraph {
        root_path: root_str.clone(),
        name: "repo".to_string(),
        files: vec![
            mk_file("a.py", 20, 2, 0, 60.0),
            mk_file("b.py", 20, 2, 0, 40.0),
        ],
        symbols: vec![mk_symbol("a.py", "run", 1)],
        imports: vec![],
    };
    store.replace_repository_graph(&graph).unwrap();
    let llm = Arc::new(FakeLlm::ok("  Summary text  ").with_embedding(vec![0.6, 0.8]));
    let services = services_with(llm.clone(), DecisionService::disabled(), offline_config());
    let status = generate_summaries_for_repo(&store, &services, &root_str, Some(1))
        .await
        .unwrap();
    assert_eq!(status.requested, 1);
    assert_eq!(status.created, 1);
    assert_eq!(status.skipped, 0);
    assert_eq!(status.triaged_out, 0);
    let prompts = llm.prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("File: a.py"));
    let embed_inputs = llm.embed_inputs.lock().unwrap().clone();
    assert_eq!(
        embed_inputs,
        vec![("Summary text".to_string(), "RETRIEVAL_DOCUMENT".to_string())]
    );
    let matches = store
        .semantic_search(&[0.6, 0.8], 5, Some(&root_str))
        .unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, "a.py");
    assert_eq!(matches[0].summary, "Summary text");
    let detail = store.file_detail("a.py", Some(&root_str)).unwrap().unwrap();
    assert_eq!(detail.summary.as_deref(), Some("Summary text"));
}

#[tokio::test]
async fn summaries_triage_filters_and_orders_by_priority() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    write_repo_files(&root, &["a.py", "b.py", "c.py"]);
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let graph = RepositoryGraph {
        root_path: root_str.clone(),
        name: "repo".to_string(),
        files: vec![
            mk_file("a.py", 20, 2, 0, 80.0),
            mk_file("b.py", 20, 2, 0, 50.0),
            mk_file("c.py", 20, 2, 0, 20.0),
        ],
        symbols: vec![mk_symbol("a.py", "run", 1)],
        imports: vec![],
    };
    store.replace_repository_graph(&graph).unwrap();
    let llm = Arc::new(FakeLlm::ok("Summary text"));
    let (decisions, provider) = make_decisions(|state, questions| {
        let path = state["file_path"].as_str().unwrap_or_default().to_string();
        let priority = match path.as_str() {
            "a.py" => 9.0,
            "c.py" => 3.0,
            _ => 5.0,
        };
        let needs = if path == "b.py" { 0.2 } else { 0.9 };
        answers_for(
            questions,
            &[
                ("needs_summary", noul_decision(needs, 0.9)),
                ("summary_priority", score_decision(priority, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let status = generate_summaries_for_repo(&store, &services, &root_str, Some(1))
        .await
        .unwrap();
    assert_eq!(status.requested, 1);
    assert_eq!(status.created, 1);
    assert_eq!(status.skipped, 0);
    assert_eq!(status.triaged_out, 1);
    let prompts = llm.prompts();
    assert_eq!(prompts.len(), 1);
    assert!(prompts[0].contains("File: a.py"));
    assert_eq!(provider.calls.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn summaries_resummarize_skips_when_change_is_minor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    write_repo_files(&root, &["a.py"]);
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let graph = RepositoryGraph {
        root_path: root_str.clone(),
        name: "repo".to_string(),
        files: vec![mk_file("a.py", 20, 2, 0, 80.0)],
        symbols: vec![mk_symbol("a.py", "run", 1)],
        imports: vec![],
    };
    store.replace_repository_graph(&graph).unwrap();
    store
        .upsert_file_summary(&root_str, "a.py", "Existing summary", None, "m", "p")
        .unwrap();

    let llm = Arc::new(FakeLlm::ok("New summary"));
    let (decisions, provider) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("needs_summary", noul_decision(0.9, 0.9)),
                ("summary_priority", score_decision(8.0, 0.9)),
                ("needs_resummarize", noul_decision(0.2, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let status = generate_summaries_for_repo(&store, &services, &root_str, Some(1))
        .await
        .unwrap();
    assert_eq!(status.requested, 1);
    assert_eq!(status.created, 0);
    assert_eq!(status.skipped, 1);
    assert!(llm.prompts().is_empty());
    {
        let calls = provider.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let resummarize_state = &calls[1].0;
        assert_eq!(resummarize_state["content_hash_changed"], true);
        assert_eq!(
            resummarize_state["existing_summary_preview"],
            "Existing summary"
        );
    }
    let detail = store.file_detail("a.py", Some(&root_str)).unwrap().unwrap();
    assert_eq!(detail.summary.as_deref(), Some("Existing summary"));

    // High re-summarize probability refreshes the summary.
    let (decisions, _) = make_decisions(|_state, questions| {
        answers_for(
            questions,
            &[
                ("needs_summary", noul_decision(0.9, 0.9)),
                ("summary_priority", score_decision(8.0, 0.9)),
                ("needs_resummarize", noul_decision(0.9, 0.9)),
            ],
        )
    });
    let services = services_with(llm.clone(), decisions, offline_config());
    let status = generate_summaries_for_repo(&store, &services, &root_str, Some(1))
        .await
        .unwrap();
    assert_eq!(status.created, 1);
    assert_eq!(llm.prompts().len(), 1);
    let detail = store.file_detail("a.py", Some(&root_str)).unwrap().unwrap();
    assert_eq!(detail.summary.as_deref(), Some("New summary"));
}

#[tokio::test]
async fn summaries_skip_when_llm_returns_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    write_repo_files(&root, &["a.py"]);
    let root_str = dunce::canonicalize(&root)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let graph = RepositoryGraph {
        root_path: root_str.clone(),
        name: "repo".to_string(),
        files: vec![mk_file("a.py", 20, 2, 0, 80.0)],
        symbols: vec![],
        imports: vec![],
    };
    store.replace_repository_graph(&graph).unwrap();
    let llm = Arc::new(FakeLlm::err("AI provider unavailable"));
    let services = services_with(llm, DecisionService::disabled(), offline_config());
    let status = generate_summaries_for_repo(&store, &services, &root_str, Some(1))
        .await
        .unwrap();
    assert_eq!(status.requested, 1);
    assert_eq!(status.created, 0);
    assert_eq!(status.skipped, 1);
    assert!(store
        .file_detail("a.py", Some(&root_str))
        .unwrap()
        .unwrap()
        .summary
        .is_none());
}

#[tokio::test]
async fn summaries_for_empty_repository_return_zeroes() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().join("test.db")).unwrap();
    let llm = Arc::new(FakeLlm::ok("unused"));
    let services = services_with(llm, DecisionService::disabled(), offline_config());
    let status = generate_summaries_for_repo(&store, &services, "/missing", Some(5))
        .await
        .unwrap();
    assert_eq!(
        status,
        cartographer_desktop_core::models::SummaryStatus::default()
    );
}
