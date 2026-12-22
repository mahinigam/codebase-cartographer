use cartographer_desktop_core::ai::config::{AiConfig, DecisionProviderSetting, SecretKeys};
use cartographer_desktop_core::ai::decision::{
    parse_answers_response, parse_decision, Decision, DecisionProvider, DecisionResult,
    DecisionService, NoopDecisionProvider,
};
use cartographer_desktop_core::ai::gemini::GeminiClient;
use cartographer_desktop_core::ai::gemini_decision::{
    normalize_decision_questions, GeminiDecisionClient,
};
use cartographer_desktop_core::ai::jev::JevClient;
use cartographer_desktop_core::ai::llm::{LlmChain, LlmProvider};
use cartographer_desktop_core::ai::ollama::OllamaClient;
use cartographer_desktop_core::ai::services::AiServices;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use wiremock::matchers::{body_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn jev_config(base_url: &str) -> AiConfig {
    AiConfig {
        jev_base_url: base_url.to_string(),
        ..AiConfig::default()
    }
}

fn gemini_config(base_url: &str) -> AiConfig {
    AiConfig {
        gemini_base_url: base_url.to_string(),
        ..AiConfig::default()
    }
}

#[tokio::test]
async fn jev_client_posts_expected_request_and_parses_decisions() {
    let server = MockServer::start().await;
    let response = json!({
        "answers": {
            "is_test": {"type": "noul", "noul": 0.85},
            "risk": {"type": "score", "score": 7.5, "confidence": 0.9},
            "role": {
                "type": "choice",
                "choice": "service-layer",
                "confidence": 0.8,
                "probabilities": {"service-layer": 0.8, "utility-helper": 0.2}
            }
        }
    });
    Mock::given(method("POST"))
        .and(path("/v1/systemone"))
        .and(header("authorization", "Bearer ts-key"))
        .and(body_json(json!({
            "state": {"file_path": "a.py"},
            "model": "jev-latest",
            "questions": {"is_test": {"type": "noul", "instructions": "?"}}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(response))
        .expect(1)
        .mount(&server)
        .await;

    let client = JevClient::new(&jev_config(&server.uri()), Some("ts-key"));
    assert!(client.enabled());
    let result = client
        .decide(
            &json!({"file_path": "a.py"}),
            &json!({"is_test": {"type": "noul", "instructions": "?"}}),
            Duration::from_secs(5),
        )
        .await
        .expect("decision result");

    let is_test = result.get("is_test").unwrap();
    assert_eq!(is_test.probability(), Some(0.85));
    // Jev NoulAnswer has no confidence field, so it defaults to 0.0.
    assert_eq!(is_test.confidence, 0.0);
    let risk = result.get("risk").unwrap();
    assert_eq!(risk.value(), Some(7.5));
    assert_eq!(risk.confidence, 0.9);
    let role = result.get("role").unwrap();
    assert_eq!(role.answer(), Some("service-layer"));
    assert_eq!(role.distribution.get("utility-helper"), Some(&0.2));
    assert_eq!(client.calls_made(), 1);
}

#[tokio::test]
async fn jev_client_respects_call_budget() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/systemone"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"answers": {}})))
        .mount(&server)
        .await;
    let mut config = jev_config(&server.uri());
    config.jev_max_calls_per_scan = 2;
    let client = JevClient::new(&config, Some("ts-key"));
    for _ in 0..4 {
        let _ = client
            .decide(&json!({}), &json!({}), Duration::from_secs(5))
            .await;
    }
    assert_eq!(client.calls_made(), 2);
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
    client.reset_call_budget();
    assert_eq!(client.calls_made(), 0);
}

#[tokio::test]
async fn jev_client_is_disabled_without_key_or_when_disabled() {
    let config = jev_config("http://127.0.0.1:1");
    let no_key = JevClient::new(&config, None);
    assert!(!no_key.enabled());
    assert!(no_key
        .decide(&json!({}), &json!({}), Duration::from_secs(1))
        .await
        .is_none());
    let blank_key = JevClient::new(&config, Some("   "));
    assert!(!blank_key.enabled());
    let mut disabled_config = config.clone();
    disabled_config.jev_enabled = false;
    let disabled = JevClient::new(&disabled_config, Some("ts-key"));
    assert!(!disabled.enabled());
}

#[tokio::test]
async fn gemini_decision_sends_header_and_normalized_questions() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/decisions"))
        .and(header("x-goog-api-key", "gem-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "answers": {
                "is_test": {"type": "noul", "noul": 0.91, "confidence": 0.7},
                "risk": {"type": "score", "score": 4.5, "confidence": 0.8},
                "role": {"type": "choice", "choice": "service-layer", "confidence": 0.6}
            },
            "usage": {
                "total_input_tokens": 10,
                "input_tokens_by_modality": {"text": 10},
                "total_output_tokens": 0,
                "total_tokens": 10
            }
        })))
        .mount(&server)
        .await;

    let client = GeminiDecisionClient::new(&gemini_config(&server.uri()), Some("gem-key"));
    let questions = json!({
        "is_test": {"type": "noul", "instructions": "Is test?"},
        "risk": {"type": "score", "instructions": "Risk?", "criteria": ["1", "2", "3", "4", "5"]},
        "role": {
            "type": "choice",
            "instructions": "Role?",
            "criteria": {"z-role": "Z", "a-role": "A"}
        }
    });
    let result = client
        .decide(
            &json!({"file_path": "a.py"}),
            &questions,
            Duration::from_secs(5),
        )
        .await
        .expect("decision result");

    // Gemini Decision score is zero-based; the client shifts it to Jev's 1..N scale.
    assert_eq!(result.get("risk").unwrap().value(), Some(5.5));
    assert_eq!(result.get("is_test").unwrap().probability(), Some(0.91));
    assert_eq!(result.get("role").unwrap().answer(), Some("service-layer"));
    assert_eq!(client.calls_made(), 1);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert!(request.url.query().is_none());
    let body = request.body_json::<Value>().unwrap();
    assert_eq!(body["model"], "gemini-decision-2");
    assert_eq!(body["input"], "{\"file_path\":\"a.py\"}");
    let sent_questions = body["questions"].as_object().unwrap();
    assert_eq!(
        sent_questions["is_test"]["criteria"]["true_description"],
        Value::Null
    );
    let role_keys: Vec<&String> = sent_questions["role"]["criteria"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(role_keys, vec!["a-role", "z-role"]);
    assert_eq!(
        sent_questions["risk"]["criteria"],
        json!(["1", "2", "3", "4", "5"])
    );
}

#[tokio::test]
async fn gemini_decision_handles_safety_error_and_budget() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/decisions"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {"code": "safety", "message": "blocked"}
        })))
        .mount(&server)
        .await;
    let mut config = gemini_config(&server.uri());
    config.jev_max_calls_per_scan = 1;
    let client = GeminiDecisionClient::new(&config, Some("gem-key"));
    let questions = json!({"is_test": {"type": "noul", "instructions": "?"}});
    let first = client
        .decide(&json!({"x": 1}), &questions, Duration::from_secs(5))
        .await;
    assert!(first.is_none());
    let second = client
        .decide(&json!({"x": 1}), &questions, Duration::from_secs(5))
        .await;
    assert!(second.is_none());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn gemini_decision_rejects_invalid_question_specs_without_calling_api() {
    let server = MockServer::start().await;
    let client = GeminiDecisionClient::new(&gemini_config(&server.uri()), Some("gem-key"));
    let bad = json!({"bad key": {"type": "noul", "instructions": "?"}});
    assert!(client
        .decide(&json!({}), &bad, Duration::from_secs(5))
        .await
        .is_none());
    assert_eq!(client.calls_made(), 0);
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn gemini_client_completion_and_embedding() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .and(header("x-goog-api-key", "gem-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "Hello "}, {"text": "world"}]}}]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-embedding-001:embedContent"))
        .and(header("x-goog-api-key", "gem-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embedding": {"values": [0.1, 0.2, 0.3]}
        })))
        .mount(&server)
        .await;

    let client = GeminiClient::new(&gemini_config(&server.uri()), "gem-key");
    assert_eq!(client.complete("hi").await.unwrap(), "Hello world");
    let embedding = client.embed("doc", "RETRIEVAL_DOCUMENT").await.unwrap();
    assert_eq!(embedding.len(), 3);
    assert!((embedding[0] - 0.1).abs() < 1e-6);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert!(request.url.query().is_none());
    }
    let completion_body = requests[0].body_json::<Value>().unwrap();
    assert_eq!(completion_body["contents"][0]["parts"][0]["text"], "hi");
    let embed_body = requests[1].body_json::<Value>().unwrap();
    assert_eq!(embed_body["taskType"], "RETRIEVAL_DOCUMENT");
    assert_eq!(embed_body["outputDimensionality"], 768);
    assert_eq!(embed_body["content"]["parts"][0]["text"], "doc");
}

#[tokio::test]
async fn gemini_client_retries_rate_limits_and_reports_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;
    let client = GeminiClient::new(&gemini_config(&server.uri()), "gem-key")
        .with_retry_delay(Duration::from_millis(1));
    let error = client.complete("hi").await.unwrap_err();
    assert!(error.to_string().contains("429"));
    assert_eq!(server.received_requests().await.unwrap().len(), 5);

    let error_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&error_server)
        .await;
    let error_client = GeminiClient::new(&gemini_config(&error_server.uri()), "gem-key");
    let error = error_client.complete("hi").await.unwrap_err();
    assert!(error.to_string().contains("boom"));
    assert_eq!(error_server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn gemini_client_retries_then_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(429))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "recovered"}]}}]
        })))
        .mount(&server)
        .await;
    let client = GeminiClient::new(&gemini_config(&server.uri()), "gem-key")
        .with_retry_delay(Duration::from_millis(1));
    assert_eq!(client.complete("hi").await.unwrap(), "recovered");
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn ollama_client_completion_and_embedding() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .and(body_json(json!({
            "model": "qwen2.5-coder:7b",
            "prompt": "hello",
            "stream": false
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"response": "local answer"})))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"embedding": [0.5, 0.6]})))
        .mount(&server)
        .await;
    let config = AiConfig {
        ollama_base_url: server.uri(),
        ..AiConfig::default()
    };
    let client = OllamaClient::new(&config);
    assert_eq!(client.complete("hello").await.unwrap(), "local answer");
    let embedding = client.embed("doc").await.unwrap();
    assert_eq!(embedding, vec![0.5, 0.6]);
}

#[tokio::test]
async fn llm_chain_falls_back_to_ollama() {
    let gemini_server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_string("down"))
        .mount(&gemini_server)
        .await;
    let ollama_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"response": "fallback"})))
        .mount(&ollama_server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"embedding": [0.25]})))
        .mount(&ollama_server)
        .await;

    let config = AiConfig {
        gemini_base_url: gemini_server.uri(),
        ollama_base_url: ollama_server.uri(),
        ..AiConfig::default()
    };
    let keys = SecretKeys::new(Some("gem-key".to_string()), None);
    let chain = LlmChain::new(config, &keys);
    assert_eq!(chain.complete("hi").await.unwrap(), "fallback");
    assert_eq!(chain.embed("doc", "RETRIEVAL_DOCUMENT").await, vec![0.25]);
    assert_eq!(chain.active_provider(), "gemini");
    assert_eq!(chain.active_model(), "gemini-3.5-flash-lite");
}

#[tokio::test]
async fn llm_chain_reports_unavailable_when_no_provider_configured() {
    let config = AiConfig {
        llm_provider: "none".to_string(),
        fallback_llm_provider: "none".to_string(),
        embedding_provider: "none".to_string(),
        fallback_embedding_provider: "none".to_string(),
        ..AiConfig::default()
    };
    let chain = LlmChain::new(config, &SecretKeys::default());
    let error = chain.complete("hi").await.unwrap_err();
    assert!(error.to_string().contains("AI provider unavailable"));
    assert!(chain.embed("doc", "RETRIEVAL_QUERY").await.is_empty());
    assert_eq!(chain.active_provider(), "none");
    assert_eq!(chain.active_model(), "none");
}

#[test]
fn ai_services_selects_decision_backend_from_settings() {
    let config = AiConfig::default();
    let auto_both = AiServices::from_config(
        config.clone(),
        SecretKeys::new(Some("g".to_string()), Some("t".to_string())),
    );
    assert_eq!(auto_both.decision_backend(), "jev");
    assert!(auto_both.decisions.enabled());

    let auto_gemini =
        AiServices::from_config(config.clone(), SecretKeys::new(Some("g".to_string()), None));
    assert_eq!(auto_gemini.decision_backend(), "gemini_decision");
    assert!(auto_gemini.decisions.enabled());

    let auto_none = AiServices::from_config(config.clone(), SecretKeys::default());
    assert_eq!(auto_none.decision_backend(), "none");
    assert!(!auto_none.decisions.enabled());

    let jev_without_key = AiServices::from_config(
        AiConfig {
            decision_provider: DecisionProviderSetting::Jev,
            ..config.clone()
        },
        SecretKeys::new(Some("g".to_string()), None),
    );
    assert_eq!(jev_without_key.decision_backend(), "none");
    assert!(!jev_without_key.decisions.enabled());

    let forced_gemini = AiServices::from_config(
        AiConfig {
            decision_provider: DecisionProviderSetting::GeminiDecision,
            ..config.clone()
        },
        SecretKeys::new(Some("g".to_string()), Some("t".to_string())),
    );
    assert_eq!(forced_gemini.decision_backend(), "gemini_decision");

    let disabled_decision = AiServices::from_config(
        AiConfig {
            decision_provider: DecisionProviderSetting::None,
            ..config.clone()
        },
        SecretKeys::new(Some("g".to_string()), Some("t".to_string())),
    );
    assert_eq!(disabled_decision.decision_backend(), "none");
    assert!(!disabled_decision.decisions.enabled());

    let jev_off_falls_back_to_gemini = AiServices::from_config(
        AiConfig {
            jev_enabled: false,
            ..config
        },
        SecretKeys::new(Some("g".to_string()), Some("t".to_string())),
    );
    assert_eq!(
        jev_off_falls_back_to_gemini.decision_backend(),
        "gemini_decision"
    );
}

#[test]
fn parse_decision_handles_wire_variants() {
    let noul = parse_decision(&json!({"noul": 0.4}), 0.0).unwrap();
    assert_eq!(noul.probability(), Some(0.4));
    assert_eq!(noul.confidence, 0.0);
    let score = parse_decision(&json!({"score": 3.0, "confidence": 0.5}), 1.0).unwrap();
    assert_eq!(score.value(), Some(4.0));
    let choice = parse_decision(
        &json!({"choice": "a", "probabilities": {"a": 0.7, "b": 0.3}, "confidence": 0.7}),
        0.0,
    )
    .unwrap();
    assert_eq!(choice.answer(), Some("a"));
    assert_eq!(choice.distribution.len(), 2);
    assert!(parse_decision(&json!("not-an-object"), 0.0).is_none());
    let result =
        parse_answers_response(&json!({"answers": {"q": {"noul": 0.1}, "bad": 5}}), 0.0).unwrap();
    assert!(result.get("q").is_some());
    assert!(result.get("bad").is_none());
    assert!(parse_answers_response(&json!({}), 0.0).is_none());
}

struct CapturingDecisions {
    seen: Mutex<Vec<Value>>,
}

#[async_trait::async_trait]
impl DecisionProvider for CapturingDecisions {
    fn enabled(&self) -> bool {
        true
    }

    async fn decide(
        &self,
        _state: &Value,
        questions: &Value,
        _timeout: Duration,
    ) -> Option<DecisionResult> {
        self.seen.lock().unwrap().push(questions.clone());
        let mut decisions = std::collections::HashMap::new();
        for (key, spec) in questions.as_object().unwrap() {
            let kind = spec.get("type").and_then(Value::as_str).unwrap_or("noul");
            let decision = match kind {
                "choice" => Decision {
                    answer: Some("x".to_string()),
                    confidence: 0.9,
                    ..Decision::default()
                },
                "score" => Decision {
                    value: Some(5.0),
                    confidence: 0.9,
                    ..Decision::default()
                },
                _ => Decision {
                    probability: Some(0.5),
                    confidence: 0.9,
                    ..Decision::default()
                },
            };
            decisions.insert(key.clone(), decision);
        }
        Some(DecisionResult::new(decisions))
    }
}

#[tokio::test]
async fn all_ten_bonds_emit_gemini_compatible_question_specs() {
    let provider = Arc::new(CapturingDecisions {
        seen: Mutex::new(Vec::new()),
    });
    let service = DecisionService::new(provider.clone());
    let strings = vec!["a.py".to_string()];
    let pairs = vec![("b.py".to_string(), 2i64)];
    let calls = vec![
        service
            .classify_file(
                "a.py", "python", 10, 2, 1, 1, &strings, &strings, &strings, "code",
            )
            .await,
        service
            .score_semantic_risk(
                "a.py", "python", 10, 2, 1, 1, 3, &strings, &strings, &strings, &strings, "", 42.0,
            )
            .await,
        service
            .detect_test_file("a.py", "python", &strings, &strings, &strings, "code")
            .await,
        service.route_query("what is risky?", true).await,
        service
            .assess_cluster("src", 3, 40.0, 80.0, &strings, 2, 1, 1)
            .await,
        service
            .evaluate_refactor_safety("a.py", &strings, &pairs, 42.0, 2, 10)
            .await,
        service
            .triage_for_summary("a.py", "python", 10, 2, 1, 0, &strings, "code")
            .await,
        service
            .detect_framework("a.py", "python", &strings, &strings, &strings, "code")
            .await,
        service
            .should_resummarize("a.py", "python", 10, 12, 2, 3, "", "hash", "summary")
            .await,
        service
            .detect_dead_code(
                "a.py", "python", 10, 0, 0, 0, None, &strings, &strings, "code",
            )
            .await,
    ];
    assert!(calls.iter().all(Option::is_some));
    let seen = provider.seen.lock().unwrap();
    assert_eq!(seen.len(), 10);
    for questions in seen.iter() {
        let normalized = normalize_decision_questions(questions)
            .expect("every bond must produce Gemini-compatible questions");
        assert!(normalized.is_object());
    }
    // Bond 4 carries both routing questions.
    let route_questions = seen[3].as_object().unwrap();
    assert!(route_questions.contains_key("intent"));
    assert!(route_questions.contains_key("needs_ai_generation"));
}

#[tokio::test]
async fn noop_decision_provider_is_disabled() {
    let provider = NoopDecisionProvider;
    assert!(!provider.enabled());
    assert!(provider
        .decide(&json!({}), &json!({}), Duration::from_secs(1))
        .await
        .is_none());
    let service = DecisionService::disabled();
    assert!(!service.enabled());
    assert!(service
        .detect_test_file("a.py", "python", &[], &[], &[], "")
        .await
        .is_none());
}

#[tokio::test]
async fn test_connection_reports_missing_keys_and_invalid_config() {
    let result = cartographer_desktop_core::ai::test_ai_connection(
        AiConfig::default(),
        SecretKeys::default(),
    )
    .await;
    assert!(!result.ok);
    assert!(result.message.contains("No AI providers configured"));
    assert!(result.models.is_empty());

    let invalid = AiConfig {
        embedding_dimensions: 0,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        invalid,
        SecretKeys::new(Some("gem".to_string()), None),
    )
    .await;
    assert!(!result.ok);
    assert!(result.message.contains("embedding_dimensions"));
}

#[tokio::test]
async fn test_connection_verifies_gemini_text_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .and(header("x-goog-api-key", "gem-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "candidates": [{"content": {"parts": [{"text": "OK"}]}}]
        })))
        .mount(&server)
        .await;
    let config = AiConfig {
        gemini_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::new(Some("gem-key".to_string()), None),
    )
    .await;
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.models, vec!["gemini-3.5-flash-lite"]);
    assert!(result.message.contains("Connection successful"));
}

#[tokio::test]
async fn test_connection_verifies_jev_decision_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/systemone"))
        .and(header("authorization", "Bearer ts-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "answers": {"is_valid": {"type": "noul", "noul": 0.99}}
        })))
        .mount(&server)
        .await;
    let config = AiConfig {
        jev_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::Jev,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::new(None, Some("ts-key".to_string())),
    )
    .await;
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.models, vec!["jev-latest"]);
}

#[tokio::test]
async fn test_connection_verifies_gemini_decision_and_partial_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/decisions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "answers": {"is_valid": {"type": "noul", "noul": 0.99, "confidence": 0.9}}
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(500).set_body_string("down"))
        .mount(&server)
        .await;
    let config = AiConfig {
        gemini_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::GeminiDecision,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::new(Some("gem-key".to_string()), None),
    )
    .await;
    assert!(!result.ok);
    assert!(result.message.contains("Partial connection"));
    assert_eq!(result.models, vec!["gemini-decision-2"]);
}

#[tokio::test]
async fn test_connection_reports_provider_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/systemone"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {"code": "safety"}
        })))
        .mount(&server)
        .await;
    let config = AiConfig {
        jev_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::Jev,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::new(None, Some("ts-key".to_string())),
    )
    .await;
    assert!(!result.ok);
    assert!(result.message.contains("Jev decision model failed"));
    assert!(result.models.is_empty());
}

#[tokio::test]
async fn test_connection_verifies_ollama_when_selected() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "response": "OK"
        })))
        .mount(&server)
        .await;
    let config = AiConfig {
        llm_provider: "ollama".to_string(),
        ollama_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::default(),
    )
    .await;
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.models, vec!["qwen2.5-coder:7b"]);
}

#[tokio::test]
async fn test_connection_skips_gemini_when_ollama_or_none_selected() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "response": "OK"
        })))
        .mount(&server)
        .await;
    // Gemini endpoint returns 500 — must NOT be called when llm_provider is ollama or none.
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-3.5-flash-lite:generateContent"))
        .respond_with(ResponseTemplate::new(500).set_body_string("should not be called"))
        .expect(0)
        .mount(&server)
        .await;

    let keys = SecretKeys::new(Some("stale-gem-key".to_string()), None);

    let ollama_config = AiConfig {
        llm_provider: "ollama".to_string(),
        ollama_base_url: server.uri(),
        gemini_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        ollama_config,
        keys.clone(),
    )
    .await;
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.models, vec!["qwen2.5-coder:7b"]);

    let none_config = AiConfig {
        llm_provider: "none".to_string(),
        gemini_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(none_config, keys).await;
    assert!(!result.ok);
    assert!(result.message.contains("No AI providers configured"));
    assert!(result.message.contains("Ollama"));
}

#[tokio::test]
async fn test_connection_reports_ollama_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&server)
        .await;
    let config = AiConfig {
        llm_provider: "ollama".to_string(),
        ollama_base_url: server.uri(),
        decision_provider: DecisionProviderSetting::None,
        ..AiConfig::default()
    };
    let result = cartographer_desktop_core::ai::test_ai_connection(
        config,
        SecretKeys::default(),
    )
    .await;
    assert!(!result.ok);
    assert!(result.message.contains("Ollama text model failed"));
    assert!(result.models.is_empty());
}
