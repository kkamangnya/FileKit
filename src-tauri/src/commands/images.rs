use crate::converters::image;
use crate::services::job;
use crate::types::{CommandResult, ImageConvertOptions, OperationSummary};
use tauri::AppHandle;

#[tauri::command]
pub async fn convert_images(
    paths: Vec<String>,
    options: ImageConvertOptions,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        image::convert_images(paths, options, job)
    })
    .await
}
