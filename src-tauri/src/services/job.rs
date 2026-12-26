use tauri::{AppHandle, Manager};

use crate::services::progress::{batch_progress, check_cancelled, emit_progress};
use crate::state::AppState;
use crate::types::{CommandResult, OperationSummary};

/// Child jobs share cancellation, but only report progress within their own step.
#[derive(Clone, Copy)]
pub struct Job<'a> {
    app: Option<&'a AppHandle>,
    state: &'a AppState,
    id: Option<&'a str>,
    start: usize,
    end: usize,
}

impl<'a> Job<'a> {
    #[cfg(test)]
    pub fn test(state: &'a AppState) -> Self {
        Self {
            app: None,
            state,
            id: Some("test"),
            start: 0,
            end: 100,
        }
    }

    pub fn step(self, index: usize, total: usize) -> Self {
        let span = self.end - self.start;
        Self {
            start: self.start + span * index / total,
            end: self.start + span * (index + 1) / total,
            ..self
        }
    }

    pub fn id(self) -> Option<String> {
        self.id.map(str::to_owned)
    }

    pub fn check(self) -> CommandResult<()> {
        check_cancelled(self.state, self.id)
    }

    pub fn progress(self, percent: u8, message: impl Into<String>) {
        if let Some(app) = self.app {
            let progress = self.start + (self.end - self.start) * percent as usize / 100;
            emit_progress(app, self.id, progress as u8, "running", message);
        }
    }

    pub fn item(self, index: usize, total: usize, message: &str) {
        if let Some(progress) = batch_progress(index, total) {
            self.progress(progress, message);
        }
    }

    pub fn success(
        self,
        message: impl Into<String>,
        paths: Vec<String>,
        logs: Vec<String>,
    ) -> OperationSummary {
        OperationSummary::success(self.id.map(str::to_owned), message, paths, logs)
    }
}

pub async fn run(
    app: AppHandle,
    id: Option<String>,
    work: impl FnOnce(Job<'_>) -> CommandResult<OperationSummary> + Send + 'static,
) -> CommandResult<OperationSummary> {
    let handle = app.clone();
    let key = id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let job = Job {
            app: Some(&handle),
            state: &state,
            id: key.as_deref(),
            start: 0,
            end: 100,
        };
        job.check()?;
        work(job)
    })
    .await;
    if let Some(id) = id {
        app.state::<AppState>().clear(&id)?;
    }
    result.map_err(|err| err.to_string())?
}
