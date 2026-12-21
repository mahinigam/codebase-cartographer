import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
  onDragDrop: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mocks.invoke(...args),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => mocks.listen(...args),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (...args: unknown[]) => mocks.onDragDrop(...args),
  }),
}));

import * as transport from "./transport";

describe("transport", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    delete (window as unknown as Record<string, unknown>).__TAURI__;
  });

  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    delete (window as unknown as Record<string, unknown>).__TAURI__;
  });

  it("detects the Tauri runtime", () => {
    expect(transport.isDesktop()).toBe(false);
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    expect(transport.isDesktop()).toBe(true);
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    (window as unknown as Record<string, unknown>).__TAURI__ = {};
    expect(transport.isDesktop()).toBe(true);
  });

  it("normalizes Tauri errors into Error instances", () => {
    const original = new Error("boom");
    expect(transport.normalizeTauriError(original)).toBe(original);
    expect(transport.normalizeTauriError("plain").message).toBe("plain");
    expect(transport.normalizeTauriError({ message: "wrapped" }).message).toBe(
      "wrapped"
    );
    expect(transport.normalizeTauriError({ message: "" }).message).toBe(
      "Desktop command failed"
    );
    expect(transport.normalizeTauriError({ message: 42 }).message).toBe(
      "Desktop command failed"
    );
    expect(transport.normalizeTauriError(null).message).toBe(
      "Desktop command failed"
    );
  });

  it("invokes commands and converts rejections", async () => {
    mocks.invoke.mockResolvedValueOnce({ ok: true });
    await expect(
      transport.invokeDesktop("get_repositories", { repoPath: "/a" })
    ).resolves.toEqual({ ok: true });
    expect(mocks.invoke).toHaveBeenCalledWith("get_repositories", {
      repoPath: "/a",
    });

    mocks.invoke.mockRejectedValueOnce({ message: "not found" });
    await expect(transport.invokeDesktop("get_files")).rejects.toThrow(
      "not found"
    );
  });

  it("subscribes to backend events and unwraps payloads", async () => {
    let captured: ((event: { payload: unknown }) => void) | undefined;
    mocks.listen.mockImplementation(
      (_event: string, handler: (event: { payload: unknown }) => void) => {
        captured = handler;
        return Promise.resolve(() => {});
      }
    );
    const handler = vi.fn();
    await transport.listenDesktop("scan-progress", handler);
    expect(mocks.listen).toHaveBeenCalledWith(
      "scan-progress",
      expect.any(Function)
    );
    captured?.({ payload: { stage: "parsing" } });
    expect(handler).toHaveBeenCalledWith({ stage: "parsing" });
  });

  it("forwards file drop events", async () => {
    let captured: ((event: { payload: any }) => void) | undefined;
    mocks.onDragDrop.mockImplementation((handler: (event: { payload: any }) => void) => {
      captured = handler;
      return Promise.resolve(() => {});
    });
    const onEnter = vi.fn();
    const onLeave = vi.fn();
    const onDrop = vi.fn();
    await transport.listenForFileDrop({ onEnter, onLeave, onDrop });

    captured?.({ payload: { type: "enter", paths: ["/repo"], position: {} } });
    expect(onEnter).toHaveBeenCalledWith(["/repo"]);
    captured?.({ payload: { type: "over", position: {} } });
    captured?.({ payload: { type: "leave" } });
    expect(onLeave).toHaveBeenCalled();
    captured?.({ payload: { type: "drop", paths: ["/repo2"], position: {} } });
    expect(onDrop).toHaveBeenCalledWith(["/repo2"]);
  });
});
