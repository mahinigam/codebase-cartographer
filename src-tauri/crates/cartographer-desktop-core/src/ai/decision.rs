use async_trait::async_trait;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// A single parsed decision answer. The field names mirror the Python
/// `JevDecision` wrapper (`answer`, `probability`, `value`, `confidence`,
/// `distribution`) so the rest of the pipeline ports directly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decision {
    pub answer: Option<String>,
    pub probability: Option<f64>,
    pub value: Option<f64>,
    pub confidence: f64,
    pub distribution: HashMap<String, f64>,
}

impl Decision {
    pub fn answer(&self) -> Option<&str> {
        self.answer.as_deref()
    }

    pub fn probability(&self) -> Option<f64> {
        self.probability
    }

    pub fn value(&self) -> Option<f64> {
        self.value
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecisionResult {
    decisions: HashMap<String, Decision>,
}

impl DecisionResult {
    pub fn new(decisions: HashMap<String, Decision>) -> Self {
        Self { decisions }
    }

    pub fn get(&self, name: &str) -> Option<&Decision> {
        self.decisions.get(name)
    }

    pub fn decisions(&self) -> &HashMap<String, Decision> {
        &self.decisions
    }
}

/// Parse a single wire answer. `score_offset` is 0 for Jev (scores arrive on
/// the rubric's 1..N scale) and 1 for Gemini Decision (which returns a
/// zero-based weighted expected index).
pub fn parse_decision(raw: &Value, score_offset: f64) -> Option<Decision> {
    if !raw.is_object() {
        return None;
    }
    let answer = raw
        .get("choice")
        .or_else(|| raw.get("answer"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let probability = raw
        .get("noul")
        .or_else(|| raw.get("probability"))
        .and_then(Value::as_f64);
    let value = raw
        .get("score")
        .or_else(|| raw.get("value"))
        .and_then(Value::as_f64)
        .map(|value| value + score_offset);
    let confidence = raw.get("confidence").and_then(Value::as_f64).unwrap_or(0.0);
    let mut distribution = HashMap::new();
    if let Some(map) = raw
        .get("probabilities")
        .or_else(|| raw.get("distribution"))
        .and_then(Value::as_object)
    {
        for (key, value) in map {
            if let Some(number) = value.as_f64() {
                distribution.insert(key.clone(), number);
            }
        }
    }
    Some(Decision {
        answer,
        probability,
        value,
        confidence,
        distribution,
    })
}

pub fn parse_answers_response(response: &Value, score_offset: f64) -> Option<DecisionResult> {
    let answers = response.get("answers")?.as_object()?;
    let mut decisions = HashMap::with_capacity(answers.len());
    for (name, raw) in answers {
        if let Some(decision) = parse_decision(raw, score_offset) {
            decisions.insert(name.clone(), decision);
        }
    }
    Some(DecisionResult::new(decisions))
}

#[async_trait]
pub trait DecisionProvider: Send + Sync {
    fn enabled(&self) -> bool;

    fn reset_call_budget(&self) {}

    async fn decide(
        &self,
        state: &Value,
        questions: &Value,
        timeout: Duration,
    ) -> Option<DecisionResult>;
}

pub struct NoopDecisionProvider;

#[async_trait]
impl DecisionProvider for NoopDecisionProvider {
    fn enabled(&self) -> bool {
        false
    }

    async fn decide(
        &self,
        _state: &Value,
        _questions: &Value,
        _timeout: Duration,
    ) -> Option<DecisionResult> {
        None
    }
}

/// Typed wrappers around the three decision primitives for all 10 integration
/// bonds. Mirrors `backend/app/services/jev_client.py`.
#[derive(Clone)]
pub struct DecisionService {
    provider: Arc<dyn DecisionProvider>,
}

impl std::fmt::Debug for DecisionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecisionService")
            .field("enabled", &self.enabled())
            .finish()
    }
}

const DECISION_TIMEOUT: Duration = Duration::from_secs(10);

fn noul(instructions: &str) -> Value {
    json!({"type": "noul", "instructions": instructions})
}

fn choice(instructions: &str, keys: &[&str]) -> Value {
    let mut criteria = Map::new();
    for key in keys {
        criteria.insert((*key).to_string(), Value::String((*key).to_string()));
    }
    json!({
        "type": "choice",
        "instructions": instructions,
        "criteria": Value::Object(criteria),
    })
}

fn score(instructions: &str, levels: &[&str]) -> Value {
    json!({
        "type": "score",
        "instructions": instructions,
        "criteria": levels,
    })
}

fn take_strings(values: &[String], limit: usize) -> Vec<String> {
    values.iter().take(limit).cloned().collect()
}

fn take_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

const SCORE_1_TO_10: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
const SCORE_1_TO_5: &[&str] = &["1", "2", "3", "4", "5"];

impl DecisionService {
    pub fn new(provider: Arc<dyn DecisionProvider>) -> Self {
        Self { provider }
    }

    pub fn disabled() -> Self {
        Self::new(Arc::new(NoopDecisionProvider))
    }

    pub fn enabled(&self) -> bool {
        self.provider.enabled()
    }

    pub fn reset_call_budget(&self) {
        self.provider.reset_call_budget();
    }

    pub async fn decide(&self, state: Value, questions: Value) -> Option<DecisionResult> {
        if !self.enabled() {
            return None;
        }
        self.provider
            .decide(&state, &questions, DECISION_TIMEOUT)
            .await
    }

    /// Bond 1: Classify a file's architectural role.
    #[allow(clippy::too_many_arguments)]
    pub async fn classify_file(
        &self,
        file_path: &str,
        language: &str,
        loc: usize,
        complexity: usize,
        fan_in: usize,
        fan_out: usize,
        symbols: &[String],
        imports: &[String],
        external_deps: &[String],
        snippet: &str,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "loc": loc,
            "complexity": complexity,
            "fan_in": fan_in,
            "fan_out": fan_out,
            "symbols": take_strings(symbols, 30),
            "imports": take_strings(imports, 20),
            "external_deps": take_strings(external_deps, 20),
            "source_snippet": take_chars(snippet, 2000),
        });
        let questions = json!({
            "architectural_role": choice(
                "Analyze this source file's structural metadata and source snippet. \
        What is the primary architectural role this file plays in the codebase? \
        Consider the file path, the symbols it defines, its import/export patterns, \
        its complexity, and its position in the dependency graph (fan-in/fan-out).",
                &[
                    "core-business-logic",
                    "api-endpoint-handler",
                    "api-route-definition",
                    "middleware",
                    "authentication-authorization",
                    "data-model-schema",
                    "database-access-layer",
                    "orm-migration",
                    "service-layer",
                    "utility-helper",
                    "shared-constants-enums",
                    "type-definitions",
                    "configuration",
                    "environment-setup",
                    "entrypoint-main",
                    "cli-command",
                    "factory-provider",
                    "event-handler-listener",
                    "message-queue-worker",
                    "cron-scheduled-task",
                    "state-management-store",
                    "ui-component",
                    "ui-page-view",
                    "ui-layout-template",
                    "ui-hook-composable",
                    "ui-context-provider",
                    "ui-style-theme",
                    "test-unit",
                    "test-integration",
                    "test-e2e",
                    "test-fixture-factory",
                    "test-helper-utility",
                    "mock-stub",
                    "documentation-generator",
                    "build-script",
                    "deployment-infra",
                    "logging-telemetry",
                    "error-handling-boundary",
                    "serialization-parsing",
                    "validation-sanitization",
                    "caching-layer",
                    "adapter-wrapper",
                    "plugin-extension",
                    "index-barrel-reexport",
                    "generated-code",
                    "seed-data-fixture",
                    "internationalization-i18n",
                    "feature-flag-gate",
                ],
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 2: Score the semantic refactoring risk of a file.
    #[allow(clippy::too_many_arguments)]
    pub async fn score_semantic_risk(
        &self,
        file_path: &str,
        language: &str,
        loc: usize,
        complexity: usize,
        fan_in: usize,
        fan_out: usize,
        churn_count: i64,
        symbols: &[String],
        imports: &[String],
        dependents: &[String],
        external_deps: &[String],
        summary: &str,
        deterministic_score: f64,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "loc": loc,
            "complexity": complexity,
            "fan_in": fan_in,
            "fan_out": fan_out,
            "churn_count": churn_count,
            "symbols": take_strings(symbols, 30),
            "imports": take_strings(imports, 20),
            "dependents": take_strings(dependents, 20),
            "external_deps": take_strings(external_deps, 20),
            "ai_summary": summary,
            "current_deterministic_risk_score": deterministic_score,
        });
        let questions = json!({
            "semantic_risk": score(
                "Evaluate how risky it would be to modify, refactor, or delete this file. \
        Consider: (1) Is this file a critical chokepoint in the dependency graph? \
        (2) Does it implement security, authentication, or data-integrity logic? \
        (3) Is it a shared contract or schema that many other files \
        depend on implicitly? \
        (4) Does it manage state that is hard to reason about? \
        (5) Is the complexity concentrated in fragile patterns \
        (deep nesting, global mutation)? \
        (6) Does the churn suggest instability or active development that \
        compounds risk? \
        A score of 1 means trivially safe to touch; 10 means extremely dangerous.",
                SCORE_1_TO_10,
            ),
            "risk_category": choice(
                "What is the primary source of risk for this file?",
                &[
                    "structural-chokepoint",
                    "security-critical",
                    "data-integrity",
                    "shared-contract-schema",
                    "complex-state-management",
                    "high-churn-instability",
                    "cross-cutting-concern",
                    "implicit-coupling",
                    "minimal-risk",
                ],
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 3: Detect whether a file is a test/spec/fixture.
    pub async fn detect_test_file(
        &self,
        file_path: &str,
        language: &str,
        symbols: &[String],
        imports: &[String],
        external_deps: &[String],
        snippet: &str,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "symbols": take_strings(symbols, 30),
            "imports": take_strings(imports, 20),
            "external_deps": take_strings(external_deps, 20),
            "source_snippet": take_chars(snippet, 1500),
        });
        let questions = json!({
            "is_test": noul(
                "Is this file a test file, spec file, test fixture, test factory, \
        test helper, test configuration (e.g., conftest.py, jest.config.js, \
        setup.ts), mock/stub module, or any other file whose primary purpose is \
        to support automated testing rather than production runtime behavior? \
        Consider the file path, the symbols it defines, the testing frameworks \
        it imports (pytest, jest, mocha, vitest, playwright, cypress, unittest, \
        testing-library, supertest, etc.), and whether the function/class names \
        follow testing conventions (test_, it(), describe(), expect(), assert).",
            ),
            "test_category": choice(
                "If this is a test-related file, what specific category does it fall into?",
                &[
                    "unit-test",
                    "integration-test",
                    "end-to-end-test",
                    "snapshot-test",
                    "performance-benchmark-test",
                    "test-fixture-factory",
                    "test-helper-utility",
                    "test-configuration",
                    "mock-stub-module",
                    "not-a-test-file",
                ],
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 4: Classify user question intent for smart routing.
    pub async fn route_query(
        &self,
        question: &str,
        repo_has_summaries: bool,
    ) -> Option<DecisionResult> {
        let state = json!({
            "user_question": question,
            "repo_has_ai_summaries": repo_has_summaries,
        });
        let questions = json!({
            "intent": choice(
                "A developer is querying an architecture analysis tool about their codebase. \
        Classify the intent of their question to determine the optimal processing \
        strategy. The system supports: direct file navigation (just look up a file), \
        symbol lookup (find where a function/class/variable is defined), \
        risk assessment (which files are most dangerous to modify), \
        dependency tracing (what depends on X, or what does X depend on), \
        architecture overview (explain the high-level structure), \
        refactor planning (what would break if I change X), \
        and general AI-assisted questions (anything requiring deeper reasoning). \
        Choose the most specific intent that matches.",
                &[
                    "navigate-to-file",
                    "symbol-lookup",
                    "risk-assessment",
                    "dependency-trace-forward",
                    "dependency-trace-reverse",
                    "architecture-overview",
                    "module-boundary-analysis",
                    "refactor-impact-planning",
                    "dead-code-identification",
                    "technology-stack-query",
                    "code-pattern-search",
                    "comparison-between-files",
                    "general-ai-question",
                ],
            ),
            "needs_ai_generation": noul(
                "Does this question require a generative AI (LLM) to produce a \
        natural-language explanation, or can it be fully answered with \
        structured graph data alone \
        (file lists, dependency trees, risk scores, symbol tables)?",
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 5: Assess the quality of a directory cluster.
    #[allow(clippy::too_many_arguments)]
    pub async fn assess_cluster(
        &self,
        cluster_name: &str,
        file_count: i64,
        avg_score: f64,
        max_score: f64,
        file_paths: &[String],
        internal_edges: i64,
        external_edges_in: i64,
        external_edges_out: i64,
    ) -> Option<DecisionResult> {
        let state = json!({
            "cluster_name": cluster_name,
            "file_count": file_count,
            "avg_risk_score": avg_score,
            "max_risk_score": max_score,
            "sample_files": take_strings(file_paths, 20),
            "internal_dependency_edges": internal_edges,
            "external_incoming_edges": external_edges_in,
            "external_outgoing_edges": external_edges_out,
        });
        let questions = json!({
            "cohesion": score(
                "Rate the cohesion of this module/directory cluster. \
        High cohesion means files within the cluster are strongly related \
        to each other and share a single well-defined responsibility. \
        Low cohesion means the cluster is a grab-bag of unrelated files. \
        Consider the file names, the ratio of internal-to-external edges, \
        and the cluster name. \
        1 = completely incoherent, 5 = perfectly cohesive.",
                SCORE_1_TO_5,
            ),
            "coupling": score(
                "Rate how tightly coupled this module is to the rest of the codebase. \
        High coupling means many external edges crossing the cluster boundary. \
        Low coupling means the cluster is well-encapsulated with a narrow interface. \
        1 = completely decoupled, 5 = deeply entangled.",
                SCORE_1_TO_5,
            ),
            "extraction_readiness": choice(
                "Could this module be safely extracted into a standalone package \
        or microservice?",
                &[
                    "ready-to-extract",
                    "extractable-with-minor-refactoring",
                    "extractable-with-significant-refactoring",
                    "not-extractable-too-coupled",
                    "too-small-to-warrant-extraction",
                    "already-well-bounded",
                ],
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 6: Evaluate whether a file is safe to refactor.
    #[allow(clippy::too_many_arguments)]
    pub async fn evaluate_refactor_safety(
        &self,
        target_path: &str,
        direct_dependents: &[String],
        transitive_dependents: &[(String, i64)],
        target_risk_score: f64,
        target_complexity: i64,
        target_loc: i64,
    ) -> Option<DecisionResult> {
        let transitive_paths: Vec<String> = transitive_dependents
            .iter()
            .take(20)
            .map(|(path, _)| path.clone())
            .collect();
        let max_depth = transitive_dependents
            .iter()
            .map(|(_, distance)| *distance)
            .max()
            .unwrap_or(0);
        let state = json!({
            "target_file": target_path,
            "target_risk_score": target_risk_score,
            "target_complexity": target_complexity,
            "target_loc": target_loc,
            "direct_dependent_count": direct_dependents.len(),
            "direct_dependents": take_strings(direct_dependents, 20),
            "transitive_dependent_count": transitive_dependents.len(),
            "transitive_dependents": transitive_paths,
            "max_transitive_depth": max_depth,
        });
        let questions = json!({
            "safe_to_refactor": noul(
                "Given the number of direct and transitive dependents, the risk score, \
        the complexity, and the dependency depth — is it safe to refactor this file \
        in a single pull request without a staged rollout, feature flag, or \
        coordinated multi-team effort? Consider that a file with 0 dependents is \
        almost always safe, while a file with 10+ transitive dependents at depth 3+ \
        is risky. Also factor in whether the file is likely a shared contract.",
            ),
            "recommended_strategy": choice(
                "What refactoring strategy should the developer use for this file?",
                &[
                    "safe-direct-refactor",
                    "refactor-with-deprecation-period",
                    "refactor-behind-feature-flag",
                    "strangler-fig-pattern",
                    "parallel-implementation-then-swap",
                    "break-into-smaller-changes",
                    "requires-team-coordination",
                    "do-not-refactor-too-risky",
                ],
            ),
            "estimated_blast_radius": score(
                "On a scale of 1 to 10, how large is the blast radius if this refactor \
        introduces a bug? 1 = affects only this file, 10 = cascading failures \
        across the entire application.",
                SCORE_1_TO_10,
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 7: Decide if a file is worth sending to Gemini for summarization.
    #[allow(clippy::too_many_arguments)]
    pub async fn triage_for_summary(
        &self,
        file_path: &str,
        language: &str,
        loc: usize,
        complexity: usize,
        fan_in: usize,
        fan_out: usize,
        symbols: &[String],
        snippet: &str,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "loc": loc,
            "complexity": complexity,
            "fan_in": fan_in,
            "fan_out": fan_out,
            "symbol_names": take_strings(symbols, 20),
            "source_snippet": take_chars(snippet, 1000),
        });
        let questions = json!({
            "needs_summary": noul(
                "Does this file contain enough meaningful logic, architecture, or domain \
        knowledge to warrant spending an LLM API call to generate an AI summary? \
        Files that do NOT need a summary include: empty or near-empty files, \
        barrel/index re-export files that just re-export symbols from other modules, \
        auto-generated code, pure type definition files with no logic, \
        configuration files that are self-documenting (package.json, tsconfig.json), \
        CSS/style-only files, trivial constant/enum files, and files under 10 LOC \
        with no complex logic. Files that DO need a summary include: files with \
        business logic, complex algorithms, non-obvious architectural decisions, \
        database queries, API handlers, middleware, state management, or anything \
        that a new developer would benefit from understanding.",
            ),
            "summary_priority": score(
                "If this file were to be summarized, how high priority is it relative to \
        other files in the codebase? A high-fan-in, high-complexity service file \
        should be summarized before a low-complexity utility. \
        1 = lowest priority, 10 = should be summarized first.",
                SCORE_1_TO_10,
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 8: Detect the framework ecosystem a file belongs to.
    pub async fn detect_framework(
        &self,
        file_path: &str,
        language: &str,
        imports: &[String],
        external_deps: &[String],
        symbols: &[String],
        snippet: &str,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "imports": take_strings(imports, 20),
            "external_deps": take_strings(external_deps, 20),
            "symbols": take_strings(symbols, 20),
            "source_snippet": take_chars(snippet, 1500),
        });
        let questions = json!({
            "framework": choice(
                "What framework or library ecosystem does this file primarily belong to? \
        Analyze the imports, external dependencies, file path conventions, \
        and source patterns to determine the dominant framework.",
                &[
                    "react",
                    "react-native",
                    "nextjs",
                    "remix",
                    "gatsby",
                    "vue",
                    "nuxt",
                    "angular",
                    "svelte",
                    "sveltekit",
                    "solid",
                    "astro",
                    "express",
                    "fastify",
                    "nestjs",
                    "koa",
                    "hono",
                    "fastapi",
                    "flask",
                    "django",
                    "starlette",
                    "litestar",
                    "tornado",
                    "aiohttp",
                    "celery",
                    "sqlalchemy",
                    "prisma",
                    "drizzle",
                    "typeorm",
                    "sequelize",
                    "mongoose",
                    "pydantic",
                    "pytest",
                    "jest",
                    "vitest",
                    "mocha",
                    "playwright",
                    "cypress",
                    "storybook",
                    "tailwindcss",
                    "electron",
                    "tauri",
                    "generic-python",
                    "generic-javascript",
                    "generic-typescript",
                    "framework-agnostic",
                    "unknown",
                ],
            ),
            "layer": choice(
                "In a standard layered architecture, which layer does this file belong to?",
                &[
                    "presentation-ui",
                    "api-transport",
                    "application-service",
                    "domain-business",
                    "infrastructure-persistence",
                    "infrastructure-messaging",
                    "infrastructure-external-service",
                    "cross-cutting-concern",
                    "build-tooling",
                    "testing",
                    "configuration",
                    "unknown",
                ],
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 9: Decide if a changed file needs re-summarization.
    #[allow(clippy::too_many_arguments)]
    pub async fn should_resummarize(
        &self,
        file_path: &str,
        language: &str,
        old_loc: i64,
        new_loc: i64,
        old_complexity: i64,
        new_complexity: i64,
        old_content_hash: &str,
        new_content_hash: &str,
        existing_summary: &str,
    ) -> Option<DecisionResult> {
        let loc_delta = new_loc - old_loc;
        let loc_delta_percent =
            ((loc_delta.abs() as f64 / old_loc.max(1) as f64) * 100.0 * 10.0).round() / 10.0;
        let state = json!({
            "file_path": file_path,
            "language": language,
            "previous_loc": old_loc,
            "current_loc": new_loc,
            "loc_delta": loc_delta,
            "loc_delta_percent": loc_delta_percent,
            "previous_complexity": old_complexity,
            "current_complexity": new_complexity,
            "complexity_delta": new_complexity - old_complexity,
            "content_hash_changed": old_content_hash != new_content_hash,
            "existing_summary_preview": take_chars(existing_summary, 500),
        });
        let questions = json!({
            "needs_resummarize": noul(
                "A file in the codebase has been modified since its last AI summary was \
        generated. Based on the magnitude of changes (LOC delta, complexity delta), \
        is the existing summary likely to be materially invalidated? \
        Changes that should NOT trigger re-summarization include: \
        whitespace-only changes, comment additions/edits, import reordering, \
        formatting changes, renaming of local variables, and minor constant tweaks. \
        Changes that SHOULD trigger re-summarization include: \
        new function/class definitions, changed function signatures, \
        new dependencies added, significant logic changes (complexity delta > 3), \
        LOC change > 20%, and structural refactors.",
            ),
            "change_significance": score(
                "How significant is this change to the file's architectural role? \
        1 = cosmetic/trivial, 10 = fundamental structural change.",
                SCORE_1_TO_10,
            ),
        });
        self.decide(state, questions).await
    }

    /// Bond 10: Detect whether a file is likely dead/unused code.
    #[allow(clippy::too_many_arguments)]
    pub async fn detect_dead_code(
        &self,
        file_path: &str,
        language: &str,
        loc: usize,
        fan_in: usize,
        fan_out: usize,
        churn_count: i64,
        last_modified: Option<&str>,
        symbols: &[String],
        external_deps: &[String],
        snippet: &str,
    ) -> Option<DecisionResult> {
        let state = json!({
            "file_path": file_path,
            "language": language,
            "loc": loc,
            "fan_in": fan_in,
            "fan_out": fan_out,
            "churn_count": churn_count,
            "last_modified": last_modified.unwrap_or("unknown"),
            "symbols": take_strings(symbols, 20),
            "external_deps": take_strings(external_deps, 20),
            "source_snippet": take_chars(snippet, 1000),
        });
        let questions = json!({
            "is_dead_code": noul(
                "Is this file likely dead code — meaning it is no longer used by any \
        other file in the codebase, is not an entrypoint, is not a CLI script, \
        is not dynamically loaded, and serves no active purpose? \
        Consider: zero fan-in strongly suggests dead code UNLESS the file is an \
        entrypoint (main.py, index.ts, app startup), a CLI command, a cron job, \
        a migration script, a standalone utility meant to be run directly, \
        or a plugin that is loaded dynamically by convention. \
        Low churn (no edits recently) combined with zero fan-in is a strong signal. \
        Also consider whether the file path suggests it was deprecated or replaced \
        (e.g., old_, deprecated_, backup_, .bak).",
            ),
            "dead_code_category": choice(
                "If the file appears to be dead code, what category does it fall into?",
                &[
                    "abandoned-feature",
                    "replaced-by-newer-implementation",
                    "leftover-from-refactor",
                    "deprecated-api-version",
                    "experimental-prototype",
                    "unused-utility",
                    "orphaned-test",
                    "stale-migration-seed",
                    "backup-copy",
                    "not-dead-code",
                ],
            ),
        });
        self.decide(state, questions).await
    }
}
