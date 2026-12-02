# Development & Testing

The test tiers progress from fast, service-free checks to isolated Neo4j and browser integration. Providers are mocked in all automated tiers.

---

## Default local gate

Run the normal local checks:

```bash
bash ./check.sh
```

This runs Rust unit tests, backend pytest with the **90% coverage floor**, Ruff, mypy, frontend Vitest with the **85% coverage target**, and TypeScript checking. It does not start Docker services or make AI-provider requests.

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

Port `5183` must be available. The suite intercepts API requests with controlled fixtures and covers empty/loading states, scan and recovery flows, graph/file/risk inspection, questions and evidence, keyboard focus, and horizontal overflow at mobile, tablet, and desktop viewport sizes. It owns and stops its frontend server. GitHub Actions runs it in the separate `e2e` job and installs Chromium system dependencies.

---

## Continuous Integration

For pushes to `main` and pull requests, GitHub Actions defines three independent jobs: `check`, `integration`, and `e2e`. Their results are reported separately; the service-backed and browser tiers do not slow or add dependencies to the default local gate.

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
