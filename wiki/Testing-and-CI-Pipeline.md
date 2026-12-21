# Testing & CI Pipeline

Automated verification is split into independent tiers so fast local checks stay service-free while Neo4j, browser, and desktop builds run in isolation. All automated tiers mock external AI providers.

---

## Pipeline & Gate Topology

```mermaid
flowchart TD
    PR["Push to main / Pull Request"] --> CI["GitHub Actions (.github/workflows/ci.yml)"]

    CI --> J1["Job 1: check\n(Python 3.12 · Node 22 · Rust 1.94.0)"]
    CI --> J2["Job 2: integration\n(Docker Neo4j)"]
    CI --> J3["Job 3: e2e\n(Playwright Chromium + desktop static smoke)"]
    CI --> J4["Job 4: desktop\n(Linux Tauri deps · Rust 1.94.0)"]

    J1 --> G1["Credential Guard\n(.env* & docker-compose.yml)"]
    G1 --> G2["bash ./check.sh"]
    G2 --> C1["Cargo unit tests (Rust)"]
    G2 --> C2["pytest (90% coverage floor)"]
    G2 --> C3["Ruff + mypy"]
    G2 --> C4["Vitest (85% coverage target) + tsc"]
    G2 --> C5["Desktop core Cargo tests\n(cartographer-desktop-core)"]

    J2 --> I1["./scripts/test-integration.sh\n(Disposable Neo4j · scan/read/rescan)"]
    J3 --> E1["./scripts/test-e2e.sh\n(Port 5183 · Mobile/Tablet/Desktop)\n+ frontend/e2e/desktop_static.py"]
    J4 --> D1["cargo fmt --check (desktop packages)\ncargo test -p cartographer-desktop-core\ncargo clippy --workspace -D warnings\nnpx tauri build --debug --no-bundle"]
```

---

## Test Tiers Reference

| Tier | Command | External Services | Purpose |
|---|---|---|---|
| **Local Gate** | `bash ./check.sh` | None (mocked) | Rust unit tests, backend `pytest` (`>= 90%` cov), Ruff, `mypy`, frontend Vitest (`>= 85%` cov), `tsc`, desktop core Cargo tests |
| **Neo4j Integration** | `./scripts/test-integration.sh` | Disposable Docker Neo4j | Direct-store + public-API scan/read/rescan tests against temp repos; tears down Compose resources on exit |
| **Browser E2E** | `./scripts/test-e2e.sh` | Production Next.js (`:5183`) + mocked API / mocked Tauri IPC | Empty/loading states, scan/recovery, graph/inspector, Q&A, keyboard focus, responsive overflow, plus desktop static-export UX smoke |
| **Desktop Core** | `cargo test --manifest-path src-tauri/Cargo.toml -p cartographer-desktop-core` | None | SQLite store/reopen, incremental scan, search/impact/risk contracts, Gemini/Jev/Gemini Decision wiremock tests, keychain/settings, real-repo offline persistence |
| **Live Provider Smoke** | `RUN_LIVE_PROVIDER_SMOKE=1 ./scripts/test-live-provider-smoke.sh` | Gemini or local Ollama | **Local opt-in only (never in CI)**; single 45s-timeout request |

---

## Desktop Release Workflow

Pushing a `v*` tag triggers `.github/workflows/release.yml`, which builds macOS arm64 and x64 DMGs, a Windows x64 installer, and a Linux x64 AppImage with `tauri-apps/tauri-action` and uploads them to a draft GitHub Release. Auto-update is deferred to v1.1.
