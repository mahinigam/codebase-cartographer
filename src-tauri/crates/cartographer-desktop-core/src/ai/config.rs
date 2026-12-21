use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};

/// Which decision backend to use for enrichment and query routing.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DecisionProviderSetting {
    /// Use Jev when a TypeSafe key exists, otherwise Gemini Decision when a
    /// Gemini key exists.
    #[default]
    Auto,
    Jev,
    GeminiDecision,
    None,
}

impl DecisionProviderSetting {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Jev => "jev",
            Self::GeminiDecision => "gemini_decision",
            Self::None => "none",
        }
    }

    pub fn parse(value: &str) -> CoreResult<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "jev" => Ok(Self::Jev),
            "gemini_decision" | "gemini-decision" | "gemini" => Ok(Self::GeminiDecision),
            "none" | "off" | "disabled" => Ok(Self::None),
            other => Err(CoreError::InvalidInput(format!(
                "Unknown decision provider: {other}"
            ))),
        }
    }
}

fn default_llm_provider() -> String {
    "gemini".to_string()
}
fn default_fallback_llm_provider() -> String {
    "ollama".to_string()
}
fn default_gemini_base_url() -> String {
    "https://generativelanguage.googleapis.com".to_string()
}
fn default_gemini_model() -> String {
    "gemini-3.5-flash-lite".to_string()
}
fn default_gemini_embedding_model() -> String {
    "gemini-embedding-001".to_string()
}
fn default_embedding_dimensions() -> usize {
    768
}
fn default_ollama_base_url() -> String {
    "http://localhost:11434".to_string()
}
fn default_ollama_model() -> String {
    "qwen2.5-coder:7b".to_string()
}
fn default_ollama_embedding_model() -> String {
    "nomic-embed-text".to_string()
}
fn default_embedding_provider() -> String {
    "gemini".to_string()
}
fn default_fallback_embedding_provider() -> String {
    "ollama".to_string()
}
fn default_jev_base_url() -> String {
    "https://api.typesafe.ai".to_string()
}
fn default_jev_model() -> String {
    "jev-latest".to_string()
}
fn default_true() -> bool {
    true
}
fn default_jev_max_calls_per_scan() -> usize {
    500
}
fn default_jev_batch_concurrency() -> usize {
    5
}
fn default_gemini_decision_model() -> String {
    "gemini-decision-2".to_string()
}
fn default_summary_max_files() -> usize {
    120
}
fn default_summary_max_chars() -> usize {
    4000
}
fn default_scan_max_files() -> usize {
    10_000
}
fn default_scan_max_repositories() -> i64 {
    50
}
fn default_scan_max_file_bytes() -> usize {
    2_000_000
}

/// Non-secret AI and scan configuration for the desktop app.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AiConfig {
    pub llm_provider: String,
    pub fallback_llm_provider: String,
    pub gemini_base_url: String,
    pub gemini_model: String,
    pub gemini_embedding_model: String,
    pub embedding_dimensions: usize,
    pub ollama_base_url: String,
    pub ollama_model: String,
    pub ollama_embedding_model: String,
    pub embedding_provider: String,
    pub fallback_embedding_provider: String,
    pub decision_provider: DecisionProviderSetting,
    pub jev_base_url: String,
    pub jev_model: String,
    pub jev_enabled: bool,
    pub jev_max_calls_per_scan: usize,
    pub jev_batch_concurrency: usize,
    pub gemini_decision_model: String,
    pub summary_max_files: usize,
    pub summary_max_chars: usize,
    pub scan_max_files: usize,
    pub scan_max_repositories: i64,
    pub scan_max_file_bytes: usize,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            llm_provider: default_llm_provider(),
            fallback_llm_provider: default_fallback_llm_provider(),
            gemini_base_url: default_gemini_base_url(),
            gemini_model: default_gemini_model(),
            gemini_embedding_model: default_gemini_embedding_model(),
            embedding_dimensions: default_embedding_dimensions(),
            ollama_base_url: default_ollama_base_url(),
            ollama_model: default_ollama_model(),
            ollama_embedding_model: default_ollama_embedding_model(),
            embedding_provider: default_embedding_provider(),
            fallback_embedding_provider: default_fallback_embedding_provider(),
            decision_provider: DecisionProviderSetting::Auto,
            jev_base_url: default_jev_base_url(),
            jev_model: default_jev_model(),
            jev_enabled: default_true(),
            jev_max_calls_per_scan: default_jev_max_calls_per_scan(),
            jev_batch_concurrency: default_jev_batch_concurrency(),
            gemini_decision_model: default_gemini_decision_model(),
            summary_max_files: default_summary_max_files(),
            summary_max_chars: default_summary_max_chars(),
            scan_max_files: default_scan_max_files(),
            scan_max_repositories: default_scan_max_repositories(),
            scan_max_file_bytes: default_scan_max_file_bytes(),
        }
    }
}

impl AiConfig {
    pub fn validate(&self) -> CoreResult<()> {
        if self.embedding_dimensions == 0 || self.embedding_dimensions > 4096 {
            return Err(CoreError::InvalidInput(
                "embedding_dimensions must be between 1 and 4096.".to_string(),
            ));
        }
        if self.jev_batch_concurrency == 0 || self.jev_batch_concurrency > 32 {
            return Err(CoreError::InvalidInput(
                "jev_batch_concurrency must be between 1 and 32.".to_string(),
            ));
        }
        for (name, value) in [
            ("llm_provider", &self.llm_provider),
            ("fallback_llm_provider", &self.fallback_llm_provider),
            ("embedding_provider", &self.embedding_provider),
            (
                "fallback_embedding_provider",
                &self.fallback_embedding_provider,
            ),
        ] {
            if !matches!(value.as_str(), "gemini" | "ollama" | "none") {
                return Err(CoreError::InvalidInput(format!(
                    "{name} must be one of gemini, ollama, or none."
                )));
            }
        }
        Ok(())
    }
}

/// API keys held in memory. Never serialized or logged.
#[derive(Clone, Default)]
pub struct SecretKeys {
    pub gemini_api_key: Option<String>,
    pub typesafe_api_key: Option<String>,
}

impl SecretKeys {
    pub fn new(gemini: Option<String>, typesafe: Option<String>) -> Self {
        Self {
            gemini_api_key: gemini.filter(|value| !value.trim().is_empty()),
            typesafe_api_key: typesafe.filter(|value| !value.trim().is_empty()),
        }
    }

    pub fn has_gemini(&self) -> bool {
        self.gemini_api_key.is_some()
    }

    pub fn has_typesafe(&self) -> bool {
        self.typesafe_api_key.is_some()
    }
}

impl std::fmt::Debug for SecretKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretKeys")
            .field(
                "gemini_api_key",
                &self.gemini_api_key.as_ref().map(|_| "***"),
            )
            .field(
                "typesafe_api_key",
                &self.typesafe_api_key.as_ref().map(|_| "***"),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_defaults_match_approved_settings() {
        let config = AiConfig::default();
        assert_eq!(config.gemini_model, "gemini-3.5-flash-lite");
        assert_eq!(config.gemini_embedding_model, "gemini-embedding-001");
        assert_eq!(config.embedding_dimensions, 768);
        assert_eq!(config.gemini_decision_model, "gemini-decision-2");
        assert_eq!(config.jev_max_calls_per_scan, 500);
        assert_eq!(config.decision_provider, DecisionProviderSetting::Auto);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn validates_dimensions_and_concurrency() {
        let config = AiConfig {
            embedding_dimensions: 0,
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
        let config = AiConfig {
            embedding_dimensions: 4097,
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
        let config = AiConfig {
            jev_batch_concurrency: 0,
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
        let config = AiConfig {
            jev_batch_concurrency: 33,
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
        let config = AiConfig {
            llm_provider: "mystery".to_string(),
            ..AiConfig::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn decision_provider_parses_aliases() {
        assert_eq!(
            DecisionProviderSetting::parse("gemini-decision").unwrap(),
            DecisionProviderSetting::GeminiDecision
        );
        assert_eq!(
            DecisionProviderSetting::parse("off").unwrap(),
            DecisionProviderSetting::None
        );
        assert!(DecisionProviderSetting::parse("bogus").is_err());
        assert_eq!(DecisionProviderSetting::Auto.as_str(), "auto");
        assert_eq!(
            DecisionProviderSetting::GeminiDecision.as_str(),
            "gemini_decision"
        );
    }

    #[test]
    fn secret_keys_redact_debug_and_ignore_blank() {
        let keys = SecretKeys::new(Some("  ".to_string()), Some("ts-key".to_string()));
        assert!(!keys.has_gemini());
        assert!(keys.has_typesafe());
        let debug = format!("{keys:?}");
        assert!(!debug.contains("ts-key"));
        assert!(debug.contains("***"));
    }

    #[test]
    fn config_round_trips_with_defaults() {
        let json = r#"{"gemini_model":"custom-model"}"#;
        let config: AiConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.gemini_model, "custom-model");
        assert_eq!(config.jev_max_calls_per_scan, 500);
        let encoded = serde_json::to_string(&config).unwrap();
        let decoded: AiConfig = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, config);
    }
}
