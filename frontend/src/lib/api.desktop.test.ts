import { describe, it, expect, vi, beforeEach } from "vitest";

const mocks = vi.hoisted(() => ({
  isDesktop: vi.fn(),
  invokeDesktop: vi.fn(),
  listenDesktop: vi.fn(),
  listenForFileDrop: vi.fn(),
}));

vi.mock("./transport", () => ({
  isDesktop: (...args: unknown[]) => mocks.isDesktop(...args),
  invokeDesktop: (...args: unknown[]) => mocks.invokeDesktop(...args),
  listenDesktop: (...args: unknown[]) => mocks.listenDesktop(...args),
  listenForFileDrop: (...args: unknown[]) => mocks.listenForFileDrop(...args),
}));

import * as api from "./api";

describe("desktop API transport", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.isDesktop.mockReturnValue(true);
    mocks.invokeDesktop.mockResolvedValue({ ok: true });
  });

  it("routes every repository query through IPC with camelCase args", async () => {
    await api.scanRepo("/repo", true, false);
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("scan_repo", {
      path: "/repo",
      summarize: true,
      incremental: false,
    });

    await api.getRepositories();
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_repositories");

    await api.deleteRepository("/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("delete_repository", {
      repoPath: "/repo",
    });

    await api.getFiles();
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_files", {
      repoPath: null,
    });

    await api.getFiles("/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_files", {
      repoPath: "/repo",
    });

    await api.getOverview("/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_overview", {
      repoPath: "/repo",
    });

    await api.getGraph("/repo", 50, "src");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_graph", {
      repoPath: "/repo",
      limit: 50,
      pathPrefix: "src",
    });

    await api.getGraph();
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_graph", {
      repoPath: null,
      limit: 80,
      pathPrefix: null,
    });

    await api.askQuestion("why?", "/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("ask_question", {
      question: "why?",
      repoPath: "/repo",
    });

    await api.searchFiles("auth", "/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("search_files", {
      query: "auth",
      repoPath: "/repo",
    });

    await api.analyzeImpact("a.py", 4, "/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("analyze_impact", {
      path: "a.py",
      depth: 4,
      repoPath: "/repo",
    });

    await api.getFileDetail("a.py", "/repo");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_file_detail", {
      path: "a.py",
      repoPath: "/repo",
    });

    await api.generateSummaries("/repo", 10);
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith(
      "generate_summaries",
      {
        repoPath: "/repo",
        maxFiles: 10,
      }
    );
  });

  it("routes settings, folder, and reveal commands through IPC", async () => {
    await api.getSettings();
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("get_settings");

    const config = {} as api.AiConfig;
    await api.saveSettings({
      config,
      geminiApiKey: "g",
      typesafeApiKey: "t",
      clearGeminiApiKey: true,
      clearTypesafeApiKey: false,
    });
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("save_settings", {
      config,
      geminiApiKey: "g",
      typesafeApiKey: "t",
      clearGeminiApiKey: true,
      clearTypesafeApiKey: false,
    });

    await api.saveSettings({ config });
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("save_settings", {
      config,
      geminiApiKey: null,
      typesafeApiKey: null,
      clearGeminiApiKey: false,
      clearTypesafeApiKey: false,
    });

    await api.testAiConnection({ config, geminiApiKey: "g" });
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("test_connection", {
      config,
      geminiApiKey: "g",
      typesafeApiKey: null,
    });

    await api.testAiConnection();
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("test_connection", {
      config: null,
      geminiApiKey: null,
      typesafeApiKey: null,
    });

    mocks.invokeDesktop.mockResolvedValueOnce("/picked");
    await expect(api.pickFolder()).resolves.toBe("/picked");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("pick_folder");

    await api.revealInFolder("/picked");
    expect(mocks.invokeDesktop).toHaveBeenLastCalledWith("reveal_in_folder", {
      path: "/picked",
    });
  });

  it("subscribes to progress and file drop events", async () => {
    mocks.listenDesktop.mockResolvedValueOnce(() => {});
    await api.subscribeScanProgress(() => {});
    expect(mocks.listenDesktop).toHaveBeenCalledWith(
      "scan-progress",
      expect.any(Function)
    );

    mocks.listenForFileDrop.mockResolvedValueOnce(() => {});
    await api.subscribeFileDrop({ onDrop: () => {} });
    expect(mocks.listenForFileDrop).toHaveBeenCalled();

    mocks.listenDesktop.mockRejectedValueOnce(new Error("no listener"));
    const unlisten = await api.subscribeScanProgress(() => {});
    expect(unlisten()).toBeUndefined();

    mocks.listenForFileDrop.mockRejectedValueOnce(new Error("no drop"));
    const unlistenDrop = await api.subscribeFileDrop({});
    expect(unlistenDrop()).toBeUndefined();
  });

  it("disables desktop-only helpers outside Tauri", async () => {
    mocks.isDesktop.mockReturnValue(false);
    await expect(api.getSettings()).rejects.toThrow(
      "Settings are only available in the desktop app."
    );
    await expect(api.saveSettings({ config: {} as api.AiConfig })).rejects.toThrow(
      "Settings are only available in the desktop app."
    );
    await expect(api.testAiConnection()).rejects.toThrow(
      "Settings are only available in the desktop app."
    );
    await expect(api.pickFolder()).resolves.toBeNull();
    await expect(api.revealInFolder("/x")).resolves.toBeUndefined();
    const progressUnlisten = await api.subscribeScanProgress(() => {});
    expect(progressUnlisten()).toBeUndefined();
    const dropUnlisten = await api.subscribeFileDrop({});
    expect(dropUnlisten()).toBeUndefined();
  });
});
