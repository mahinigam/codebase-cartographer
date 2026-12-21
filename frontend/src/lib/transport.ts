/**
 * Bridge to the Tauri runtime.
 *
 * The same UI runs in two modes:
 *  - web mode (Next.js dev/prod + Python backend) where API calls go over HTTP
 *  - desktop mode (Tauri webview) where API calls go through IPC commands
 *
 * `@tauri-apps/api` is imported lazily so the web bundle never touches it.
 */

export type ScanProgressEvent = {
  repoPath: string;
  stage: string;
  current: number;
  total: number;
  message: string;
};

export type FileDropHandlers = {
  onEnter?: (paths: string[]) => void;
  onLeave?: () => void;
  onDrop?: (paths: string[]) => void;
};

export function isDesktop(): boolean {
  if (typeof window === "undefined") return false;
  const candidate = window as unknown as Record<string, unknown>;
  return "__TAURI_INTERNALS__" in candidate || "__TAURI__" in candidate;
}

export function normalizeTauriError(error: unknown): Error {
  if (error instanceof Error) return error;
  if (typeof error === "string") return new Error(error);
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.length > 0) {
      return new Error(message);
    }
  }
  return new Error("Desktop command failed");
}

export async function invokeDesktop<T>(
  command: string,
  args?: Record<string, unknown>
): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalizeTauriError(error);
  }
}

export async function listenDesktop<T>(
  event: string,
  handler: (payload: T) => void
): Promise<() => void> {
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (eventPayload) => handler(eventPayload.payload));
}

export async function listenForFileDrop(
  handlers: FileDropHandlers
): Promise<() => void> {
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload;
    if (payload.type === "enter") {
      handlers.onEnter?.(payload.paths);
    } else if (payload.type === "leave") {
      handlers.onLeave?.();
    } else if (payload.type === "drop") {
      handlers.onDrop?.(payload.paths);
    }
  });
}
