use cartographer_desktop_core::ai::config::AiConfig;
use cartographer_desktop_core::ai::decision::{
    Decision, DecisionProvider, DecisionResult, DecisionService,
};
use cartographer_desktop_core::enrichment::enrich_graph_with_decisions;
use cartographer_desktop_core::models::{CodeFile, CodeSymbol, ImportEdge, RepositoryGraph};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

fn sample_graph() -> RepositoryGraph {
    RepositoryGraph {
        root_path: "/repo".to_string(),
        name: "repo".to_string(),
        files: vec![
            mk_file("a.py", 50, 4, 2, 40.0),
            mk_file("b.py", 10, 1, 0, 10.0),
            mk_file("c.py", 10, 1, 0, 5.0),
        ],
        symbols: vec![CodeSymbol {
            id: "a.py:run:1".to_string(),
            file_path: "a.py".to_string(),
            name: "run".to_string(),
            kind: "function".to_string(),
            signature: Some("def run()".to_string()),
            start_line: 1,
            end_line: 3,
            complexity: 1,
        }],
        imports: vec![
            ImportEdge {
                source_path: "a.py".to_string(),
                target: "./b".to_string(),
                target_path: Some("b.py".to_string()),
                line_number: Some(1),
            },
            ImportEdge {
                source_path: "a.py".to_string(),
                target: "requests".to_string(),
                target_path: None,
                line_number: Some(2),
            },
        ],
    }
}

struct RecordingDecisions {
    calls: Mutex<Vec<(String, String)>>,
}

#[async_trait::async_trait]
impl DecisionProvider for RecordingDecisions {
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
            .unwrap_or_default()
            .to_string();
        let mut answers = HashMap::new();
        for key in questions.as_object()?.keys() {
            self.calls.lock().unwrap().push((key.clone(), path.clone()));
            let decision = match key.as_str() {
                "architectural_role" => Decision {
                    answer: Some("core-business-logic".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "semantic_risk" => Decision {
                    value: Some(9.0),
                    confidence: 0.8,
                    ..Decision::default()
                },
                "risk_category" => Decision {
                    answer: Some("security-critical".to_string()),
                    confidence: 0.8,
                    ..Decision::default()
                },
                "is_test" => {
                    let probability = if path == "a.py" { 0.7 } else { 0.6 };
                    Decision {
                        probability: Some(probability),
                        confidence: 0.8,
                        ..Decision::default()
                    }
                }
                "test_category" => Decision {
                    answer: Some("unit-test".to_string()),
                    confidence: 0.8,
                    ..Decision::default()
                },
                "framework" => Decision {
                    answer: Some("fastapi".to_string()),
                    confidence: 0.85,
                    ..Decision::default()
                },
                "layer" => Decision {
                    answer: Some("application-service".to_string()),
                    confidence: 0.85,
                    ..Decision::default()
                },
                "is_dead_code" => {
                    let probability = if path == "c.py" { 0.7 } else { 0.65 };
                    Decision {
                        probability: Some(probability),
                        confidence: 0.8,
                        ..Decision::default()
                    }
                }
                "dead_code_category" => Decision {
                    answer: Some("unused-utility".to_string()),
                    confidence: 0.8,
                    ..Decision::default()
                },
                _ => continue,
            };
            answers.insert(key.clone(), decision);
        }
        Some(DecisionResult::new(answers))
    }
}

#[tokio::test]
async fn enrichment_applies_all_bonds_with_thresholds_and_risk_blend() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["a.py", "b.py", "c.py"] {
        std::fs::write(
            dir.path().join(path),
            format!("def {0}(): pass\n", &path[0..1]),
        )
        .unwrap();
    }
    let provider = Arc::new(RecordingDecisions {
        calls: Mutex::new(Vec::new()),
    });
    let decisions = DecisionService::new(provider.clone());
    let config = AiConfig::default();
    let mut graph = sample_graph();
    enrich_graph_with_decisions(&mut graph, dir.path(), &decisions, &config).await;

    let a = graph.files.iter().find(|f| f.path == "a.py").unwrap();
    assert_eq!(a.architectural_role.as_deref(), Some("core-business-logic"));
    assert_eq!(a.architectural_role_confidence, 0.9);
    assert!(a.is_test_file);
    assert_eq!(a.is_test_probability, 0.7);
    assert_eq!(a.test_category.as_deref(), Some("unit-test"));
    assert_eq!(a.framework.as_deref(), Some("fastapi"));
    assert_eq!(a.framework_confidence, 0.85);
    assert_eq!(a.architecture_layer.as_deref(), Some("application-service"));
    // 0.7 * 40 + 0.3 * ((9 - 1) / 9 * 100) = 54.666... => 54.67
    assert!((a.load_bearing_score - 54.67).abs() < 1e-9);
    assert_eq!(a.semantic_risk_score, Some(9.0));
    assert_eq!(a.risk_category.as_deref(), Some("security-critical"));
    assert!(!a.is_dead_code);

    let b = graph.files.iter().find(|f| f.path == "b.py").unwrap();
    // Boundary: probability exactly 0.6 is not a test file.
    assert!(!b.is_test_file);
    assert_eq!(b.is_test_probability, 0.6);
    assert_eq!(b.load_bearing_score, 10.0);
    assert!(b.semantic_risk_score.is_none());
    assert!(!b.is_dead_code);
    assert!(b.dead_code_category.is_none());

    let c = graph.files.iter().find(|f| f.path == "c.py").unwrap();
    assert!(!c.is_test_file);
    // Boundary: probability 0.7 > 0.65 is dead code.
    assert!(c.is_dead_code);
    assert_eq!(c.is_dead_code_probability, 0.7);
    assert_eq!(c.dead_code_category.as_deref(), Some("unused-utility"));
    assert_eq!(c.load_bearing_score, 5.0);

    let calls = provider.calls.lock().unwrap();
    let paths_for = |bond: &str| -> Vec<String> {
        let mut paths: Vec<String> = calls
            .iter()
            .filter(|(key, _)| key == bond)
            .map(|(_, path)| path.clone())
            .collect();
        paths.sort();
        paths
    };
    assert_eq!(
        paths_for("architectural_role"),
        vec!["a.py", "b.py", "c.py"]
    );
    assert_eq!(paths_for("is_test"), vec!["a.py", "b.py", "c.py"]);
    assert_eq!(paths_for("framework"), vec!["a.py", "b.py", "c.py"]);
    // Bond 2 only for deterministic score > 20.
    assert_eq!(paths_for("semantic_risk"), vec!["a.py"]);
    // Bond 10 only for zero fan-in candidates (b.py is imported by a.py).
    assert_eq!(paths_for("is_dead_code"), vec!["a.py", "c.py"]);
}

#[tokio::test]
async fn enrichment_is_a_noop_without_decision_provider() {
    let dir = tempfile::tempdir().unwrap();
    let decisions = DecisionService::disabled();
    let mut graph = sample_graph();
    let before = serde_json::to_value(&graph).unwrap();
    enrich_graph_with_decisions(&mut graph, dir.path(), &decisions, &AiConfig::default()).await;
    let after = serde_json::to_value(&graph).unwrap();
    assert_eq!(before, after);
    assert_eq!(graph.files[0].load_bearing_score, 40.0);
}

#[tokio::test]
async fn enrichment_handles_empty_graph() {
    let dir = tempfile::tempdir().unwrap();
    let provider = Arc::new(RecordingDecisions {
        calls: Mutex::new(Vec::new()),
    });
    let decisions = DecisionService::new(provider.clone());
    let mut graph = RepositoryGraph {
        root_path: "/repo".to_string(),
        name: "repo".to_string(),
        files: vec![],
        symbols: vec![],
        imports: vec![],
    };
    enrich_graph_with_decisions(&mut graph, dir.path(), &decisions, &AiConfig::default()).await;
    assert!(provider.calls.lock().unwrap().is_empty());
    assert!(graph.files.is_empty());
    let _ = json!({});
}
