use serde::{Deserialize, Serialize};

pub fn os() -> &'static str {
    std::env::consts::OS
}

pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

pub fn family() -> &'static str {
    std::env::consts::FAMILY
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfoDto {
    pub os: String,
    pub arch: String,
    pub family: String,
    pub runtime_dir: String,
}

impl PlatformInfoDto {
    pub fn new(runtime_dir: impl Into<String>) -> Self {
        Self {
            os: os().to_string(),
            arch: arch().to_string(),
            family: family().to_string(),
            runtime_dir: runtime_dir.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_constants_are_non_empty() {
        assert!(!os().is_empty());
        assert!(!arch().is_empty());
        assert!(!family().is_empty());
    }

    #[test]
    fn platform_info_dto_round_trips() {
        let dto = PlatformInfoDto::new("C:\\data\\runtimes");
        let json = serde_json::to_string(&dto).unwrap();
        let decoded: PlatformInfoDto = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, dto);
        assert_eq!(decoded.os, os());
        assert_eq!(decoded.runtime_dir, "C:\\data\\runtimes");
    }
}
