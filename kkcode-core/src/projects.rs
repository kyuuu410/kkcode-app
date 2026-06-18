use crate::storage::global_state_dir;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectEntry {
    pub path: PathBuf,
    pub name: String,
    pub pinned: bool,
    pub last_opened_at: DateTime<Utc>,
    pub last_session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ProjectIndex {
    projects: Vec<ProjectEntry>,
}

pub struct ProjectRegistry {
    index_path: PathBuf,
}

impl ProjectRegistry {
    pub fn new() -> Result<Self> {
        let root = global_state_dir().join("projects");
        fs::create_dir_all(&root)?;
        Ok(Self {
            index_path: root.join("index.json"),
        })
    }

    pub fn list(&self) -> Result<Vec<ProjectEntry>> {
        let mut index = self.load()?;
        index.projects.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.last_opened_at.cmp(&a.last_opened_at))
        });
        Ok(index.projects)
    }

    pub fn touch(
        &self,
        path: impl AsRef<Path>,
        session_id: Option<String>,
    ) -> Result<ProjectEntry> {
        let path = normalize_path(path.as_ref())?;
        let mut index = self.load()?;
        let now = Utc::now();
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("workspace")
            .to_string();

        if let Some(position) = index
            .projects
            .iter()
            .position(|entry| same_path(&entry.path, &path))
        {
            index.projects[position].last_opened_at = now;
            index.projects[position].last_session_id =
                session_id.or_else(|| index.projects[position].last_session_id.clone());
            let output = index.projects[position].clone();
            self.save(&index)?;
            return Ok(output);
        }

        let entry = ProjectEntry {
            path,
            name,
            pinned: false,
            last_opened_at: now,
            last_session_id: session_id,
        };
        index.projects.push(entry.clone());
        self.save(&index)?;
        Ok(entry)
    }

    pub fn pin(&self, path: impl AsRef<Path>, pinned: bool) -> Result<ProjectEntry> {
        let path = normalize_path(path.as_ref())?;
        let mut index = self.load()?;
        let entry = index
            .projects
            .iter_mut()
            .find(|entry| same_path(&entry.path, &path))
            .ok_or_else(|| anyhow!("프로젝트를 찾을 수 없습니다: {}", path.display()))?;
        entry.pinned = pinned;
        let output = entry.clone();
        self.save(&index)?;
        Ok(output)
    }

    pub fn forget(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = normalize_path(path.as_ref())?;
        let mut index = self.load()?;
        index
            .projects
            .retain(|entry| !same_path(&entry.path, &path));
        self.save(&index)?;
        Ok(())
    }

    fn load(&self) -> Result<ProjectIndex> {
        if !self.index_path.exists() {
            return Ok(ProjectIndex::default());
        }

        let content = fs::read_to_string(&self.index_path)?;
        Ok(serde_json::from_str(&content).unwrap_or_default())
    }

    fn save(&self, index: &ProjectIndex) -> Result<()> {
        if let Some(parent) = self.index_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.index_path, serde_json::to_string_pretty(index)?)?;
        Ok(())
    }
}

fn normalize_path(path: &Path) -> Result<PathBuf> {
    if path.exists() {
        Ok(path.canonicalize()?)
    } else {
        Ok(path.to_path_buf())
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().replace('\\', "/").to_lowercase()
        == b.to_string_lossy().replace('\\', "/").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_path_handles_windows_case() {
        assert!(same_path(
            Path::new(r"C:\Users\Project"),
            Path::new("c:/users/project")
        ));
    }
}
