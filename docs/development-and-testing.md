# Development & Testing

The test tiers progress from fast, service-free checks to isolated Neo4j and browser integration. Providers are mocked in all automated tiers.

---

## Default local gate

Run the normal local checks:

```bash
bash ./check.sh
```

This runs Rust unit tests, backend pytest with the **90% coverage floor**, Ruff, mypy, frontend Vitest with the **85% coverage target**, TypeScript checking, and the desktop core Cargo tests. It does not start Docker services or make AI-provider requests.

---

## Desktop app checks

```bash
# Pure-Rust desktop core (no Tauri/webkit needed)
cargo test --manifest-path src-tauri/Cargo.toml -p cartographer-desktop-core
cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets -- -D warnings
cargo fmt --manifest-path src-tauri/Cargo.toml -p cartographer-desktop -p cartographer-desktop-core -- --check

# Static export used by the Tauri bundle
(cd frontend && npm run build:desktop)
```

See [Desktop App](desktop.md) for full build and release instructions.

---

## Neo4j integration

```bash
# Requires Docker Engine and Docker Compose.
./scripts/test-integration.sh
```

This starts a uniquely named disposable Neo4j service, runs direct-store and public-API scan/read/rescan tests against temporary repositories, and removes its Compose resources on exit. GitHub Actions runs it in the separate `integration` job.

---

## Browser E2E

Install Chromium once, then run the production-build browser suite:

```bash
(cd backend && uv run playwright install chromium)
./scripts/test-e2e.sh
```

Port `5183` must be available. The suite intercepts API requests with controlled fixtures and covers empty/loading states, scan and recovery flows, graph/file/risk inspection, questions and evidence, keyboard focus, and horizontal overflow at mobile, tablet, and desktop viewport sizes. It then builds the desktop static export and runs a desktop-mode smoke test with mocked Tauri IPC, covering offline hints, folder browse, drag-enter/leave/drop, streamed scan progress, reveal-in-folder, Settings test/save, `Ctrl+K`, and confirmed repository removal. It owns and stops its frontend server. GitHub Actions runs it in the separate `e2e` job and installs Chromium system dependencies.

---

## Continuous Integration

For pushes to `main` and pull requests, GitHub Actions defines four independent jobs: `check`, `desktop`, `integration`, and `e2e`. Their results are reported separately; the service-backed and browser tiers do not slow or add dependencies to the default local gate. The `check` job also installs `libdbus-1-dev` and `pkg-config` because `check.sh` runs the pure-Rust desktop core tests. The `desktop` job installs Linux Tauri dependencies (including `libdbus-1-dev` and `pkg-config`), checks desktop formatting and clippy, runs the pure-Rust desktop core tests, and builds the Tauri app in debug mode without bundling. Pushing a `v*` tag triggers `.github/workflows/release.yml`, which builds macOS arm64/x64 DMGs, Windows x64 `.msi`/`.exe` installers, and Linux x64 `.deb`/`.rpm`/`.AppImage` bundles and uploads them to a draft GitHub Release.

---

## Optional live-provider smoke

The provider smoke command is local-only and **never runs in CI**. It requires the explicit `RUN_LIVE_PROVIDER_SMOKE=1` opt-in, sends one direct request with a 45-second timeout, and may use network access or incur provider charges. Set the required provider configuration securely in your shell before running it:

```bash
# Gemini: provide GEMINI_API_KEY in the environment.
RUN_LIVE_PROVIDER_SMOKE=1 LLM_PROVIDER=gemini \
  ./scripts/test-live-provider-smoke.sh

# Or Ollama: provide the URL of the local server.
RUN_LIVE_PROVIDER_SMOKE=1 LLM_PROVIDER=ollama \
  OLLAMA_BASE_URL=http://localhost:11434 \
  ./scripts/test-live-provider-smoke.sh
```

This smoke check is intentionally excluded from `check.sh`, integration tests, browser tests, and CI. The automated test suite uses fake provider clients and does not send live requests.
