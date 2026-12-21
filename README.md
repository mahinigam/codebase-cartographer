# Codebase Cartographer

**Structural forensics and code-intelligence infrastructure for understanding software repositories.**

Codebase Cartographer turns a source repository into an **interactive knowledge graph of files, symbols, dependencies, Git history, structural risk, and semantic evidence** — shipped as a **standalone native desktop app** for macOS, Windows, and Linux with zero Docker, Neo4j, Python, or Node.js required.

It combines deterministic static analysis, graph reasoning, structured AI decisions, vector retrieval, and generative reasoning into a single local-first investigation workflow.

> **Understand the architecture before you change the code.**

![Codebase Cartographer interactive workspace inspecting pallets/flask](docs/assets/workspace-graph.png)
*Interactive dependency graph and file inspector running on [`pallets/flask`](https://github.com/pallets/flask) (`src/flask/app.py` selected).*

---

## Why Codebase Cartographer?

A large repository does not come with a reliable architectural map.

The important relationships are distributed across imports, dependency chains, historical changes, shared utilities, undocumented modules, and patterns that only become obvious when many signals are considered together.

Cartographer is built around a simple idea:

**Software architecture should be derived from evidence, not guessed from filenames or generated from an LLM alone.**

It helps answer questions such as:

- **Where does this behavior actually live?**
- **Which files are structurally load-bearing?**
- **What is likely to be affected if I change this module?**
- **Which parts of the repository are tightly coupled?**
- **Does this file appear to be test code, infrastructure, UI, or business logic?**
- **Which modules deserve architectural attention first?**
- **What does an unfamiliar file appear to do?**
- **Can I investigate the repository conversationally without losing the underlying evidence?**

---

## What It Does

Cartographer performs a multi-stage analysis of a repository:

```text
Repository
    │
    ▼
File Discovery
    │
    ├── Python AST analysis
    ├── JavaScript / TypeScript Tree-sitter analysis
    └── Git history mining
    │
    ▼
Dependency Resolution
    │
    ▼
Deterministic Structural Analysis
    │
    ├── Fan-in / fan-out
    ├── Complexity
    ├── Churn
    └── Load-bearing risk
    │
    ▼
Structured AI Analysis (Jev)
    │
    ├── Architectural role
    ├── Test detection
    ├── Framework detection
    ├── Semantic risk
    ├── Dead-code candidates
    ├── Query routing
    ├── Cluster assessment
    └── Refactor safety
    │
    ▼
Embedded SQLite Graph (desktop) · Neo4j (web stack)
    │
    ├── Files
    ├── Symbols
    ├── Import edges
    ├── External dependencies
    └── AI-generated summaries + embeddings
    │
    ▼
Investigation Layer
    │
    ├── Interactive dependency map
    ├── Risk hotspots
    ├── File inspector
    ├── Natural-language architecture Q&A
    └── Change-impact analysis
```

The important design decision is that **AI is not the foundation of the system**.

The repository is first converted into deterministic structural evidence. AI then enriches, classifies, prioritizes, and explains that evidence.

---

## Screenshots

Captured against a live scan of [`pallets/flask`](https://github.com/pallets/flask) (`83` files, `1,622` symbols, `648` imports, with Jev structured analysis and Gemini summaries enabled).

| View | Description |
|---|---|
| ![Impact analysis on src/flask/app.py](docs/assets/impact-analysis.png) | **Impact Analysis** — Traces direct (`6`) and transitive (`100`) dependents with red dashed blast-radius edges, refactor-safety probability (`0.11`), and recommended strategy (`break-into-smaller-changes`). |
| ![Ask Cartographer Q&A panel](docs/assets/ask-cartographer.png) | **Ask Cartographer** — Answers natural-language architecture questions using graph evidence (matched files, risk scores, symbols, imports, dependents, and external dependencies). |
| ![Command palette search](docs/assets/command-palette.png) | **Command Palette (`Cmd+K`)** — Fast fuzzy search across indexed files and symbols, with one-key handoff to Ask Cartographer. |

---

## Desktop App (Recommended)

Codebase Cartographer runs as a **single native desktop binary** built with **Tauri v2**, a static **Next.js / React 19** frontend, the native **Rust analysis core**, and an embedded **SQLite** graph store — **no Docker, Neo4j, Python, or Node.js runtime required**.

- **100% offline core**: drag and drop a repository folder (or use Open Folder) to scan, explore the dependency graph, inspect symbols, score structural risk, mine Git churn, search with `Cmd+K`, and trace change impact with **no API key**.
- **Optional AI via OS keychain**: add your own Gemini and/or TypeSafe (Jev) keys in **Settings** (stored securely in macOS Keychain, Windows Credential Manager, or Linux Secret Service). You can also pick the Gemini Decision API instead of Jev, or fall back to local Ollama.
- **Local-only data**: graphs persist in a local SQLite database inside your app data directory. Removing a repository from the index never touches files on disk.

### Download

Pre-built installers for **macOS** (Apple Silicon & Intel), **Windows**, and **Linux** are published on [GitHub Releases](https://github.com/mahinigam/codebase-cartographer/releases).

> **macOS note:** Release builds are currently unsigned. If macOS says *"is damaged and can't be opened"* after downloading, clear the quarantine attribute once and relaunch:
>
> ```bash
> xattr -cr "/Applications/Codebase Cartographer.app"
> ```

### Build from source

Prerequisites:

- Node.js 22+ and npm
- Rust toolchain (`1.94.0`, pinned in `backend/rust-toolchain.toml`)
- On Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libdbus-1-dev pkg-config`

```bash
npm ci
(cd frontend && npm ci)
npm run desktop:build
```

For development with hot reload, run `npm run desktop:dev`. See [Desktop App](docs/desktop.md) for full details on AI configuration, data locations, security model, and releases.

---

## Web Stack (Self-Hosted / Docker)

The original FastAPI + Neo4j + Next.js web stack remains available for server or Docker-based workflows.

### Prerequisites

- Docker / Docker Compose
- Python 3.11+ (3.13 recommended)
- Rust toolchain (`1.94.0`, pinned in `backend/rust-toolchain.toml`) + `maturin`
- `uv`
- Node.js 22+
- npm

### 1. Configure environment

```bash
./scripts/setup.sh
```

This copies `.env.example` to `.env` (if missing) and generates a random
`NEO4J_PASSWORD` if one is not already set. Configure any AI providers you intend
to use in `.env` (or use a local Ollama setup).

> **Troubleshooting:** If you change `NEO4J_PASSWORD` in `.env` after Neo4j has
> already been initialized, run `docker compose down -v` to reset the
> `neo4j_data` volume.

### 2. Start Neo4j

```bash
docker compose up -d neo4j
```

### 3. Start the backend

```bash
cd backend
uv sync
uv run maturin develop --release
uv run uvicorn app.main:app --reload --port 8000
```

> **Tip:** If the Rust extension is already built, `uv run --no-sync uvicorn app.main:app --reload --port 8000` skips rebuilding on subsequent runs.

### 4. Start the frontend

```bash
cd frontend
npm install
npm run dev
```

Open:

```text
http://localhost:5173
```

---

## Full Docker Startup

To start the complete stack:

```bash
docker compose up --build
```

By default, every published service port is loopback-only. Set `HOST_BIND=0.0.0.0`
only for an intentionally exposed deployment, with an API token and explicit CORS
configuration.

The stack exposes:

| Service | Port | Published on |
|---|---:|---|
| Frontend | `5173` | `127.0.0.1` (loopback only) |
| Backend | `8000` | `127.0.0.1` (loopback only) |
| Neo4j Browser | `7474` | `127.0.0.1` (loopback only) |
| Neo4j Bolt | `7687` | `127.0.0.1` (loopback only) |

Neo4j's admin plane is only reachable from the local machine. Set
`NEO4J_PASSWORD` in `.env` before starting — compose fails fast without it,
and the same value authenticates the backend to Bolt.

---

## Documentation

| Guide | What it covers |
|---|---|
| [Desktop App](docs/desktop.md) | Standalone Tauri v2 app: installation, offline behavior, AI settings/keychain, local data, security model, development, and release workflow |
| [Architecture](docs/architecture.md) | System overview, Neo4j schema & indexes, scan/query/impact pipelines, frontend state, API security, and configuration reference |
| [Analysis, Risk Engine & AI](docs/analysis-and-ai.md) | Repository mapping, Rust Tree-sitter static analysis, dependency resolution, structural risk scoring, Two-Tier AI (Jev + Gemini/Ollama), incremental scanning, Git churn, and semantic retrieval |
| [Workspace & Investigation Workflows](docs/workspace-and-workflows.md) | Repository Explorer, Graph Canvas, Inspector, Command Palette (`Cmd+K`), Ask Cartographer, impact analysis, and an example 9-step investigation session |
| [Security, Deployment & API Surface](docs/security-and-deployment.md) | Local-first security & privacy, non-dev hardening checklist, Docker stack diagram, and `/api` endpoint reference |
| [Development & Testing](docs/development-and-testing.md) | `check.sh` local gate, Neo4j integration tests, Playwright browser E2E, GitHub Actions CI jobs, and optional live-provider smoke tests |
| [Design Philosophy, Scope & Limitations](docs/design-philosophy.md) | Core engineering principles, intentional scope boundaries, and why the layered architecture is designed this way |

The synced GitHub wiki pages live under [`wiki/`](wiki/Home.md) and cover the same architecture, scan/risk pipeline, AI routing, security topology, and testing pipeline in wiki format.

Key implementation entry points:

- [`backend/app/indexing/scanner.py`](backend/app/indexing/scanner.py)
- [`backend/app/services/neo4j_store.py`](backend/app/services/neo4j_store.py)
- [`backend/app/services/jev_client.py`](backend/app/services/jev_client.py)
- [`backend/app/services/analysis.py`](backend/app/services/analysis.py)
- [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs) and [`src-tauri/crates/cartographer-desktop-core/`](src-tauri/crates/cartographer-desktop-core/) (desktop app)

---

## Technology Stack

| Layer | Technology |
|---|---|
| **Frontend** | Next.js 16 · React 19 · TypeScript |
| **Desktop** | Tauri v2 · Rust · embedded SQLite (`cartographer-desktop-core`) |
| **Backend** | FastAPI · Python 3.11+ · `uv` · native Rust extension through PyO3 |
| **Graph Database** | Neo4j 5 Community Edition (web stack) · SQLite (desktop app) |
| **Source Analysis** | Native Rust · Tree-sitter Python, JavaScript, and TypeScript grammars |
| **Git Analysis** | Native Rust · `git2` |
| **Structured AI** | TypeSafe AI / Jev |
| **Generative AI** | Google Gemini · Ollama fallback |
| **Embeddings** | Gemini / Ollama fallback |
| **Graph Visualization** | ReactFlow · Dagre |
| **UI** | `react-resizable-panels` · `lucide-react` · React Markdown |
| **Backend Testing** | pytest · pytest-asyncio · pytest-cov |
| **Frontend Testing** | Vitest · Testing Library |
| **Rust Testing** | Cargo unit tests |
| **Static Checks** | Ruff · mypy · TypeScript |
| **CI** | GitHub Actions |
| **Containerization** | Docker Compose |

---

## Repository Structure

```text
codebase-cartographer/
│
├── backend/
│   ├── Dockerfile
│   ├── pyproject.toml
│   ├── uv.lock
│   ├── app/
│   │   ├── api/
│   │   │   └── routes.py
│   │   │
│   │   ├── core/
│   │   │   ├── config.py
│   │   │   └── errors.py
│   │   │
│   │   ├── indexing/
│   │   │   ├── discovery.py
│   │   │   ├── git_history.py
│   │   │   ├── js_parser.py
│   │   │   ├── python_parser.py
│   │   │   └── scanner.py
│   │   │
│   │   ├── models/
│   │   │   └── graph.py
│   │   │
│   │   ├── services/
│   │   │   ├── analysis.py
│   │   │   ├── jev_client.py
│   │   │   ├── llm.py
│   │   │   └── neo4j_store.py
│   │   │
│   │   └── main.py
│   │
│   ├── rust/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── discovery.rs
│   │       ├── git_history.rs
│   │       ├── js_parser.rs
│   │       ├── lib.rs
│   │       ├── models.rs
│   │       ├── python_parser.rs
│   │       ├── resolver.rs
│   │       └── scanner.rs
│   │
│   ├── rust-toolchain.toml
│   └── tests/
│       ├── integration/          # Real Neo4j persistence/rescan tests
│       ├── conftest.py
│       └── test_*.py             # API, indexing, providers, storage, and deployment tests
│
├── frontend/
│   ├── Dockerfile
│   ├── package.json
│   ├── package-lock.json
│   ├── src/
│   │   ├── app/
│   │   ├── components/
│   │   ├── lib/
│   │   └── styles/
│   │
│   ├── e2e/                      # Headless browser critical-path checks
│   └── vitest.config.ts
│
├── docs/
│   ├── analysis-and-ai.md
│   ├── architecture.md
│   ├── design-philosophy.md
│   ├── desktop.md
│   ├── development-and-testing.md
│   ├── security-and-deployment.md
│   └── workspace-and-workflows.md
│
├── scripts/
│   ├── test-e2e.sh
│   ├── test-integration.sh
│   └── test-live-provider-smoke.sh # Explicitly gated; one live request only
│
├── docker-compose.integration.yml
├── docker-compose.yml
├── check.sh
├── package.json                     # Tauri CLI scripts (desktop dev/build/icons)
├── .env.example
│
├── src-tauri/                       # Tauri v2 desktop shell + pure-Rust core crate
│   ├── Cargo.toml
│   ├── tauri.conf.json
│   ├── capabilities/
│   ├── icons/
│   ├── src/
│   └── crates/cartographer-desktop-core/
│       ├── src/
│       └── tests/
│
├── .github/
│   └── workflows/
│       ├── ci.yml
│       └── release.yml              # v* tag desktop release builds
│
└── LICENSE
```

---

## License

See [`LICENSE`](LICENSE).
