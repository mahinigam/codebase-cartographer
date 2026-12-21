import React from "react";
import { Home, Settings } from "lucide-react";
import { ScanProgressEvent } from "../lib/api";

type Props = {
  repoName: string;
  branch?: string;
  isScanning?: boolean;
  onOpenCommandPalette: () => void;
  onHome?: () => void;
  onOpenSettings?: () => void;
  progress?: ScanProgressEvent | null;
};

export function WorkspaceTopbar({ repoName, branch, isScanning = false, onOpenCommandPalette, onHome, onOpenSettings, progress }: Props) {
  return (
    <header className="workspace-topbar">
      <div className="topbar-left">
        {onHome && (
          <button className="home-button" onClick={onHome} aria-label="Home" title="Back to home">
            <Home size={16} />
          </button>
        )}
        <span className="brand">Cartographer</span>
        <span className="divider">/</span>
        <span className="repo-name">{repoName || "No repository selected"}</span>
        {branch && <span className="branch-name">{branch}</span>}
      </div>
      
      <div className="topbar-center">
        <button className="command-palette-trigger" onClick={onOpenCommandPalette}>
          <span className="icon">⌕</span>
          <span className="text">Search files, symbols, or ask Cartographer...</span>
          <span className="shortcut">⌘K</span>
        </button>
      </div>
      
      <div className="topbar-right">
        <div
          className={`topbar-status ${isScanning ? "scanning" : ""}`}
          title={isScanning && progress ? progress.message : undefined}
        >
          <span className="status-dot" />
          <span>{isScanning ? (progress?.message || "Scanning…") : "Ready"}</span>
        </div>
        {onOpenSettings && (
          <button
            type="button"
            className="icon-btn"
            onClick={onOpenSettings}
            aria-label="Settings"
            title="Settings (⌘,)"
          >
            <Settings size={16} />
          </button>
        )}
      </div>
    </header>
  );
}
