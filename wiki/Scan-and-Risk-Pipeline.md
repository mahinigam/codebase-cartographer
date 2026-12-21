# Scan & Risk Pipeline

Every `/api/scan` request in the web stack — and every offline scan in the desktop app — produces a deterministic structural graph first, then optionally layers structured AI classification and generative summaries on top.

The desktop app runs the **same Rust scanner pipeline** (`backend/rust` `cartographer_core` via `cartographer-desktop-core`) and persists results to embedded SQLite instead of Neo4j. Step 9's atomic write is replaced by a SQLite transaction over `repositories`, `files`, `symbols`, `imports`, `external_deps`, `summaries`, and `embeddings`; incremental rescan logic reuses the same stat/hash cache semantics from the local store. Desktop scan progress is streamed to the UI through `scan-progress` Tauri events.

---

## 1. End-to-End Scan Pipeline (Web Stack)

```mermaid
flowchart LR
    A["1. validate_repo_path()\n(ALLOWED_REPO_ROOTS)"] --> B["2. Rust discovery.rs\n(.py .js .jsx .ts .tsx\nsymlink containment)"]
    B --> C["3. git2 History\n(up to 500 commits\nchurn + last modified)"]
    C --> D{"4. Incremental Cache\n(size + mtime match\nor SHA-256 hash?)"}
    D -->|"Cache hit"| E["Reuse cached symbols,\nimports & metadata"]
    D -->|"Cache miss"| F["5. Rayon + Tree-sitter\n(Python / JS / TS / TSX)"]
    E --> G["6. resolver.rs\nInternal IMPORTS +\nExternal DEPENDS_ON"]
    F --> G
    G --> H["7. Deterministic\nLoad-Bearing Risk Score"]
    H --> I{"8. JEV_ENABLED &\nTYPESAFE_API_KEY?"}
    I -->|"Yes"| J["Bonds 1, 3, 8, 10, 2\n(Role · Test · Framework\nDead Code · Risk Blend)"]
    I -->|"No"| K["Keep deterministic\nscores only"]
    J --> L["9. Atomic Neo4j Write\n(UNWIND batches of 250)"]
    K --> L
    L --> M{"10. Summaries\nrequested?"}
    M -->|"Yes"| N["Bonds 7 & 9 triage +\nLLM summary + embed"]
    M -->|"No"| O["Return Scan Result"]
```

---

## 2. Deterministic Indexing Details

| Stage | Mechanism | Scope & Limits |
|---|---|---|
| **File Discovery** | Rust `ignore` crate | Indexes `.py`, `.js`, `.jsx`, `.ts`, `.tsx`; prunes vendor/generated dirs; rejects symlinks escaping repo root; capped by `SCAN_MAX_FILES` (default `10,000`) and `SCAN_MAX_FILE_BYTES` (default `2,000,000`) |
| **Git Churn** | Rust `git2` | Traverses up to `500` most recent commits for per-file commit counts and timestamps (gracefully empty on non-Git dirs) |
| **Incremental Cache** | Neo4j `scan_cache()` | Fast-path on `(size, mtime)`; fallback on bounded SHA-256 content hash |
| **Import Resolution** | Rust `resolver.rs` | Python dotted/relative/`__init__.py`; JS/TS relative, extensionless, `/index`, and `.mjs`/`.cjs` lookup suffixes |

---

## 3. Hybrid Structural + Semantic Risk Engine

### Step A — Deterministic Load-Bearing Score

```text
deterministic_score = 100 × (
    0.45 × normalized_fan_in
  + 0.25 × normalized_complexity
  + 0.20 × normalized_churn
  + 0.10 × normalized_fan_out
)
```

### Step B — Trivial-File Damping

To prevent tiny, widely imported helpers or re-export shims from outranking genuinely complex architectural modules:

- **Condition:** `LOC < 30` **and** `complexity <= 1`
- **Effect:** `fan_in` is dampened by **`0.3×`** before computing the final deterministic score.

### Step C — Semantic Enhancement (Jev Bond 2)

When Jev is enabled and `deterministic_score > 20`:

```text
final_score = (0.70 × deterministic_score) + (0.30 × normalized_jev_semantic_risk)
```

> [!NOTE]
> `jev_semantic_risk` is normalized from Jev's `1–10` scale to `0–100`. When Jev is disabled or unavailable, `final_score` equals `deterministic_score`.
