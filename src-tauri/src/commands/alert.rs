//! Workflow alert test IPC.

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::tasks::alert::{send_alert_step, AlertContext, AlertStep, ControlAlertSink};

#[tauri::command]
pub async fn alert_test(
    state: State<'_, AppState>,
    request: AlertStep,
    task_name: Option<String>,
) -> Result<(), KeresErrorDto> {
    let auth = std::sync::Arc::clone(&state.auth);
    let composio = std::sync::Arc::clone(&state.composio);
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sink = ControlAlertSink::new(auth);
        let name = task_name.unwrap_or_else(|| "Keres workflow".to_string());
        send_alert_step(
            &request,
            &AlertContext {
                task_id: None,
                task_name: &name,
                step_seq: None,
                workspace_id: Some(workspace_id.as_str()),
                run_id: None,
            },
            Some(composio.as_ref()),
            Some(&sink),
        )
        .map_err(|error| KeresError::internal(error.message))
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "alert test panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
