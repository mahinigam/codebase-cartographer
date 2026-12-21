use super::config::{AiConfig, DecisionProviderSetting, SecretKeys};
use super::decision::{DecisionProvider, DecisionService};
use super::gemini_decision::GeminiDecisionClient;
use super::jev::JevClient;
use super::llm::{LlmChain, LlmProvider};
use std::sync::Arc;

/// Bundle of AI collaborators used by the analysis and scan pipelines.
#[derive(Clone)]
pub struct AiServices {
    pub config: AiConfig,
    pub llm: Arc<dyn LlmProvider>,
    pub decisions: DecisionService,
    decision_backend: &'static str,
}

impl std::fmt::Debug for AiServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiServices")
            .field("config", &self.config)
            .field("decision_backend", &self.decision_backend)
            .finish()
    }
}

impl AiServices {
    pub fn from_config(config: AiConfig, keys: SecretKeys) -> Self {
        let llm: Arc<dyn LlmProvider> = Arc::new(LlmChain::new(config.clone(), &keys));
        let (provider, decision_backend): (
            Arc<dyn super::decision::DecisionProvider>,
            &'static str,
        ) = match config.decision_provider {
            DecisionProviderSetting::None => {
                (Arc::new(super::decision::NoopDecisionProvider), "none")
            }
            DecisionProviderSetting::Jev => {
                let client = JevClient::new(&config, keys.typesafe_api_key.as_deref());
                if client.enabled() {
                    (Arc::new(client), "jev")
                } else {
                    (Arc::new(super::decision::NoopDecisionProvider), "none")
                }
            }
            DecisionProviderSetting::GeminiDecision => {
                let client = GeminiDecisionClient::new(&config, keys.gemini_api_key.as_deref());
                if client.enabled() {
                    (Arc::new(client), "gemini_decision")
                } else {
                    (Arc::new(super::decision::NoopDecisionProvider), "none")
                }
            }
            DecisionProviderSetting::Auto => {
                if keys.has_typesafe() && config.jev_enabled {
                    (
                        Arc::new(JevClient::new(&config, keys.typesafe_api_key.as_deref())),
                        "jev",
                    )
                } else if keys.has_gemini() {
                    (
                        Arc::new(GeminiDecisionClient::new(
                            &config,
                            keys.gemini_api_key.as_deref(),
                        )),
                        "gemini_decision",
                    )
                } else {
                    (Arc::new(super::decision::NoopDecisionProvider), "none")
                }
            }
        };
        Self {
            config,
            llm,
            decisions: DecisionService::new(provider),
            decision_backend,
        }
    }

    pub fn with_fakes(
        config: AiConfig,
        llm: Arc<dyn LlmProvider>,
        decisions: DecisionService,
    ) -> Self {
        Self {
            config,
            llm,
            decisions,
            decision_backend: "fake",
        }
    }

    /// Which decision backend was selected: `jev`, `gemini_decision`, or `none`.
    pub fn decision_backend(&self) -> &'static str {
        self.decision_backend
    }
}
