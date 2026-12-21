import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import React from "react";
import { ScanProgressBar } from "./ScanProgressBar";

describe("ScanProgressBar", () => {
  it("renders an indeterminate bar without progress details", () => {
    render(<ScanProgressBar progress={null} />);
    expect(screen.getByRole("status").textContent).toContain("Scanning repository");
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBeNull();
    expect(document.querySelector(".scan-progress-fill.indeterminate")).not.toBeNull();
  });

  it("renders determinate progress, percent, and stage", () => {
    render(
      <ScanProgressBar
        progress={{
          repoPath: "/repo",
          stage: "ai_enrichment",
          current: 25,
          total: 100,
          message: "Running AI enrichment…",
        }}
      />
    );
    expect(screen.getByText("Running AI enrichment…")).toBeTruthy();
    expect(screen.getByText("25%")).toBeTruthy();
    expect(screen.getByText("ai enrichment")).toBeTruthy();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("25");
    const fill = document.querySelector(".scan-progress-fill") as HTMLElement;
    expect(fill.style.width).toBe("25%");
  });

  it("renders compact mode with clamped percent and fallback message", () => {
    render(
      <ScanProgressBar
        compact
        progress={{
          repoPath: "/repo",
          stage: "parsing",
          current: 250,
          total: 100,
          message: "",
        }}
      />
    );
    expect(screen.getByText("100%")).toBeTruthy();
    expect(screen.getByText("Scanning repository…")).toBeTruthy();
    expect(document.querySelector(".scan-progress-stage")).toBeNull();
  });
});
