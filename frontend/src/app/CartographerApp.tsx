"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import {
  ApiNetworkError,
  analyzeImpact,
  deleteRepository,
  getGraph,
  getOverview,
  getRepositories,
  getFiles,
  getFileDetail,
  getSettings,
  askQuestion,
  pickFolder,
  revealInFolder,
  subscribeFileDrop,
  subscribeScanProgress,
  GraphData,
  RepositoryInfo,
  ScanProgressEvent,
  SettingsView,
  scanRepo,
  FileDetail,
} from "../lib/api";
import { isDesktop } from "../lib/transport";
import { Panel, Group as PanelGroup, Separator as PanelResizeHandle } from "react-resizable-panels";
import { FolderGit2 } from "lucide-react";
import { ToastContainer, ToastItem, createToast } from "../components/Toast";
import { EmptyWorkspace } from "../components/EmptyWorkspace";
import { WorkspaceTopbar } from "../components/WorkspaceTopbar";
import { RepositoryExplorer } from "../components/RepositoryExplorer";
import { GraphPanel } from "../components/GraphPanel";
// GraphToolbar is now rendered inside GraphPanel
import { Inspector } from "../components/Inspector";
import { CommandPalette } from "../components/CommandPalette";
import { AskPanel } from "../components/AskPanel";
import { ScanProgressBar } from "../components/ScanProgressBar";
import { SettingsModal } from "../components/SettingsModal";
import { ConfirmDialog } from "../components/ConfirmDialog";

type Props = {
  defaultRepoPath: string;
};

export default function CartographerApp({ defaultRepoPath }: Props) {
  // Detect Tauri after mount so the static-export HTML and first client render
  // match; otherwise desktop-only controls cause a hydration mismatch.
  const [desktop, setDesktop] = useState(false);
  useEffect(() => {
    setDesktop(isDesktop());
  }, []);
  // Workspace state
  const [repoPath, setRepoPath] = useState(() => {
    try {
      return localStorage.getItem("cartographer_last_repo") || defaultRepoPath;
    } catch {
      return defaultRepoPath;
    }
  });
  const [activeRepoPath, setActiveRepoPath] = useState(() => {
    try {
      return localStorage.getItem("cartographer_last_repo") || defaultRepoPath;
    } catch {
      return defaultRepoPath;
    }
  });

  useEffect(() => {
    try {
      if (activeRepoPath) {
        localStorage.setItem("cartographer_last_repo", activeRepoPath);
      } else {
        localStorage.removeItem("cartographer_last_repo");
      }
    } catch {
      // localStorage unavailable (SSR or test environment)
    }
  }, [activeRepoPath]);

  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [fileDetail, setFileDetail] = useState<FileDetail | null>(null);
  const [pathPrefix, setPathPrefix] = useState<string | null>(null);
  const [graphMode, setGraphMode] = useState<"architecture" | "risk" | "recent">("architecture");
  const [impactMode, setImpactMode] = useState(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [scanRepoName, setScanRepoName] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [confirmDeletePath, setConfirmDeletePath] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [dragActive, setDragActive] = useState(false);
  const [aiConfigured, setAiConfigured] = useState<boolean | undefined>(undefined);
  
  // Data state
  const [repositories, setRepositories] = useState<RepositoryInfo[]>([]);
  const [overview, setOverview] = useState({ files: 0, symbols: 0, avg_score: 0 });
  const [files, setFiles] = useState<Array<any>>([]);
  const [graph, setGraph] = useState<GraphData>({ nodes: [], edges: [] });
  const [graphLimit, setGraphLimit] = useState(80);

  // Status state
  const [loadingScan, setLoadingScan] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [status, setStatus] = useState("Ready to map a repository.");
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const [semanticMatches, setSemanticMatches] = useState<any[]>([]);
  const [loadingAsk, setLoadingAsk] = useState(false);

  const addToast = useCallback(
    (message: string, type: ToastItem["type"] = "error") =>
      setToasts((prev) => [...prev, createToast(message, type)]),
    []
  );
  const dismissToast = useCallback(
    (id: number) => setToasts((prev) => prev.filter((t) => t.id !== id)),
    []
  );

  async function handleAsk(q: string) {
    setQuestion(q);
    setAnswer("");
    setSemanticMatches([]);
    setLoadingAsk(true);
    try {
      const result = await askQuestion(q, activeRepoPath);
      setAnswer(result.answer);
      setSemanticMatches(result.semantic_matches || []);
    } catch (err: unknown) {
      addToast(err instanceof Error ? err.message : "Query failed");
    } finally {
      setLoadingAsk(false);
    }
  }

  const clearRepoViewState = useCallback(() => {
    setSelectedFile(null);
    setFileDetail(null);
    setImpactMode(false);
    setImpactData(null);
    setQuestion("");
    setAnswer("");
    setSemanticMatches([]);
    setPathPrefix(null);
  }, []);

  async function refresh(repoScope?: string) {
    const repoData = await getRepositories();
    setRepositories(repoData.repositories);

    const resolvedScope = repoScope || activeRepoPath || defaultRepoPath;
    if (!resolvedScope) return;

    // Recovery: the remembered repository is no longer in the local index.
    if (
      repoData.repositories.length > 0 &&
      !repoData.repositories.some((repo) => repo.root_path === resolvedScope)
    ) {
      setActiveRepoPath("");
      setRepoPath("");
      clearRepoViewState();
      addToast(
        `Repository "${resolvedScope}" is no longer indexed. Scan it again or choose another folder.`,
        "info"
      );
      return;
    }

    if (resolvedScope !== activeRepoPath) setActiveRepoPath(resolvedScope);
    if (!repoPath) setRepoPath(resolvedScope);

    const [overviewData, graphData, filesData] = await Promise.all([
      getOverview(resolvedScope),
      getGraph(resolvedScope, graphLimit), // We will add pathPrefix later
      getFiles(resolvedScope)
    ]);

    setOverview({
      files: overviewData.overview.files ?? 0,
      symbols: overviewData.overview.symbols ?? 0,
      avg_score: overviewData.overview.avg_score ?? 0,
    });
    setGraph(graphData);
    setFiles(filesData.files);
  }

  async function handleScan(path: string, summarize: boolean) {
    setLoadingScan(true);
    setScanProgress({
      repoPath: path,
      stage: "validating",
      current: 0,
      total: 0,
      message: "Validating repository path…",
    });
    setStatus("Scanning source, mining Git history, and building the graph…");
    try {
      const result = await scanRepo(path, summarize);
      setStatus(`Indexed ${result.files} files, ${result.symbols} symbols, ${result.imports} edges.`);
      // Store the repo name from the scan result so the topbar can use it immediately
      setScanRepoName(result.repository || path.split("/").filter(Boolean).pop() || "Repository");
      // Fetch all data BEFORE transitioning to workspace view
      if (result.root_path !== activeRepoPath) {
        clearRepoViewState();
      }
      await refresh(result.root_path);
      // NOW set active path — this triggers the transition from EmptyWorkspace to workspace
      setActiveRepoPath(result.root_path);
      setRepoPath(result.root_path);
      addToast("Repository scanned successfully.", "success");
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Scan failed";
      setStatus("Scan failed.");
      addToast(msg);
    } finally {
      setLoadingScan(false);
      setScanProgress(null);
    }
  }

  const handleScanRef = useRef(handleScan);
  handleScanRef.current = handleScan;

  async function handleRepoChange(path: string) {
    setActiveRepoPath(path);
    setRepoPath(path);
    clearRepoViewState();
    setStatus(`Viewing ${path}`);
    try {
      await refresh(path);
    } catch (err: unknown) {
      addToast(err instanceof Error ? err.message : "Failed to load repository");
    }
  }

  // The universal selection action
  async function selectFile(path: string, source: "graph" | "tree" | "search" | "risk" | "ai" | "inspector") {
    setSelectedFile(path);
    setImpactMode(false);
    setImpactData(null);
    try {
      const detail = await getFileDetail(path, activeRepoPath);
      setFileDetail(detail);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : "Failed to load file details";
      addToast(msg);
    }
  }

  const [impactData, setImpactData] = useState<any>(null);
  const [loadingImpact, setLoadingImpact] = useState(false);

  async function handleTraceImpact(path: string) {
    setImpactMode(true);
    setImpactData(null);
    setLoadingImpact(true);
    try {
      const result = await analyzeImpact(path, 3, activeRepoPath);
      setImpactData(result);
      const directCount = result.direct_dependents?.length ?? 0;
      const transitiveCount = result.transitive_dependents?.length ?? 0;
      if (directCount === 0 && transitiveCount === 0) {
        addToast(`No dependents found for ${path.split("/").pop() || path}.`, "info");
      } else {
        addToast(`Impact analysis complete: ${directCount} direct, ${transitiveCount} transitive dependents.`, "success");
      }
    } catch (err: unknown) {
      addToast(err instanceof Error ? err.message : "Impact analysis failed");
      setImpactMode(false);
    } finally {
      setLoadingImpact(false);
    }
  }

  async function handleReveal(path: string) {
    try {
      await revealInFolder(path);
    } catch (err: unknown) {
      addToast(err instanceof Error ? err.message : "Unable to reveal folder");
    }
  }

  function requestDeleteRepo(path: string) {
    setConfirmDeletePath(path);
  }

  async function confirmDeleteRepo() {
    if (!confirmDeletePath) return;
    setDeleting(true);
    try {
      await deleteRepository(confirmDeletePath);
      const deletedName =
        repositories.find((repo) => repo.root_path === confirmDeletePath)?.name ||
        confirmDeletePath.split(/[\\/]/).filter(Boolean).pop() ||
        confirmDeletePath;
      if (activeRepoPath === confirmDeletePath) {
        setActiveRepoPath("");
        setRepoPath("");
        clearRepoViewState();
      }
      setConfirmDeletePath(null);
      const repoData = await getRepositories();
      setRepositories(repoData.repositories);
      addToast(`Removed ${deletedName} from the local index.`, "success");
    } catch (err: unknown) {
      addToast(err instanceof Error ? err.message : "Failed to remove repository");
    } finally {
      setDeleting(false);
    }
  }

  useEffect(() => {
    let cancelled = false;
    const retryDelaysMs = [800, 1600, 3200];

    async function loadWithRetry() {
      for (let attempt = 0; attempt <= retryDelaysMs.length; attempt++) {
        try {
          await refresh();
          return;
        } catch (err: unknown) {
          if (cancelled) return;
          const isTransientNetworkError =
            err instanceof ApiNetworkError ||
            (err instanceof Error && err.name === "ApiNetworkError");
          if (isTransientNetworkError && attempt < retryDelaysMs.length) {
            await new Promise((resolve) => setTimeout(resolve, retryDelaysMs[attempt]));
            if (cancelled) return;
            continue;
          }
          addToast(err instanceof Error ? err.message : "Failed to load workspace");
          return;
        }
      }
    }

    loadWithRetry();
    return () => {
      cancelled = true;
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Desktop: subscribe to scan progress events.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    subscribeScanProgress((event) => {
      if (cancelled) return;
      setScanProgress(event);
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Desktop: load settings presence so the empty state can show an offline hint.
  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    getSettings()
      .then((view: SettingsView) => {
        if (!cancelled) {
          setAiConfigured(view.has_gemini_api_key || view.has_typesafe_api_key);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [desktop]);

  // Desktop: drag a folder onto the window to scan it.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    subscribeFileDrop({
      onEnter: () => setDragActive(true),
      onLeave: () => setDragActive(false),
      onDrop: (paths) => {
        setDragActive(false);
        const first = paths[0];
        if (first) {
          void handleScanRef.current(first, false);
        }
      },
    })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Keyboard shortcuts: Cmd/Ctrl+K (palette), Cmd/Ctrl+, (settings), Esc.
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      const mod = event.metaKey || event.ctrlKey;
      if (mod && event.key.toLowerCase() === "k") {
        if (commandPaletteOpen) return;
        if (activeRepoPath) {
          event.preventDefault();
          setCommandPaletteOpen(true);
        }
        return;
      }
      if (mod && event.key === ",") {
        if (desktop) {
          event.preventDefault();
          setSettingsOpen(true);
        }
        return;
      }
      if (event.key === "Escape") {
        setSettingsOpen(false);
        if (!deleting) setConfirmDeletePath(null);
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [activeRepoPath, commandPaletteOpen, desktop, deleting]);

  const activeRepo = repositories.find((r) => r.root_path === activeRepoPath);
  // Show empty state when there's no active repo selected, OR when a scan is in progress
  // (the EmptyWorkspace component shows its own loading spinner during scans)
  const showEmptyState = !activeRepoPath || (repositories.length === 0 && !loadingScan);

  return (
    <div className="workspace-shell">
      {showEmptyState ? (
        <EmptyWorkspace
          defaultRepoPath={defaultRepoPath}
          onScan={handleScan}
          loading={loadingScan}
          repositories={repositories}
          onSelectRepo={handleRepoChange}
          onBrowse={desktop ? () => pickFolder() : undefined}
          onOpenSettings={desktop ? () => setSettingsOpen(true) : undefined}
          onDeleteRepo={requestDeleteRepo}
          onRevealRepo={desktop ? handleReveal : undefined}
          progress={scanProgress}
          aiConfigured={aiConfigured}
        />
      ) : (
        <>
          <WorkspaceTopbar
            repoName={activeRepo?.name || scanRepoName || "Codebase"}
            branch="main" // Can add real branch detection later
            isScanning={loadingScan}
            onOpenCommandPalette={() => setCommandPaletteOpen(true)}
            onOpenSettings={desktop ? () => setSettingsOpen(true) : undefined}
            progress={scanProgress}
            onHome={() => {
              setActiveRepoPath("");
              setRepoPath("");
              clearRepoViewState();
            }}
          />

          {loadingScan && <ScanProgressBar progress={scanProgress} compact />}
          
          <div className="workspace-main">
            <PanelGroup orientation="horizontal" style={{ width: '100%', height: '100%' }}>
              <Panel defaultSize="25" minSize="22" maxSize="35">
                <RepositoryExplorer
                  repositories={repositories}
                  activeRepoPath={activeRepoPath}
                  files={files}
                  selectedFile={selectedFile}
                  onSelectFile={(path) => selectFile(path, "tree")}
                  onRepoChange={handleRepoChange}
                  onRescan={() => handleScan(activeRepoPath, false)}
                  onViewChange={setGraphMode}
                  onRevealRepo={desktop ? handleReveal : undefined}
                  onDeleteRepo={requestDeleteRepo}
                />
              </Panel>

              <PanelResizeHandle className="resize-handle" />

              <Panel minSize="30">
                <div className="graph-workspace">
                  <GraphPanel
                    graph={graph}
                    selectedFile={selectedFile}
                    impactMode={impactMode}
                    impactData={impactData}
                    onNodeClick={(path) => selectFile(path, "graph")}
                    overview={overview}
                    totalFiles={graph.total_files || files.length}
                    totalEdges={graph.total_edges || graph.edges.length}
                    avgRisk={overview.avg_score}
                    onFilterToggle={() => {}}
                  />
                </div>
              </Panel>

              {selectedFile && fileDetail && (
                <PanelResizeHandle className="resize-handle" />
              )}
              {selectedFile && fileDetail && (
                <Panel defaultSize="25" minSize="20" maxSize="45">
                  <Inspector
                    file={fileDetail}
                    onClose={() => setSelectedFile(null)}
                    onSelectFile={(path) => selectFile(path, "inspector")}
                    onTraceImpact={handleTraceImpact}
                    impactData={impactData}
                    tracingImpact={loadingImpact}
                  />
                </Panel>
              )}
            </PanelGroup>
            
            <div className="ai-investigation-layer">
              <AskPanel
                question={question}
                answer={answer}
                semanticMatches={semanticMatches}
                loading={loadingAsk}
                onSelectFile={selectFile}
                onClear={() => { setQuestion(""); setAnswer(""); setSemanticMatches([]); }}
              />
            </div>
          </div>
        </>
      )}

      <CommandPalette
        isOpen={commandPaletteOpen}
        onClose={() => setCommandPaletteOpen(false)}
        activeRepoPath={activeRepoPath}
        onSelectFile={selectFile}
        onAsk={handleAsk}
      />

      <SettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        onSaved={(view) =>
          setAiConfigured(view.has_gemini_api_key || view.has_typesafe_api_key)
        }
        onToast={addToast}
      />

      <ConfirmDialog
        open={confirmDeletePath !== null}
        title="Remove repository from local index?"
        message={
          confirmDeletePath
            ? `This removes "${confirmDeletePath}" from your local graph database. Your files on disk are not touched.`
            : ""
        }
        confirmLabel="Remove repository"
        busy={deleting}
        onConfirm={confirmDeleteRepo}
        onCancel={() => setConfirmDeletePath(null)}
      />

      {dragActive && (
        <div className="drop-overlay" data-testid="drop-overlay">
          <div className="drop-overlay-card">
            <FolderGit2 size={36} />
            <p>Drop a folder to scan</p>
          </div>
        </div>
      )}

      <ToastContainer toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}
