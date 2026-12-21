use crate::ai::config::{AiConfig, SecretKeys};
use crate::error::{CoreError, CoreResult};
use crate::keychain::{OsKeychain, SharedKeychain};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const KEYCHAIN_SERVICE: &str = "codebase-cartographer";
pub const GEMINI_ACCOUNT: &str = "gemini_api_key";
pub const TYPESAFE_ACCOUNT: &str = "typesafe_api_key";

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
struct StoredSettings {
    config: AiConfig,
}

/// Settings returned to the UI. Never includes raw API keys.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SettingsView {
    pub config: AiConfig,
    pub has_gemini_api_key: bool,
    pub has_typesafe_api_key: bool,
    /// False when the OS keychain is unavailable (e.g. Linux without a
    /// Secret Service daemon). Keys are then kept in memory for this session
    /// only and the UI shows a "not persisted" notice.
    pub keychain_available: bool,
}

/// Owns non-secret settings (JSON on disk) and secret keys (OS keychain with a
/// session-only fallback when the keychain is unavailable).
pub struct SettingsManager {
    path: PathBuf,
    keychain: SharedKeychain,
    session: Mutex<SecretKeys>,
    keychain_available: AtomicBool,
}

impl std::fmt::Debug for SettingsManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsManager")
            .field("path", &self.path)
            .field("keychain_available", &self.keychain_available())
            .finish()
    }
}

impl SettingsManager {
    /// Create a manager backed by the real OS keychain.
    pub fn with_os_keychain(data_dir: impl AsRef<Path>) -> CoreResult<Self> {
        Self::new(data_dir, Arc::new(OsKeychain::new(KEYCHAIN_SERVICE)))
    }

    pub fn new(data_dir: impl AsRef<Path>, keychain: SharedKeychain) -> CoreResult<Self> {
        let data_dir = data_dir.as_ref();
        fs::create_dir_all(data_dir)?;
        let manager = Self {
            path: data_dir.join("settings.json"),
            keychain,
            session: Mutex::new(SecretKeys::default()),
            keychain_available: AtomicBool::new(true),
        };
        // Probe the keychain once so we know whether to surface the
        // "not persisted" notice.
        if let Err(error) = manager.keychain.get(GEMINI_ACCOUNT) {
            log::warn!("OS keychain unavailable, using session-only keys: {error}");
            manager.keychain_available.store(false, Ordering::SeqCst);
        }
        Ok(manager)
    }

    pub fn settings_path(&self) -> &Path {
        &self.path
    }

    pub fn keychain_available(&self) -> bool {
        self.keychain_available.load(Ordering::SeqCst)
    }

    fn read_stored(&self) -> StoredSettings {
        match fs::read_to_string(&self.path) {
            Ok(text) => match serde_json::from_str::<StoredSettings>(&text) {
                Ok(stored) => stored,
                Err(error) => {
                    log::warn!(
                        "Ignoring malformed settings file {}: {error}",
                        self.path.display()
                    );
                    StoredSettings::default()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => StoredSettings::default(),
            Err(error) => {
                log::warn!(
                    "Unable to read settings file {}: {error}",
                    self.path.display()
                );
                StoredSettings::default()
            }
        }
    }

    fn write_stored(&self, stored: &StoredSettings) -> CoreResult<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_string_pretty(stored)
            .map_err(|error| CoreError::InvalidInput(format!("settings encode: {error}")))?;
        let temp_path = self.path.with_extension("json.tmp");
        fs::write(&temp_path, payload)?;
        match fs::rename(&temp_path, &self.path) {
            Ok(()) => Ok(()),
            Err(_) => {
                // Windows cannot rename over an existing file.
                let _ = fs::remove_file(&self.path);
                fs::rename(&temp_path, &self.path)?;
                Ok(())
            }
        }
    }

    fn read_key(&self, account: &str) -> Option<String> {
        if self.keychain_available() {
            match self.keychain.get(account) {
                Ok(Some(secret)) if !secret.trim().is_empty() => return Some(secret),
                Ok(_) => return None,
                Err(error) => {
                    log::warn!("OS keychain read failed for {account}: {error}");
                    self.keychain_available.store(false, Ordering::SeqCst);
                }
            }
        }
        None
    }

    fn session_key(session: &SecretKeys, account: &str) -> Option<String> {
        match account {
            GEMINI_ACCOUNT => session.gemini_api_key.clone(),
            TYPESAFE_ACCOUNT => session.typesafe_api_key.clone(),
            _ => None,
        }
    }

    fn set_session_key(session: &mut SecretKeys, account: &str, value: Option<String>) {
        match account {
            GEMINI_ACCOUNT => session.gemini_api_key = value,
            TYPESAFE_ACCOUNT => session.typesafe_api_key = value,
            _ => {}
        }
    }

    /// Load secrets for AI calls. Keychain values take priority; session keys
    /// are used when the keychain is unavailable.
    pub fn load_secrets(&self) -> SecretKeys {
        let session = self.session.lock().unwrap().clone();
        let gemini = self
            .read_key(GEMINI_ACCOUNT)
            .or_else(|| Self::session_key(&session, GEMINI_ACCOUNT));
        let typesafe = self
            .read_key(TYPESAFE_ACCOUNT)
            .or_else(|| Self::session_key(&session, TYPESAFE_ACCOUNT));
        SecretKeys::new(gemini, typesafe)
    }

    pub fn config(&self) -> AiConfig {
        self.read_stored().config
    }

    pub fn get_settings(&self) -> SettingsView {
        let stored = self.read_stored();
        let secrets = self.load_secrets();
        SettingsView {
            config: stored.config,
            has_gemini_api_key: secrets.has_gemini(),
            has_typesafe_api_key: secrets.has_typesafe(),
            keychain_available: self.keychain_available(),
        }
    }

    fn apply_key(&self, account: &str, new_value: Option<String>, clear: bool) -> CoreResult<()> {
        let mut session = self.session.lock().unwrap();
        if clear {
            if self.keychain_available() {
                if let Err(error) = self.keychain.delete(account) {
                    log::warn!("OS keychain delete failed for {account}: {error}");
                    self.keychain_available.store(false, Ordering::SeqCst);
                }
            }
            Self::set_session_key(&mut session, account, None);
            return Ok(());
        }
        let Some(value) = new_value else {
            return Ok(());
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        if self.keychain_available() {
            match self.keychain.set(account, trimmed) {
                Ok(()) => {
                    Self::set_session_key(&mut session, account, None);
                    return Ok(());
                }
                Err(error) => {
                    log::warn!(
                        "OS keychain write failed for {account}, keeping key for this session only: {error}"
                    );
                    self.keychain_available.store(false, Ordering::SeqCst);
                }
            }
        }
        Self::set_session_key(&mut session, account, Some(trimmed.to_string()));
        Ok(())
    }

    /// Persist non-secret config and update secrets.
    ///
    /// - `gemini_api_key` / `typesafe_api_key`: `Some(non-empty)` replaces the
    ///   stored key; `None` or blank leaves it unchanged.
    /// - `clear_*`: remove the key (takes precedence over replacement).
    pub fn save_settings(
        &self,
        config: AiConfig,
        gemini_api_key: Option<String>,
        typesafe_api_key: Option<String>,
        clear_gemini_api_key: bool,
        clear_typesafe_api_key: bool,
    ) -> CoreResult<SettingsView> {
        config.validate()?;
        self.write_stored(&StoredSettings {
            config: config.clone(),
        })?;
        self.apply_key(GEMINI_ACCOUNT, gemini_api_key, clear_gemini_api_key)?;
        self.apply_key(TYPESAFE_ACCOUNT, typesafe_api_key, clear_typesafe_api_key)?;
        Ok(self.get_settings())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::KeychainBackend;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct FakeKeychain {
        values: StdMutex<HashMap<String, String>>,
        fail_get: AtomicBool,
        fail_set: AtomicBool,
    }

    impl FakeKeychain {
        fn with_value(account: &str, value: &str) -> Self {
            let fake = Self::default();
            fake.values
                .lock()
                .unwrap()
                .insert(account.to_string(), value.to_string());
            fake
        }
    }

    impl KeychainBackend for FakeKeychain {
        fn get(&self, account: &str) -> Result<Option<String>, String> {
            if self.fail_get.load(Ordering::SeqCst) {
                return Err("keychain unavailable".to_string());
            }
            Ok(self.values.lock().unwrap().get(account).cloned())
        }

        fn set(&self, account: &str, secret: &str) -> Result<(), String> {
            if self.fail_set.load(Ordering::SeqCst) {
                return Err("keychain locked".to_string());
            }
            self.values
                .lock()
                .unwrap()
                .insert(account.to_string(), secret.to_string());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.values.lock().unwrap().remove(account);
            Ok(())
        }
    }

    #[test]
    fn defaults_and_round_trip_without_secrets_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(FakeKeychain::default());
        let manager = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        let view = manager.get_settings();
        assert_eq!(view.config, AiConfig::default());
        assert!(!view.has_gemini_api_key);
        assert!(!view.has_typesafe_api_key);
        assert!(view.keychain_available);

        let config = AiConfig {
            gemini_model: "custom-model".to_string(),
            ..AiConfig::default()
        };
        let saved = manager
            .save_settings(
                config.clone(),
                Some("  gem-secret  ".to_string()),
                Some("ts-secret".to_string()),
                false,
                false,
            )
            .unwrap();
        assert_eq!(saved.config, config);
        assert!(saved.has_gemini_api_key);
        assert!(saved.has_typesafe_api_key);
        assert!(saved.keychain_available);

        let file_text = fs::read_to_string(manager.settings_path()).unwrap();
        assert!(file_text.contains("custom-model"));
        assert!(!file_text.contains("gem-secret"));
        assert!(!file_text.contains("ts-secret"));
        assert_eq!(
            fake.values
                .lock()
                .unwrap()
                .get(GEMINI_ACCOUNT)
                .map(String::as_str),
            Some("gem-secret")
        );
        assert_eq!(
            fake.values
                .lock()
                .unwrap()
                .get(TYPESAFE_ACCOUNT)
                .map(String::as_str),
            Some("ts-secret")
        );

        let reopened = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        let view = reopened.get_settings();
        assert_eq!(view.config.gemini_model, "custom-model");
        assert!(view.has_gemini_api_key);
        assert!(view.has_typesafe_api_key);
        let secrets = reopened.load_secrets();
        assert_eq!(secrets.gemini_api_key.as_deref(), Some("gem-secret"));
        assert_eq!(secrets.typesafe_api_key.as_deref(), Some("ts-secret"));
    }

    #[test]
    fn blank_key_leaves_existing_and_clear_removes() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(FakeKeychain::with_value(GEMINI_ACCOUNT, "old-gem"));
        let manager = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        let saved = manager
            .save_settings(
                AiConfig::default(),
                Some("   ".to_string()),
                None,
                false,
                false,
            )
            .unwrap();
        assert!(saved.has_gemini_api_key);
        assert_eq!(
            fake.values
                .lock()
                .unwrap()
                .get(GEMINI_ACCOUNT)
                .map(String::as_str),
            Some("old-gem")
        );

        let cleared = manager
            .save_settings(AiConfig::default(), None, None, true, false)
            .unwrap();
        assert!(!cleared.has_gemini_api_key);
        assert!(fake.values.lock().unwrap().get(GEMINI_ACCOUNT).is_none());
    }

    #[test]
    fn unavailable_keychain_falls_back_to_session_keys() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(FakeKeychain::default());
        fake.fail_get.store(true, Ordering::SeqCst);
        let manager = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        let initial = manager.get_settings();
        assert!(!initial.keychain_available);
        assert!(!initial.has_gemini_api_key);

        let saved = manager
            .save_settings(
                AiConfig::default(),
                Some("session-gem".to_string()),
                Some("session-ts".to_string()),
                false,
                false,
            )
            .unwrap();
        assert!(!saved.keychain_available);
        assert!(saved.has_gemini_api_key);
        assert!(saved.has_typesafe_api_key);
        let secrets = manager.load_secrets();
        assert_eq!(secrets.gemini_api_key.as_deref(), Some("session-gem"));
        assert_eq!(secrets.typesafe_api_key.as_deref(), Some("session-ts"));
        assert!(fake.values.lock().unwrap().is_empty());

        // A fresh manager (new session) does not see session-only keys.
        let reopened = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        assert!(!reopened.get_settings().has_gemini_api_key);
    }

    #[test]
    fn keychain_write_failure_degrades_to_session() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(FakeKeychain::default());
        fake.fail_set.store(true, Ordering::SeqCst);
        let manager = SettingsManager::new(dir.path(), fake.clone()).unwrap();
        assert!(manager.keychain_available());
        let saved = manager
            .save_settings(
                AiConfig::default(),
                Some("gem".to_string()),
                None,
                false,
                false,
            )
            .unwrap();
        assert!(!saved.keychain_available);
        assert!(saved.has_gemini_api_key);
        assert_eq!(
            manager.load_secrets().gemini_api_key.as_deref(),
            Some("gem")
        );
    }

    #[test]
    fn rejects_invalid_config_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Arc::new(FakeKeychain::default());
        let manager = SettingsManager::new(dir.path(), fake).unwrap();
        let config = AiConfig {
            embedding_dimensions: 0,
            ..AiConfig::default()
        };
        assert!(manager
            .save_settings(config, Some("gem".to_string()), None, false, false)
            .is_err());
        assert!(!manager.settings_path().exists());
        assert!(!manager.get_settings().has_gemini_api_key);
    }

    #[test]
    fn malformed_settings_file_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.json"), "{ not json").unwrap();
        let fake = Arc::new(FakeKeychain::default());
        let manager = SettingsManager::new(dir.path(), fake).unwrap();
        assert_eq!(manager.get_settings().config, AiConfig::default());
    }
}
