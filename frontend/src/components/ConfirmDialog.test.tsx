import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import React from "react";
import { ConfirmDialog } from "./ConfirmDialog";

describe("ConfirmDialog", () => {
  it("renders nothing when closed", () => {
    const { container } = render(
      <ConfirmDialog
        open={false}
        title="Remove?"
        message="Are you sure?"
        onConfirm={vi.fn()}
        onCancel={vi.fn()}
      />
    );
    expect(container.firstChild).toBeNull();
  });

  it("confirms and cancels", () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(
      <ConfirmDialog
        open
        title="Remove repository?"
        message="This does not touch files."
        confirmLabel="Remove"
        onConfirm={onConfirm}
        onCancel={onCancel}
      />
    );
    expect(screen.getByRole("dialog", { name: "Remove repository?" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onConfirm).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalled();
  });

  it("closes on overlay click but not card click, and disables actions while busy", () => {
    const onCancel = vi.fn();
    render(
      <ConfirmDialog
        open
        title="Remove?"
        message="Confirm"
        busy
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    );
    fireEvent.click(document.querySelector(".modal-overlay")!);
    expect(onCancel).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("dialog"));
    expect(onCancel).not.toHaveBeenCalled();
    expect((screen.getByRole("button", { name: "Working…" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Cancel" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("cancels on overlay click when not busy", () => {
    const onCancel = vi.fn();
    render(
      <ConfirmDialog
        open
        title="Remove?"
        message="Confirm"
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    );
    fireEvent.click(document.querySelector(".modal-overlay")!);
    expect(onCancel).toHaveBeenCalled();
  });
});
