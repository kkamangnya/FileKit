use crate::compression;
use crate::services::job;
use crate::types::{CommandResult, CompressionOptions, ExtractOptions, OperationSummary};
use tauri::AppHandle;

#[tauri::command]
pub async fn compress_files(
    paths: Vec<String>,
    options: CompressionOptions,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        compression::compress(paths, options, job)
    })
    .await
}

#[tauri::command]
pub async fn extract_archive(
    archive_path: String,
    options: ExtractOptions,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        compression::extract(archive_path, options, job)
    })
    .await
}
