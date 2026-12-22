use cartographer_desktop_core::ai::config::AiConfig;
use cartographer_desktop_core::ai::services::AiServices;
use cartographer_desktop_core::ai::{test_ai_connection, TestConnectionResult};
use cartographer_desktop_core::analysis::{
    answer_architecture_question, explain_impact, generate_summaries_for_repo,
};
use cartographer_desktop_core::error::CoreError;
use cartographer_desktop_core::models::{
    AskResponse, DeleteResponse, FileDetail, FilesResponse, GraphSlice, ImpactResult,
    OverviewResponse, RepositoriesResponse, ScanResponse, SearchResponse, SummaryStatus,
};
use cartographer_desktop_core::scan::scan_repository;
use cartographer_desktop_core::settings::{SettingsManager, SettingsView};
use cartographer_desktop_core::store::Store;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// Serializable error returned to the frontend for every failed IPC command.
#[derive(Clone, Debug, Serialize)]
pub struct CommandError {
    pub message: String,
}

impl CommandError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<CoreError> for CommandError {
    fn from(error: CoreError) -> Self {
        Self {
            message: error.to_string(),
        }
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandError {}

struct AppState {
    store: Store,
    settings: Arc<SettingsManager>,
    scan_in_progress: AtomicBool,
}

struct ScanGuard<'a>(&'a AtomicBool);

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanProgressEvent {
    repo_path: String,
    stage: String,
    current: usize,
    total: usize,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct SummariesResponse {
    status: SummaryStatus,
}

fn stage_message(stage: &str, current: usize, total: usize) -> String {
    match stage {
        "validating" => "Validating repository path…".to_string(),
        "git_history" => "Mining Git history for churn…".to_string(),
        "discovery" => "Discovering source files…".to_string(),
        "parsing" if total > 0 => format!("Parsing source files ({current}/{total})…"),
        "parsing" => "Parsing source files…".to_string(),
        "resolving" => "Resolving imports and scoring risk…".to_string(),
        "ai_enrichment" => "Running AI enrichment…".to_string(),
        "storing" => "Saving graph to local database…".to_string(),
        "summarizing" => "Generating AI summaries…".to_string(),
        "done" => "Scan complete.".to_string(),
        "error" => "Scan failed.".to_string(),
        other => format!("Working: {other}…"),
    }
}

fn emit_progress(app: &AppHandle, repo_path: &str, stage: &str, current: usize, total: usize) {
    let event = ScanProgressEvent {
        repo_path: repo_path.to_string(),
        stage: stage.to_string(),
        current,
        total,
        message: stage_message(stage, current, total),
    };
    let _ = app.emit("scan-progress", event);
}

fn services_for(state: &AppState) -> AiServices {
    let config = state.settings.config();
    let keys = state.settings.load_secrets();
    AiServices::from_config(config, keys)
}

#[tauri::command]
async fn scan_repo(
    state: State<'_, AppState>,
    app: AppHandle,
    path: String,
    summarize: Option<bool>,
    incremental: Option<bool>,
) -> Result<ScanResponse, CommandError> {
    if state
        .scan_in_progress
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(CommandError::new("A scan is already in progress."));
    }
    let _guard = ScanGuard(&state.scan_in_progress);

    let summarize = summarize.unwrap_or(false);
    let incremental = incremental.unwrap_or(true);
    let services = services_for(&state);
    let event_app = app.clone();
    let event_path = path.clone();
    let result = scan_repository(
        &state.store,
        &services,
        &path,
        summarize,
        incremental,
        move |stage, current, total| {
            emit_progress(&event_app, &event_path, stage, current, total);
        },
    )
    .await;

    match result {
        Ok(response) => Ok(response),
        Err(error) => {
            emit_progress(&app, &path, "error", 0, 1);
            Err(error.into())
        }
    }
}

#[tauri::command]
fn get_repositories(state: State<'_, AppState>) -> Result<RepositoriesResponse, CommandError> {
    let repositories = state.store.repositories()?;
    Ok(RepositoriesResponse { repositories })
}

#[tauri::command]
fn delete_repository(
    state: State<'_, AppState>,
    repo_path: String,
) -> Result<DeleteResponse, CommandError> {
    if !state.store.delete_repository(&repo_path)? {
        return Err(CoreError::NotFound("Repository not found in graph".to_string()).into());
    }
    Ok(DeleteResponse { deleted: repo_path })
}

#[tauri::command]
fn get_files(
    state: State<'_, AppState>,
    repo_path: Option<String>,
) -> Result<FilesResponse, CommandError> {
    let files = state.store.files_list(repo_path.as_deref())?;
    Ok(FilesResponse { files })
}

#[tauri::command]
fn get_overview(
    state: State<'_, AppState>,
    repo_path: Option<String>,
) -> Result<OverviewResponse, CommandError> {
    let overview = state.store.overview(repo_path.as_deref())?;
    let load_bearing = state
        .store
        .top_load_bearing_files(10, repo_path.as_deref())?;
    Ok(OverviewResponse {
        overview,
        load_bearing,
    })
}

#[tauri::command]
fn get_graph(
    state: State<'_, AppState>,
    repo_path: Option<String>,
    limit: Option<usize>,
    edge_limit: Option<usize>,
    path_prefix: Option<String>,
) -> Result<GraphSlice, CommandError> {
    let limit = limit.unwrap_or(cartographer_desktop_core::store::GRAPH_DEFAULT_NODE_LIMIT);
    let edge_limit =
        edge_limit.unwrap_or(cartographer_desktop_core::store::GRAPH_DEFAULT_EDGE_LIMIT);
    let slice = state.store.graph_slice(
        limit,
        edge_limit,
        repo_path.as_deref(),
        path_prefix.as_deref(),
    )?;
    Ok(slice)
}

#[tauri::command]
fn search_files(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
    repo_path: Option<String>,
) -> Result<SearchResponse, CommandError> {
    if query.trim().chars().count() < 2 {
        return Ok(SearchResponse {
            results: Vec::new(),
        });
    }
    let results = state
        .store
        .search_files(&query, limit.unwrap_or(8), repo_path.as_deref())?;
    Ok(SearchResponse { results })
}

#[tauri::command]
fn get_file_detail(
    state: State<'_, AppState>,
    path: String,
    repo_path: Option<String>,
) -> Result<FileDetail, CommandError> {
    match state.store.file_detail(&path, repo_path.as_deref())? {
        Some(detail) => Ok(detail),
        None => Err(CoreError::NotFound("File not found in graph".to_string()).into()),
    }
}

#[tauri::command]
async fn analyze_impact(
    state: State<'_, AppState>,
    path: String,
    depth: Option<i64>,
    repo_path: Option<String>,
) -> Result<ImpactResult, CommandError> {
    let services = services_for(&state);
    let impact = explain_impact(
        &state.store,
        &services,
        &path,
        depth.unwrap_or(3),
        repo_path.as_deref(),
    )
    .await?;
    Ok(impact)
}

#[tauri::command]
async fn ask_question(
    state: State<'_, AppState>,
    question: String,
    repo_path: Option<String>,
) -> Result<AskResponse, CommandError> {
    if question.trim().is_empty() {
        return Err(CoreError::InvalidInput("Question must not be empty.".to_string()).into());
    }
    let services = services_for(&state);
    let response =
        answer_architecture_question(&state.store, &services, &question, repo_path.as_deref())
            .await?;
    Ok(response)
}

#[tauri::command]
async fn generate_summaries(
    state: State<'_, AppState>,
    repo_path: String,
    max_files: Option<usize>,
) -> Result<SummariesResponse, CommandError> {
    let services = services_for(&state);
    let status =
        generate_summaries_for_repo(&state.store, &services, &repo_path, max_files).await?;
    Ok(SummariesResponse { status })
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsView {
    state.settings.get_settings()
}

#[tauri::command]
fn save_settings(
    state: State<'_, AppState>,
    config: AiConfig,
    gemini_api_key: Option<String>,
    typesafe_api_key: Option<String>,
    clear_gemini_api_key: Option<bool>,
    clear_typesafe_api_key: Option<bool>,
) -> Result<SettingsView, CommandError> {
    let view = state.settings.save_settings(
        config,
        gemini_api_key,
        typesafe_api_key,
        clear_gemini_api_key.unwrap_or(false),
        clear_typesafe_api_key.unwrap_or(false),
    )?;
    Ok(view)
}

#[tauri::command]
async fn test_connection(
    state: State<'_, AppState>,
    config: Option<AiConfig>,
    gemini_api_key: Option<String>,
    typesafe_api_key: Option<String>,
) -> Result<TestConnectionResult, CommandError> {
    let stored_config = state.settings.config();
    let config = config.unwrap_or(stored_config);
    let mut keys = state.settings.load_secrets();
    if let Some(key) = gemini_api_key.filter(|value| !value.trim().is_empty()) {
        keys.gemini_api_key = Some(key.trim().to_string());
    }
    if let Some(key) = typesafe_api_key.filter(|value| !value.trim().is_empty()) {
        keys.typesafe_api_key = Some(key.trim().to_string());
    }
    Ok(test_ai_connection(config, keys).await)
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |file_path| {
        let _ = tx.send(file_path);
    });
    rx.await
        .ok()
        .flatten()
        .and_then(|file_path| file_path.simplified().into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
}

#[tauri::command]
fn reveal_in_folder(app: AppHandle, path: String) -> Result<(), CommandError> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(CoreError::InvalidInput(format!("Path does not exist: {path}")).into());
    }
    app.opener()
        .reveal_item_in_dir(target)
        .map_err(|error| CommandError::new(error.to_string()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_name = if cfg!(debug_assertions) {
                "cartographer-dev.db"
            } else {
                "cartographer.db"
            };
            let store = Store::open(data_dir.join(db_name))?;
            let settings = Arc::new(SettingsManager::with_os_keychain(&data_dir)?);
            app.manage(AppState {
                store,
                settings,
                scan_in_progress: AtomicBool::new(false),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_repo,
            get_repositories,
            delete_repository,
            get_files,
            get_overview,
            get_graph,
            search_files,
            get_file_detail,
            analyze_impact,
            ask_question,
            generate_summaries,
            get_settings,
            save_settings,
            test_connection,
            pick_folder,
            reveal_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
