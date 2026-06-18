use crate::permissions::PermissionMode;
use crate::projects::{ProjectEntry, ProjectRegistry};
use crate::sessions::ConversationSessionStore;
use crate::storage::{ensure_workspace_state_dir, load_workspace_settings};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceState {
    pub path: PathBuf,
    pub name: String,
    pub state_dir: PathBuf,
    pub permission_mode: PermissionMode,
    pub sessions_count: usize,
    pub has_spec: bool,
    pub has_plan: bool,
    pub is_git_repository: bool,
    pub project_entry: ProjectEntry,
}

pub fn open_workspace(path: impl AsRef<Path>) -> Result<WorkspaceState> {
    let path = normalize_workspace(path.as_ref())?;
    if !path.exists() {
        fs::create_dir_all(&path)?;
    }
    if !path.is_dir() {
        return Err(anyhow!(
            "작업공간은 디렉터리여야 합니다: {}",
            path.display()
        ));
    }

    let state_dir = ensure_workspace_state_dir(&path)?;
    let settings = load_workspace_settings(&path)?;
    let session_store = ConversationSessionStore::new(path.clone())?;
    let sessions_count = session_store.index()?.sessions.len();
    let registry = ProjectRegistry::new()?;
    let project_entry = registry.touch(&path, None)?;

    Ok(WorkspaceState {
        name: path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("workspace")
            .to_string(),
        has_spec: path.join("SPEC.md").exists(),
        has_plan: path.join("plan.md").exists(),
        is_git_repository: path.join(".git").exists(),
        permission_mode: PermissionMode::parse(&settings.permission_mode),
        sessions_count,
        state_dir,
        path,
        project_entry,
    })
}

fn normalize_workspace(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        Ok(path.canonicalize()?)
    } else if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_workspace_creates_state_outside_workspace() {
        let temp = tempfile::tempdir().unwrap();
        let state = open_workspace(temp.path()).unwrap();
        assert!(state.path.exists());
        assert!(!state.state_dir.starts_with(temp.path()));
    }
}
