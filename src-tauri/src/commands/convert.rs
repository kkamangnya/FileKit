use crate::converters::{document_adapter, table};
use crate::file_ops::paths::validate_input_paths;
use crate::services::filesystem::{file_stem, path_to_string, unique_child_path, write_output};
use crate::services::job::{self, Job};
use crate::types::{CommandResult, OperationSummary};
use std::io::{Read, Write};
use std::path::Path;
use tauri::AppHandle;

#[tauri::command]
pub fn office_available() -> bool {
    document_adapter::office_executable().is_some()
}

#[tauri::command]
pub async fn preview_table(path: String, encoding: String) -> CommandResult<table::Preview> {
    tauri::async_runtime::spawn_blocking(move || table::preview(Path::new(&path), &encoding))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn convert_documents(
    paths: Vec<String>,
    mode: String,
    encoding: String,
    output_dir: Option<String>,
    job_id: Option<String>,
    app: AppHandle,
) -> CommandResult<OperationSummary> {
    job::run(app, job_id, move |job| {
        convert(paths, &mode, &encoding, output_dir.as_deref(), job)
    })
    .await
}

fn convert(
    paths: Vec<String>,
    mode: &str,
    encoding: &str,
    output_dir: Option<&str>,
    job: Job<'_>,
) -> CommandResult<OperationSummary> {
    let inputs = validate_input_paths(&paths)?;
    let (allowed, ext) = match mode {
        "office-text" => ("docx pptx xlsx", "txt"),
        "office-pdf" => ("docx pptx xlsx", "pdf"),
        "csv-json" => ("csv tsv", "json"),
        "yaml-to-json" => ("yaml yml", "json"),
        "json-to-yaml" => ("json", "yaml"),
        _ => return Err("Unknown conversion type".into()),
    };
    let extension = |path: &Path| {
        path.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    };
    for path in &inputs {
        if !path.is_file()
            || !allowed
                .split_whitespace()
                .any(|value| value == extension(path))
        {
            return Err(format!("Expected {allowed}: {}", path.display()));
        }
    }
    let mut outputs = Vec::new();
    for (i, path) in inputs.iter().enumerate() {
        job.check()?;
        let dir = output_dir
            .filter(|s| !s.trim().is_empty())
            .map(Path::new)
            .or_else(|| path.parent())
            .ok_or("Choose a folder")?;
        let target = unique_child_path(dir, &file_stem(path, "converted"), ext, false);
        write_output(&target, false, |out| {
            match mode {
                "office-text" => document_adapter::extract_text(path, &extension(path), out, job)?,
                "office-pdf" => document_adapter::to_pdf(path, out, job)?,
                "csv-json" => table::to_json(path, out, encoding, job)?,
                _ => {
                    const MAX: u64 = 32 * 1024 * 1024;
                    let mut text = String::new();
                    std::fs::File::open(path)
                        .map_err(|e| e.to_string())?
                        .take(MAX + 1)
                        .read_to_string(&mut text)
                        .map_err(|e| e.to_string())?;
                    if text.len() > MAX as usize {
                        return Err("JSON/YAML file exceeds 32 MiB".into());
                    }
                    let converted = super::developer::convert_yaml_json(text, mode.into())?;
                    out.write_all(converted.as_bytes())
                        .map_err(|e| e.to_string())?;
                }
            }
            job.check()
        })?;
        outputs.push(path_to_string(&target));
        job.item(i, inputs.len(), "Converting documents");
    }
    Ok(job.success(
        format!("Converted {} file(s)", outputs.len()),
        outputs,
        vec![],
    ))
}
