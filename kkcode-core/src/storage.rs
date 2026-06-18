use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_DIR_NAME: &str = ".kkcode";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CoreSettings {
    pub default_permission_mode: String,
    pub telemetry_enabled: bool,
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            default_permission_mode: "balanced".to_string(),
            telemetry_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceSettings {
    pub permission_mode: String,
    pub default_agent: Option<String>,
    pub default_model: Option<String>,
    /// Directories outside the workspace the user has explicitly granted the
    /// agent access to (passed to the CLI via `--add-dir` / `--include-directories`).
    #[serde(default)]
    pub granted_dirs: Vec<PathBuf>,
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            permission_mode: "balanced".to_string(),
            default_agent: None,
            default_model: None,
            granted_dirs: Vec::new(),
        }
    }
}

pub fn global_state_dir() -> PathBuf {
    if let Some(data_dir) = dirs::data_dir() {
        return data_dir.join("KKcode");
    }

    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

pub fn workspace_fingerprint(workspace: &Path) -> String {
    let normalized = workspace
        .to_string_lossy()
        .replace('\\', "/")
        .to_lowercase();
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let digest = hasher.finalize();
    format!("{:x}", digest)[..16].to_string()
}

pub fn workspace_state_dir(workspace: &Path) -> PathBuf {
    let name = workspace
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("workspace");
    global_state_dir().join("workspaces").join(format!(
        "{}-{}",
        sanitize_path_component(name),
        workspace_fingerprint(workspace)
    ))
}

pub fn ensure_workspace_state_dir(workspace: &Path) -> Result<PathBuf> {
    let dir = workspace_state_dir(workspace);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn load_core_settings() -> Result<CoreSettings> {
    let path = global_state_dir().join("settings.json");
    if !path.exists() {
        return Ok(CoreSettings::default());
    }

    let content = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content).unwrap_or_default())
}

pub fn save_core_settings(settings: &CoreSettings) -> Result<()> {
    let root = global_state_dir();
    fs::create_dir_all(&root)?;
    fs::write(
        root.join("settings.json"),
        serde_json::to_string_pretty(settings)?,
    )?;
    Ok(())
}

pub fn load_workspace_settings(workspace: &Path) -> Result<WorkspaceSettings> {
    let path = workspace_state_dir(workspace).join("settings.json");
    if !path.exists() {
        return Ok(WorkspaceSettings::default());
    }

    let content = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content).unwrap_or_default())
}

pub fn save_workspace_settings(workspace: &Path, settings: &WorkspaceSettings) -> Result<()> {
    let root = ensure_workspace_state_dir(workspace)?;
    fs::write(
        root.join("settings.json"),
        serde_json::to_string_pretty(settings)?,
    )?;
    Ok(())
}

pub fn sanitize_path_component(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            output.push(ch);
        } else {
            output.push('-');
        }
    }

    let output = output.trim_matches('-');
    if output.is_empty() {
        "workspace".to_string()
    } else {
        output.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_state_is_outside_project_folder() {
        let workspace = PathBuf::from(r"C:\Users\example\project");
        let state = workspace_state_dir(&workspace);
        assert!(!state.starts_with(&workspace));
        assert!(state.to_string_lossy().contains("KKcode"));
    }

    #[test]
    fn fingerprint_is_stable_for_case_and_separator_changes() {
        let a = PathBuf::from(r"C:\Users\Example\Project");
        let b = PathBuf::from("c:/users/example/project");
        assert_eq!(workspace_fingerprint(&a), workspace_fingerprint(&b));
    }
}
