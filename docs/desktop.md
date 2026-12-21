# Desktop App

Codebase Cartographer ships as a standalone desktop application built with
[Tauri v2](https://v2.tauri.app/). It embeds the existing Rust analysis core,
the static-exported Next.js frontend, and a local SQLite graph store in one
native binary.

The desktop app has **no runtime dependency on Docker, Neo4j, Python, or Node.js**.
The web/Docker workflow remains supported separately; see the [README](../README.md)
and [Architecture](architecture.md).

---

## Install and Run

Download the installer for your platform from the GitHub Releases page:

| Platform | Artifact |
|---|---|
| macOS (Apple Silicon) | `Codebase Cartographer_<version>_aarch64.dmg` |
| macOS (Intel) | `Codebase Cartographer_<version>_x64.dmg` |
| Windows (x64) | `.msi` or `.exe` (NSIS) installer |
| Linux (x64) | `.AppImage` (plus `.deb`/`.rpm` where available) |

Local release builds are written to:

```text
src-tauri/target/release/bundle/
```

On macOS, pre-built and local builds are currently unsigned and not notarized.
If Gatekeeper reports **“Codebase Cartographer is damaged and can’t be opened”**
(caused by the download quarantine flag on Apple Silicon), clear it once in
Terminal and launch the app normally:

```bash
xattr -cr "/Applications/Codebase Cartographer.app"
```

On Intel Macs, right-click the app and choose **Open** on first launch if
prompted. On Linux, AppImage builds need FUSE or can be run with
`--appimage-extract-and-run`.

### First Scan

1. Launch **Codebase Cartographer**.
2. Click **Browse for folder**, type a repository path, or drag a folder onto
   the window.
3. Click **Analyze repository** (or drop the folder) to start scanning.

Progress is streamed from the Rust core through Tauri events, including Git
history mining, file discovery, Tree-sitter parsing, import resolution, and
optional AI enrichment.

Everything below works offline without any API key:

- File discovery, Tree-sitter symbol parsing, and Git churn mining
- Import resolution and deterministic load-bearing risk scoring
- Dependency graph, file explorer, search, and inspector
- Change-impact tracing and deterministic Markdown impact explanation
- Evidence-based **Ask Cartographer** answers (the answer is assembled from
  matched graph evidence instead of generated prose)
- Local persistence across restarts via SQLite

AI keys unlock optional enrichment: architectural roles, test/framework
detection, semantic risk, dead-code candidates, summaries, embeddings, and
generative explanations.

---

## Local Data

Application data lives in the OS application-data directory for the bundle
identifier `com.codebasecartographer.desktop`:

| Platform | Data directory |
|---|---|
| macOS | `~/Library/Application Support/com.codebasecartographer.desktop/` |
| Windows | `%APPDATA%\com.codebasecartographer.desktop\` |
| Linux | `~/.local/share/com.codebasecartographer.desktop/` |

The directory contains:

- `cartographer.db` — SQLite database with repositories, files, symbols,
  imports, external dependencies, and summaries. Debug builds use
  `cartographer-dev.db`.
- `settings.json` — non-secret AI and scan configuration only. API keys are
  never written to this file.

Use **Reveal in folder** to open an indexed repository in Finder/Explorer.
**Remove** deletes a repository from the local SQLite index only; files on disk
are never touched. Removal asks for confirmation first.

If a previously remembered repository is missing from the local index, the app
clears the stale selection and lets you pick another repository or rescan.

---

## AI Configuration

Open **Settings** from the gear icon in the workspace top bar, the link in the
empty state, or `Cmd+,` / `Ctrl+,`.

### API keys

- **Gemini API key** — used for Gemini text generation, embeddings, and
  optionally the Gemini Decision API.
- **TypeSafe API key** — used for Jev structured decisions.

Keys are stored in the OS keychain (macOS Keychain, Windows Credential Manager,
Linux Secret Service). If the Linux Secret Service is unavailable, keys are
kept for the current session only and the Settings dialog shows a visible
"not persisted" warning. There is no plaintext key-file fallback.

The settings API never returns raw keys to the frontend; it only reports
presence flags (`has_gemini_api_key`, `has_typesafe_api_key`,
`keychain_available`). The Settings dialog lets you replace or clear saved keys
and test the connection before saving.

### Decision provider

Structured enrichment decisions can run through either provider:

| Setting | Behavior |
|---|---|
| `auto` (default) | Use Jev when a TypeSafe key exists and Jev is enabled; otherwise use Gemini Decision when a Gemini key exists; otherwise disable decisions. |
| `jev` | Use TypeSafe Jev only. |
| `gemini_decision` | Use the Gemini Decision API instead of Jev. |
| `none` | Disable structured decisions. |

The Gemini Decision client calls
`POST https://generativelanguage.googleapis.com/v1beta/decisions` with the
`x-goog-api-key` header (never a query parameter) and supports the
`gemini-decision-2` (default) and `gemini-decision-1` models. Score answers are
shifted from the API's zero-based scale to Jev's 1..N rubric scale so downstream
enrichment logic is provider-agnostic.

### Defaults

| Setting | Default |
|---|---|
| Gemini model | `gemini-3.5-flash-lite` |
| Gemini embedding model | `gemini-embedding-001` (`768` dimensions) |
| Decision provider | `auto` |
| Gemini Decision model | `gemini-decision-2` |
| Jev model | `jev-latest` |
| Jev calls per scan | `500` |
| Jev batch concurrency | `5` |
| Summary max files / chars | `120` / `4000` |
| Scan max files / file bytes | `10000` / `2000000` |
| Scan max repositories | `50` |

When a TypeSafe key is configured, all ten Jev enrichment bonds run
automatically within the per-scan call budget. Set **Max Jev calls per scan** to
`0` to disable Jev decision calls without removing the key. Jev and Gemini
requests are sent from Rust using `reqwest` with `rustls`; the webview is not
allowed to make external network requests.

Ollama remains available as a local fallback provider in the configuration
(`http://localhost:11434`), but no key is required.

---

## Security Model

- **Strict CSP**: the Tauri window only loads bundled assets and IPC; external
  connections are blocked at the webview boundary. AI and provider HTTP calls
  happen in Rust.
- **No secrets in the bundle**: the desktop frontend build clears
  `NEXT_PUBLIC_API_BASE`, `NEXT_PUBLIC_API_TOKEN`, and
  `NEXT_PUBLIC_DEFAULT_REPO` before static export, and `.env` is never copied
  into the app.
- **Keychain-only secrets**: keys are kept in the OS keychain, or in memory for
  the current session on Linux when Secret Service is unavailable. Settings
  responses expose presence flags only.
- **Minimal permissions**: the Tauri capability allows only `core:default`,
  `dialog:default`, and `opener:default`. There is no filesystem or shell plugin;
  all file IO happens in Rust. Repository removal is local-only and confirmed in
  the UI.
- **Path containment**: summary generation verifies resolved file paths stay
  inside the scanned repository root before reading file contents.

---

## Desktop Development

### Prerequisites

- Node.js 22+ and npm
- Rust `1.94.0` (pinned in CI; the Tauri workspace lives in `src-tauri/`)
- Platform build dependencies for Tauri v2:
  - macOS: Xcode Command Line Tools
  - Windows: Microsoft C++ Build Tools and WebView2 (included with Windows 10/11)
  - Ubuntu/Debian:
    ```bash
    sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
      libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev patchelf \
      libdbus-1-dev pkg-config
    ```

### Install

```bash
npm ci                      # Tauri CLI (dev dependency at repo root)
(cd frontend && npm ci)     # Next.js frontend
```

### Run

```bash
npm run desktop:dev         # tauri dev: starts Next.js dev server + Tauri shell
```

`beforeDevCommand` runs `npm --prefix frontend run dev` on port `5173`.

### Build installers

```bash
npm run desktop:build       # tauri build: static export + release bundles
```

The build runs `frontend/scripts/build-desktop.mjs`, which sets
`CARTOGRAPHER_DESKTOP=1`, clears web-only `NEXT_PUBLIC_*` variables, and runs a
static `next build` into `frontend/out`. Tauri then embeds that output in the
binary and produces platform installers in
`src-tauri/target/release/bundle/`.

Build only the frontend static export:

```bash
(cd frontend && npm run build:desktop)
```

Regenerate app icons from `src-tauri/icons/icon.svg` (requires `sharp` from
`frontend/node_modules` and macOS `iconutil` for `.icns`):

```bash
npm run desktop:icons
```

### Architecture

```text
src-tauri/
├── Cargo.toml                       # workspace: desktop shell + core crate
├── tauri.conf.json                  # bundle config, CSP, build commands
├── capabilities/default.json        # core + dialog + opener permissions
├── icons/                           # generated PNG/ICNS/ICO app icons
├── src/
│   ├── main.rs
│   └── lib.rs                       # Tauri commands, state, scan progress events
└── crates/cartographer-desktop-core/
    ├── src/
    │   ├── store/                   # SQLite schema and graph queries
    │   ├── ai/                      # Gemini, Jev, Gemini Decision, connection test
    │   ├── analysis/                # impact explanation, Ask, summaries
    │   ├── enrichment.rs            # decision-bond orchestration
    │   ├── settings.rs              # settings.json + keychain integration
    │   ├── keychain.rs              # OS keychain abstraction
    │   ├── scan.rs                  # scan pipeline
    │   └── paths.rs                 # cross-platform path canonicalization
    └── tests/                       # integration tests (store, AI, analysis, scan)
```

`cartographer-desktop-core` is pure Rust and does not depend on Tauri, so its
logic is tested without a window. It reuses the existing
`backend/rust` `cartographer_core` crate for discovery, Tree-sitter parsing,
Git history, import resolution, and deterministic risk scoring. The shared
crate keeps PyO3 behind an opt-in `python` Cargo feature so the Python extension
continues to build unchanged.

The frontend talks to the backend through `frontend/src/lib/transport.ts`:
when running inside Tauri (`window.__TAURI_INTERNALS__`), API calls in
`frontend/src/lib/api.ts` are dispatched to Tauri commands instead of HTTP.
Tauri command arguments are passed in camelCase from JS and mapped to snake_case
Rust parameters.

Desktop commands: `scan_repo`, `get_repositories`, `delete_repository`,
`get_files`, `get_overview`, `get_graph`, `search_files`, `get_file_detail`,
`analyze_impact`, `ask_question`, `generate_summaries`, `get_settings`,
`save_settings`, `test_connection`, `pick_folder`, `reveal_in_folder`.

Events:

- `scan-progress` — `{repoPath, stage, current, total, message}` while a scan
  runs.
- File drag/drop is handled through Tauri's webview drag-drop event and starts
  a scan when a folder is dropped.

### Tests and checks

```bash
# Desktop core (no Tauri/webkit required)
cargo test --manifest-path src-tauri/Cargo.toml -p cartographer-desktop-core
cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -p cartographer-desktop -p cartographer-desktop-core -- --check

# Frontend
(cd frontend && npm test -- --coverage && npx tsc --noEmit)
```

`bash ./check.sh` also runs the desktop core tests, alongside the existing
backend Rust/Python and frontend suites.

The desktop core tests cover SQLite persistence and reopen, graph/search/impact
queries, AI provider contracts (including the Gemini Decision API), enrichment,
analysis offline fallbacks, settings/keychain behavior, and a real offline scan
of this repository verifying persistence across store reopen.

`frontend/e2e/desktop_static.py` (run by `./scripts/test-e2e.sh`) loads the
static desktop export in Chromium with mocked Tauri IPC and verifies the
desktop UX end to end: offline hint, folder browse, drag enter/leave/drop,
streamed scan progress, workspace transition, reveal in folder, Settings
connection test and save, command palette shortcut, and confirmed repository
removal. Tauri detection is deferred until after mount so the static HTML and
first client render match without hydration errors.

### CI and releases

- `.github/workflows/ci.yml` has a `desktop` job that installs Linux Tauri
  dependencies, checks formatting/clippy, runs the desktop core tests, and
  builds the Tauri app in debug mode without bundling.
- `.github/workflows/release.yml` runs on `v*` tags. It builds macOS arm64 and
  x64 DMGs, a Windows x64 installer, and a Linux x64 AppImage, then uploads the
  artifacts to a draft GitHub Release via `tauri-apps/tauri-action`.

### Known limitations (v1.0)

- Auto-update is deferred to v1.1; there is no updater plugin or signing
  configuration yet.
- macOS builds are signed/notarized only if you add signing secrets to the
  release workflow.
- The desktop app does not include the Docker/Neo4j workflow or a Python
  runtime; it is a standalone local store and scanner.
