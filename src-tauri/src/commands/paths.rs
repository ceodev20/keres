use tauri::State;

use crate::errors::KeresErrorDto;
use crate::state::AppState;
use crate::storage::PathInfoDto;

#[tauri::command]
pub fn paths_list(state: State<AppState>) -> Result<Vec<PathInfoDto>, KeresErrorDto> {
    Ok(state.workspace().storage.to_dto())
}
