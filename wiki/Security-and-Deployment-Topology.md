# Security & Deployment Topology

Cartographer is designed around a **local-first, loopback-only** default posture with explicit opt-in for network exposure. The standalone desktop app goes further: it has no server or network listener at all. See [`docs/desktop.md`](https://github.com/mahinigam/codebase-cartographer/blob/main/docs/desktop.md).

---

## 1. Docker Compose Network & Trust Boundaries

```mermaid
flowchart LR
    Host["Host Machine\n(127.0.0.1 loopback by default)"]

    subgraph Compose["Docker Compose Internal Network"]
        FE["frontend (Next.js)\n:5173\nno-new-privileges:true"]
        BE["backend (FastAPI + Rust)\n:8000\nno-new-privileges:true"]
        N4J["neo4j:5-community\n:7474 / :7687\n(apoc)"]
    end

    Repo[("Target Repository\n./:/workspace:ro")]
    Oll["Host Ollama (optional)\nhost.docker.internal:11434"]

    Host -->|"HOST_BIND:-127.0.0.1 :5173"| FE
    Host -->|"HOST_BIND:-127.0.0.1 :8000"| BE
    Host -->|"Hard-pinned 127.0.0.1 :7474/:7687"| N4J

    FE -->|"http://backend:8000"| BE
    BE -->|"bolt://neo4j:7687"| N4J
    BE -->|"Read-only mount"| Repo
    BE -.->|"Optional local LLM"| Oll
```

### Health-Gated Boot Order

1. `neo4j` starts and passes HTTP check on `:7474`.
2. `backend` starts only after `neo4j` is `service_healthy` and passes `/api/health`.
3. `frontend` starts only after `backend` is `service_healthy`.

---

## 2. Security Controls

| Control | Configuration | Behavior |
|---|---|---|
| **API Auth** | `API_TOKEN` | Protects all `/api/*` routes except `/api/health` (`Authorization: Bearer` or `X-API-Key`). `DELETE /api/repositories` is disabled unless `API_TOKEN` is set. |
| **Path Allowlist** | `ALLOWED_REPO_ROOTS` | Comma-separated root paths eligible for scanning (`docker-compose.yml` sets `/workspace`). Symlinks escaping the repo root are rejected in Rust. |
| **Rate Limiting** | `SCAN_RATE_LIMIT_PER_MINUTE` | Sliding-window limit (default `6`) on `/api/scan`, `DELETE /api/repositories`, `/api/query`, `/api/impact`, `/api/summaries`. |
| **Resource Caps** | `SCAN_MAX_FILES`, `SCAN_MAX_FILE_BYTES`, `SCAN_MAX_REPOSITORIES`, `SUMMARY_MAX_FILES`, `SUMMARY_MAX_CHARS` | Bounds memory, Neo4j growth, and LLM snippet size (`<= 0` disables scan caps). |
| **CORS** | `CORS_ORIGINS` | Default `http://localhost:5173`; `GET` and `POST` only; `DELETE` excluded from cross-origin browser calls. |

> [!IMPORTANT]
> **Non-dev exposure checklist:** Keep `NEO4J_PASSWORD` generated (`openssl rand -base64 24`), set a strong `API_TOKEN`, set `HOST_BIND=0.0.0.0` only when intentionally exposing, and restrict `CORS_ORIGINS` to your exact frontend origin(s).

---

## Desktop App Security Model (Tauri v2)

```mermaid
flowchart LR
    subgraph Desktop["Codebase Cartographer Desktop"]
        WV["Webview: static bundled assets only\n(strict CSP · no external network)"]
        RS["Rust core + reqwest/rustls\n(all provider HTTP calls)"]
        DB[("Local app-data dir\ncartographer.db + settings.json\n(no secrets)")]
        KC[("OS Keychain\nGemini + TypeSafe keys")]
    end
    EXT["Gemini / Jev / Gemini Decision APIs"]

    WV -->|"Tauri IPC (16 commands + events)"| RS
    RS --> DB
    RS --> KC
    RS -->|"x-goog-api-key / Bearer"| EXT
```

| Control | Behavior |
|---|---|
| **Strict CSP** | Webview loads only bundled assets and IPC; AI/provider HTTP is sent from Rust, never from the webview. |
| **Keychain-only secrets** | Keys live in the OS keychain (`codebase-cartographer` service). On Linux without Secret Service, keys are session-only with a visible warning in Settings. No plaintext key file exists, and settings responses return presence flags only. |
| **No secrets in bundle** | Static desktop build clears `NEXT_PUBLIC_API_BASE`, `NEXT_PUBLIC_API_TOKEN`, and `NEXT_PUBLIC_DEFAULT_REPO`; `.env` is never copied into the app. |
| **Minimal permissions** | Tauri capabilities allow only `core:default`, `dialog:default`, `opener:default` — no filesystem or shell plugin. |
| **Local-only removal** | Removing a repository deletes only local SQLite rows after confirmation; repository files on disk are untouched. |
| **No auth surface** | No API token, CORS, rate limiter, or `/health` endpoint; data stays in the app-data directory. |

---

## 3. API Surface (`/api`)

| Method | Endpoint | Auth | Purpose |
|---|---|---|---|
| `GET` | `/api/health` | Token-free | API + Neo4j health probe |
| `POST` | `/api/scan` | `API_TOKEN` (if set) | Scan or incrementally rescan a repository |
| `GET` | `/api/overview` | `API_TOKEN` (if set) | Repository statistics + load-bearing files |
| `GET` | `/api/repositories` | `API_TOKEN` (if set) | List indexed repositories |
| `DELETE` | `/api/repositories?repo_path=...` | **Requires `API_TOKEN`** | Purge an indexed repository and its graph data |
| `GET` | `/api/files` | `API_TOKEN` (if set) | List indexed file metadata |
| `GET` | `/api/graph` | `API_TOKEN` (if set) | Bounded graph slice (default `80/200`, max `400/2000`) + clusters |
| `GET` | `/api/search` | `API_TOKEN` (if set) | Keyword file/symbol/dependency search |
| `POST` | `/api/query` | `API_TOKEN` (if set) | Architecture Q&A |
| `POST` | `/api/impact` | `API_TOKEN` (if set) | Dependency impact analysis + refactor safety |
| `GET` | `/api/file-detail` | `API_TOKEN` (if set) | Detailed file inspection (symbols, imports, dependents) |
| `POST` | `/api/summaries` | `API_TOKEN` (if set) | AI summary + embedding generation |
