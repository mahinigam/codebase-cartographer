use super::config::{AiConfig, SecretKeys};
use super::gemini::GeminiClient;
use super::ollama::OllamaClient;
use super::services::AiServices;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TestConnectionResult {
    pub ok: bool,
    pub message: String,
    pub models: Vec<String>,
}

fn failure(message: impl Into<String>) -> TestConnectionResult {
    TestConnectionResult {
        ok: false,
        message: message.into(),
        models: Vec::new(),
    }
}

/// Probe the configured AI providers with tiny requests and a ~10s timeout per
/// call. Used by the Settings modal's "Test connection" button.
pub async fn test_ai_connection(config: AiConfig, keys: SecretKeys) -> TestConnectionResult {
    if let Err(error) = config.validate() {
        return failure(error.to_string());
    }

    let mut models: Vec<String> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let mut attempted = 0usize;

    match config.llm_provider.as_str() {
        "gemini" => {
            if let Some(key) = keys.gemini_api_key.as_deref() {
                attempted += 1;
                let client = GeminiClient::new(&config, key);
                match tokio::time::timeout(
                    Duration::from_secs(10),
                    client.complete("Reply with the single word OK."),
                )
                .await
                {
                    Ok(Ok(_)) => models.push(config.gemini_model.clone()),
                    Ok(Err(error)) => problems.push(format!("Gemini text model failed: {error}")),
                    Err(_) => problems.push("Gemini text model timed out.".to_string()),
                }
            }
        }
        "ollama" => {
            attempted += 1;
            let client = OllamaClient::new(&config);
            match tokio::time::timeout(
                Duration::from_secs(10),
                client.complete("Reply with the single word OK."),
            )
            .await
            {
                Ok(Ok(_)) => models.push(config.ollama_model.clone()),
                Ok(Err(error)) => problems.push(format!("Ollama text model failed: {error}")),
                Err(_) => problems.push("Ollama text model timed out.".to_string()),
            }
        }
        _ => {}
    }

    let services = AiServices::from_config(config.clone(), keys.clone());
    match services.decision_backend() {
        "jev" => {
            attempted += 1;
            let result = services
                .decisions
                .decide(
                    json!({"probe": true}),
                    json!({
                        "is_valid": {
                            "type": "noul",
                            "instructions": "Is this a connectivity probe? Return true."
                        }
                    }),
                )
                .await;
            if result.is_some() {
                models.push(config.jev_model.clone());
            } else {
                problems.push("Jev decision model failed or was blocked.".to_string());
            }
        }
        "gemini_decision" => {
            attempted += 1;
            let result = services
                .decisions
                .decide(
                    json!({"probe": true}),
                    json!({
                        "is_valid": {
                            "type": "noul",
                            "instructions": "Is this a connectivity probe? Return true."
                        }
                    }),
                )
                .await;
            if result.is_some() {
                models.push(config.gemini_decision_model.clone());
            } else {
                problems.push("Gemini Decision model failed or was blocked.".to_string());
            }
        }
        _ => {}
    }

    if attempted == 0 {
        return failure(
            "No AI providers configured. Add a Gemini or TypeSafe API key, or switch the LLM provider to Ollama, to test; the app still works offline.",
        );
    }

    if problems.is_empty() {
        TestConnectionResult {
            ok: true,
            message: format!("Connection successful. Verified: {}.", models.join(", ")),
            models,
        }
    } else if models.is_empty() {
        TestConnectionResult {
            ok: false,
            message: problems.join(" "),
            models,
        }
    } else {
        TestConnectionResult {
            ok: false,
            message: format!(
                "Partial connection. Verified: {}. Failed: {}",
                models.join(", "),
                problems.join(" ")
            ),
            models,
        }
    }
}
