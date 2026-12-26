use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};
use tauri::AppHandle;

use crate::file_ops::paths::validate_input_paths;
use crate::services::progress::{batch_progress, check_cancelled, emit_progress};
use crate::state::AppState;
use crate::types::{CommandResult, HashResult};

pub fn calculate_hashes(
    paths: Vec<String>,
    algorithm: String,
    job_id: Option<String>,
    app: &AppHandle,
    state: &AppState,
) -> CommandResult<Vec<HashResult>> {
    let input_paths = validate_input_paths(&paths)?;
    let normalized_algorithm = algorithm.to_ascii_lowercase();
    let total = input_paths.len().max(1);
    let mut results = Vec::new();

    emit_progress(app, job_id.as_deref(), 0, "running", "Calculating hashes");

    for (index, path) in input_paths.iter().enumerate() {
        check_cancelled(state, job_id.as_deref())?;
        if !path.is_file() {
            continue;
        }

        let check = |_| check_cancelled(state, job_id.as_deref());
        let hash = match normalized_algorithm.as_str() {
            "sha256" => sha256_file(path, check)?,
            "md5" => md5_file(path, check)?,
            other => return Err(format!("Unsupported hash algorithm: {other}")),
        };

        results.push(HashResult {
            path: path.to_string_lossy().to_string(),
            algorithm: normalized_algorithm.clone(),
            hash,
        });

        if let Some(progress) = batch_progress(index, total) {
            emit_progress(
                app,
                job_id.as_deref(),
                progress,
                "running",
                format!("Hashed {}", path.display()),
            );
        }
    }

    emit_progress(
        app,
        job_id.as_deref(),
        100,
        "success",
        "Hash calculation complete",
    );
    Ok(results)
}

fn read_chunks(
    path: &Path,
    mut update: impl FnMut(&[u8]),
    mut on_chunk: impl FnMut(usize) -> CommandResult<()>,
) -> CommandResult<()> {
    let mut file = File::open(path)
        .map_err(|error| format!("Failed to open '{}': {error}", path.display()))?;
    let mut buffer = [0_u8; 64 * 1024];

    loop {
        let bytes_read = file
            .read(&mut buffer)
            .map_err(|error| format!("Failed to read '{}': {error}", path.display()))?;
        if bytes_read == 0 {
            break;
        }
        on_chunk(bytes_read)?;
        update(&buffer[..bytes_read]);
    }
    Ok(())
}

pub(crate) fn sha256_file(
    path: &Path,
    on_chunk: impl FnMut(usize) -> CommandResult<()>,
) -> CommandResult<String> {
    let mut hasher = Sha256::new();
    read_chunks(path, |chunk| hasher.update(chunk), on_chunk)?;
    Ok(format!("{:x}", hasher.finalize()))
}

fn md5_file(
    path: &Path,
    on_chunk: impl FnMut(usize) -> CommandResult<()>,
) -> CommandResult<String> {
    let mut context = md5::Context::new();
    read_chunks(path, |chunk| context.consume(chunk), on_chunk)?;
    Ok(format!("{:x}", context.compute()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_for_cancellation_while_reading() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock");
        let result = sha256_file(&path, |_| Err("cancelled".into()));
        assert_eq!(result.unwrap_err(), "cancelled");
    }
}
