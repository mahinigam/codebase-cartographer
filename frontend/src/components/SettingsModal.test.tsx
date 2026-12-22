import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import React from "react";
import * as api from "../lib/api";
import { SettingsModal } from "./SettingsModal";

vi.mock("../lib/api", () => ({
  getSettings: vi.fn(),
  saveSettings: vi.fn(),
  testAiConnection: vi.fn(),
}));

const baseConfig: api.AiConfig = {
  llm_provider: "gemini",
  fallback_llm_provider: "ollama",
  gemini_base_url: "https://generativelanguage.googleapis.com",
  gemini_model: "gemini-3.5-flash-lite",
  gemini_embedding_model: "gemini-embedding-001",
  embedding_dimensions: 768,
  ollama_base_url: "http://localhost:11434",
  ollama_model: "qwen2.5-coder:7b",
  ollama_embedding_model: "nomic-embed-text",
  embedding_provider: "gemini",
  fallback_embedding_provider: "ollama",
  decision_provider: "auto",
  jev_base_url: "https://api.typesafe.ai",
  jev_model: "jev-latest",
  jev_enabled: true,
  jev_max_calls_per_scan: 500,
  jev_batch_concurrency: 5,
  gemini_decision_model: "gemini-decision-2",
  summary_max_files: 120,
  summary_max_chars: 4000,
  scan_max_files: 10000,
  scan_max_repositories: 25,
  scan_max_file_bytes: 500000,
};

function makeSettings(overrides: Partial<api.SettingsView> = {}): api.SettingsView {
  return {
    config: baseConfig,
    has_gemini_api_key: false,
    has_typesafe_api_key: false,
    keychain_available: true,
    ...overrides,
  };
}

describe("SettingsModal", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(api.getSettings).mockResolvedValue(makeSettings());
  });

  it("renders nothing when closed", () => {
    const { container } = render(<SettingsModal open={false} onClose={vi.fn()} />);
    expect(container.firstChild).toBeNull();
    expect(api.getSettings).not.toHaveBeenCalled();
  });

  it("loads settings, edits config and keys, and saves", async () => {
    const onSaved = vi.fn();
    const onToast = vi.fn();
    const saved = makeSettings({
      config: { ...baseConfig, decision_provider: "gemini_decision" },
      has_gemini_api_key: true,
      has_typesafe_api_key: true,
    });
    vi.mocked(api.saveSettings).mockResolvedValue(saved);
    vi.mocked(api.getSettings).mockResolvedValue(
      makeSettings({ has_gemini_api_key: true, has_typesafe_api_key: true })
    );

    render(
      <SettingsModal open onClose={vi.fn()} onSaved={onSaved} onToast={onToast} />
    );

    expect(screen.getByText("Loading settings…")).toBeTruthy();
    expect(await screen.findByLabelText("Gemini API key")).toBeTruthy();
    expect(screen.getByText(/AI is optional/)).toBeTruthy();
    expect(screen.getByText("Gemini key saved")).toBeTruthy();
    expect(screen.getByText("TypeSafe key saved")).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Gemini API key"), {
      target: { value: "  new-gem  " },
    });
    fireEvent.change(screen.getByLabelText("TypeSafe API key"), {
      target: { value: "new-ts" },
    });
    fireEvent.change(screen.getByLabelText("Gemini model"), {
      target: { value: "gemini-custom" },
    });
    fireEvent.change(screen.getByLabelText("Gemini embedding model"), {
      target: { value: "embed-custom" },
    });
    fireEvent.change(screen.getByLabelText("LLM provider"), {
      target: { value: "none" },
    });
    fireEvent.change(screen.getByLabelText("Jev model"), {
      target: { value: "jev-custom" },
    });
    fireEvent.change(screen.getByLabelText("Max Jev calls per scan"), {
      target: { value: "0" },
    });
    fireEvent.change(screen.getByLabelText("Decision provider"), {
      target: { value: "gemini_decision" },
    });
    fireEvent.change(screen.getByLabelText("Gemini Decision model"), {
      target: { value: "gemini-decision-1" },
    });

    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));

    await waitFor(() => expect(api.saveSettings).toHaveBeenCalledTimes(1));
    expect(api.saveSettings).toHaveBeenCalledWith({
      config: {
        ...baseConfig,
        gemini_model: "gemini-custom",
        gemini_embedding_model: "embed-custom",
        llm_provider: "none",
        jev_model: "jev-custom",
        jev_max_calls_per_scan: 0,
        decision_provider: "gemini_decision",
        gemini_decision_model: "gemini-decision-1",
      },
      geminiApiKey: "new-gem",
      typesafeApiKey: "new-ts",
      clearGeminiApiKey: false,
      clearTypesafeApiKey: false,
    });
    expect(onSaved).toHaveBeenCalledWith(saved);
    expect(onToast).toHaveBeenCalledWith("Settings saved.", "success");
    expect((screen.getByLabelText("Gemini API key") as HTMLInputElement).value).toBe("");
  });

  it("supports clearing saved keys and undo", async () => {
    vi.mocked(api.getSettings).mockResolvedValue(
      makeSettings({ has_gemini_api_key: true, has_typesafe_api_key: true })
    );
    vi.mocked(api.saveSettings).mockResolvedValue(
      makeSettings({ has_gemini_api_key: false, has_typesafe_api_key: false })
    );
    render(<SettingsModal open onClose={vi.fn()} />);
    await screen.findByLabelText("Gemini API key");

    const clearButtons = screen.getAllByRole("button", { name: "Clear saved key" });
    fireEvent.click(clearButtons[0]);
    expect(screen.getByText("Gemini key will be cleared on save")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.getByText("Gemini key saved")).toBeTruthy();

    fireEvent.click(screen.getAllByRole("button", { name: "Clear saved key" })[0]);
    fireEvent.click(screen.getByRole("button", { name: "Clear saved key" }));
    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() => expect(api.saveSettings).toHaveBeenCalled());
    expect(api.saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        clearGeminiApiKey: true,
        clearTypesafeApiKey: true,
        geminiApiKey: undefined,
        typesafeApiKey: undefined,
      })
    );
  });

  it("shows the keychain warning and offline note", async () => {
    vi.mocked(api.getSettings).mockResolvedValue(
      makeSettings({ keychain_available: false })
    );
    render(<SettingsModal open onClose={vi.fn()} />);
    expect(
      await screen.findByText(/OS keychain unavailable/)
    ).toBeTruthy();
    expect(screen.getByText("No Gemini key saved")).toBeTruthy();
    expect(screen.getByText("No TypeSafe key saved")).toBeTruthy();
  });

  it("tests the connection with typed keys and shows success or failure", async () => {
    vi.mocked(api.testAiConnection)
      .mockResolvedValueOnce({
        ok: true,
        message: "Connection successful. Verified: gemini-3.5-flash-lite.",
        models: ["gemini-3.5-flash-lite"],
      })
      .mockResolvedValueOnce({ ok: false, message: "Bad key", models: [] })
      .mockRejectedValueOnce(new Error("IPC failure"));

    render(<SettingsModal open onClose={vi.fn()} />);
    await screen.findByLabelText("Gemini API key");
    fireEvent.change(screen.getByLabelText("Gemini API key"), {
      target: { value: "gem" },
    });
    fireEvent.change(screen.getByLabelText("TypeSafe API key"), {
      target: { value: "ts" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText(/Connection successful/)).toBeTruthy();
    expect(api.testAiConnection).toHaveBeenLastCalledWith(
      expect.objectContaining({ geminiApiKey: "gem", typesafeApiKey: "ts" })
    );

    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("Bad key")).toBeTruthy();
    expect(document.querySelector(".settings-test-result.error")).not.toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    expect(await screen.findByText("IPC failure")).toBeTruthy();
  });

  it("reports load and save failures", async () => {
    const onToast = vi.fn();
    vi.mocked(api.getSettings).mockRejectedValueOnce("load failed");
    const { rerender } = render(
      <SettingsModal open onClose={vi.fn()} onToast={onToast} />
    );
    expect(await screen.findByText("Unable to load settings")).toBeTruthy();

    vi.mocked(api.getSettings).mockResolvedValue(makeSettings());
    rerender(<SettingsModal open onClose={vi.fn()} onToast={onToast} />);
    // Reopen to trigger the load effect again.
    rerender(<SettingsModal open={false} onClose={vi.fn()} onToast={onToast} />);
    rerender(<SettingsModal open onClose={vi.fn()} onToast={onToast} />);
    await screen.findByLabelText("Gemini API key");

    vi.mocked(api.saveSettings).mockRejectedValueOnce(new Error("disk full"));
    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    expect(await screen.findByText("disk full")).toBeTruthy();
    expect(onToast).toHaveBeenCalledWith("disk full", "error");

    vi.mocked(api.saveSettings).mockRejectedValueOnce("string failure");
    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() =>
      expect(screen.getByText("Unable to save settings")).toBeTruthy()
    );
  });

  it("closes from the overlay, close button, and header button without closing on card clicks", async () => {
    const onClose = vi.fn();
    render(<SettingsModal open onClose={onClose} />);
    await screen.findByLabelText("Gemini API key");

    fireEvent.click(screen.getByRole("dialog"));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Close settings" }));
    expect(onClose).toHaveBeenCalledTimes(2);
    fireEvent.click(document.querySelector(".modal-overlay")!);
    expect(onClose).toHaveBeenCalledTimes(3);
  });

  it("disables actions while settings are unavailable", async () => {
    vi.mocked(api.getSettings).mockImplementation(
      () => new Promise(() => {})
    );
    render(<SettingsModal open onClose={vi.fn()} />);
    expect(screen.getByText("Loading settings…")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Save settings" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Test connection" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("cancels pending key clear when the user types a replacement key", async () => {
    vi.mocked(api.getSettings).mockResolvedValue(
      makeSettings({ has_gemini_api_key: true, has_typesafe_api_key: true })
    );
    vi.mocked(api.saveSettings).mockResolvedValue(
      makeSettings({ has_gemini_api_key: true, has_typesafe_api_key: true })
    );
    render(<SettingsModal open onClose={vi.fn()} />);
    await screen.findByText("Gemini key saved");

    const clearButtons = screen.getAllByRole("button", { name: "Clear saved key" });
    fireEvent.click(clearButtons[0]);
    fireEvent.click(clearButtons[1]);
    expect(screen.getByText("Gemini key will be cleared on save")).toBeTruthy();
    expect(screen.getByText("TypeSafe key will be cleared on save")).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Gemini API key"), {
      target: { value: "new-gem-key" },
    });
    fireEvent.change(screen.getByLabelText("TypeSafe API key"), {
      target: { value: "new-ts-key" },
    });
    expect(screen.getByText("Gemini key saved")).toBeTruthy();
    expect(screen.getByText("TypeSafe key saved")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await waitFor(() =>
      expect(api.saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          geminiApiKey: "new-gem-key",
          typesafeApiKey: "new-ts-key",
          clearGeminiApiKey: false,
          clearTypesafeApiKey: false,
        })
      )
    );
  });
});
