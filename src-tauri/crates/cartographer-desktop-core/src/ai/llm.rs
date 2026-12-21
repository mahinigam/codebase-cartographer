use super::config::{AiConfig, SecretKeys};
use super::gemini::GeminiClient;
use super::ollama::OllamaClient;
use crate::error::{CoreError, CoreResult};
use async_trait::async_trait;

/// Text generation and embedding interface used by the analysis pipelines.
#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete(&self, prompt: &str) -> CoreResult<String>;

    /// Returns an empty vector when no embedding provider is available.
    async fn embed(&self, text: &str, task: &str) -> Vec<f32>;

    fn active_model(&self) -> String;

    fn active_provider(&self) -> String;
}

/// Provider chain mirroring `backend/app/services/llm.py::LLMClient`:
/// try the primary provider, then the fallback provider, then give up.
pub struct LlmChain {
    config: AiConfig,
    gemini: Option<GeminiClient>,
    ollama: Option<OllamaClient>,
}

impl LlmChain {
    pub fn new(config: AiConfig, keys: &SecretKeys) -> Self {
        let gemini = keys
            .gemini_api_key
            .as_deref()
            .filter(|key| !key.trim().is_empty())
            .map(|key| GeminiClient::new(&config, key));
        let ollama = Some(OllamaClient::new(&config));
        Self {
            config,
            gemini,
            ollama,
        }
    }

    fn completion_providers(&self) -> Vec<&str> {
        vec![
            self.config.llm_provider.as_str(),
            self.config.fallback_llm_provider.as_str(),
        ]
    }

    fn embedding_providers(&self) -> Vec<&str> {
        vec![
            self.config.embedding_provider.as_str(),
            self.config.fallback_embedding_provider.as_str(),
        ]
    }
}

#[async_trait]
impl LlmProvider for LlmChain {
    async fn complete(&self, prompt: &str) -> CoreResult<String> {
        for provider in self.completion_providers() {
            match provider {
                "gemini" => {
                    if let Some(gemini) = &self.gemini {
                        match gemini.complete(prompt).await {
                            Ok(answer) => return Ok(answer),
                            Err(exc) => log::warn!("Gemini completion failed: {exc}"),
                        }
                    }
                }
                "ollama" => {
                    if let Some(ollama) = &self.ollama {
                        match ollama.complete(prompt).await {
                            Ok(answer) => return Ok(answer),
                            Err(exc) => log::warn!("Ollama completion failed: {exc}"),
                        }
                    }
                }
                _ => {}
            }
        }
        Err(CoreError::Http("AI provider unavailable".to_string()))
    }

    async fn embed(&self, text: &str, task: &str) -> Vec<f32> {
        for provider in self.embedding_providers() {
            match provider {
                "gemini" => {
                    if let Some(gemini) = &self.gemini {
                        match gemini.embed(text, task).await {
                            Ok(embedding) if !embedding.is_empty() => return embedding,
                            Ok(_) => {}
                            Err(exc) => log::warn!("Gemini embedding failed: {exc}"),
                        }
                    }
                }
                "ollama" => {
                    if let Some(ollama) = &self.ollama {
                        match ollama.embed(text).await {
                            Ok(embedding) if !embedding.is_empty() => return embedding,
                            Ok(_) => {}
                            Err(exc) => log::warn!("Ollama embedding failed: {exc}"),
                        }
                    }
                }
                _ => {}
            }
        }
        Vec::new()
    }

    fn active_model(&self) -> String {
        let has_gemini = self.gemini.is_some();
        match (
            self.config.llm_provider.as_str(),
            self.config.fallback_llm_provider.as_str(),
            has_gemini,
        ) {
            ("gemini", _, true) => self.config.gemini_model.clone(),
            ("ollama", _, _) => self.config.ollama_model.clone(),
            (_, "gemini", true) => self.config.gemini_model.clone(),
            (_, "ollama", _) => self.config.ollama_model.clone(),
            _ => "none".to_string(),
        }
    }

    fn active_provider(&self) -> String {
        let has_gemini = self.gemini.is_some();
        match (
            self.config.llm_provider.as_str(),
            self.config.fallback_llm_provider.as_str(),
            has_gemini,
        ) {
            ("gemini", _, true) => "gemini".to_string(),
            ("ollama", _, _) => "ollama".to_string(),
            (_, "gemini", true) => "gemini".to_string(),
            (_, "ollama", _) => "ollama".to_string(),
            _ => "none".to_string(),
        }
    }
}
