use super::budget::CallBudget;
use super::config::AiConfig;
use super::decision::{parse_answers_response, DecisionProvider, DecisionResult};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;

/// HTTP client for the TypeSafe Jev System One API.
///
/// Mirrors `backend/app/services/jev_client.py::JevClient` wire behavior:
/// `POST {base_url}/v1/systemone` with `Authorization: Bearer <key>` and body
/// `{state, model, questions}`.
pub struct JevClient {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
    enabled: bool,
    budget: CallBudget,
}

impl JevClient {
    pub fn new(config: &AiConfig, api_key: Option<&str>) -> Self {
        let key = api_key.unwrap_or_default().trim().to_string();
        let enabled = !key.is_empty() && config.jev_enabled;
        Self {
            http: reqwest::Client::new(),
            api_key: key,
            base_url: config.jev_base_url.trim_end_matches('/').to_string(),
            model: config.jev_model.clone(),
            enabled,
            budget: CallBudget::new(config.jev_max_calls_per_scan),
        }
    }

    pub fn calls_made(&self) -> usize {
        self.budget.calls_made()
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

#[async_trait]
impl DecisionProvider for JevClient {
    fn enabled(&self) -> bool {
        self.enabled
    }

    fn reset_call_budget(&self) {
        self.budget.reset();
    }

    async fn decide(
        &self,
        state: &Value,
        questions: &Value,
        timeout: Duration,
    ) -> Option<DecisionResult> {
        if !self.enabled {
            return None;
        }
        if !self.budget.try_acquire() {
            return None;
        }
        let url = format!("{}/v1/systemone", self.base_url);
        let body = json!({
            "state": state,
            "model": self.model,
            "questions": questions,
        });
        let response = self
            .http
            .post(&url)
            .bearer_auth(&self.api_key)
            .timeout(timeout)
            .json(&body)
            .send()
            .await;
        let response = match response {
            Ok(response) => response,
            Err(exc) => {
                log::warn!("Jev API request failed: {exc}");
                return None;
            }
        };
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            log::warn!("Jev API request failed: status {status}: {text}");
            return None;
        }
        let decoded: Value = match response.json().await {
            Ok(value) => value,
            Err(exc) => {
                log::warn!("Jev API response was not valid JSON: {exc}");
                return None;
            }
        };
        let parsed = parse_answers_response(&decoded, 0.0);
        if parsed.is_none() {
            log::warn!("Jev API response did not contain answers");
        }
        parsed
    }
}
