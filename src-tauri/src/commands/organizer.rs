use tauri::{AppHandle, Manager};

use crate::file_ops::{duplicates, organizer};
use crate::services::progress::{check_cancelled, emit_progress};
use crate::state::AppState;
use crate::types::{CommandResult, DuplicateReport, OperationSummary, OrganizeOptions, PathInfo};

#[tauri::command]
pub async fn inspect_paths(paths: Vec<String>) -> CommandResult<Vec<Option<PathInfo>>> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .into_iter()
            .map(|path| {
                let info = std::fs::metadata(path).ok()?;
                Some(PathInfo {
                    is_directory: info.is_dir(),
                    size: info.is_file().then_some(info.len()),
                })
            })
            .collect()
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn scan_duplicates(
    paths: Vec<String>,
    job_id: String,
    app: AppHandle,
) -> CommandResult<DuplicateReport> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let result = duplicates::scan(
            &paths,
            || check_cancelled(&state, Some(&job_id)),
            |percent| emit_progress(&app, Some(&job_id), percent, "running", "Scanning files"),
        );
        let _ = state.clear(&job_id);
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn organize_files(
    paths: Vec<String>,
    options: OrganizeOptions,
    job_id: Option<String>,
    preview: Option<bool>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    crate::services::job::run(app, job_id, move |job| {
        organizer::organize_files(paths, options, preview.unwrap_or(false), job)
    })
    .await
}
