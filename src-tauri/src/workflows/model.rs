use crate::compression;
use crate::converters::image;
use crate::file_ops::organizer;
use crate::pdf::service;
use crate::services::job::Job;
use crate::types::{
    CommandResult, CompressionOptions, ImageConvertOptions, OperationSummary, OrganizeOptions,
    PdfMergeOptions, WorkflowDefinition,
};

pub fn run_workflow(workflow: WorkflowDefinition, job: Job<'_>) -> CommandResult<OperationSummary> {
    let steps: Vec<_> = workflow.steps.iter().filter(|step| step.enabled).collect();
    if steps.is_empty() || workflow.input_paths.is_empty() {
        return Err("Choose inputs and enable a step".into());
    }
    let dir = workflow
        .output_dir
        .filter(|dir| !dir.trim().is_empty())
        .ok_or("Choose an output folder")?;
    let mut kind = "input";
    for step in &steps {
        match step.kind.as_str() {
            "image.convert" if matches!(kind, "input" | "image") => {
                let format = step.config["targetFormat"].as_str().unwrap_or("webp");
                if !matches!(format, "png" | "jpg" | "webp") {
                    return Err("Invalid image format".into());
                }
                kind = "image";
            }
            "pdf.merge" if kind != "archive" => kind = "pdf",
            "compression.zip" => kind = "archive",
            "organizer.extension" | "organizer.size" | "organizer.date" => {}
            _ => return Err(format!("Incompatible workflow step: {}", step.kind)),
        }
    }
    let mut current = workflow.input_paths;
    let mut logs = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let sub = job.step(i, steps.len());
        sub.check()?;
        sub.progress(0, format!("{} / {} · {}", i + 1, steps.len(), step.kind));
        let output_dir = Some(dir.clone());
        let result =
            match step.kind.as_str() {
                "image.convert" => image::convert_images(
                    current,
                    ImageConvertOptions {
                        target_format: step.config["targetFormat"]
                            .as_str()
                            .unwrap_or("webp")
                            .to_owned(),
                        quality: Some(
                            step.config["quality"].as_u64().unwrap_or(85).clamp(1, 100) as u8
                        ),
                        strip_exif: true,
                        overwrite: false,
                        resize: None,
                        output_dir,
                    },
                    sub,
                ),
                "pdf.merge" => service::merge_pdfs(
                    current,
                    PdfMergeOptions {
                        output_name: Some("workflow".into()),
                        output_dir,
                        overwrite: false,
                    },
                    sub,
                ),
                "compression.zip" => compression::compress(
                    current,
                    CompressionOptions {
                        format: "zip".into(),
                        output_dir,
                        output_name: Some("workflow".into()),
                        password: None,
                        split_size_mb: None,
                        preserve_paths: true,
                        overwrite: false,
                    },
                    sub,
                ),
                _ => organizer::organize_files(
                    current,
                    OrganizeOptions {
                        mode: step.kind.trim_start_matches("organizer.").into(),
                        output_dir: dir.clone(),
                        preserve_original: true,
                        overwrite: false,
                        recursive: false,
                        date_unit: None,
                        size_limits_mib: None,
                    },
                    false,
                    sub,
                ),
            }
            .map_err(|error| {
                if error == "Job cancelled by user" {
                    error
                } else {
                    format!("Step {} ({}): {error}", i + 1, step.kind)
                }
            })?;
        current = result.output_paths;
        logs.push(format!("{} · {} · {}", i + 1, step.kind, current.len()));
    }
    Ok(job.success(format!("{} steps completed", steps.len()), current, logs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::filesystem::path_to_string;
    use crate::state::AppState;
    use std::fs::File;

    #[test]
    fn pipes_real_outputs_skips_disabled_steps_and_keeps_source() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("image.png");
        ::image::RgbImage::new(10, 4).save(&input).unwrap();
        let workflow = serde_json::from_value(serde_json::json!({
            "name":"test", "inputPaths":[path_to_string(&input)], "outputDir":path_to_string(dir.path()),
            "steps":[
                {"id":"1","kind":"image.convert","enabled":true,"label":"webp","config":{"targetFormat":"webp"}},
                {"id":"2","kind":"pdf.merge","enabled":false,"label":"skip","config":{}},
                {"id":"3","kind":"compression.zip","enabled":true,"label":"zip","config":{}},
                {"id":"4","kind":"organizer.extension","enabled":true,"label":"organize","config":{}}
            ]
        })).unwrap();
        let result = run_workflow(workflow, Job::test(&AppState::default())).unwrap();
        assert_eq!(result.logs.len(), 3);
        assert_eq!(
            result.output_paths[0],
            path_to_string(&dir.path().join("zip").join("workflow.zip"))
        );
        let mut archive =
            zip::ZipArchive::new(File::open(&result.output_paths[0]).unwrap()).unwrap();
        assert_eq!(archive.by_index(0).unwrap().name(), "image.webp");
        assert!(input.exists());
    }
}
