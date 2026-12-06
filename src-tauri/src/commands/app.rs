use serde::Serialize;
use tauri::{AppHandle, State};

use crate::errors::KeresErrorDto;
use crate::platform::PlatformInfoDto;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoDto {
    pub name: String,
    pub version: String,
    pub platform: PlatformInfoDto,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthDto {
    pub status: String,
    pub version: String,
    pub started_at_ms: u64,
}

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<AppState>) -> Result<AppInfoDto, KeresErrorDto> {
    let package = app.package_info();
    let platform =
        PlatformInfoDto::new(state.workspace().storage.runtime_dir.display().to_string());
    Ok(AppInfoDto {
        name: package.name.to_string(),
        version: package.version.to_string(),
        platform,
    })
}

#[tauri::command]
pub fn app_health(app: AppHandle, state: State<AppState>) -> Result<HealthDto, KeresErrorDto> {
    let package = app.package_info();
    Ok(HealthDto {
        status: "ok".to_string(),
        version: package.version.to_string(),
        started_at_ms: state.started_at.elapsed().as_millis() as u64,
    })
}
