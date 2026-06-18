use crate::approvals::{ApprovalBundle, ApprovalFile, ApprovalStore};
use crate::permissions::{OperationKind, PermissionMode, PermissionRequest};
use crate::storage::workspace_state_dir;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 15 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileSnapshot {
    pub path: PathBuf,
    pub content: Option<String>,
    pub binary: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilePatch {
    pub path: PathBuf,
    pub content: String,
    pub expected_old_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum FileWriteOutcome {
    Written { path: PathBuf },
    ApprovalRequired { bundle: ApprovalBundle },
}

pub struct FileService {
    workspace: PathBuf,
    approval_store: ApprovalStore,
}

impl FileService {
    pub fn new(workspace: impl Into<PathBuf>) -> Result<Self> {
        let workspace = workspace.into();
        let approval_store = ApprovalStore::new(workspace.clone())?;
        Ok(Self {
            workspace,
            approval_store,
        })
    }

    pub fn list_dir(&self, relative: impl AsRef<Path>) -> Result<Vec<FileEntry>> {
        let dir = self.resolve_inside_workspace(relative.as_ref())?;
        if !dir.is_dir() {
            return Err(anyhow!("디렉터리가 아닙니다: {}", dir.display()));
        }

        let mut entries = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let metadata = entry.metadata()?;
            let path = entry.path();
            entries.push(FileEntry {
                name: entry.file_name().to_string_lossy().to_string(),
                path: self.relative_path(&path)?,
                is_dir: metadata.is_dir(),
                size: if metadata.is_file() {
                    Some(metadata.len())
                } else {
                    None
                },
                extension: path
                    .extension()
                    .and_then(|value| value.to_str())
                    .map(|value| value.to_string()),
            });
        }

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub fn read_file(&self, relative: impl AsRef<Path>) -> Result<FileSnapshot> {
        let path = self.resolve_inside_workspace(relative.as_ref())?;
        if !path.is_file() {
            return Err(anyhow!("파일이 아닙니다: {}", path.display()));
        }

        let metadata = fs::metadata(&path)?;
        if metadata.len() > MAX_ASSET_BYTES {
            return Ok(FileSnapshot {
                path: self.relative_path(&path)?,
                content: None,
                binary: true,
                size: metadata.len(),
            });
        }

        let bytes = fs::read(&path)?;
        let binary = is_likely_binary(&bytes);
        let content = if binary || metadata.len() > MAX_FILE_BYTES {
            None
        } else {
            Some(String::from_utf8_lossy(&bytes).to_string())
        };

        Ok(FileSnapshot {
            path: self.relative_path(&path)?,
            content,
            binary,
            size: metadata.len(),
        })
    }

    pub fn write_file(
        &self,
        patch: FilePatch,
        mode: PermissionMode,
        apply_if_allowed: bool,
    ) -> Result<FileWriteOutcome> {
        let target = self.resolve_inside_workspace(&patch.path)?;
        let request = PermissionRequest {
            mode,
            workspace: self.workspace.clone(),
            target_path: Some(target.clone()),
            operation: OperationKind::WriteFiles { count: 1 },
        };
        let decision = request.evaluate();

        if decision.requires_approval {
            let existing_content = if patch.expected_old_content.is_some() {
                None
            } else {
                fs::read_to_string(&target).ok()
            };
            let diff = make_simple_diff(
                patch
                    .expected_old_content
                    .as_deref()
                    .or(existing_content.as_deref()),
                &patch.content,
            );
            let bundle = self.approval_store.create(
                "파일 변경 승인",
                format!("{} 파일을 수정합니다.", patch.path.display()),
                OperationKind::WriteFiles { count: 1 },
                decision,
                vec![ApprovalFile::new(&patch.path, "write", diff)],
                vec![],
                Some(serde_json::to_value(&patch)?),
            )?;
            return Ok(FileWriteOutcome::ApprovalRequired { bundle });
        }

        if !decision.allowed {
            return Err(anyhow!(decision.reason));
        }

        if apply_if_allowed {
            write_target(&target, &patch.content)?;
        }
        Ok(FileWriteOutcome::Written { path: patch.path })
    }

    pub fn apply_approval_payload(&self, approval_id: &str) -> Result<Vec<PathBuf>> {
        let bundle = self.approval_store.get(approval_id)?;
        if bundle.status != crate::approvals::ApprovalStatus::Approved {
            return Err(anyhow!("승인되지 않은 항목은 적용할 수 없습니다."));
        }

        let payload = bundle
            .payload
            .ok_or_else(|| anyhow!("승인 항목에 적용할 payload가 없습니다."))?;
        let patch: FilePatch = serde_json::from_value(payload)?;
        let target = self.resolve_inside_workspace(&patch.path)?;
        write_target(&target, &patch.content)?;
        Ok(vec![patch.path])
    }

    pub fn trash_path(
        &self,
        relative: impl AsRef<Path>,
        mode: PermissionMode,
    ) -> Result<ApprovalBundle> {
        let target = self.resolve_inside_workspace(relative.as_ref())?;
        let request = PermissionRequest {
            mode,
            workspace: self.workspace.clone(),
            target_path: Some(target.clone()),
            operation: OperationKind::DeleteFiles { count: 1 },
        };
        let decision = request.evaluate();
        if !decision.requires_approval {
            return Err(anyhow!("삭제는 항상 승인 흐름으로 처리합니다."));
        }

        self.approval_store.create(
            "파일 삭제 승인",
            format!(
                "{} 항목을 휴지통으로 이동합니다.",
                relative.as_ref().display()
            ),
            OperationKind::DeleteFiles { count: 1 },
            decision,
            vec![ApprovalFile::new(relative.as_ref(), "delete", None)],
            vec![],
            Some(serde_json::json!({
                "operation": "trash",
                "path": relative.as_ref(),
            })),
        )
    }

    fn resolve_inside_workspace(&self, relative: &Path) -> Result<PathBuf> {
        let candidate = if relative.is_absolute() {
            relative.to_path_buf()
        } else {
            self.workspace.join(relative)
        };

        let normalized_workspace = normalize_for_compare(&self.workspace);
        let normalized_candidate = normalize_for_compare(&candidate);
        if !normalized_candidate.starts_with(&normalized_workspace) {
            return Err(anyhow!(
                "작업공간 밖 경로는 사용할 수 없습니다: {}",
                candidate.display()
            ));
        }
        Ok(candidate)
    }

    fn relative_path(&self, path: &Path) -> Result<PathBuf> {
        Ok(path.strip_prefix(&self.workspace)?.to_path_buf())
    }

    pub fn trash_root(&self) -> PathBuf {
        workspace_state_dir(&self.workspace).join("trash")
    }
}

fn write_target(target: &Path, content: &str) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}

fn normalize_for_compare(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

fn is_likely_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(4096).any(|byte| *byte == 0)
}

fn make_simple_diff(old: Option<&str>, new: &str) -> Option<String> {
    let old = old.unwrap_or("");
    if old == new {
        return None;
    }

    Some(format!(
        "--- old\n+++ new\n-{}\n+{}",
        preview(old),
        preview(new)
    ))
}

fn preview(value: &str) -> String {
    let mut output: String = value.chars().take(1000).collect();
    if value.chars().count() > 1000 {
        output.push_str("\n...");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_write_and_read_file() {
        let temp = tempfile::tempdir().unwrap();
        let service = FileService::new(temp.path()).unwrap();
        let outcome = service
            .write_file(
                FilePatch {
                    path: PathBuf::from("hello.txt"),
                    content: "안녕".to_string(),
                    expected_old_content: None,
                },
                PermissionMode::Balanced,
                true,
            )
            .unwrap();
        assert!(matches!(outcome, FileWriteOutcome::Written { .. }));

        let snapshot = service.read_file("hello.txt").unwrap();
        assert_eq!(snapshot.content.as_deref(), Some("안녕"));
    }

    #[test]
    fn list_dir_sorts_folders_first() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("b_folder")).unwrap();
        fs::write(temp.path().join("a.txt"), "x").unwrap();
        let service = FileService::new(temp.path()).unwrap();
        let entries = service.list_dir(".").unwrap();
        assert!(entries[0].is_dir);
    }
}
