use tauri::{AppHandle, Emitter};

use crate::state::AppState;
use crate::types::{CommandResult, ProgressPayload};

pub const PROGRESS_EVENT: &str = "filekit://progress";

// The UI displays whole percentages. Avoid one IPC message per file when
// multiple consecutive items fall within the same percentage.
pub fn batch_progress(index: usize, total: usize) -> Option<u8> {
    let previous = index * 100 / total;
    let next = (index + 1) * 100 / total;
    (next > previous).then_some(next as u8)
}

pub fn emit_progress(
    app: &AppHandle,
    job_id: Option<&str>,
    progress: u8,
    status: &str,
    message: impl Into<String>,
) {
    if let Some(job_id) = job_id {
        let payload = ProgressPayload {
            job_id: job_id.to_string(),
            progress: progress.min(100),
            status: status.to_string(),
            message: message.into(),
        };
        let _ = app.emit(PROGRESS_EVENT, payload);
    }
}

pub fn check_cancelled(state: &AppState, job_id: Option<&str>) -> CommandResult<()> {
    if let Some(job_id) = job_id {
        if state.is_cancelled(job_id)? {
            return Err("Job cancelled by user".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_bounded_for_large_batches() {
        let steps: Vec<_> = (0..10_000)
            .filter_map(|i| batch_progress(i, 10_000))
            .collect();
        assert_eq!(steps, (1..=100).collect::<Vec<_>>());
        assert_eq!(batch_progress(0, 1), Some(100));
        assert_eq!(batch_progress(1, 3), Some(66));
    }
}
