# Architecture Atlas

Codebase Cartographer ships in two runtimes that share the same native Rust scanner and React workspace. The **web stack** is **Next.js 16 / React 19** → **FastAPI** Python orchestration → **Neo4j 5** property graph and vector index. The **standalone desktop app** is **Tauri v2** → pure-Rust `cartographer-desktop-core` → embedded **SQLite** (`cartographer.db`), with no Docker, Neo4j, Python, or Node.js runtime.

---

## Desktop App Runtime (Tauri v2 + Rust + SQLite)

```mermaid
flowchart LR
    subgraph App["Tauri v2 App (com.codebasecartographer.desktop)"]
        UI["Static Next.js export\n(React 19 + ReactFlow)"]
        IPC["Tauri IPC commands\n(16 commands) + scan-progress events"]
        CORE["cartographer-desktop-core\n(pure Rust, no Tauri in tests)"]
        DB[("cartographer.db\nSQLite: repositories, files,\nsymbols, imports, external_deps,\nsummaries, embeddings")]
        KC[("OS Keychain\nGemini + TypeSafe keys")]
    end

    subgraph Shared["Shared Rust core (backend/rust)"]
        SCN["discovery · Tree-sitter parsers\ngit2 history · resolver · risk"]
    end

    subgraph Net["Rust HTTP clients (reqwest + rustls)"]
        AI["Gemini · Jev · Gemini Decision · Ollama"]
    end

    UI -->|"invoke / events"| IPC --> CORE
    CORE --> SCN
    CORE --> DB
    CORE --> KC
    CORE -->|"x-goog-api-key / Bearer"| AI
```

- **Frontend transport**: `frontend/src/lib/api.ts` keeps HTTP requests for web mode and dispatches to Tauri commands in desktop mode (`transport.ts`, `isDesktop()` checks `window.__TAURI_INTERNALS__`; detection is deferred until mount to avoid static-export hydration mismatches).
- **Commands**: `scan_repo`, `get_repositories`, `delete_repository`, `get_files`, `get_overview`, `get_graph`, `search_files`, `get_file_detail`, `analyze_impact`, `ask_question`, `generate_summaries`, `get_settings`, `save_settings`, `test_connection`, `pick_folder`, `reveal_in_folder`. Scan progress is streamed as `scan-progress` `{repoPath, stage, current, total, message}`.
- **SQLite store**: mirrors the Neo4j model below. Overview/risk math, bounded graph slices with directory clusters, search ranking, recursive-CTE impact traversal (depth 1–6, limit 100), repository cap, and deletion match the Python/Neo4j contracts.
- **Settings**: `settings.json` holds non-secret config only; keys live in the OS keychain (session-only fallback with visible warning on Linux when Secret Service is unavailable). Desktop AI defaults: `gemini-3.5-flash-lite`, `gemini-embedding-001` (768 dims), `gemini-decision-2`, `jev_max_calls_per_scan=500`.
- **Offline behavior**: scanning, graph, search, impact, and deterministic Markdown Ask/impact explanations work with no API key. See [`docs/desktop.md`](https://github.com/mahinigam/codebase-cartographer/blob/main/docs/desktop.md).

---

## 1. Web Stack — Frontend Component & State Topology

Workspace state is managed in `CartographerApp` via React hooks (`activeRepoPath`, `selectedFile`, `fileDetail`, `graph`, `files`, `repositories`, `overview`, `impactMode`, `question`/`answer`/`semanticMatches`) and synced across all panels through `selectFile(path, source)`.

```mermaid
flowchart TD
    Page["app/page.tsx"] --> CA["CartographerApp"]
    CA -->|"No active repo"| EW["EmptyWorkspace"]
    CA -->|"Active workspace"| WT["WorkspaceTopbar"]
    CA --> PG["PanelGroup (resizable)"]

    PG --> RE["RepositoryExplorer"]
    RE --> RH["RiskHotspots"]
    RE --> LBF["LoadBearingFiles"]

    PG --> GW["Graph Workspace"]
    GW --> GT["GraphToolbar\n(Hide tests · High-risk > 75 · Hide isolated)"]
    GW --> GP["GraphPanel (ReactFlow + Dagre)"]
    GP --> CN["CartographerNode"]

    PG --> INS["Inspector"]
    INS --> RB["RiskBreakdown\n(Fan-in · Complexity · Churn · Fan-out)"]
    INS --> IP["ImpactPanel"]
    INS --> NDD["NodeDetailDrawer"]

    CA --> AP["AskPanel (MarkdownView)"]
    CA --> CP["CommandPalette (Cmd+K · 300ms debounce)"]
    CA --> TC["ToastContainer"]
```

---

## 2. Backend & Native Rust Bridge (`app._native`)

Python handles HTTP routing, path validation, Neo4j persistence, and AI orchestration; Rust (`backend/rust/src/`) handles CPU-bound discovery, parsing, Git mining, import resolution, and deterministic scoring with the Python GIL released.

```mermaid
flowchart LR
    subgraph Py["Python Orchestration (backend/app)"]
        RT["api/routes.py\n(12 endpoints)"]
        CFG["core/config.py\n(Pydantic Settings)"]
        SCN["indexing/scanner.py"]
        ANA["services/analysis.py"]
        N4S["services/neo4j_store.py"]
    end

    subgraph RS["Native Rust Extension (backend/rust/src)"]
        LIB["lib.rs (PyO3 bridge)"]
        R_SCN["scanner.rs (Rayon parallel)"]
        R_DSC["discovery.rs (ignore crate)"]
        R_PY["python_parser.rs (tree-sitter-python)"]
        R_JS["js_parser.rs (tree-sitter-js/ts)"]
        R_GIT["git_history.rs (git2)"]
        R_RES["resolver.rs (imports + risk)"]
    end

    RT --> SCN --> LIB --> R_SCN
    R_SCN --> R_DSC
    R_SCN --> R_PY
    R_SCN --> R_JS
    R_SCN --> R_GIT
    R_SCN --> R_RES
    RT --> ANA --> N4S
    CFG --> RT
```

---

## 3. Neo4j 5 Knowledge Graph Schema

All structural, Git, and AI-derived metadata is persisted atomically in a single Neo4j transaction (`WRITE_BATCH_SIZE = 250`).

```mermaid
erDiagram
    Repository ||--o{ File : CONTAINS
    File ||--o{ Symbol : DEFINES
    File ||--o{ File : IMPORTS
    File ||--o{ ExternalDependency : DEPENDS_ON
    File ||--o| Summary : SUMMARIZES

    Repository {
        string root_path PK
        string name
        datetime indexed_at
    }
    File {
        string key PK
        string path
        int loc
        int complexity
        int churn
        float score
        string content_hash
        string arch_role
        string framework
        float semantic_risk
        bool is_test
        bool is_dead_code
    }
    Symbol {
        string id PK
        string name
        string kind
        string signature
        int start_line
        int end_line
        int complexity
    }
    ExternalDependency {
        string name PK
    }
    Summary {
        string key PK
        string text
        float[] embedding
        string model
        string provider
    }
```

### Constraints & Indexes

| Index / Constraint | Type | Target | Purpose |
|---|---|---|---|
| `repo_path` | Uniqueness constraint | `Repository.root_path` | Repository identity |
| `file_key` | Uniqueness constraint | `File.key` (`{root_path}:{path}`) | File identity |
| `symbol_id` | Uniqueness constraint | `Symbol.id` | Symbol identity |
| `summary_key` | Uniqueness constraint | `Summary.key` | Summary identity |
| `file_score` | B-tree index | `File.score` | Load-bearing risk ordering |
| `file_arch_role` | B-tree index | `File.arch_role` | Architectural role queries |
| `file_risk` | B-tree index | `File.semantic_risk` | Semantic risk filtering |
| `file_framework` | B-tree index | `File.framework` | Framework filtering |
| `summary_embedding` | Vector index (cosine) | `Summary.embedding` | Semantic similarity search (default `768` dims) |
