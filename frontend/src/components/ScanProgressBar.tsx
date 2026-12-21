import React from "react";
import { ScanProgressEvent } from "../lib/api";

type Props = {
  progress: ScanProgressEvent | null;
  compact?: boolean;
};

export function ScanProgressBar({ progress, compact = false }: Props) {
  const total = progress?.total ?? 0;
  const current = progress?.current ?? 0;
  const percent =
    total > 0 ? Math.min(100, Math.max(0, Math.round((current / total) * 100))) : null;
  const message = progress?.message || "Scanning repository…";

  return (
    <div
      className={`scan-progress ${compact ? "compact" : ""}`}
      role="status"
      aria-live="polite"
    >
      <div className="scan-progress-header">
        <span className="scan-progress-message">{message}</span>
        {percent !== null && (
          <span className="scan-progress-percent">{percent}%</span>
        )}
      </div>
      <div
        className="scan-progress-track"
        role="progressbar"
        aria-label="Scan progress"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent ?? undefined}
      >
        <div
          className={`scan-progress-fill ${percent === null ? "indeterminate" : ""}`}
          style={percent !== null ? { width: `${percent}%` } : undefined}
        />
      </div>
      {progress?.stage && !compact && (
        <span className="scan-progress-stage">
          {progress.stage.replace(/_/g, " ")}
        </span>
      )}
    </div>
  );
}
