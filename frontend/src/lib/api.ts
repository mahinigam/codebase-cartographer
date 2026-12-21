import {
  invokeDesktop,
  isDesktop,
  listenDesktop,
  listenForFileDrop,
  ScanProgressEvent,
  FileDropHandlers,
} from "./transport";

export type { ScanProgressEvent } from "./transport";

export type Overview = {
  overview: {
    repos?: number;
    files?: number;
    symbols?: number;
    avg_score?: number;
  };
  load_bearing: LoadBearingFile[];
};

export type RepositoryInfo = {
  name: string;
  root_path: string;
  files: number;
  indexed_at?: string;
};

export type LoadBearingFile = {
  path: string;
  language: string;
  loc: number;
  complexity: number;
  churn_count: number;
  load_bearing_score: number;
  architectural_role?: string;
  semantic_risk_score?: number;
  is_test_file?: boolean;
};

export type GraphData = {
  nodes: Array<{ 
    id: string; 
    label: string; 
    score: number; 
    labels: string[]; 
    language?: string; 
    loc?: number; 
    fan_in?: number; 
    fan_out?: number; 
    churn?: number; 
    complexity?: number;
    architectural_role?: string;
    semantic_risk_score?: number;
    is_test_file?: boolean;
    framework?: string;
    is_dead_code?: boolean;
  }>;
  edges: Array<{ source: string; target: string; type: string }>;
  clusters?: Array<{ name: string; files: number; avg_score: number; max_score: number; cohesion?: number; coupling?: number; extraction_readiness?: string }>;
  total_files?: number;
  total_edges?: number;
  truncated?: boolean;
  node_limit?: number;
  edge_limit?: number;
};

export type SemanticMatch = {
  path: string;
  summary: string;
  score: number;
};

export type AskResponse = {
  answer: string;
  evidence: Array<Record<string, unknown>>;
  semantic_matches: SemanticMatch[];
};

export type FileDetail = {
  path: string;
  language: string;
  loc: number;
  complexity: number;
  churn_count: number;
  last_modified: string | null;
  load_bearing_score: number;
  architectural_role?: string;
  is_test_file?: boolean;
  test_category?: string;
  framework?: string;
  architecture_layer?: string;
  semantic_risk_score?: number;
  risk_category?: string;
  is_dead_code?: boolean;
  dead_code_category?: string;
  needs_summary?: boolean;
  symbols: Array<{
    name: string;
    kind: string;
    signature: string | null;
    start_line: number;
    end_line: number;
  }>;
  imports: string[];
  dependents: string[];
  external_deps: string[];
  summary?: string;
  risk_components?: {
    fan_in: number;
    fan_out: number;
    complexity: number;
    churn_count: number;
    fan_in_normalized: number;
    complexity_normalized: number;
    churn_normalized: number;
    fan_out_normalized: number;
  };
};

export type DecisionProviderSetting = "auto" | "jev" | "gemini_decision" | "none";

export type AiConfig = {
  llm_provider: string;
  fallback_llm_provider: string;
  gemini_base_url: string;
  gemini_model: string;
  gemini_embedding_model: string;
  embedding_dimensions: number;
  ollama_base_url: string;
  ollama_model: string;
  ollama_embedding_model: string;
  embedding_provider: string;
  fallback_embedding_provider: string;
  decision_provider: DecisionProviderSetting;
  jev_base_url: string;
  jev_model: string;
  jev_enabled: boolean;
  jev_max_calls_per_scan: number;
  jev_batch_concurrency: number;
  gemini_decision_model: string;
  summary_max_files: number;
  summary_max_chars: number;
  scan_max_files: number;
  scan_max_repositories: number;
  scan_max_file_bytes: number;
};

export type SettingsView = {
  config: AiConfig;
  has_gemini_api_key: boolean;
  has_typesafe_api_key: boolean;
  keychain_available: boolean;
};

export type SaveSettingsPayload = {
  config: AiConfig;
  geminiApiKey?: string;
  typesafeApiKey?: string;
  clearGeminiApiKey?: boolean;
  clearTypesafeApiKey?: boolean;
};

export type TestConnectionResult = {
  ok: boolean;
  message: string;
  models: string[];
};

export type TestConnectionPayload = {
  config?: AiConfig;
  geminiApiKey?: string;
  typesafeApiKey?: string;
};

export async function scanRepo(path: string, summarize = false, incremental = true) {
  if (isDesktop()) {
    return invokeDesktop("scan_repo", {
      path,
      summarize,
      incremental,
    });
  }
  return request("/api/scan", {
    method: "POST",
    body: JSON.stringify({ path, summarize, incremental })
  });
}

export async function getRepositories(): Promise<{ repositories: RepositoryInfo[] }> {
  if (isDesktop()) {
    return invokeDesktop("get_repositories");
  }
  return request("/api/repositories");
}

export async function deleteRepository(repoPath: string): Promise<{ deleted: string }> {
  if (isDesktop()) {
    return invokeDesktop("delete_repository", { repoPath });
  }
  return request(withRepoPath("/api/repositories", repoPath), { method: "DELETE" });
}

export async function getFiles(repoPath?: string): Promise<{ files: Array<{ path: string; language: string; loc: number; complexity: number; churn_count: number; load_bearing_score: number; architectural_role?: string; semantic_risk_score?: number; is_test_file?: boolean; }> }> {
  if (isDesktop()) {
    return invokeDesktop("get_files", { repoPath: repoPath ?? null });
  }
  return request(withRepoPath("/api/files", repoPath));
}

export async function getOverview(repoPath?: string): Promise<Overview> {
  if (isDesktop()) {
    return invokeDesktop("get_overview", { repoPath: repoPath ?? null });
  }
  return request(withRepoPath("/api/overview", repoPath));
}

export async function getGraph(repoPath?: string, limit = 80, pathPrefix?: string): Promise<GraphData> {
  if (isDesktop()) {
    return invokeDesktop("get_graph", {
      repoPath: repoPath ?? null,
      limit,
      pathPrefix: pathPrefix ?? null,
    });
  }
  return request(withQuery("/api/graph", { repo_path: repoPath, limit, path_prefix: pathPrefix }));
}

export async function askQuestion(question: string, repoPath?: string): Promise<AskResponse> {
  if (isDesktop()) {
    return invokeDesktop("ask_question", { question, repoPath: repoPath ?? null });
  }
  return request("/api/query", {
    method: "POST",
    body: JSON.stringify({ question, repo_path: repoPath })
  });
}

export async function searchFiles(query: string, repoPath?: string): Promise<{ results: any[] }> {
  if (isDesktop()) {
    return invokeDesktop("search_files", {
      query,
      repoPath: repoPath ?? null,
    });
  }
  return request(withQuery("/api/search", { q: query, repo_path: repoPath }));
}

export async function analyzeImpact(path: string, depth = 3, repoPath?: string) {
  if (isDesktop()) {
    return invokeDesktop("analyze_impact", {
      path,
      depth,
      repoPath: repoPath ?? null,
    });
  }
  return request("/api/impact", {
    method: "POST",
    body: JSON.stringify({ path, depth, repo_path: repoPath })
  });
}

export async function getFileDetail(
  path: string,
  repoPath?: string
): Promise<FileDetail> {
  if (isDesktop()) {
    return invokeDesktop("get_file_detail", {
      path,
      repoPath: repoPath ?? null,
    });
  }
  const params = new URLSearchParams({ path });
  if (repoPath) params.set("repo_path", repoPath);
  return request(`/api/file-detail?${params.toString()}`);
}

export async function generateSummaries(repoPath: string, maxFiles?: number) {
  if (isDesktop()) {
    return invokeDesktop("generate_summaries", {
      repoPath,
      maxFiles: maxFiles ?? null,
    });
  }
  return request("/api/summaries", {
    method: "POST",
    body: JSON.stringify({ repo_path: repoPath, max_files: maxFiles })
  });
}

export async function getSettings(): Promise<SettingsView> {
  if (!isDesktop()) {
    throw new Error("Settings are only available in the desktop app.");
  }
  return invokeDesktop("get_settings");
}

export async function saveSettings(payload: SaveSettingsPayload): Promise<SettingsView> {
  if (!isDesktop()) {
    throw new Error("Settings are only available in the desktop app.");
  }
  return invokeDesktop("save_settings", {
    config: payload.config,
    geminiApiKey: payload.geminiApiKey ?? null,
    typesafeApiKey: payload.typesafeApiKey ?? null,
    clearGeminiApiKey: payload.clearGeminiApiKey ?? false,
    clearTypesafeApiKey: payload.clearTypesafeApiKey ?? false,
  });
}

export async function testAiConnection(
  payload: TestConnectionPayload = {}
): Promise<TestConnectionResult> {
  if (!isDesktop()) {
    throw new Error("Settings are only available in the desktop app.");
  }
  return invokeDesktop("test_connection", {
    config: payload.config ?? null,
    geminiApiKey: payload.geminiApiKey ?? null,
    typesafeApiKey: payload.typesafeApiKey ?? null,
  });
}

export async function pickFolder(): Promise<string | null> {
  if (!isDesktop()) return null;
  return invokeDesktop<string | null>("pick_folder");
}

export async function revealInFolder(path: string): Promise<void> {
  if (!isDesktop()) return;
  await invokeDesktop("reveal_in_folder", { path });
}

export async function subscribeScanProgress(
  handler: (progress: ScanProgressEvent) => void
): Promise<() => void> {
  if (!isDesktop()) return () => {};
  try {
    return await listenDesktop<ScanProgressEvent>("scan-progress", handler);
  } catch {
    return () => {};
  }
}

export async function subscribeFileDrop(
  handlers: FileDropHandlers
): Promise<() => void> {
  if (!isDesktop()) return () => {};
  try {
    return await listenForFileDrop(handlers);
  } catch {
    return () => {};
  }
}

export function withRepoPath(path: string, repoPath?: string) {
  return withQuery(path, { repo_path: repoPath });
}

export function withQuery(
  path: string,
  params: Record<string, string | number | undefined>
) {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "") continue;
    search.set(key, String(value));
  }
  const query = search.toString();
  return query ? `${path}?${query}` : path;
}

export class ApiNetworkError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ApiNetworkError";
  }
}

async function request(path: string, init?: RequestInit) {
  const base = process.env.NEXT_PUBLIC_API_BASE || "http://localhost:8000";
  const apiToken = process.env.NEXT_PUBLIC_API_TOKEN;
  const headers = new Headers(init?.headers);
  if (init?.body) headers.set("Content-Type", "application/json");
  if (apiToken) headers.set("X-API-Key", apiToken);
  let response: Response;
  try {
    response = await fetch(`${base}${path}`, {
      ...init,
      cache: "no-store",
      headers,
    });
  } catch (err) {
    if (err instanceof Error && err.name === "AbortError") {
      throw err;
    }
    const target = base || "the backend";
    throw new ApiNetworkError(
      `Cannot reach backend at ${target}. Make sure the API server is running and try again.`
    );
  }
  if (!response.ok) {
    const text = await response.text();
    throw new Error(text || response.statusText);
  }
  return response.json();
}
