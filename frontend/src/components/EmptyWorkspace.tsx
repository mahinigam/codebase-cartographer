import React, { useState } from "react";
import {
  FolderGit2,
  Map,
  Scan,
  Loader2,
  Database,
  FolderOpen,
  Trash2,
  Settings,
} from "lucide-react";
import { RepositoryInfo, ScanProgressEvent } from "../lib/api";
import { ScanProgressBar } from "./ScanProgressBar";

type Props = {
  defaultRepoPath: string;
  onScan: (path: string, summarize: boolean) => void;
  loading: boolean;
  repositories?: RepositoryInfo[];
  onSelectRepo?: (path: string) => void;
  onBrowse?: () => Promise<string | null> | string | null;
  onOpenSettings?: () => void;
  onDeleteRepo?: (path: string) => void;
  onRevealRepo?: (path: string) => void;
  progress?: ScanProgressEvent | null;
  aiConfigured?: boolean;
};

export function EmptyWorkspace({
  defaultRepoPath,
  onScan,
  loading,
  repositories = [],
  onSelectRepo,
  onBrowse,
  onOpenSettings,
  onDeleteRepo,
  onRevealRepo,
  progress,
  aiConfigured,
}: Props) {
  const [path, setPath] = useState(defaultRepoPath || "");
  const [summarize, setSummarize] = useState(true);
  const [browsing, setBrowsing] = useState(false);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (path.trim()) {
      onScan(path.trim(), summarize);
    }
  };

  async function handleBrowse() {
    if (!onBrowse) return;
    setBrowsing(true);
    try {
      const picked = await onBrowse();
      if (picked) setPath(picked);
    } finally {
      setBrowsing(false);
    }
  }

  return (
    <div className="empty-workspace">
      <div className="empty-content">
        <div className="empty-icon">
          <Map size={48} />
        </div>
        <h1>Map your codebase</h1>
        <p className="subtitle">
          Turn a local repository into an interactive architecture map.
        </p>

        <form onSubmit={handleSubmit} className="scan-form">
          <div className="path-row">
            <div className="input-group">
              <FolderGit2 className="input-icon" size={18} />
              <input
                type="text"
                aria-label="Repository path"
                value={path}
                onChange={(e) => setPath(e.target.value)}
                placeholder="/Users/you/projects/my-app"
                disabled={loading}
                className="path-input"
              />
            </div>
            {onBrowse && (
              <button
                type="button"
                className="browse-btn"
                onClick={handleBrowse}
                disabled={loading || browsing}
                aria-label="Browse for folder"
              >
                <FolderOpen size={15} />
                Browse…
              </button>
            )}
          </div>

          <div className="options-group">
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={summarize}
                onChange={(e) => setSummarize(e.target.checked)}
                disabled={loading}
              />
              Generate AI summaries after scan
            </label>
          </div>

          <button type="submit" className="scan-submit-btn" disabled={loading || !path.trim()}>
            {loading ? (
              <>
                <Loader2 size={16} className="spin" /> Scanning repository...
              </>
            ) : (
              <>
                <Scan size={16} /> Analyze repository
              </>
            )}
          </button>

          {loading && <ScanProgressBar progress={progress ?? null} />}
        </form>

        {aiConfigured === false && (
          <div className="ai-offline-hint">
            <span>
              No AI keys configured — scanning and analysis work fully offline.
            </span>
            {onOpenSettings && (
              <button
                type="button"
                className="link-btn"
                onClick={onOpenSettings}
              >
                <Settings size={12} /> Add keys in Settings
              </button>
            )}
          </div>
        )}

        <div className="features-list">
          <span>Local-first indexing</span> • <span>dependency graph</span> • <span>risk analysis</span> • <span>AI explanations</span>
        </div>

        {repositories.length > 0 && onSelectRepo && (
          <div className="recent-repos">
            <h3>Previously Scanned Repositories</h3>
            <ul className="repo-list">
              {repositories.map(repo => (
                <li key={repo.root_path} className="repo-list-item">
                  <button
                    type="button"
                    className="repo-list-btn"
                    onClick={() => onSelectRepo(repo.root_path)}
                  >
                    <Database size={16} className="repo-icon" />
                    <div className="repo-info">
                      <span className="repo-list-name">{repo.name}</span>
                      <span className="repo-path">{repo.root_path}</span>
                    </div>
                  </button>
                  {onRevealRepo && (
                    <button
                      type="button"
                      className="repo-action-btn"
                      onClick={() => onRevealRepo(repo.root_path)}
                      aria-label={`Reveal ${repo.name} in folder`}
                      title="Reveal in folder"
                    >
                      <FolderOpen size={14} />
                    </button>
                  )}
                  {onDeleteRepo && (
                    <button
                      type="button"
                      className="repo-action-btn danger"
                      onClick={() => onDeleteRepo(repo.root_path)}
                      aria-label={`Remove ${repo.name} from local index`}
                      title="Remove from local index"
                    >
                      <Trash2 size={14} />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </div>
  );
}
