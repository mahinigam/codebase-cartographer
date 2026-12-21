use serde::{Deserialize, Serialize};

/// A file as stored in the graph, mirroring `backend/app/models/graph.py::CodeFile`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CodeFile {
    pub path: String,
    pub language: String,
    pub loc: usize,
    pub size_bytes: u64,
    pub mtime_ns: i64,
    pub content_hash: Option<String>,
    pub churn_count: i64,
    pub last_modified: Option<String>,
    pub complexity: usize,
    pub load_bearing_score: f64,
    pub architectural_role: Option<String>,
    pub architectural_role_confidence: f64,
    pub is_test_file: bool,
    pub is_test_probability: f64,
    pub test_category: Option<String>,
    pub framework: Option<String>,
    pub framework_confidence: f64,
    pub architecture_layer: Option<String>,
    pub semantic_risk_score: Option<f64>,
    pub risk_category: Option<String>,
    pub is_dead_code: bool,
    pub is_dead_code_probability: f64,
    pub dead_code_category: Option<String>,
    pub needs_summary: bool,
    pub summary_priority: f64,
}

impl CodeFile {
    pub fn from_indexed(file: cartographer_core::models::IndexedFile) -> Self {
        Self {
            path: file.path,
            language: file.language,
            loc: file.loc,
            size_bytes: file.size_bytes,
            mtime_ns: file.mtime_ns,
            content_hash: Some(file.content_hash),
            churn_count: file.churn_count,
            last_modified: file.last_modified,
            complexity: file.complexity,
            load_bearing_score: file.load_bearing_score,
            architectural_role: None,
            architectural_role_confidence: 0.0,
            is_test_file: false,
            is_test_probability: 0.0,
            test_category: None,
            framework: None,
            framework_confidence: 0.0,
            architecture_layer: None,
            semantic_risk_score: None,
            risk_category: None,
            is_dead_code: false,
            is_dead_code_probability: 0.0,
            dead_code_category: None,
            needs_summary: true,
            summary_priority: 5.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CodeSymbol {
    pub id: String,
    pub file_path: String,
    pub name: String,
    pub kind: String,
    pub signature: Option<String>,
    pub start_line: usize,
    pub end_line: usize,
    pub complexity: usize,
}

impl From<cartographer_core::models::IndexedSymbol> for CodeSymbol {
    fn from(symbol: cartographer_core::models::IndexedSymbol) -> Self {
        Self {
            id: symbol.id,
            file_path: symbol.file_path,
            name: symbol.name,
            kind: symbol.kind,
            signature: symbol.signature,
            start_line: symbol.start_line,
            end_line: symbol.end_line,
            complexity: symbol.complexity,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ImportEdge {
    pub source_path: String,
    pub target: String,
    pub target_path: Option<String>,
    pub line_number: Option<usize>,
}

impl From<cartographer_core::models::IndexedImport> for ImportEdge {
    fn from(edge: cartographer_core::models::IndexedImport) -> Self {
        Self {
            source_path: edge.source_path,
            target: edge.target,
            target_path: edge.target_path,
            line_number: edge.line_number,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RepositoryGraph {
    pub root_path: String,
    pub name: String,
    pub files: Vec<CodeFile>,
    pub symbols: Vec<CodeSymbol>,
    pub imports: Vec<ImportEdge>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedFile {
    pub file: CodeFile,
    pub symbols: Vec<CodeSymbol>,
    pub imports: Vec<ImportEdge>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RepositoryInfo {
    pub name: String,
    pub root_path: String,
    pub files: i64,
    pub indexed_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct OverviewCounts {
    pub repos: i64,
    pub files: i64,
    pub symbols: i64,
    pub avg_score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LoadBearingFile {
    pub path: String,
    pub language: String,
    pub loc: i64,
    pub complexity: i64,
    pub churn_count: i64,
    pub load_bearing_score: f64,
    pub architectural_role: Option<String>,
    pub semantic_risk_score: Option<f64>,
    pub is_test_file: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileSummaryRow {
    pub path: String,
    #[serde(skip)]
    pub content_hash: Option<String>,
    pub language: String,
    pub loc: i64,
    pub complexity: i64,
    pub churn_count: i64,
    pub load_bearing_score: f64,
    pub architectural_role: Option<String>,
    pub semantic_risk_score: Option<f64>,
    pub is_test_file: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub score: f64,
    pub labels: Vec<String>,
    pub repo_path: String,
    pub language: String,
    pub loc: i64,
    pub fan_in: i64,
    pub fan_out: i64,
    pub churn: i64,
    pub complexity: i64,
    pub architectural_role: Option<String>,
    pub semantic_risk_score: Option<f64>,
    pub is_test_file: bool,
    pub framework: Option<String>,
    pub is_dead_code: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub edge_type: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cluster {
    pub name: String,
    pub files: i64,
    pub avg_score: f64,
    pub max_score: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cohesion: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coupling: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extraction_readiness: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct ClusterEdgeCounts {
    pub name: String,
    pub internal_edges: i64,
    pub external_in: i64,
    pub external_out: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphSlice {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub clusters: Vec<Cluster>,
    pub total_files: i64,
    pub total_edges: i64,
    pub truncated: bool,
    pub node_limit: usize,
    pub edge_limit: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SymbolBrief {
    pub name: String,
    pub kind: String,
    pub signature: Option<String>,
    pub start_line: i64,
    pub end_line: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RiskComponents {
    pub fan_in: i64,
    pub fan_out: i64,
    pub complexity: i64,
    pub churn_count: i64,
    pub fan_in_normalized: f64,
    pub complexity_normalized: f64,
    pub churn_normalized: f64,
    pub fan_out_normalized: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileDetail {
    pub path: String,
    pub language: String,
    pub loc: i64,
    pub complexity: i64,
    pub churn_count: i64,
    pub last_modified: Option<String>,
    pub load_bearing_score: f64,
    pub architectural_role: Option<String>,
    pub is_test_file: bool,
    pub test_category: Option<String>,
    pub framework: Option<String>,
    pub architecture_layer: Option<String>,
    pub semantic_risk_score: Option<f64>,
    pub risk_category: Option<String>,
    pub is_dead_code: bool,
    pub dead_code_category: Option<String>,
    pub needs_summary: bool,
    pub symbols: Vec<SymbolBrief>,
    pub imports: Vec<String>,
    pub dependents: Vec<String>,
    pub external_deps: Vec<String>,
    pub summary: Option<String>,
    pub risk_components: RiskComponents,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SearchResult {
    pub path: String,
    pub language: String,
    pub symbols: Vec<String>,
    pub imports: Vec<String>,
    pub dependents: Vec<String>,
    pub external_deps: Vec<String>,
    pub load_bearing_score: f64,
    pub matched_words: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TransitiveDependent {
    pub path: String,
    pub distance: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ImpactResult {
    pub target: String,
    pub repo_path: Option<String>,
    pub direct_dependents: Vec<String>,
    pub transitive_dependents: Vec<TransitiveDependent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refactor_safety: Option<RefactorSafety>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RefactorSafety {
    pub safe_to_refactor: Option<bool>,
    pub safe_probability: Option<f64>,
    pub recommended_strategy: Option<String>,
    pub blast_radius: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SemanticMatch {
    pub path: String,
    pub summary: String,
    pub score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AskResponse {
    pub answer: String,
    pub evidence: Vec<SearchResult>,
    pub semantic_matches: Vec<SemanticMatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routed_intent: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExistingSummary {
    pub text: String,
    pub file_path: String,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct SummaryStatus {
    pub requested: usize,
    pub created: usize,
    pub skipped: usize,
    pub triaged_out: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanResponse {
    pub repository: String,
    pub root_path: String,
    pub files: usize,
    pub symbols: usize,
    pub imports: usize,
    pub overview: OverviewCounts,
    pub summaries: Option<SummaryStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OverviewResponse {
    pub overview: OverviewCounts,
    pub load_bearing: Vec<LoadBearingFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepositoriesResponse {
    pub repositories: Vec<RepositoryInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilesResponse {
    pub files: Vec<FileSummaryRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchResponse {
    pub results: Vec<SearchResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeleteResponse {
    pub deleted: String,
}
