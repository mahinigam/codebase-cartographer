import React, { useEffect, useState } from "react";
import { CheckCircle2, KeyRound, Loader2, Settings, ShieldAlert, X, XCircle } from "lucide-react";
import {
  AiConfig,
  DecisionProviderSetting,
  SettingsView,
  TestConnectionResult,
  getSettings,
  saveSettings,
  testAiConnection,
} from "../lib/api";

type Props = {
  open: boolean;
  onClose: () => void;
  onSaved?: (settings: SettingsView) => void;
  onToast?: (message: string, type?: "error" | "success" | "info") => void;
};

const DECISION_PROVIDER_OPTIONS: Array<{
  value: DecisionProviderSetting;
  label: string;
}> = [
  { value: "auto", label: "Auto (Jev when key is set, otherwise Gemini Decision)" },
  { value: "jev", label: "TypeSafe Jev" },
  { value: "gemini_decision", label: "Gemini Decision API (alternative to Jev)" },
  { value: "none", label: "Off (deterministic heuristics only)" },
];

export function SettingsModal({ open, onClose, onSaved, onToast }: Props) {
  const [settings, setSettings] = useState<SettingsView | null>(null);
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [geminiKey, setGeminiKey] = useState("");
  const [typesafeKey, setTypesafeKey] = useState("");
  const [clearGemini, setClearGemini] = useState(false);
  const [clearTypesafe, setClearTypesafe] = useState(false);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<TestConnectionResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setTestResult(null);
    setGeminiKey("");
    setTypesafeKey("");
    setClearGemini(false);
    setClearTypesafe(false);
    getSettings()
      .then((view) => {
        if (cancelled) return;
        setSettings(view);
        setConfig(view.config);
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        setError(err instanceof Error ? err.message : "Unable to load settings");
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  if (!open) return null;

  function updateConfig(patch: Partial<AiConfig>) {
    setConfig((prev) => (prev ? { ...prev, ...patch } : prev));
  }

  async function handleSave() {
    if (!config) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await saveSettings({
        config,
        geminiApiKey: geminiKey.trim() ? geminiKey.trim() : undefined,
        typesafeApiKey: typesafeKey.trim() ? typesafeKey.trim() : undefined,
        clearGeminiApiKey: clearGemini,
        clearTypesafeApiKey: clearTypesafe,
      });
      setSettings(saved);
      setConfig(saved.config);
      setGeminiKey("");
      setTypesafeKey("");
      setClearGemini(false);
      setClearTypesafe(false);
      onSaved?.(saved);
      onToast?.("Settings saved.", "success");
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : "Unable to save settings";
      setError(message);
      onToast?.(message, "error");
    } finally {
      setSaving(false);
    }
  }

  async function handleTest() {
    if (!config) return;
    setTesting(true);
    setTestResult(null);
    setError(null);
    try {
      const result = await testAiConnection({
        config,
        geminiApiKey: geminiKey.trim() ? geminiKey.trim() : undefined,
        typesafeApiKey: typesafeKey.trim() ? typesafeKey.trim() : undefined,
      });
      setTestResult(result);
    } catch (err: unknown) {
      const message = err instanceof Error ? err.message : "Connection test failed";
      setTestResult({ ok: false, message, models: [] });
    } finally {
      setTesting(false);
    }
  }

  const geminiSaved = Boolean(settings?.has_gemini_api_key) && !clearGemini;
  const typesafeSaved = Boolean(settings?.has_typesafe_api_key) && !clearTypesafe;

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        className="modal-card settings-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Settings"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title">
            <Settings size={18} className="modal-title-icon" />
            <h2>Settings</h2>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={onClose}
            aria-label="Close settings"
          >
            <X size={16} />
          </button>
        </div>

        <div className="settings-body">
          {loading && (
            <div className="settings-loading" role="status">
              <Loader2 size={16} className="spin" /> Loading settings…
            </div>
          )}

          {!loading && settings && !settings.keychain_available && (
            <div className="settings-banner warning" role="alert">
              <ShieldAlert size={16} />
              <span>
                OS keychain unavailable — keys are kept for this session only and
                will not persist after you quit.
              </span>
            </div>
          )}

          {!loading && config && (
            <>
              <p className="settings-note">
                AI is optional. Without keys, scanning, risk scoring, impact
                analysis, and Ask answers all work offline with deterministic
                results. Keys are stored in your OS keychain and never written to
                disk.
              </p>

              <section className="settings-section" aria-label="Gemini">
                <h3>
                  <KeyRound size={14} /> Gemini
                </h3>
                <label className="settings-field">
                  <span>Gemini API key</span>
                  <input
                    type="password"
                    aria-label="Gemini API key"
                    autoComplete="off"
                    value={geminiKey}
                    onChange={(event) => {
                      const next = event.target.value;
                      setGeminiKey(next);
                      if (next.trim()) setClearGemini(false);
                    }}
                    placeholder={
                      geminiSaved
                        ? "Saved in keychain — leave blank to keep"
                        : "Paste your Gemini API key"
                    }
                  />
                </label>
                <div className="settings-key-status">
                  <span className={geminiSaved ? "key-present" : "key-absent"}>
                    {geminiSaved
                      ? "Gemini key saved"
                      : clearGemini
                        ? "Gemini key will be cleared on save"
                        : "No Gemini key saved"}
                  </span>
                  {settings?.has_gemini_api_key && !clearGemini && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => {
                        setClearGemini(true);
                        setGeminiKey("");
                      }}
                    >
                      Clear saved key
                    </button>
                  )}
                  {clearGemini && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => setClearGemini(false)}
                    >
                      Undo
                    </button>
                  )}
                </div>
                <div className="settings-grid">
                  <label className="settings-field">
                    <span>Gemini model</span>
                    <input
                      type="text"
                      aria-label="Gemini model"
                      value={config.gemini_model}
                      onChange={(event) =>
                        updateConfig({ gemini_model: event.target.value })
                      }
                    />
                  </label>
                  <label className="settings-field">
                    <span>Gemini embedding model</span>
                    <input
                      type="text"
                      aria-label="Gemini embedding model"
                      value={config.gemini_embedding_model}
                      onChange={(event) =>
                        updateConfig({ gemini_embedding_model: event.target.value })
                      }
                    />
                  </label>
                </div>
                <label className="settings-field">
                  <span>LLM provider for Ask &amp; summaries</span>
                  <select
                    aria-label="LLM provider"
                    value={config.llm_provider}
                    onChange={(event) =>
                      updateConfig({ llm_provider: event.target.value })
                    }
                  >
                    <option value="gemini">Gemini</option>
                    <option value="ollama">Ollama (local)</option>
                    <option value="none">Off (offline answers only)</option>
                  </select>
                </label>
              </section>

              <section className="settings-section" aria-label="TypeSafe Jev">
                <h3>
                  <KeyRound size={14} /> TypeSafe Jev
                </h3>
                <label className="settings-field">
                  <span>TypeSafe API key</span>
                  <input
                    type="password"
                    aria-label="TypeSafe API key"
                    autoComplete="off"
                    value={typesafeKey}
                    onChange={(event) => {
                      const next = event.target.value;
                      setTypesafeKey(next);
                      if (next.trim()) setClearTypesafe(false);
                    }}
                    placeholder={
                      typesafeSaved
                        ? "Saved in keychain — leave blank to keep"
                        : "Paste your TypeSafe API key"
                    }
                  />
                </label>
                <div className="settings-key-status">
                  <span className={typesafeSaved ? "key-present" : "key-absent"}>
                    {typesafeSaved
                      ? "TypeSafe key saved"
                      : clearTypesafe
                        ? "TypeSafe key will be cleared on save"
                        : "No TypeSafe key saved"}
                  </span>
                  {settings?.has_typesafe_api_key && !clearTypesafe && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => {
                        setClearTypesafe(true);
                        setTypesafeKey("");
                      }}
                    >
                      Clear saved key
                    </button>
                  )}
                  {clearTypesafe && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => setClearTypesafe(false)}
                    >
                      Undo
                    </button>
                  )}
                </div>
                <div className="settings-grid">
                  <label className="settings-field">
                    <span>Jev model</span>
                    <input
                      type="text"
                      aria-label="Jev model"
                      value={config.jev_model}
                      onChange={(event) =>
                        updateConfig({ jev_model: event.target.value })
                      }
                    />
                  </label>
                  <label className="settings-field">
                    <span>Max Jev calls per scan (0 = unlimited)</span>
                    <input
                      type="number"
                      min={0}
                      aria-label="Max Jev calls per scan"
                      value={config.jev_max_calls_per_scan}
                      onChange={(event) =>
                        updateConfig({
                          jev_max_calls_per_scan: Math.max(
                            0,
                            Number(event.target.value) || 0
                          ),
                        })
                      }
                    />
                  </label>
                </div>
              </section>

              <section className="settings-section" aria-label="Decision model">
                <h3>Decision model</h3>
                <label className="settings-field">
                  <span>Decision provider</span>
                  <select
                    aria-label="Decision provider"
                    value={config.decision_provider}
                    onChange={(event) =>
                      updateConfig({
                        decision_provider: event.target
                          .value as DecisionProviderSetting,
                      })
                    }
                  >
                    {DECISION_PROVIDER_OPTIONS.map((option) => (
                      <option key={option.value} value={option.value}>
                        {option.label}
                      </option>
                    ))}
                  </select>
                </label>
                <p className="settings-hint">
                  Gemini Decision runs the same 10 decision bonds as Jev using
                  your Gemini key and the{" "}
                  <code>{config.gemini_decision_model}</code> API, so you can use
                  Gemini instead of TypeSafe.
                </p>
                <div className="settings-grid">
                  <label className="settings-field">
                    <span>Gemini Decision model</span>
                    <select
                      aria-label="Gemini Decision model"
                      value={config.gemini_decision_model}
                      onChange={(event) =>
                        updateConfig({
                          gemini_decision_model: event.target.value,
                        })
                      }
                    >
                      <option value="gemini-decision-2">gemini-decision-2</option>
                      <option value="gemini-decision-1">gemini-decision-1</option>
                    </select>
                  </label>
                </div>
              </section>

              {error && (
                <div className="settings-banner error" role="alert">
                  <XCircle size={16} />
                  <span>{error}</span>
                </div>
              )}

              {testResult && (
                <div
                  className={`settings-test-result ${testResult.ok ? "ok" : "error"}`}
                  role="status"
                >
                  {testResult.ok ? (
                    <CheckCircle2 size={16} />
                  ) : (
                    <XCircle size={16} />
                  )}
                  <span>{testResult.message}</span>
                </div>
              )}
            </>
          )}

          {!loading && !config && error && (
            <div className="settings-banner error" role="alert">
              <XCircle size={16} />
              <span>{error}</span>
            </div>
          )}
        </div>

        <div className="modal-actions">
          <button
            type="button"
            className="btn-secondary"
            onClick={handleTest}
            disabled={!config || testing || saving}
          >
            {testing ? <Loader2 size={14} className="spin" /> : null}
            {testing ? "Testing…" : "Test connection"}
          </button>
          <div className="modal-actions-spacer" />
          <button type="button" className="btn-secondary" onClick={onClose}>
            Close
          </button>
          <button
            type="button"
            className="btn-primary"
            onClick={handleSave}
            disabled={!config || saving || loading}
          >
            {saving ? <Loader2 size={14} className="spin" /> : null}
            {saving ? "Saving…" : "Save settings"}
          </button>
        </div>
      </div>
    </div>
  );
}
