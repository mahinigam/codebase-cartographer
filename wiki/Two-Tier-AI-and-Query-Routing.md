# Two-Tier AI & Query Routing

Cartographer separates **structured classification/routing** (**System One: TypeSafe Jev**) from **natural-language synthesis** (**System Two: Gemini / Ollama**). AI is strictly an enhancement layer — every core workflow degrades gracefully to deterministic graph results.

---

## 1. System One — TypeSafe Jev (10 Bonds)

All 10 bonds in [`jev_client.py`](https://github.com/mahinigam/codebase-cartographer/blob/main/backend/app/services/jev_client.py) share `decide(state, questions, timeout=10.0)` and are gated by `JEV_ENABLED`, `TYPESAFE_API_KEY`, `JEV_BATCH_CONCURRENCY` (default `5`), and `JEV_MAX_CALLS_PER_SCAN` (`0` = unlimited).

| # | Method | Trigger | Output / Threshold |
|---:|---|---|---|
| 1 | `classify_file` | Scan | Architectural role classification |
| 2 | `score_semantic_risk` | Scan (`score > 20`) | Semantic risk (`1–10`), blended `30%` into final score |
| 3 | `detect_test_file` | Scan | Test/spec/fixture flag (`is_test_probability > 0.6`) |
| 4 | `route_query` | `/api/query` | Intent category (13 classes) + generative-needed flag |
| 5 | `assess_cluster` | `/api/graph` | Directory cluster cohesion (`1–5`), coupling (`1–5`), extraction readiness |
| 6 | `evaluate_refactor_safety` | `/api/impact` | Safe single-PR probability, blast radius (`1–10`), strategy (8 options) |
| 7 | `triage_for_summary` | `/api/summaries` | Priority + skip gate (`probability < 0.5` skipped) |
| 8 | `detect_framework` | Scan | Framework + architectural layer |
| 9 | `should_resummarize` | `/api/summaries` | Staleness check (`needs_resummarize < 0.4` skipped) |
| 10 | `detect_dead_code` | Scan (`fan_in == 0`) | Likely dead-code flag (`is_dead_code_probability > 0.65`) |

---

## 2. Query, Impact & Summary Flows

```mermaid
sequenceDiagram
    actor User
    participant API as FastAPI (/api/query, /impact, /summaries)
    participant Jev as JevClient (System One)
    participant N4J as Neo4j (Graph + Vector Index)
    participant LLM as LLMClient (Gemini -> Ollama -> Fallback)

    rect rgb(24, 24, 27)
    note right of User: Architecture Q&A (/api/query)
    User->>API: POST /api/query {question}
    API->>Jev: Bond 4: route_query()
    alt Simple intent (file nav / risk / direct deps)
        API->>N4J: Cypher graph lookup (fast path)
        N4J-->>API: Deterministic graph evidence
    else Complex architectural question
        API->>N4J: Keyword graph search
        API->>LLM: embed(question)
        API->>N4J: Vector similarity (top-6 summaries)
        API->>LLM: complete(context + question)
    end
    API-->>User: Cited Markdown answer + semantic matches
    end

    rect rgb(24, 24, 27)
    note right of User: Impact Analysis (/api/impact)
    User->>API: POST /api/impact {file_path}
    API->>N4J: Traverse dependents (depth 1..6, limit 100)
    API->>Jev: Bond 6: evaluate_refactor_safety()
    API->>LLM: complete(impact + safety context)
    API-->>User: Direct/transitive dependents + safety + narrative
    end
```

---

## 3. Generative & Embedding Cascade (System Two)

```mermaid
flowchart LR
    REQ["LLMClient Request"] --> P1{"Primary Provider\n(default: Gemini)"}
    P1 -->|"Success"| OK["Return Response /\n768d Embedding"]
    P1 -->|"429 Rate Limit"| RT["Retry up to 5x\n(5s backoff)"]
    RT -->|"Exhausted / Error"| P2{"Fallback Provider\n(default: Ollama)"}
    P2 -->|"Success"| OK
    P2 -->|"Unavailable"| FB["Deterministic Graph Fallback\n(Structured context · no embedding)"]
```

- **Snippet bounding:** Summary generation caps source input at `SUMMARY_MAX_CHARS` (default `4,000`) and files per request at `SUMMARY_MAX_FILES` (default `120`).
