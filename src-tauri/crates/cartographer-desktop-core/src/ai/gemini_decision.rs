use super::budget::CallBudget;
use super::config::AiConfig;
use super::decision::{parse_answers_response, DecisionProvider, DecisionResult};
use async_trait::async_trait;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::Duration;

/// Validate a Gemini Decision identifier (`[A-Za-z0-9_-]+`, at most 64 chars).
pub fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

fn contains_gs_uri(value: &str) -> bool {
    value.contains("gs://")
}

/// Convert Jev-style question specs into Gemini Decision API specs.
///
/// Gemini Decision requires:
/// - question keys matching `[A-Za-z0-9_-]+` and <= 64 chars;
/// - text-only instructions;
/// - `noul` criteria keyed `true_description` / `false_description`;
/// - `choice` criteria sorted alphabetically by option key;
/// - `score` criteria of 2..=255 non-empty level strings;
/// - no `gs://` URIs.
pub fn normalize_decision_questions(questions: &Value) -> Option<Value> {
    let map = questions.as_object()?;
    if map.is_empty() {
        return None;
    }
    let mut normalized_questions = Map::new();
    for (name, spec) in map {
        if !valid_identifier(name) {
            return None;
        }
        let spec = spec.as_object()?;
        let kind = spec.get("type")?.as_str()?;
        let instructions = match spec.get("instructions") {
            Some(Value::String(text)) => {
                if contains_gs_uri(text) {
                    return None;
                }
                Some(text.clone())
            }
            Some(_) => return None,
            None => None,
        };
        let mut normalized = Map::new();
        normalized.insert("type".to_string(), Value::String(kind.to_string()));
        if let Some(text) = instructions {
            normalized.insert("instructions".to_string(), Value::String(text));
        }
        match kind {
            "noul" => {
                if let Some(criteria) = spec.get("criteria") {
                    let criteria = criteria.as_object()?;
                    let mut out = Map::new();
                    for (key, target_key) in [
                        ("true", "true_description"),
                        ("false", "false_description"),
                        ("true_description", "true_description"),
                        ("false_description", "false_description"),
                    ] {
                        if let Some(Value::String(text)) = criteria.get(key) {
                            if contains_gs_uri(text) {
                                return None;
                            }
                            out.insert(target_key.to_string(), Value::String(text.clone()));
                        } else if criteria.contains_key(key) {
                            return None;
                        }
                    }
                    if !out.is_empty() {
                        normalized.insert("criteria".to_string(), Value::Object(out));
                    }
                }
            }
            "choice" => {
                let criteria = spec.get("criteria")?.as_object()?;
                if criteria.is_empty() {
                    return None;
                }
                // BTreeMap guarantees alphabetical option-key ordering.
                let mut sorted = BTreeMap::new();
                for (key, value) in criteria {
                    if !valid_identifier(key) {
                        return None;
                    }
                    let Value::String(text) = value else {
                        return None;
                    };
                    if contains_gs_uri(text) {
                        return None;
                    }
                    sorted.insert(key.clone(), Value::String(text.clone()));
                }
                let mut out = Map::new();
                for (key, value) in sorted {
                    out.insert(key, value);
                }
                normalized.insert("criteria".to_string(), Value::Object(out));
            }
            "score" => {
                let criteria = spec.get("criteria")?.as_array()?;
                if criteria.len() < 2 || criteria.len() > 255 {
                    return None;
                }
                let mut levels = Vec::with_capacity(criteria.len());
                for level in criteria {
                    let Value::String(text) = level else {
                        return None;
                    };
                    if text.is_empty() || contains_gs_uri(text) {
                        return None;
                    }
                    levels.push(Value::String(text.clone()));
                }
                normalized.insert("criteria".to_string(), Value::Array(levels));
            }
            _ => return None,
        }
        normalized_questions.insert(name.clone(), Value::Object(normalized));
    }
    Some(Value::Object(normalized_questions))
}

/// Alternative decision backend using the Gemini Decision API.
///
/// `POST {gemini_base_url}/v1beta/decisions` with `x-goog-api-key` and body
/// `{model, input, questions}`. Score answers arrive as zero-based weighted
/// expected indices; they are shifted by +1 so downstream consumers see the
/// same 1..N rubric scale as Jev.
pub struct GeminiDecisionClient {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
    enabled: bool,
    budget: CallBudget,
}

impl GeminiDecisionClient {
    pub fn new(config: &AiConfig, api_key: Option<&str>) -> Self {
        let key = api_key.unwrap_or_default().trim().to_string();
        let enabled = !key.is_empty();
        Self {
            http: reqwest::Client::new(),
            api_key: key,
            base_url: config.gemini_base_url.trim_end_matches('/').to_string(),
            model: config.gemini_decision_model.clone(),
            enabled,
            budget: CallBudget::new(config.jev_max_calls_per_scan),
        }
    }

    pub fn calls_made(&self) -> usize {
        self.budget.calls_made()
    }
}

#[async_trait]
impl DecisionProvider for GeminiDecisionClient {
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
        let Some(normalized_questions) = normalize_decision_questions(questions) else {
            log::warn!("Gemini Decision request rejected: invalid question specification");
            return None;
        };
        if !self.budget.try_acquire() {
            return None;
        }
        let input = match state {
            Value::String(text) => text.clone(),
            other => match serde_json::to_string(other) {
                Ok(text) => text,
                Err(exc) => {
                    log::warn!("Gemini Decision state serialization failed: {exc}");
                    return None;
                }
            },
        };
        let url = format!("{}/v1beta/decisions", self.base_url);
        let body = json!({
            "model": self.model,
            "input": input,
            "questions": normalized_questions,
        });
        let response = self
            .http
            .post(&url)
            .header("x-goog-api-key", &self.api_key)
            .timeout(timeout)
            .json(&body)
            .send()
            .await;
        let response = match response {
            Ok(response) => response,
            Err(exc) => {
                log::warn!("Gemini Decision request failed: {exc}");
                return None;
            }
        };
        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            log::warn!("Gemini Decision request failed: status {status}: {text}");
            return None;
        }
        let decoded: Value = match response.json().await {
            Ok(value) => value,
            Err(exc) => {
                log::warn!("Gemini Decision response was not valid JSON: {exc}");
                return None;
            }
        };
        let parsed = parse_answers_response(&decoded, 1.0);
        if parsed.is_none() {
            log::warn!("Gemini Decision response did not contain answers");
        }
        parsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_rules_match_contract() {
        assert!(valid_identifier("architectural_role"));
        assert!(valid_identifier("core-business-logic"));
        assert!(!valid_identifier(""));
        assert!(!valid_identifier("has space"));
        assert!(!valid_identifier(&"a".repeat(65)));
    }

    #[test]
    fn normalizes_noul_choice_and_score_questions() {
        let questions = json!({
            "is_test": {
                "type": "noul",
                "instructions": "Is test?",
                "criteria": {"true": "yes", "false": "no"}
            },
            "role": {
                "type": "choice",
                "instructions": "Role?",
                "criteria": {"z-option": "Z", "a-option": "A"}
            },
            "risk": {
                "type": "score",
                "instructions": "Risk?",
                "criteria": ["1", "2", "3"]
            }
        });
        let normalized = normalize_decision_questions(&questions).unwrap();
        assert_eq!(normalized["is_test"]["criteria"]["true_description"], "yes");
        assert_eq!(normalized["is_test"]["criteria"]["false_description"], "no");
        let role_keys: Vec<&String> = normalized["role"]["criteria"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(role_keys, vec!["a-option", "z-option"]);
        assert_eq!(normalized["risk"]["criteria"], json!(["1", "2", "3"]));
    }

    #[test]
    fn rejects_invalid_specs() {
        let bad_key = json!({"bad key": {"type": "noul", "instructions": "x"}});
        assert!(normalize_decision_questions(&bad_key).is_none());
        let bad_score = json!({"q": {"type": "score", "instructions": "x", "criteria": ["only"]}});
        assert!(normalize_decision_questions(&bad_score).is_none());
        let non_text = json!({"q": {"type": "noul", "instructions": {"nested": true}}});
        assert!(normalize_decision_questions(&non_text).is_none());
        let gs = json!({"q": {"type": "noul", "instructions": "see gs://bucket/file"}});
        assert!(normalize_decision_questions(&gs).is_none());
        let bad_choice = json!({"q": {"type": "choice", "criteria": {}}});
        assert!(normalize_decision_questions(&bad_choice).is_none());
        let unknown_type = json!({"q": {"type": "maybe", "instructions": "x"}});
        assert!(normalize_decision_questions(&unknown_type).is_none());
    }
}
