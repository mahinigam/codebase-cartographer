import asyncio
import functools
import http.server
import threading
from pathlib import Path

from playwright.async_api import expect, async_playwright


ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "frontend" / "out"
if not (OUT / "index.html").is_file():
    raise SystemExit("frontend/out is missing; run `npm --prefix frontend run build:desktop` first.")

MOCK_TAURI = r"""
(() => {
  const callbacks = new Map();
  const events = new Map();
  let nextCallbackId = 1;
  let nextEventId = 1;
  let scanned = false;
  const repository = { name: "fixture", root_path: "/fixture", files: 2, indexed_at: "2025-01-01T00:00:00Z" };
  const files = {
    files: [
      { path: "main.py", language: "Python", loc: 2, complexity: 1, churn_count: 3, load_bearing_score: 92, risk_category: "HIGH_RISK" },
      { path: "service.py", language: "Python", loc: 2, complexity: 1, churn_count: 0, load_bearing_score: 12 },
    ],
  };
  const graph = {
    nodes: [
      { id: "main.py", label: "main.py", score: 92, labels: ["File"], language: "Python", loc: 2, fan_in: 1 },
      { id: "service.py", label: "service.py", score: 12, labels: ["File"], language: "Python", loc: 2, fan_in: 0 },
    ],
    edges: [{ source: "main.py", target: "service.py", type: "IMPORTS" }],
    total_files: 2,
    total_edges: 1,
  };
  const fileDetail = {
    path: "main.py", language: "Python", loc: 2, complexity: 1, churn_count: 3,
    last_modified: null, load_bearing_score: 92, risk_category: "HIGH_RISK",
    symbols: [{ name: "run", kind: "function", signature: "()", start_line: 1, end_line: 2 }],
    imports: ["service.py"], dependents: [], external_deps: [],
    risk_components: { fan_in: 1, fan_out: 1, complexity: 1, churn_count: 3,
      fan_in_normalized: 0.9, complexity_normalized: 0.1, churn_normalized: 0.3, fan_out_normalized: 0.2 },
  };
  const settings = {
    config: {
      llm_provider: "gemini", fallback_llm_provider: "ollama",
      gemini_base_url: "https://generativelanguage.googleapis.com",
      gemini_model: "gemini-3.5-flash-lite", gemini_embedding_model: "gemini-embedding-001",
      embedding_dimensions: 768, ollama_base_url: "http://localhost:11434",
      ollama_model: "qwen2.5-coder:7b", ollama_embedding_model: "nomic-embed-text",
      embedding_provider: "gemini", fallback_embedding_provider: "ollama",
      decision_provider: "auto", jev_base_url: "https://api.typesafe.ai", jev_model: "jev-latest",
      jev_enabled: true, jev_max_calls_per_scan: 500, jev_batch_concurrency: 5,
      gemini_decision_model: "gemini-decision-2", summary_max_files: 120, summary_max_chars: 4000,
      scan_max_files: 10000, scan_max_repositories: 50, scan_max_file_bytes: 2000000,
    },
    has_gemini_api_key: false,
    has_typesafe_api_key: false,
    keychain_available: true,
  };
  const state = { scanned, savedKeys: {}, revealed: [], deleted: [], scanCalls: [], testCalls: [] };
  window.__mockState = state;

  window.__mockEmit = (event, payload) => {
    const record = events.get(event);
    if (!record) throw new Error(`No listener registered for ${event}`);
    const callback = callbacks.get(record.callback);
    if (!callback) throw new Error(`Callback ${record.callback} is not registered`);
    callback.cb({ event, id: record.id, payload });
  };

  window.__TAURI_INTERNALS__ = {
    metadata: {
      currentWebview: { label: "main" },
      currentWindow: { label: "main" },
    },
    transformCallback(cb, once = false) {
      const id = nextCallbackId++;
      callbacks.set(id, { cb, once });
      return id;
    },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc(path) { return path; },
    async invoke(cmd, args = {}) {
      switch (cmd) {
        case "plugin:event|listen": {
          const id = nextEventId++;
          events.set(args.event, { id, callback: args.handler });
          return id;
        }
        case "plugin:event|unlisten": {
          for (const [event, record] of events) {
            if (record.id === args.eventId) events.delete(event);
          }
          return null;
        }
        case "get_repositories":
          return { repositories: state.scanned ? [repository] : [] };
        case "get_settings":
          return structuredClone(settings);
        case "save_settings": {
          settings.config = { ...settings.config, ...args.config };
          if (args.geminiApiKey) {
            state.savedKeys.gemini = args.geminiApiKey;
            settings.has_gemini_api_key = true;
          }
          if (args.typesafeApiKey) {
            state.savedKeys.typesafe = args.typesafeApiKey;
            settings.has_typesafe_api_key = true;
          }
          if (args.clearGeminiApiKey) {
            delete state.savedKeys.gemini;
            settings.has_gemini_api_key = false;
          }
          if (args.clearTypesafeApiKey) {
            delete state.savedKeys.typesafe;
            settings.has_typesafe_api_key = false;
          }
          return structuredClone(settings);
        }
        case "test_connection":
          state.testCalls.push(args);
          return { ok: true, message: "Connection successful. Verified: gemini-3.5-flash-lite.", models: ["gemini-3.5-flash-lite"] };
        case "scan_repo": {
          state.scanCalls.push(args);
          window.__mockEmit("scan-progress", {
            repoPath: args.path, stage: "parsing", current: 1, total: 2,
            message: "Parsing source files (1/2)…",
          });
          await new Promise((resolve) => setTimeout(resolve, 500));
          state.scanned = true;
          return { repository: "fixture", root_path: "/fixture", files: 2, symbols: 5, imports: 1 };
        }
        case "get_overview":
          return { overview: { repos: 1, files: 2, symbols: 5, avg_score: 52 }, load_bearing: files.files.slice(0, 1) };
        case "get_graph":
          return graph;
        case "get_files":
          return files;
        case "get_file_detail":
          return { ...fileDetail, path: args.path };
        case "search_files":
          return { results: [] };
        case "ask_question":
          return { answer: "Offline answer from graph evidence.", evidence: [], semantic_matches: [] };
        case "generate_summaries":
          return { status: { summarized: 0, skipped: 0, errors: 0, total_candidates: 0 } };
        case "pick_folder":
          return "/fixture";
        case "reveal_in_folder":
          state.revealed.push(args.path);
          return null;
        case "delete_repository":
          state.deleted.push(args.repoPath);
          state.scanned = false;
          return { deleted: args.repoPath };
        default:
          throw new Error(`Unhandled Tauri command in desktop static smoke: ${cmd}`);
      }
    },
  };
  window.__TAURI__ = {};
})();
"""


def serve_static():
    handler = functools.partial(
        http.server.SimpleHTTPRequestHandler,
        directory=str(OUT),
    )
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, server.server_address[1]


async def run() -> None:
    server, port = serve_static()
    errors: list[str] = []
    console_errors: list[str] = []
    try:
        async with async_playwright() as playwright:
            browser = await playwright.chromium.launch()
            page = await browser.new_page(viewport={"width": 1440, "height": 900})
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("console", lambda message: console_errors.append(message.text) if message.type == "error" else None)
            await page.add_init_script(MOCK_TAURI)
            await page.goto(f"http://127.0.0.1:{port}/", wait_until="networkidle")

            # Empty state + offline hint render from the static export.
            await expect(page.get_by_text("Map your codebase")).to_be_visible()
            await expect(page.get_by_text("No AI keys configured")).to_be_visible()

            # Browse fills the path input.
            await page.get_by_role("button", name="Browse for folder").click()
            await expect(page.get_by_label("Repository path")).to_have_value("/fixture")

            # Drag-enter shows the overlay and drag-leave hides it.
            await page.evaluate("window.__mockEmit('tauri://drag-enter', { paths: ['/fixture'], position: { x: 1, y: 1 } })")
            await expect(page.get_by_test_id("drop-overlay")).to_be_visible()
            await page.evaluate("window.__mockEmit('tauri://drag-leave', null)")
            await expect(page.get_by_test_id("drop-overlay")).to_have_count(0)

            # Drop starts a scan, streams progress, and transitions to the workspace.
            await page.evaluate("window.__mockEmit('tauri://drag-drop', { paths: ['/fixture'], position: { x: 1, y: 1 } })")
            await expect(page.get_by_text("Parsing source files (1/2)…")).to_be_visible()
            await expect(page.get_by_text("Repository scanned successfully.")).to_be_visible()
            await expect(page.locator(".repo-name")).to_have_text("fixture")
            await expect(page.get_by_role("button", name="Reveal repository in folder")).to_be_visible()
            assert await page.evaluate("window.__mockState.scanCalls[0]") == {
                "path": "/fixture", "summarize": False, "incremental": True
            }

            # Reveal in folder and settings save round-trip.
            await page.get_by_role("button", name="Reveal repository in folder").click()
            assert await page.evaluate("window.__mockState.revealed") == ["/fixture"]

            await page.get_by_role("button", name="Settings", exact=True).click()
            await expect(page.get_by_role("dialog", name="Settings")).to_be_visible()
            await expect(page.get_by_text("No Gemini key saved")).to_be_visible()
            await page.get_by_label("Gemini API key").fill("test-gem-key")
            await page.get_by_label("Decision provider").select_option("gemini_decision")
            await page.get_by_role("button", name="Test connection").click()
            await expect(page.get_by_text("Connection successful.")).to_be_visible()
            await page.get_by_role("button", name="Save settings").click()
            await expect(page.get_by_text("Settings saved.")).to_be_visible()
            state = await page.evaluate("window.__mockState")
            assert state["savedKeys"]["gemini"] == "test-gem-key"
            assert state["testCalls"][0]["geminiApiKey"] == "test-gem-key"
            await page.get_by_role("button", name="Close", exact=True).click()

            # Palette shortcut works in desktop mode.
            palette_input = page.get_by_role("textbox", name="Search files, symbols, or ask Cartographer...")
            await page.keyboard.press("Control+k")
            await expect(palette_input).to_be_visible()
            await page.keyboard.press("Escape")
            await expect(palette_input).to_have_count(0)

            # Delete asks for confirmation and returns to the empty state.
            await page.get_by_role("button", name="Remove repository from local index").click()
            await expect(page.get_by_role("dialog", name="Remove repository from local index?")).to_be_visible()
            await page.get_by_role("button", name="Remove repository", exact=True).click()
            await expect(page.get_by_text("Removed fixture from the local index.")).to_be_visible()
            await expect(page.get_by_text("Map your codebase")).to_be_visible()
            assert await page.evaluate("window.__mockState.deleted") == ["/fixture"]

            await browser.close()
    finally:
        server.shutdown()
        server.server_close()

    if errors or console_errors:
        raise AssertionError(f"page errors={errors}, console errors={console_errors}")
    print("Desktop static export smoke passed.")


if __name__ == "__main__":
    asyncio.run(run())
