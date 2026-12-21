use super::config::AiConfig;
use crate::error::{CoreError, CoreResult};
use serde_json::{json, Value};
use std::time::Duration;

/// Client for a local Ollama server (completion + embeddings).
pub struct OllamaClient {
    http: reqwest::Client,
    base_url: String,
    model: String,
    embedding_model: String,
}

impl OllamaClient {
    pub fn new(config: &AiConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            base_url: config.ollama_base_url.trim_end_matches('/').to_string(),
            model: config.ollama_model.clone(),
            embedding_model: config.ollama_embedding_model.clone(),
        }
    }

    pub async fn complete(&self, prompt: &str) -> CoreResult<String> {
        let url = format!("{}/api/generate", self.base_url);
        let body = json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let response = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|exc| CoreError::Http(format!("Ollama request failed: {exc}")))?;
        if !response.status().is_success() {
            let status = response.status();
            return Err(CoreError::Http(format!(
                "Ollama request failed with status {status}"
            )));
        }
        let decoded: Value = response
            .json()
            .await
            .map_err(|exc| CoreError::InvalidResponse(format!("Ollama response: {exc}")))?;
        Ok(decoded
            .get("response")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string())
    }

    pub async fn embed(&self, text: &str) -> CoreResult<Vec<f32>> {
        let url = format!("{}/api/embeddings", self.base_url);
        let body = json!({
            "model": self.embedding_model,
            "prompt": text,
        });
        let response = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|exc| CoreError::Http(format!("Ollama embedding request failed: {exc}")))?;
        if !response.status().is_success() {
            let status = response.status();
            return Err(CoreError::Http(format!(
                "Ollama embedding request failed with status {status}"
            )));
        }
        let decoded: Value = response
            .json()
            .await
            .map_err(|exc| CoreError::InvalidResponse(format!("Ollama response: {exc}")))?;
        let embedding: Vec<f32> = decoded
            .get("embedding")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_f64)
                    .map(|value| value as f32)
                    .collect()
            })
            .unwrap_or_default();
        Ok(embedding)
    }
}
