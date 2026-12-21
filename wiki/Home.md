# Codebase Cartographer Wiki

[![CI](https://github.com/mahinigam/codebase-cartographer/actions/workflows/ci.yml/badge.svg)](https://github.com/mahinigam/codebase-cartographer/actions/workflows/ci.yml)
![Desktop](https://img.shields.io/badge/Desktop-Tauri%20v2%20%7C%20Rust%20%7C%20SQLite-black?style=flat-square)
![Web Stack](https://img.shields.io/badge/Web%20Stack-Next.js%2016%20%7C%20FastAPI%20%7C%20Neo4j%205-black?style=flat-square)
![License](https://img.shields.io/github/license/mahinigam/codebase-cartographer?style=flat-square)

> **Structural forensics and code-intelligence infrastructure.**  
> Evidence-first repository mapping: deterministic Rust static analysis + graph traversal + Two-Tier AI enrichment — led by the **standalone Tauri v2 desktop app** (with an optional Docker/Neo4j web stack).

## Two Runtimes

| Runtime | Frontend | Orchestration | Graph Store | Install |
|---|---|---|---|---|
| **Desktop app (primary)** | Tauri v2 + static Next.js export | Pure-Rust `cartographer-desktop-core` | Embedded SQLite | macOS DMG · Windows `.exe`/`.msi` · Linux `.deb`/`.rpm`/`.AppImage` |
| **Web stack (optional)** | Next.js 16 → FastAPI | Python + PyO3 Rust extension | Neo4j 5 | Docker Compose |

The desktop app requires **no Docker, Neo4j, Python, or Node.js**, works fully offline (scanning, risk scoring, graph, search, impact), and stores API keys in the OS keychain. See [`docs/desktop.md`](https://github.com/mahinigam/codebase-cartographer/blob/main/docs/desktop.md).

---

## System Topology

```mermaid
flowchart TB
    subgraph Client["Frontend · Next.js 16 + React 19"]
        direction LR
        RE["RepositoryExplorer\n& RiskHotspots"]
        GP["GraphPanel\n(ReactFlow + Dagre)"]
        INS["Inspector & ImpactPanel\n& NodeDetailDrawer"]
        ASK["AskPanel &\nCommandPalette (Cmd+K)"]
    end

    subgraph Desktop["Desktop Shell · Tauri v2 (Primary)"]
        direction LR
        IPC["Tauri IPC Commands\n(Zero HTTP Ports)"]
        KC["OS Keychain\n(keyring)"]
        SCORE["cartographer-desktop-core\n(Risk · AI · Orchestration)"]
    end

    subgraph Core["Native Core · Rust (cartographer_core)"]
        direction LR
        DISC["discovery.rs\n(ignore + symlink guard)"]
        PARSE["python_parser.rs &\njs_parser.rs (Tree-sitter)"]
        GIT["git_history.rs\n(git2 · 500 commits)"]
        RES["resolver.rs & scanner.rs\n(Imports + Risk Score)"]
    end

    subgraph Store["Local Storage · Embedded SQLite"]
        direction LR
        DB[("cartographer.db\nRepositories · Files · Symbols\nImports · ExternalDeps")]
        EMB[("Packed f32 Embeddings\n(In-memory Cosine)")]
    end

    Client -->|"Tauri invoke()"| IPC
    IPC --> SCORE
    SCORE --> KC
    SCORE --> Core
    DISC --> PARSE --> RES
    GIT --> RES
    SCORE --> Store
```

*(For the optional Docker/FastAPI/Neo4j web stack diagram, see [Architecture Atlas](Architecture-Atlas).)*

---

## Wiki Atlas

| Page | Focus | Key Visuals |
|---|---|---|
| **[Architecture Atlas](Architecture-Atlas)** | Web + desktop runtimes, frontend component tree, Rust core bridge, Neo4j schema & SQLite tables | Component Hierarchy, Neo4j `erDiagram`, Desktop Topology |
| **[Scan & Risk Pipeline](Scan-and-Risk-Pipeline)** | Stat/hash incremental cache, Tree-sitter + `git2` extraction, deterministic + semantic risk formula | Scan Pipeline `flowchart LR`, Risk Weighting |
| **[Two-Tier AI & Query Routing](Two-Tier-AI-and-Query-Routing)** | Jev 10-bond decision engine, Gemini Decision alternative, Gemini/Ollama cascade, `/api/query`, `/api/impact`, `/api/summaries` | Query & Impact `sequenceDiagram`, 10-Bond Matrix |
| **[Security & Deployment Topology](Security-and-Deployment-Topology)** | Loopback-first Docker Compose, desktop CSP/keychain model, auth/rate-limit/allowlist controls, 12 `/api` endpoints | Network Boundary `flowchart LR`, API Table |
| **[Testing & CI Pipeline](Testing-and-CI-Pipeline)** | `check.sh` local gate, disposable Neo4j integration, Playwright E2E, desktop static-export smoke, GitHub Actions jobs | CI & Test Tier `flowchart TD` |

---

> [!TIP]
> Looking for environment setup, Quick Start, or full configuration tables? See the main repository [README](https://github.com/mahinigam/codebase-cartographer/blob/main/README.md) and [`docs/`](https://github.com/mahinigam/codebase-cartographer/tree/main/docs).
