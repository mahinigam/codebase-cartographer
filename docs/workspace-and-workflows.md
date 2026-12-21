# Workspace & Investigation Workflows

This guide covers the interactive investigation UI, architecture Q&A routing, dependency impact analysis, and a typical investigation session.

The same React workspace runs in the browser against the FastAPI backend and inside the standalone Tauri desktop app against the local Rust/SQLite backend. Desktop-specific controls are noted below; see [Desktop App](desktop.md) for installation and AI setup.

---

## Interactive Investigation Workspace

The frontend is designed around investigation rather than dashboards.

### Repository Explorer

Browse:

- repositories
- files
- architecture views
- risk hotspots
- previously scanned repositories, with the last active repository restored in browser local storage (web) or selected from the local SQLite index (desktop)
- scan a repository with optional summary generation, or incrementally rescan an existing one
- in the desktop app: **Browse for folder**, drag a folder onto the window (with a drop overlay), and follow a streamed scan-progress bar through validation, Git history mining, discovery, parsing, and enrichment
- in the desktop app: **Reveal in folder** for an indexed repository, and **Remove repository from local index** behind a confirmation dialog

If the remembered desktop repository is no longer present in the local index, the app clears the stale selection and shows a notice instead of leaving a broken workspace.

### Graph Canvas

ReactFlow renders the repository topology using a Dagre layout.

The graph supports:

- pan
- zoom
- node selection
- highlighting a selected file and its direct dependency neighbors
- impact highlighting for direct and transitive dependents
- filters for high-risk files (score above 75), test files, and isolated nodes
- architectural cluster summaries, including cohesion, coupling, and extraction-readiness metadata when available
- bounded graph slices for large repositories, with graph size and risk statistics

### Inspector

Selecting a file opens detailed evidence including:

- structural risk
- risk components: fan-in, fan-out, complexity, and Git churn
- symbols
- imports
- dependents
- external dependencies
- architectural role
- detected framework and architecture layer
- semantic risk category and likely dead-code signal
- test-file classification when available
- AI summary
- impact analysis, refactor-safety estimate, blast radius, and suggested strategy

### Command Palette

`Cmd+K` provides a fast entry point for:

- file and symbol search within the selected repository
- architecture questions, with keyboard navigation through results

`Cmd+,` / `Ctrl+,` opens Settings in the desktop app (also reachable from the gear icon), and `Esc` closes modals and the command palette.

### Ask Cartographer

Natural-language queries return Markdown responses with graph and semantic-summary evidence. Semantic matches can be opened in the inspector to continue investigating the repository.

When no AI provider is configured (or when AI is off in Settings), the desktop app still answers from matched graph evidence with a deterministic Markdown response and shows an offline hint in the empty state.

---

## Architecture Questions

The `/api/query` pipeline uses structured routing before deciding how much generative reasoning is necessary.

Conceptually:

```text
User Question
      │
      ▼
Jev Query Router
      │
      ├── File navigation ───────▶ graph search
      │
      ├── Risk question ─────────▶ structural risk data
      │
      ├── Dependency question ──▶ graph traversal
      │
      └── Complex question ──────▶
                  │
                  ├── graph retrieval
                  ├── semantic retrieval
                  └── Gemini / Ollama
```

This lets simple questions take a cheaper structural path while complex questions can use deeper reasoning.

---

## Impact Analysis

One of the most useful workflows is change-impact investigation.

Given a target file, Cartographer can determine:

- direct dependents
- transitive dependents
- traversal depth
- structural blast radius

The system then applies the refactor-safety decision layer and can generate a human-readable explanation.

In the desktop app, when no AI provider is configured, impact analysis still returns direct and transitive dependents, blast-radius metrics, and a deterministic Markdown explanation assembled from the graph evidence instead of prose from a model.

Conceptually:

```text
Target File
    │
    ▼
Dependency Traversal
    │
    ├── Direct dependents
    └── Transitive dependents
            │
            ▼
     Refactor Safety
            │
            ├── safety probability
            ├── blast radius
            └── suggested strategy
            │
            ▼
       AI explanation
```

This turns the graph from a visualization into an **engineering investigation tool**.

---

## Example Investigation Workflow

A typical session looks like this:

```text
1. Analyze repository
        ↓
2. Build structural graph
        ↓
3. Inspect architecture / risk hotspots
        ↓
4. Select a suspicious or important file
        ↓
5. Inspect symbols + dependencies + risk
        ↓
6. Trace impact
        ↓
7. Ask an architectural question
        ↓
8. Inspect supporting evidence
        ↓
9. Decide how to approach the change
```

The system is designed to keep the engineer close to the underlying evidence throughout the process.
