use crate::pdf::service;
use crate::services::job;
use crate::types::{CommandResult, OperationSummary, PdfMergeOptions, PdfSplitOptions};
use tauri::AppHandle;

#[tauri::command]
pub async fn merge_pdfs(
    paths: Vec<String>,
    options: PdfMergeOptions,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        service::merge_pdfs(paths, options, job)
    })
    .await
}

#[tauri::command]
pub async fn split_pdf(
    path: String,
    options: PdfSplitOptions,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        service::split_pdf(path, options, job)
    })
    .await
}

#[tauri::command]
pub async fn optimize_pdfs(
    paths: Vec<String>,
    output_dir: Option<String>,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        service::optimize_pdfs(paths, output_dir, job)
    })
    .await
}
