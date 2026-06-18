use crate::permissions::{OperationKind, PermissionDecision};
use crate::storage::workspace_state_dir;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalBundle {
    pub id: String,
    pub workspace: PathBuf,
    pub title: String,
    pub summary: String,
    pub risk: String,
    pub operation: OperationKind,
    pub decision: PermissionDecision,
    pub files: Vec<ApprovalFile>,
    pub commands: Vec<String>,
    pub status: ApprovalStatus,
    pub created_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolution_note: Option<String>,
    pub payload: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalFile {
    pub path: PathBuf,
    pub change_kind: String,
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    ChangesRequested,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalDecision {
    pub status: ApprovalStatus,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalSummary {
    pub pending: usize,
    pub approved: usize,
    pub rejected: usize,
    pub changes_requested: usize,
}

pub struct ApprovalStore {
    workspace: PathBuf,
    root: PathBuf,
}

impl ApprovalStore {
    pub fn new(workspace: impl Into<PathBuf>) -> Result<Self> {
        let workspace = workspace.into();
        let root = workspace_state_dir(&workspace).join("approvals");
        fs::create_dir_all(&root)?;
        Ok(Self { workspace, root })
    }

    pub fn create(
        &self,
        title: impl Into<String>,
        summary: impl Into<String>,
        operation: OperationKind,
        decision: PermissionDecision,
        files: Vec<ApprovalFile>,
        commands: Vec<String>,
        payload: Option<serde_json::Value>,
    ) -> Result<ApprovalBundle> {
        let bundle = ApprovalBundle {
            id: Uuid::new_v4().to_string(),
            workspace: self.workspace.clone(),
            title: title.into(),
            summary: summary.into(),
            risk: decision.risk.clone(),
            operation,
            decision,
            files,
            commands,
            status: ApprovalStatus::Pending,
            created_at: Utc::now(),
            resolved_at: None,
            resolution_note: None,
            payload,
        };

        self.save(&bundle)?;
        Ok(bundle)
    }

    pub fn list(&self) -> Result<Vec<ApprovalBundle>> {
        let mut bundles = Vec::new();
        if !self.root.exists() {
            return Ok(bundles);
        }

        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.path().extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let content = fs::read_to_string(entry.path())?;
            if let Ok(bundle) = serde_json::from_str::<ApprovalBundle>(&content) {
                bundles.push(bundle);
            }
        }

        bundles.sort_by_key(|bundle| bundle.created_at);
        bundles.reverse();
        Ok(bundles)
    }

    pub fn pending(&self) -> Result<Vec<ApprovalBundle>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|bundle| bundle.status == ApprovalStatus::Pending)
            .collect())
    }

    pub fn get(&self, id: &str) -> Result<ApprovalBundle> {
        let path = self.path_for(id);
        if !path.exists() {
            return Err(anyhow!("승인 항목을 찾을 수 없습니다: {}", id));
        }

        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content)?)
    }

    pub fn resolve(&self, id: &str, decision: ApprovalDecision) -> Result<ApprovalBundle> {
        let mut bundle = self.get(id)?;
        bundle.status = decision.status;
        bundle.resolved_at = Some(Utc::now());
        bundle.resolution_note = decision.note;
        self.save(&bundle)?;
        Ok(bundle)
    }

    pub fn summary(&self) -> Result<ApprovalSummary> {
        let mut summary = ApprovalSummary {
            pending: 0,
            approved: 0,
            rejected: 0,
            changes_requested: 0,
        };

        for bundle in self.list()? {
            match bundle.status {
                ApprovalStatus::Pending => summary.pending += 1,
                ApprovalStatus::Approved => summary.approved += 1,
                ApprovalStatus::Rejected => summary.rejected += 1,
                ApprovalStatus::ChangesRequested => summary.changes_requested += 1,
            }
        }

        Ok(summary)
    }

    fn save(&self, bundle: &ApprovalBundle) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::write(
            self.path_for(&bundle.id),
            serde_json::to_string_pretty(bundle)?,
        )?;
        Ok(())
    }

    fn path_for(&self, id: &str) -> PathBuf {
        self.root.join(format!("{}.json", sanitize_id(id)))
    }
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .collect()
}

impl ApprovalFile {
    pub fn new(
        path: impl Into<PathBuf>,
        change_kind: impl Into<String>,
        diff: Option<String>,
    ) -> Self {
        Self {
            path: path.into(),
            change_kind: change_kind.into(),
            diff,
        }
    }
}

pub fn approval_store_for(workspace: &Path) -> Result<ApprovalStore> {
    ApprovalStore::new(workspace.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::PermissionDecision;

    #[test]
    fn can_create_and_resolve_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let store = ApprovalStore::new(temp.path()).unwrap();
        let decision = PermissionDecision {
            allowed: false,
            requires_approval: true,
            risk: "medium".to_string(),
            reason: "test approval".to_string(),
        };
        let bundle = store
            .create(
                "test approval",
                "summary",
                OperationKind::WriteFiles { count: 1 },
                decision,
                vec![],
                vec![],
                None,
            )
            .unwrap();

        assert_eq!(store.pending().unwrap().len(), 1);
        store
            .resolve(
                &bundle.id,
                ApprovalDecision {
                    status: ApprovalStatus::Approved,
                    note: None,
                },
            )
            .unwrap();
        assert_eq!(store.pending().unwrap().len(), 0);
    }
}
