# Security, Deployment & API Surface

This guide covers Cartographer's local-first security model, production hardening checklist, Docker Compose topology, REST API endpoints, and the standalone desktop app's security model.

For environment variable defaults and detailed security behavior, see [Architecture](architecture.md#api-security-model). For desktop installation, keychain storage, and release details, see [Desktop App](desktop.md).

---

## Security & Privacy

Cartographer is designed around a local-first workflow.

### Repository boundaries

`ALLOWED_REPO_ROOTS` can restrict which local paths are eligible for analysis.

### API authentication

When configured, `API_TOKEN` protects the API using either:

- Bearer authentication
- `X-API-Key`

### Resource controls

The backend provides configurable limits for:

- repository file count
- scan request frequency
- graph node count
- graph edge count
- summary limits

### Source-code handling

The structural analysis itself operates on local repository files.

External model providers are only involved when those providers are enabled.

Generative summarization uses bounded source snippets rather than automatically sending entire repositories.

For environments requiring stronger privacy guarantees, Ollama can be used as the local generative fallback.

### Hardening for non-dev deployments

The default `docker-compose.yml` is tuned for local development:

- **App plane is loopback-only.** Backend (`:8000`) and frontend (`:5173`) are published via `${HOST_BIND:-127.0.0.1}` — they are unreachable from other machines unless you explicitly set `HOST_BIND=0.0.0.0` in `.env`.
- **Neo4j admin plane is always loopback-only.** Browser (7474) and Bolt (7687) are hard-pinned to `127.0.0.1` and reach the backend over the internal compose network.
- **Health-gated boot order.** The backend starts only after Neo4j reports healthy; the frontend only after the backend does. Each service ships a container healthcheck (`wget`/`python` probes against `/api/health`), and `/api/health` stays token-free so probes keep working with `API_TOKEN` configured.
- **Privilege hygiene.** Backend and frontend containers set `no-new-privileges:true`.

Before exposing anything beyond your machine, the minimum bar is:

```bash
# 1. A strong API token (every /api endpoint except /api/health):
python -c "import secrets; print(secrets.token_urlsafe(32))"   # → API_TOKEN

# 2. A generated Neo4j password (compose fails fast without one):
openssl rand -base64 24                                        # → NEO4J_PASSWORD

# 3. Explicit opt-in for network exposure:
HOST_BIND=0.0.0.0

# 4. Tighten CORS to the actual frontend origin(s):
CORS_ORIGINS=https://your-frontend-origin
```

With `HOST_BIND=127.0.0.1` (the default), `API_TOKEN` can stay empty for single-user local use — nothing is reachable off-machine.

Jev's third-party call volume per fan-out is additionally bounded by `JEV_MAX_CALLS_PER_SCAN` (≤ 0 = unlimited, the default; see [Two-Tier AI Architecture](analysis-and-ai.md#two-tier-ai-architecture)).

---

## Desktop App Security Model

The standalone desktop app (Tauri v2) has no server, API token, CORS surface, or rate limiter; all data stays in the local application-data directory:

- **Strict CSP and no webview network**: the Tauri window loads only bundled static assets and IPC. External model requests (Gemini, Jev, Gemini Decision) are sent from Rust over `reqwest` + `rustls`; the webview cannot make external requests.
- **Keychain-only secrets**: Gemini and TypeSafe API keys are stored in the OS keychain (`codebase-cartographer` service). If the Linux Secret Service is unavailable, keys live in memory for the current session only and Settings displays a visible "not persisted" warning. There is no plaintext key-file fallback, and settings responses return presence flags only.
- **No secrets in the bundle**: the desktop build clears `NEXT_PUBLIC_API_BASE`, `NEXT_PUBLIC_API_TOKEN`, and `NEXT_PUBLIC_DEFAULT_REPO` before static export, and `.env` is never copied into the app.
- **Minimal Tauri permissions**: capabilities allow only `core:default`, `dialog:default`, and `opener:default` — no filesystem or shell plugin. All IO happens in Rust, and path containment is checked before reading file contents for summaries.
- **Local-only deletion**: removing a repository from the index deletes only its rows from `cartographer.db`; files on disk are never touched, and the UI requires confirmation first.
- **Settings**: non-secret configuration lives in `settings.json` in the app-data directory (`~/Library/Application Support/com.codebasecartographer.desktop/` on macOS).

---

## Docker

The repository can run as a three-service stack:

```text
┌───────────────────────────┐
│         Frontend          │
│       Next.js / React     │
│         :5173             │
└─────────────┬─────────────┘
              │
              ▼
┌───────────────────────────┐
│          Backend          │
│        FastAPI            │
│          :8000            │
└─────────────┬─────────────┘
              │
              ▼
┌───────────────────────────┐
│          Neo4j            │
│    Graph + Vector Index   │
│      :7474 / :7687       │
└───────────────────────────┘
```

Ollama can optionally run on the host and provide local generation/embedding fallback support.

---

## API Surface

All endpoints are exposed beneath `/api`.

| Method | Endpoint | Purpose |
|---|---|---|
| `GET` | `/api/health` | API + Neo4j health status |
| `POST` | `/api/scan` | Scan or incrementally rescan a repository |
| `GET` | `/api/overview` | Repository statistics + load-bearing files |
| `GET` | `/api/repositories` | Indexed repositories |
| `DELETE` | `/api/repositories?repo_path=...` | Purge an indexed repository and its graph data; requires `API_TOKEN` to be configured |
| `GET` | `/api/files` | Indexed file metadata |
| `GET` | `/api/graph` | Bounded graph slice + architectural clusters |
| `GET` | `/api/search` | Keyword file/symbol/dependency search |
| `POST` | `/api/query` | Architecture Q&A |
| `POST` | `/api/impact` | Dependency impact analysis |
| `GET` | `/api/file-detail` | Detailed file inspection |
| `POST` | `/api/summaries` | AI summary generation |
