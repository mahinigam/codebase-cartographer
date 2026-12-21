use super::config::AiConfig;
use crate::error::{CoreError, CoreResult};
use serde_json::{json, Value};
use std::time::Duration;

/// REST client for Gemini text generation and embeddings.
///
/// The API key is always sent in the `x-goog-api-key` header, never in the
/// query string. Mirrors the model calls made by the Python `google-genai`
/// client in `backend/app/services/llm.py`.
pub struct GeminiClient {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
    model: String,
    embedding_model: String,
    embedding_dimensions: usize,
    max_attempts: usize,
    retry_delay: Duration,
}

impl GeminiClient {
    pub fn new(config: &AiConfig, api_key: &str) -> Self {
        Self {
            http: reqwest::Client::new(),
            api_key: api_key.trim().to_string(),
            base_url: config.gemini_base_url.trim_end_matches('/').to_string(),
            model: config.gemini_model.clone(),
            embedding_model: config.gemini_embedding_model.clone(),
            embedding_dimensions: config.embedding_dimensions,
            max_attempts: 5,
            retry_delay: Duration::from_secs(5),
        }
    }

    /// Test hook to avoid real sleeps when exercising 429 retries.
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn embedding_model(&self) -> &str {
        &self.embedding_model
    }

    async fn post_with_retry(&self, url: &str, body: &Value) -> CoreResult<Value> {
        let mut last_error = String::from("Gemini request failed");
        for attempt in 0..self.max_attempts {
            let response = self
                .http
                .post(url)
                .header("x-goog-api-key", &self.api_key)
                .timeout(Duration::from_secs(60))
                .json(body)
                .send()
                .await
                .map_err(|exc| CoreError::Http(format!("Gemini request failed: {exc}")))?;
            let status = response.status();
            if status.as_u16() == 429 {
                last_error = "Gemini rate limit exceeded (429)".to_string();
                if attempt + 1 < self.max_attempts {
                    tokio::time::sleep(self.retry_delay).await;
                }
                continue;
            }
            if !status.is_success() {
                let text = response.text().await.unwrap_or_default();
                return Err(CoreError::Http(format!(
                    "Gemini request failed with status {status}: {text}"
                )));
            }
            return response
                .json::<Value>()
                .await
                .map_err(|exc| CoreError::InvalidResponse(format!("Gemini response: {exc}")));
        }
        Err(CoreError::Http(last_error))
    }

    pub async fn complete(&self, prompt: &str) -> CoreResult<String> {
        let url = format!(
            "{}/v1beta/models/{}:generateContent",
            self.base_url, self.model
        );
        let body = json!({
            "contents": [{"parts": [{"text": prompt}]}],
        });
        let decoded = self.post_with_retry(&url, &body).await?;
        let parts = decoded
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                CoreError::InvalidResponse("Gemini response contained no candidates".to_string())
            })?;
        let text: String = parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect();
        if text.is_empty() {
            return Err(CoreError::InvalidResponse(
                "Gemini response contained no text".to_string(),
            ));
        }
        Ok(text)
    }

    pub async fn embed(&self, text: &str, task: &str) -> CoreResult<Vec<f32>> {
        let url = format!(
            "{}/v1beta/models/{}:embedContent",
            self.base_url, self.embedding_model
        );
        let mut body = json!({
            "content": {"parts": [{"text": text}]},
            "taskType": task,
        });
        if self.embedding_dimensions > 0 {
            body["outputDimensionality"] = json!(self.embedding_dimensions);
        }
        let decoded = self.post_with_retry(&url, &body).await?;
        let values = decoded
            .pointer("/embedding/values")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                CoreError::InvalidResponse(
                    "Gemini embedding response was missing values".to_string(),
                )
            })?;
        let embedding: Vec<f32> = values
            .iter()
            .filter_map(Value::as_f64)
            .map(|value| value as f32)
            .collect();
        if embedding.is_empty() {
            return Err(CoreError::InvalidResponse(
                "Gemini embedding response was empty".to_string(),
            ));
        }
        Ok(embedding)
    }
}
