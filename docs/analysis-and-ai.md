# Analysis, Risk Engine & AI

This guide explains how Codebase Cartographer indexes repositories, resolves dependencies, scores structural risk, persists the knowledge graph, and layers Two-Tier AI on top of deterministic evidence.

The web stack persists to Neo4j, while the standalone desktop app runs the same Rust scanner and AI pipeline against embedded SQLite (`cartographer.db`) with no Docker, Neo4j, Python, or Node runtime; see [Desktop App](desktop.md). This guide notes desktop differences where they exist.

For the low-level pipeline sequence, Neo4j indexes, and configuration reference, see [Architecture](architecture.md).

---

## Core Capabilities

### 1. Repository Mapping

Cartographer builds a navigable graph of the repository rather than treating the codebase as a collection of independent files.

The graph captures:

- repositories
- source files
- functions and classes
- internal imports
- external dependencies
- AI-generated file summaries
- semantic embeddings
- structural metrics
- Git history signals
- AI-derived architectural metadata

The graph is persisted in Neo4j (web stack) or embedded SQLite (desktop app) and can be queried independently of the generative AI layer.

---

### 2. Static Code Analysis (Native Rust Core)

The deterministic indexing pipeline (`app._native`, built in Rust with PyO3, Rayon, `ignore`, `git2`, and `tree-sitter`) runs in parallel across CPU cores while releasing the Python GIL so the FastAPI server stays responsive during scans.

#### Python

Python repositories are parsed natively in Rust using `tree-sitter-python`.

Cartographer extracts:

- classes
- functions
- async functions
- imports
- `from ... import ...` statements
- line ranges
- symbol signatures
- cyclomatic-style structural complexity

#### JavaScript / TypeScript

JavaScript, JSX, TypeScript, and TSX are analyzed natively in Rust using `tree-sitter-javascript` and `tree-sitter-typescript` (with thread-local parser reuse).

The scanner currently indexes `.py`, `.js`, `.jsx`, `.ts`, and `.tsx` files. Other languages and file extensions are not indexed.

The parser recognizes common:

- ES module imports
- CommonJS `require()`
- functions
- arrow functions
- classes
- control-flow constructs used in complexity estimation

This gives the system a unified, language-aware structural representation before any AI analysis occurs.

---

### 3. Dependency Resolution

Import statements are normalized into actual repository relationships where possible.

#### Python

The resolver handles common:

- dotted module imports
- relative imports
- package-style modules
- `__init__.py` aliases

#### JavaScript / TypeScript

The resolver handles common:

- relative imports
- extensionless modules
- `.js`, `.jsx`, `.ts`, `.tsx`
- `/index` conventions

Resolved dependencies become graph edges:

```text
File A ──IMPORTS──▶ File B
```

The resolver also checks common `.mjs` and `.cjs` suffixes when resolving an import, but those extensions are not currently discovered or indexed as source files. Unresolved imports are retained as external dependencies:

```text
File A ──DEPENDS_ON──▶ "package-name"
```

This distinction allows Cartographer to reason separately about **internal architecture** and **external coupling**.

---

## Structural Risk Engine

One of the project's central design choices is that structural risk is not delegated entirely to an LLM.

Cartographer first calculates a deterministic load-bearing score from repository evidence.

```text
Risk =
    45% × normalized fan-in
  + 25% × normalized complexity
  + 20% × normalized churn
  + 10% × normalized fan-out
```

High fan-in indicates that many modules depend on a file.

Complexity captures structural branching.

Git churn approximates how actively the file changes.

Fan-out captures how broadly the module itself depends on other modules.

### Trivial-file damping

A highly reused utility should not automatically outrank a genuinely complex architectural module.

For small, simple files, fan-in is therefore dampened before the final score is calculated.

### Semantic enhancement

Files with meaningful deterministic risk can then be evaluated by the structured AI layer.

The semantic score is blended with the deterministic score rather than replacing it.

This produces a **hybrid structural + semantic risk model**.

---

## Two-Tier AI Architecture

Cartographer deliberately separates **decision-making** from **generative reasoning**.

### System One — TypeSafe Jev

Jev acts as the structured decision engine.

It provides categorical, probabilistic, and numeric decisions instead of free-form prose.

The current integration covers ten analysis bonds.

| Bond | Purpose |
|---|---|
| **File Classification** | Identify architectural role |
| **Semantic Risk** | Estimate semantic refactoring risk |
| **Test Detection** | Identify test/spec/fixture files |
| **Query Routing** | Decide how an architecture question should be answered |
| **Cluster Assessment** | Estimate cohesion, coupling, and extraction readiness |
| **Refactor Safety** | Estimate safety, blast radius, and strategy |
| **Summary Triage** | Prioritize files for expensive summarization |
| **Framework Detection** | Identify ecosystem and architectural layer |
| **Re-summarization Check** | Decide whether an existing summary is stale |
| **Dead Code Detection** | Evaluate zero-fan-in candidates |

This is useful because many repository-analysis tasks do **not** require a generative model.

On the desktop app, if Gemini is not configured or a full offline workflow is desired, the same deterministic behavior is preserved: impact analysis produces a Markdown explanation built from graph evidence, and Ask Cartographer assembles an evidence-based answer from matched files, symbols, risk components, imports, and dependents rather than generating prose. Settings also exposes LLM provider choices (`gemini`, `ollama` local, or `off` for offline answers only).

For example:

```text
"What is this file's architectural role?"
```

can be treated as a structured classification problem.

Likewise:

```text
"Does this repository need a generated summary for this file?"
```

can be treated as a probability/priority decision.

The system does not need to spend a full generative request on every such task.

**Desktop alternative:** the desktop app can route the same ten structured decisions through Jev **or** the Gemini Decision API (`POST /v1beta/decisions`), selected in Settings (`auto`, `jev`, `gemini_decision`, or `none`). Desktop defaults differ from the Python backend: `gemini-decision-2`, `gemini-3.5-flash-lite`, `gemini-embedding-001` (768 dimensions), and a `JEV_MAX_CALLS_PER_SCAN` budget of `500`. See [Desktop App](desktop.md#ai-configuration).

---

### System Two — Gemini / Ollama

The generative layer is reserved for tasks where natural-language reasoning adds real value.

It is used for:

#### File Summaries

The system sends a bounded source snippet to the configured LLM provider and generates an architectural summary.

#### Semantic Retrieval

Generated summaries can be embedded and stored in Neo4j's vector index (web) or the desktop SQLite `embeddings` table.

#### Architecture Q&A

Questions can combine:

```text
graph evidence
+
semantic retrieval
+
generative reasoning
```

rather than relying exclusively on the model's internal knowledge.

#### Impact Narratives

Dependency results are passed to the generative layer to produce a readable explanation of change impact.

---

### Graceful AI Degradation

AI is treated as an enhancement layer rather than a hard dependency.

The generative cascade is:

```text
Gemini
   ↓ unavailable
Ollama
   ↓ unavailable
Deterministic graph-based fallback
```

This means the structural analysis system can still provide useful repository information even when external generative services are unavailable.

---

## Incremental Scanning

Cartographer does not need to fully re-parse every repository on every scan.

For indexed repositories, the scanner can reuse cached state from Neo4j (web stack) or SQLite (desktop app).

It compares:

- file size
- modification timestamp
- SHA-256 content fingerprint

Unchanged files can reuse cached:

- symbol information
- import edges
- structural metadata

This gives the scanner an incremental execution path instead of treating every rescan as a clean rebuild.

---

## Git History as an Architectural Signal

Static structure alone does not tell the full story.

Cartographer also mines Git history and tracks:

- file churn
- last modification information

The native Rust scanner uses `git2` to examine up to the 500 most recent commits and uses per-file churn and last-modified timestamps as structural risk signals.

This creates a useful distinction:

```text
How connected is this file?
+
How complex is it?
+
How frequently does it change?
=
How much architectural attention does it deserve?
```

---

## Knowledge Graph

Neo4j is the persistence layer for the web stack; the desktop app persists the same logical graph in embedded SQLite (`repositories`, `files`, `symbols`, `imports`, `external_deps`, `summaries`, `embeddings` tables).

### Graph Schema

```text
Repository
    │
    └── CONTAINS ──▶ File
                         │
                         ├── DEFINES ──▶ Symbol
                         │
                         ├── IMPORTS ──▶ File
                         │
                         ├── DEPENDS_ON ──▶ ExternalDependency
                         │
                         └── SUMMARIZES ──▶ Summary
```

#### Node types

| Node | Purpose |
|---|---|
| `Repository` | Repository identity and scan metadata |
| `File` | Source file and structural metadata |
| `Symbol` | Functions, classes, and related symbols |
| `ExternalDependency` | Unresolved third-party dependencies |
| `Summary` | AI-generated summary plus embedding metadata |

#### Why a graph?

Because repository questions are inherently relational.

For example:

```text
What depends on `neo4j_store.py`?
```

is a graph traversal.

So is:

```text
What is the transitive impact of changing `analysis.py`?
```

and:

```text
Which modules form a tightly connected architectural cluster?
```

A graph database gives these relationships a native representation instead of reconstructing them from flat JSON every time.

---

## Semantic Retrieval

Generated summaries can be embedded and indexed in Neo4j (web) or the SQLite embeddings table (desktop).

This allows architecture questions to combine two evidence sources:

### Structural evidence

```text
imports
dependents
symbols
risk
complexity
churn
```

### Semantic evidence

```text
vector similarity
+
AI-generated summaries
```

The resulting architecture assistant is therefore grounded in both:

**what the graph says**

and

**what the code appears to mean**.

---

## Incremental + Bounded by Design

Large repositories introduce two practical problems:

**recomputation** and **visual overload**.

Cartographer addresses both.

### Incremental scanning

Reuse previously indexed information when files have not changed.

### Bounded graph slices

The API deliberately returns a limited graph slice rather than forcing the browser to render every repository node simultaneously.

### Selective AI work

Jev can triage files and route queries so expensive generative calls are used where they provide the most value.

These three mechanisms work together to keep the system practical as repository size increases.
