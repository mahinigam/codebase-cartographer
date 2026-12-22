import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import React from "react";
import CartographerApp from "./CartographerApp";
import * as api from "../lib/api";
import type { FileDropHandlers, ScanProgressEvent } from "../lib/transport";

const mocks = vi.hoisted(() => ({
  isDesktop: vi.fn(() => true),
}));

vi.mock("../lib/transport", () => ({
  isDesktop: () => mocks.isDesktop(),
}));

vi.mock("../lib/api", () => {
  class ApiNetworkError extends Error {
    constructor(message: string) {
      super(message);
      this.name = "ApiNetworkError";
    }
  }
  return {
    ApiNetworkError,
    getRepositories: vi.fn(),
    scanRepo: vi.fn(),
    getOverview: vi.fn(),
    getGraph: vi.fn(),
    getFiles: vi.fn(),
    askQuestion: vi.fn(),
    analyzeImpact: vi.fn(),
    getFileDetail: vi.fn(),
    generateSummaries: vi.fn(),
    deleteRepository: vi.fn(),
    getSettings: vi.fn(),
    saveSettings: vi.fn(),
    testAiConnection: vi.fn(),
    pickFolder: vi.fn(),
    revealInFolder: vi.fn(),
    subscribeScanProgress: vi.fn(),
    subscribeFileDrop: vi.fn(),
  };
});

vi.mock("../components/WorkspaceTopbar", () => ({
  WorkspaceTopbar: (props: any) => (
    <div data-testid="topbar">
      <span>{props.repoName}</span>
      <span>{props.isScanning ? "Scanning…" : "Ready"}</span>
      {props.onOpenSettings && (
        <button data-testid="topbar-settings" onClick={props.onOpenSettings}>
          Settings
        </button>
      )}
    </div>
  ),
}));
vi.mock("../components/RepositoryExplorer", () => ({
  RepositoryExplorer: (props: any) => (
    <div>
      <button data-testid="repo-change" onClick={() => props.onRepoChange("/missing")}>
        change
      </button>
      <button data-testid="repo-change-second" onClick={() => props.onRepoChange("/test/repo-2")}>
        change-second
      </button>
      <button data-testid="explorer-select-file" onClick={() => props.onSelectFile("src/app.ts")}>
        select-file
      </button>
      <button data-testid="rescan" onClick={props.onRescan}>
        rescan
      </button>
      {props.onRevealRepo && (
        <button
          data-testid="explorer-reveal"
          onClick={() => props.onRevealRepo(props.activeRepoPath)}
        >
          reveal
        </button>
      )}
      {props.onDeleteRepo && (
        <button
          data-testid="explorer-delete"
          onClick={() => props.onDeleteRepo(props.activeRepoPath)}
        >
          delete
        </button>
      )}
    </div>
  ),
}));
vi.mock("../components/GraphPanel", () => ({ GraphPanel: () => <div /> }));
vi.mock("../components/Inspector", () => ({
  Inspector: (props: any) => (
    <div data-testid="inspector">
      <span data-testid="inspector-file">{props.file?.path}</span>
    </div>
  ),
}));
vi.mock("../components/AskPanel", () => ({
  AskPanel: (props: any) => (
    <div data-testid="ask-panel">
      <span data-testid="ask-answer">{props.answer}</span>
    </div>
  ),
}));
vi.mock("../components/CommandPalette", () => ({
  CommandPalette: (props: any) =>
    props.isOpen ? (
      <div data-testid="palette-open">
        <button data-testid="palette-ask" onClick={() => props.onAsk("risk?")}>
          ask
        </button>
      </div>
    ) : null,
}));
vi.mock("../components/SettingsModal", () => ({
  SettingsModal: (props: any) =>
    props.open ? (
      <div data-testid="settings-modal">
        <button
          data-testid="settings-save"
          onClick={() => {
            props.onSaved({
              config: {},
              has_gemini_api_key: true,
              has_typesafe_api_key: false,
              keychain_available: true,
            });
            props.onToast("Settings saved.", "success");
          }}
        >
          save
        </button>
        <button data-testid="settings-close" onClick={props.onClose}>
          close
        </button>
      </div>
    ) : null,
}));

global.ResizeObserver = class ResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
};

let progressHandler: ((event: ScanProgressEvent) => void) | undefined;
let dropHandlers: FileDropHandlers | undefined;

function mockWorkspaceData(repositories: any[]) {
  vi.mocked(api.getRepositories).mockResolvedValue({ repositories } as any);
  vi.mocked(api.getOverview).mockResolvedValue({
    overview: { files: 1, symbols: 2, avg_score: 10 },
    load_bearing: [],
  } as any);
  vi.mocked(api.getGraph).mockResolvedValue({ nodes: [], edges: [] } as any);
  vi.mocked(api.getFiles).mockResolvedValue({ files: [] } as any);
}

describe("CartographerApp desktop mode", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    try {
      localStorage.removeItem("cartographer_last_repo");
    } catch {
      // jsdom may not expose localStorage in this environment
    }
    mocks.isDesktop.mockReturnValue(true);
    progressHandler = undefined;
    dropHandlers = undefined;
    vi.mocked(api.subscribeScanProgress).mockImplementation(async (handler: any) => {
      progressHandler = handler;
      return () => {};
    });
    vi.mocked(api.subscribeFileDrop).mockImplementation(async (handlers: any) => {
      dropHandlers = handlers;
      return () => {};
    });
    vi.mocked(api.getSettings).mockResolvedValue({
      config: {} as any,
      has_gemini_api_key: false,
      has_typesafe_api_key: false,
      keychain_available: true,
    });
    vi.mocked(api.pickFolder).mockResolvedValue(null);
    vi.mocked(api.revealInFolder).mockResolvedValue(undefined);
    vi.mocked(api.deleteRepository).mockResolvedValue({ deleted: "/test/repo" });
  });

  it("shows offline hint, browses folders, and opens settings", async () => {
    mockWorkspaceData([]);
    render(<CartographerApp defaultRepoPath="" />);

    expect(
      await screen.findByText(/No AI keys configured/)
    ).toBeTruthy();

    vi.mocked(api.pickFolder).mockResolvedValueOnce("/picked/repo");
    fireEvent.click(screen.getByRole("button", { name: "Browse for folder" }));
    await waitFor(() =>
      expect(
        (screen.getByLabelText("Repository path") as HTMLInputElement).value
      ).toBe("/picked/repo")
    );

    fireEvent.click(screen.getByRole("button", { name: /Add keys in Settings/ }));
    expect(screen.getByTestId("settings-modal")).toBeTruthy();

    fireEvent.click(screen.getByTestId("settings-save"));
    expect(screen.queryByText(/No AI keys configured/)).toBeNull();

    fireEvent.click(screen.getByTestId("settings-close"));
    expect(screen.queryByTestId("settings-modal")).toBeNull();

    fireEvent.keyDown(window, { key: ",", metaKey: true });
    expect(screen.getByTestId("settings-modal")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("settings-modal")).toBeNull();
  });

  it("streams scan progress from the desktop backend", async () => {
    let resolveScan!: (value: any) => void;
    const scanPromise = new Promise((resolve) => {
      resolveScan = resolve;
    });
    vi.mocked(api.getRepositories)
      .mockResolvedValueOnce({ repositories: [] } as any)
      .mockResolvedValueOnce({
        repositories: [{ name: "demo", root_path: "/repo", files: 2 }],
      } as any);
    vi.mocked(api.getOverview).mockResolvedValue({
      overview: { files: 2, symbols: 3, avg_score: 5 },
      load_bearing: [],
    } as any);
    vi.mocked(api.getGraph).mockResolvedValue({ nodes: [], edges: [] } as any);
    vi.mocked(api.getFiles).mockResolvedValue({ files: [] } as any);
    vi.mocked(api.scanRepo).mockReturnValue(scanPromise as any);

    render(<CartographerApp defaultRepoPath="" />);
    await waitFor(() => expect(api.getRepositories).toHaveBeenCalled());

    fireEvent.change(screen.getByLabelText("Repository path"), {
      target: { value: "/repo" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Analyze repository/ }));

    expect(await screen.findByText("Validating repository path…")).toBeTruthy();
    progressHandler?.({
      repoPath: "/repo",
      stage: "parsing",
      current: 1,
      total: 2,
      message: "Parsing source files (1/2)…",
    });
    expect(await screen.findByText("Parsing source files (1/2)…")).toBeTruthy();
    expect(screen.getByText("50%")).toBeTruthy();

    resolveScan({
      repository: "demo",
      root_path: "/repo",
      files: 2,
      symbols: 3,
      imports: 1,
    });

    expect(await screen.findByTestId("topbar")).toBeTruthy();
    expect(screen.getByText("demo")).toBeTruthy();
    expect(api.scanRepo).toHaveBeenCalledWith("/repo", true);
    await waitFor(() =>
      expect(screen.getByText("Repository scanned successfully.")).toBeTruthy()
    );
  });

  it("scans a folder dropped onto the window", async () => {
    mockWorkspaceData([{ name: "dropped", root_path: "/dropped", files: 1 }]);
    vi.mocked(api.scanRepo).mockResolvedValue({
      repository: "dropped",
      root_path: "/dropped",
      files: 1,
      symbols: 1,
      imports: 0,
    } as any);

    render(<CartographerApp defaultRepoPath="" />);
    await waitFor(() => expect(dropHandlers).toBeTruthy());

    dropHandlers?.onEnter?.(["/dropped"]);
    expect(await screen.findByTestId("drop-overlay")).toBeTruthy();
    dropHandlers?.onLeave?.();
    await waitFor(() => expect(screen.queryByTestId("drop-overlay")).toBeNull());

    dropHandlers?.onDrop?.([]);
    expect(api.scanRepo).not.toHaveBeenCalled();

    dropHandlers?.onEnter?.(["/dropped"]);
    dropHandlers?.onDrop?.(["/dropped"]);
    await waitFor(() =>
      expect(api.scanRepo).toHaveBeenCalledWith("/dropped", false)
    );
    await waitFor(() => expect(screen.queryByTestId("drop-overlay")).toBeNull());
  });

  it("recovers when the remembered repository is no longer indexed", async () => {
    mockWorkspaceData([{ name: "other", root_path: "/other", files: 1 }]);
    render(<CartographerApp defaultRepoPath="/gone" />);

    expect(
      await screen.findByText(/Repository "\/gone" is no longer indexed/)
    ).toBeTruthy();
    expect(api.getOverview).not.toHaveBeenCalled();

    const revealButtons = screen.getAllByRole("button", { name: /Reveal other/ });
    fireEvent.click(revealButtons[0]);
    await waitFor(() => expect(api.revealInFolder).toHaveBeenCalledWith("/other"));

    fireEvent.click(
      screen.getByRole("button", { name: /Remove other from local index/ })
    );
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();

    fireEvent.click(
      screen.getByRole("button", { name: /Remove other from local index/ })
    );
    vi.mocked(api.getRepositories).mockResolvedValue({ repositories: [] } as any);
    fireEvent.click(screen.getByRole("button", { name: "Remove repository" }));
    await waitFor(() =>
      expect(api.deleteRepository).toHaveBeenCalledWith("/other")
    );
    expect(
      await screen.findByText("Removed other from the local index.")
    ).toBeTruthy();
  });

  it("deletes the active repository and reveals or rescans from the explorer", async () => {
    mockWorkspaceData([{ name: "repo", root_path: "/test/repo", files: 1 }]);
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.click(screen.getByTestId("explorer-reveal"));
    await waitFor(() =>
      expect(api.revealInFolder).toHaveBeenCalledWith("/test/repo")
    );

    let resolveRescan!: (value: any) => void;
    vi.mocked(api.scanRepo).mockReturnValueOnce(
      new Promise((resolve) => {
        resolveRescan = resolve;
      }) as any
    );
    fireEvent.click(screen.getByTestId("rescan"));
    expect(await screen.findByRole("progressbar")).toBeTruthy();
    resolveRescan({
      repository: "repo",
      root_path: "/test/repo",
      files: 1,
      symbols: 1,
      imports: 0,
    });
    await waitFor(() => expect(api.scanRepo).toHaveBeenCalledWith("/test/repo", false));

    fireEvent.click(screen.getByTestId("explorer-delete"));
    vi.mocked(api.getRepositories).mockResolvedValue({ repositories: [] } as any);
    fireEvent.click(screen.getByRole("button", { name: "Remove repository" }));
    await waitFor(() =>
      expect(api.deleteRepository).toHaveBeenCalledWith("/test/repo")
    );
    await waitFor(() => expect(screen.queryByTestId("topbar")).toBeNull());
    expect(screen.getByLabelText("Repository path")).toBeTruthy();
  });

  it("reports delete failures and keeps the dialog open", async () => {
    mockWorkspaceData([{ name: "repo", root_path: "/test/repo", files: 1 }]);
    vi.mocked(api.deleteRepository).mockRejectedValueOnce(new Error("db locked"));
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.click(screen.getByTestId("explorer-delete"));
    fireEvent.click(screen.getByRole("button", { name: "Remove repository" }));
    expect(await screen.findByText("db locked")).toBeTruthy();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("handles repo switches to a missing repository and reports errors", async () => {
    mockWorkspaceData([{ name: "repo", root_path: "/test/repo", files: 1 }]);
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.click(screen.getByTestId("repo-change"));
    expect(
      await screen.findByText(/Repository "\/missing" is no longer indexed/)
    ).toBeTruthy();
    expect(screen.getByLabelText("Repository path")).toBeTruthy();
  });

  it("opens the command palette with Cmd/Ctrl+K when a repo is active", async () => {
    mockWorkspaceData([{ name: "repo", root_path: "/test/repo", files: 1 }]);
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.keyDown(window, { key: "k", metaKey: true });
    expect(screen.getByTestId("palette-open")).toBeTruthy();
    // While open, the app lets the palette handle the shortcut itself.
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.getByTestId("palette-open")).toBeTruthy();
  });

  it("ignores settings failures and reveal failures without crashing", async () => {
    mockWorkspaceData([]);
    vi.mocked(api.getSettings).mockRejectedValueOnce(new Error("no settings"));
    render(<CartographerApp defaultRepoPath="" />);
    await waitFor(() => expect(api.getSettings).toHaveBeenCalled());
    expect(screen.queryByText(/No AI keys configured/)).toBeNull();
    expect(screen.getByLabelText("Repository path")).toBeTruthy();
  });

  it("opens settings from the topbar and reports reveal errors", async () => {
    mockWorkspaceData([{ name: "repo", root_path: "/test/repo", files: 1 }]);
    vi.mocked(api.revealInFolder).mockRejectedValueOnce("cannot reveal");
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.click(screen.getByTestId("topbar-settings"));
    expect(screen.getByTestId("settings-modal")).toBeTruthy();
    fireEvent.click(screen.getByTestId("settings-close"));

    fireEvent.click(screen.getByTestId("explorer-reveal"));
    expect(await screen.findByText("Unable to reveal folder")).toBeTruthy();
  });

  it("clears stale inspector and ask state when switching repositories", async () => {
    mockWorkspaceData([
      { name: "repo", root_path: "/test/repo", files: 1 },
      { name: "repo-2", root_path: "/test/repo-2", files: 1 },
    ]);
    vi.mocked(api.getFileDetail).mockResolvedValue({ path: "src/app.ts" } as any);
    vi.mocked(api.askQuestion).mockResolvedValue({
      answer: "Old repo answer",
      semantic_matches: [],
    } as any);
    render(<CartographerApp defaultRepoPath="/test/repo" />);
    await screen.findByTestId("topbar");

    fireEvent.click(screen.getByTestId("explorer-select-file"));
    expect(await screen.findByTestId("inspector-file")).toHaveProperty(
      "textContent",
      "src/app.ts"
    );

    fireEvent.keyDown(window, { key: "k", metaKey: true });
    fireEvent.click(screen.getByTestId("palette-ask"));
    await waitFor(() =>
      expect(screen.getByTestId("ask-answer").textContent).toBe("Old repo answer")
    );

    fireEvent.click(screen.getByTestId("repo-change-second"));
    await waitFor(() => expect(screen.queryByTestId("inspector")).toBeNull());
    expect(screen.getByTestId("ask-answer").textContent).toBe("");
  });
});
