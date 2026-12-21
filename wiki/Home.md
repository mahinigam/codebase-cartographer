# Codebase Cartographer Wiki

[![CI](https://github.com/mahinigam/codebase-cartographer/actions/workflows/ci.yml/badge.svg)](https://github.com/mahinigam/codebase-cartographer/actions/workflows/ci.yml)
![Stack](https://img.shields.io/badge/Stack-Next.js%2016%20%7C%20FastAPI%20%7C%20Rust%20%7C%20Neo4j%205-black?style=flat-square)
![Desktop](https://img.shields.io/badge/Desktop-Tauri%20v2%20%7C%20Rust%20%7C%20SQLite-black?style=flat-square)
![License](https://img.shields.io/github/license/mahinigam/codebase-cartographer?style=flat-square)

> **Structural forensics and code-intelligence infrastructure.**  
> Evidence-first repository mapping: deterministic Rust static analysis + graph traversal + Two-Tier AI enrichment — available as a web stack and as a standalone desktop app.

## Two Runtimes

| Runtime | Frontend | Orchestration | Graph Store | Install |
|---|---|---|---|---|
| **Web stack** | Next.js 16 → FastAPI | Python + PyO3 Rust extension | Neo4j 5 | Docker Compose (below) |
| **Desktop app** | Tauri v2 + static Next.js export | Pure-Rust `cartographer-desktop-core` | Embedded SQLite | macOS DMG · Windows installer · Linux AppImage |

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

    subgraph API["Backend · FastAPI (Python 3.11+)"]
        direction LR
        R["12 /api Routes\n(Auth + Rate Limiter)"]
        ORC["Orchestration &\nAnalysis Service"]
        JEV["JevClient\n(10 TypeSafe Bonds)"]
        LLM["LLMClient\n(Gemini -> Ollama -> Fallback)"]
    end

    subgraph Core["Native Core · Rust (PyO3 + Rayon)"]
        direction LR
        DISC["discovery.rs\n(ignore + symlink guard)"]
        PARSE["python_parser.rs &\njs_parser.rs (Tree-sitter)"]
        GIT["git_history.rs\n(git2 · 500 commits)"]
        RES["resolver.rs & scanner.rs\n(Imports + Risk Score)"]
    end

    subgraph Graph["Persistence · Neo4j 5"]
        direction LR
        KG[("Property Graph\nRepository · File · Symbol\nExternalDependency")]
        VEC[("Vector Index\nsummary_embedding\n(Cosine · 768d)")]
    end

    Client -->|"REST /api/*"| R
    R --> ORC
    ORC -->|"GIL released"| Core
    DISC --> PARSE --> RES
    GIT --> RES
    ORC --> JEV
    ORC --> LLM
    ORC --> Graph
```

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
