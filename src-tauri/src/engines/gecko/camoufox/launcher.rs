//! Camoufox launch command construction (Stage 7A).
//!
//! Camoufox is a Firefox fork, so the proven Gecko launch flags apply
//! unchanged: `--profile <dir> -no-remote --remote-debugging-port <port>
//! [-headless] <startup_url>`. The variant difference is the masking document,
//! delivered through the `CAMOU_CONFIG` environment variable (Camoufox reads
//! `CAMOU_CONFIG`, or the concatenated `CAMOU_CONFIG_1..N` chunks for payloads
//! near Windows' per-variable size limit).

use std::path::PathBuf;
use std::process::Command;

pub(crate) use crate::engines::common::ports::pick_free_port;

/// Everything needed to build a Camoufox launch command.
#[derive(Debug, Clone)]
pub struct CamoufoxLaunchSpec {
    pub executable: PathBuf,
    pub profile_dir: PathBuf,
    pub port: u16,
    pub headless: bool,
    pub startup_url: Option<String>,
    pub masking_config: String,
}

const DEFAULT_STARTUP_URL: &str = "about:blank";

/// Builds the process command for a Camoufox launch, including the masking
/// document as `CAMOU_CONFIG`.
pub fn build_launch_command(spec: &CamoufoxLaunchSpec) -> Command {
    let mut command = Command::new(&spec.executable);
    command.arg("--profile").arg(&spec.profile_dir);
    command.arg("-no-remote");
    command
        .arg("--remote-debugging-port")
        .arg(spec.port.to_string());
    if spec.headless {
        command.arg("-headless");
    }
    // Cloud interactive Camoufox restores `browser.startup.page=3`; adding a
    // positional URL would append an extra tab alongside restored tabs. The
    // runner opens the target URL in the existing active tab instead.
    let cloud_interactive = std::env::var_os("KERES_INTERACTIVE_SESSION").is_some()
        && std::env::var_os("KERES_CLOUD_RUNNER").is_some();
    if !cloud_interactive {
        command.arg(spec.startup_url.as_deref().unwrap_or(DEFAULT_STARTUP_URL));
    }
    command.env("MOZ_CRASHREPORTER_DISABLE", "1");
    set_camou_config(&mut command, &spec.masking_config);
    command
}

/// Splits the masking document into char-safe chunks for `CAMOU_CONFIG_1..N`.
/// Chunks never split a multi-byte UTF-8 sequence.
pub fn camou_config_chunks(config: &str, chunk_size: usize) -> Vec<String> {
    if config.len() <= chunk_size {
        return vec![config.to_string()];
    }
    let characters: Vec<char> = config.chars().collect();
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < characters.len() {
        let end = (start + chunk_size).min(characters.len());
        chunks.push(characters[start..end].iter().collect());
        start = end;
    }
    chunks
}

/// Writes `CAMOU_CONFIG` (single variable when small, chunked otherwise).
fn set_camou_config(command: &mut Command, config: &str) {
    const CHUNK_SIZE: usize = 16_000;
    let chunks = camou_config_chunks(config, CHUNK_SIZE);
    if chunks.len() == 1 {
        command.env("CAMOU_CONFIG", chunks[0].as_str());
        return;
    }
    for (index, chunk) in chunks.into_iter().enumerate() {
        command.env(format!("CAMOU_CONFIG_{}", index + 1), chunk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(port: u16) -> CamoufoxLaunchSpec {
        CamoufoxLaunchSpec {
            executable: PathBuf::from("firefox.exe"),
            profile_dir: PathBuf::from("C:\\profiles\\p1"),
            port,
            headless: true,
            startup_url: None,
            masking_config: r#"{"screen.width":1920}"#.to_string(),
        }
    }

    fn envs(command: &Command) -> Vec<(String, Option<String>)> {
        command
            .get_envs()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect()
    }

    #[test]
    fn launch_command_sets_mask_config_env() {
        let command = build_launch_command(&spec(9222));
        let envs = envs(&command);
        assert!(envs.contains(&(
            "CAMOU_CONFIG".to_string(),
            Some(r#"{"screen.width":1920}"#.to_string())
        )));
    }

    #[test]
    fn launch_command_uses_profile_and_debug_port() {
        let command = build_launch_command(&spec(9333));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args
            .windows(2)
            .any(|pair| { pair[0] == "--profile" && pair[1] == "C:\\profiles\\p1" }));
        assert!(args
            .windows(2)
            .any(|pair| { pair[0] == "--remote-debugging-port" && pair[1] == "9333" }));
        assert!(args.contains(&"-headless".to_string()));
    }

    #[test]
    fn small_configs_stay_in_single_variable() {
        let chunks = camou_config_chunks("short", 16_000);
        assert_eq!(chunks, vec!["short".to_string()]);
    }

    #[test]
    fn large_configs_split_on_character_boundaries() {
        let long = "ä".repeat(40);
        let chunks = camou_config_chunks(&long, 10);
        assert_eq!(chunks.len(), 4);
        assert_eq!(chunks.concat(), long);
        for chunk in &chunks {
            assert!(chunk.chars().count() == 10);
        }
    }

    #[test]
    fn chunked_config_uses_numbered_variables() {
        let long = "a".repeat(40);
        let chunks = camou_config_chunks(&long, 16);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], "a".repeat(16));
        assert_eq!(chunks[2], "a".repeat(8));
    }
}
