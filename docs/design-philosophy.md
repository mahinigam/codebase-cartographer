# Design Philosophy, Scope & Limitations

This document outlines the engineering principles behind Codebase Cartographer, its intentional scope boundaries, and why its layered architecture is structured the way it is.

---

## Engineering Principles

The architecture is built around a few deliberate principles.

### 1. Evidence before generation

The graph and deterministic analysis establish the repository facts before generative reasoning is invoked.

### 2. Structured decisions before free-form prose

Classification, routing, prioritization, and risk decisions are treated as structured problems.

### 3. AI as an augmentation layer

The system remains useful when generative AI is unavailable.

### 4. Incremental work over brute-force recomputation

Unchanged files can reuse indexed state.

### 5. Investigation over dashboarding

The interface is organized around tracing relationships and understanding changes, not merely displaying repository statistics.

### 6. Bounded complexity

Graph responses, source snippets, scan counts, and expensive AI calls are all bounded to keep the system practical.

---

## Scope & Limitations

Cartographer is intentionally a **structural code-intelligence system**, not a full compiler or language-server implementation.

The current analyzers focus on Python, JavaScript, and TypeScript and resolve common repository import patterns.

Likewise, dead-code detection is probabilistic: zero fan-in identifies candidates, but the system does not formally prove that a file is unreachable in every runtime or deployment configuration.

Risk scores are decision-support signals, not guarantees.

The objective is to provide engineers with **useful architectural evidence and investigative context**, not to replace human code review.

---

## Why This Architecture?

The central design decision can be summarized as:

```text
Static structure
      +
Git history
      +
Graph relationships
      +
Structured AI decisions
      +
Semantic retrieval
      +
Generative reasoning
      ↓
Interactive code intelligence
```

Each layer contributes something different.

Static analysis provides facts.

Git provides historical context.

Neo4j (web stack) or embedded SQLite (desktop app) provides relationships.

Structured AI provides classification and probabilistic decisions.

Vector search provides semantic retrieval.

Generative AI provides explanations.

The interface turns all of that into something an engineer can actually investigate.

---

## Same Principles, Two Runtimes

The same principles shape both delivery modes. The web stack keeps a Python/FastAPI orchestration layer over Neo4j. The standalone desktop app packages the same native Rust scanner, the same React workspace (static-exported), and an embedded SQLite graph store in a single Tauri binary with no Docker, Neo4j, Python, or Node runtime. All core investigation workflows — scanning, risk scoring, graph exploration, search, and impact analysis — remain available offline; AI remains strictly optional in both runtimes. See [Desktop App](desktop.md).
