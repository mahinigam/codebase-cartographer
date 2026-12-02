# Workspace & Investigation Workflows

This guide covers the interactive investigation UI, architecture Q&A routing, dependency impact analysis, and a typical investigation session.

---

## Interactive Investigation Workspace

The frontend is designed around investigation rather than dashboards.

### Repository Explorer

Browse:

- repositories
- files
- architecture views
- risk hotspots
- previously scanned repositories, with the last active repository restored in the browser
- scan a repository with optional summary generation, or incrementally rescan an existing one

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

### Ask Cartographer

Natural-language queries return Markdown responses with graph and semantic-summary evidence. Semantic matches can be opened in the inspector to continue investigating the repository.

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
