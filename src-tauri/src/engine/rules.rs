use serde::Deserialize;

use super::EngineError;

#[derive(Debug, Clone, Deserialize)]
pub struct RulePack {
    pub schema_version: u32,
    pub apps: Vec<AppRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AppRule {
    pub app_id: String,
    pub display_name: String,
    pub platforms: Vec<RulePlatform>,
    pub detect: DetectRule,
    pub processes: PlatformStringList,
    pub data_locations: Option<PlatformLocations>,
    pub browser: Option<BrowserRule>,
    pub credentials: Option<CredentialsRule>,
    pub risk_notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RulePlatform {
    Macos,
    Windows,
}

impl RulePlatform {
    pub fn current() -> Result<Self, EngineError> {
        if cfg!(target_os = "macos") {
            Ok(Self::Macos)
        } else if cfg!(target_os = "windows") {
            Ok(Self::Windows)
        } else {
            Err(EngineError::UnsupportedPlatform)
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DetectRule {
    pub macos: Option<MacDetectRule>,
    #[allow(dead_code)]
    pub windows: Option<WindowsDetectRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MacDetectRule {
    pub bundle_ids: Option<Vec<String>>,
    pub app_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WindowsDetectRule {
    #[allow(dead_code)]
    pub exe_names: Option<Vec<String>>,
    #[allow(dead_code)]
    pub exe_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformStringList {
    pub macos: Option<Vec<String>>,
    pub windows: Option<Vec<String>>,
}

impl PlatformStringList {
    pub fn for_current(&self) -> Result<Vec<String>, EngineError> {
        match RulePlatform::current()? {
            RulePlatform::Macos => Ok(self.macos.clone().unwrap_or_default()),
            RulePlatform::Windows => Ok(self.windows.clone().unwrap_or_default()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformLocations {
    pub macos: Option<Vec<LocationGroup>>,
    pub windows: Option<Vec<LocationGroup>>,
}

impl PlatformLocations {
    pub fn for_current(&self) -> Result<Vec<LocationGroup>, EngineError> {
        match RulePlatform::current()? {
            RulePlatform::Macos => Ok(self.macos.clone().unwrap_or_default()),
            RulePlatform::Windows => Ok(self.windows.clone().unwrap_or_default()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LocationGroup {
    pub kind: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BrowserRule {
    pub user_data_dir: PlatformString,
    pub profiles_dir_globs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlatformString {
    pub macos: Option<String>,
    pub windows: Option<String>,
}

impl PlatformString {
    pub fn for_current(&self) -> Result<Option<String>, EngineError> {
        match RulePlatform::current()? {
            RulePlatform::Macos => Ok(self.macos.clone()),
            RulePlatform::Windows => Ok(self.windows.clone()),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CredentialsRule {
    pub macos_keychain_services: Option<Vec<String>>,
    pub windows_credman_target_prefixes: Option<Vec<String>>,
}

pub fn load_rule_pack() -> Result<RulePack, EngineError> {
    let raw = include_str!("../../../rules/apps.v1.json");
    let pack: RulePack = serde_json::from_str(raw)?;

    if pack.schema_version != 1 {
        return Err(EngineError::InvalidRulePack(format!(
            "unsupported schema_version {}",
            pack.schema_version
        )));
    }

    Ok(pack)
}
