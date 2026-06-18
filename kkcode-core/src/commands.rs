use crate::agent_runtime::{AgentRuntime, AgentRuntimeRequest, AgentRuntimeResponse};
use crate::agents::{default_agents, AgentProfile};
use crate::approvals::{ApprovalBundle, ApprovalDecision, ApprovalStatus, ApprovalStore};
use crate::attachments::{AttachmentRef, AttachmentStore};
use crate::capabilities::{trust_mcp_from_payload, CapabilityManifest, CapabilityRegistry};
use crate::checkpoint;
use crate::composer::ComposerOptions;
use crate::events::{CoreEvent, EventEmitter};
use crate::files::{FileEntry, FilePatch, FileService, FileSnapshot, FileWriteOutcome};
use crate::permissions::{OperationKind, PermissionMode, PermissionRequest};
use crate::projects::{ProjectEntry, ProjectRegistry};
use crate::sessions::{
    ConversationIndex, ConversationSession, ConversationSessionStore, PersistedRunEvent,
    TranscriptEntry,
};
use crate::storage::{load_workspace_settings, save_workspace_settings};
use crate::workspace::{open_workspace, WorkspaceState};
use anyhow::Result;
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub struct CoreApi {
    events: EventEmitter,
}

impl CoreApi {
    pub fn new(events: EventEmitter) -> Self {
        Self { events }
    }

    pub fn open_workspace(&self, path: impl AsRef<Path>) -> Result<WorkspaceState> {
        let state = open_workspace(path)?;
        self.events.emit(CoreEvent::WorkspaceOpened {
            path: state.path.to_string_lossy().to_string(),
            name: state.name.clone(),
        });
        Ok(state)
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectEntry>> {
        ProjectRegistry::new()?.list()
    }

    pub fn pin_project(&self, path: impl AsRef<Path>, pinned: bool) -> Result<ProjectEntry> {
        ProjectRegistry::new()?.pin(path, pinned)
    }

    pub fn forget_project(&self, path: impl AsRef<Path>) -> Result<()> {
        ProjectRegistry::new()?.forget(path)
    }

    pub fn list_sessions(&self, workspace: impl AsRef<Path>) -> Result<ConversationIndex> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.index()
    }

    pub fn active_or_create_session(
        &self,
        workspace: impl AsRef<Path>,
        title: Option<&str>,
    ) -> Result<ConversationSession> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.active_or_create(title)
    }

    pub fn create_session(
        &self,
        workspace: impl AsRef<Path>,
        title: &str,
        agent: Option<String>,
        model: Option<String>,
    ) -> Result<ConversationSession> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.create(title, agent, model)
    }

    pub fn switch_session(
        &self,
        workspace: impl AsRef<Path>,
        id_or_title: &str,
    ) -> Result<ConversationSession> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.switch(id_or_title)
    }

    pub fn rename_session(
        &self,
        workspace: impl AsRef<Path>,
        id: &str,
        title: &str,
    ) -> Result<ConversationSession> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.rename(id, title)
    }

    pub fn delete_session(&self, workspace: impl AsRef<Path>, id: &str) -> Result<()> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.delete(id)
    }

    pub fn append_transcript(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
        entry: TranscriptEntry,
    ) -> Result<()> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?
            .append_transcript(session_id, entry)
    }

    pub fn read_transcript(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
    ) -> Result<Vec<TranscriptEntry>> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.read_transcript(session_id)
    }

    pub fn read_run_events(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
    ) -> Result<Vec<PersistedRunEvent>> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?.read_run_events(session_id)
    }

    pub fn clear_transcript(&self, workspace: impl AsRef<Path>, session_id: &str) -> Result<()> {
        ConversationSessionStore::new(workspace.as_ref().to_path_buf())?
            .clear_transcript(session_id)
    }

    pub fn list_agents(&self) -> Vec<AgentProfile> {
        default_agents()
    }

    pub fn list_capabilities(
        &self,
        workspace: impl AsRef<Path>,
    ) -> Result<Vec<CapabilityManifest>> {
        Ok(CapabilityRegistry::load(workspace.as_ref())?.list())
    }

    pub fn add_attachment(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
        path: impl AsRef<Path>,
    ) -> Result<AttachmentRef> {
        AttachmentStore::new(workspace.as_ref().to_path_buf(), session_id.to_string())?
            .add_path(path)
    }

    pub fn remove_attachment(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
        attachment_id: &str,
    ) -> Result<()> {
        AttachmentStore::new(workspace.as_ref().to_path_buf(), session_id.to_string())?
            .remove(attachment_id)
    }

    pub fn read_attachments(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
    ) -> Result<Vec<AttachmentRef>> {
        AttachmentStore::new(workspace.as_ref().to_path_buf(), session_id.to_string())?.list()
    }

    pub fn send_message(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
        agent: Option<String>,
        model: Option<String>,
        content: String,
    ) -> Result<AgentRuntimeResponse> {
        self.send_message_with_run_id(
            workspace,
            session_id,
            None,
            agent,
            model,
            content,
            ComposerOptions::default(),
        )
    }

    pub fn send_message_with_run_id(
        &self,
        workspace: impl AsRef<Path>,
        session_id: &str,
        run_id: Option<String>,
        agent: Option<String>,
        model: Option<String>,
        content: String,
        composer_options: ComposerOptions,
    ) -> Result<AgentRuntimeResponse> {
        AgentRuntime::run(
            AgentRuntimeRequest {
                workspace: workspace.as_ref().to_path_buf(),
                session_id: session_id.to_string(),
                run_id,
                agent,
                model,
                composer_options,
                content,
            },
            &self.events,
        )
    }

    pub fn list_files(
        &self,
        workspace: impl AsRef<Path>,
        relative: impl AsRef<Path>,
    ) -> Result<Vec<FileEntry>> {
        FileService::new(workspace.as_ref().to_path_buf())?.list_dir(relative)
    }

    pub fn read_file(
        &self,
        workspace: impl AsRef<Path>,
        relative: impl AsRef<Path>,
    ) -> Result<FileSnapshot> {
        FileService::new(workspace.as_ref().to_path_buf())?.read_file(relative)
    }

    pub fn write_file(
        &self,
        workspace: impl AsRef<Path>,
        patch: FilePatch,
        mode: PermissionMode,
    ) -> Result<FileWriteOutcome> {
        let workspace_path = workspace.as_ref().to_path_buf();
        let service = FileService::new(workspace_path)?;
        let outcome = service.write_file(patch, mode, true)?;

        match &outcome {
            FileWriteOutcome::Written { path } => {
                self.events.emit(CoreEvent::FileChanged {
                    path: path.to_string_lossy().to_string(),
                    kind: "write".to_string(),
                });
            }
            FileWriteOutcome::ApprovalRequired { bundle } => {
                self.events.emit(CoreEvent::ApprovalRequired {
                    approval_id: bundle.id.clone(),
                    risk: bundle.risk.clone(),
                    summary: bundle.summary.clone(),
                });
            }
        }

        Ok(outcome)
    }

    pub fn get_approval_queue(&self, workspace: impl AsRef<Path>) -> Result<Vec<ApprovalBundle>> {
        ApprovalStore::new(workspace.as_ref().to_path_buf())?.pending()
    }

    pub fn approve(&self, workspace: impl AsRef<Path>, id: &str) -> Result<ApprovalBundle> {
        self.resolve_approval(
            workspace,
            id,
            ApprovalDecision {
                status: ApprovalStatus::Approved,
                note: None,
            },
        )
    }

    pub fn reject(
        &self,
        workspace: impl AsRef<Path>,
        id: &str,
        note: Option<String>,
    ) -> Result<ApprovalBundle> {
        self.resolve_approval(
            workspace,
            id,
            ApprovalDecision {
                status: ApprovalStatus::Rejected,
                note,
            },
        )
    }

    pub fn request_changes(
        &self,
        workspace: impl AsRef<Path>,
        id: &str,
        message: String,
    ) -> Result<ApprovalBundle> {
        self.resolve_approval(
            workspace,
            id,
            ApprovalDecision {
                status: ApprovalStatus::ChangesRequested,
                note: Some(message),
            },
        )
    }

    pub fn apply_approved_file_payload(
        &self,
        workspace: impl AsRef<Path>,
        approval_id: &str,
    ) -> Result<Vec<PathBuf>> {
        let workspace_path = workspace.as_ref().to_path_buf();
        let bundle = ApprovalStore::new(workspace_path.clone())?.get(approval_id)?;
        if bundle.payload.as_ref().is_some_and(|payload| {
            payload.get("type").and_then(|value| value.as_str()) == Some("trust_mcp_server")
        }) {
            return Ok(Vec::new());
        }

        let paths = FileService::new(workspace.as_ref().to_path_buf())?
            .apply_approval_payload(approval_id)?;
        for path in &paths {
            self.events.emit(CoreEvent::FileChanged {
                path: path.to_string_lossy().to_string(),
                kind: "write".to_string(),
            });
        }
        Ok(paths)
    }

    /// Create an approval asking the user to grant the agent access to a path
    /// outside the workspace. On approval the directory is remembered for the
    /// workspace and passed to the CLI (via --add-dir) on subsequent runs.
    pub fn request_directory_access(
        &self,
        workspace: impl AsRef<Path>,
        path: impl AsRef<Path>,
    ) -> Result<ApprovalBundle> {
        let workspace = workspace.as_ref().to_path_buf();
        let path_str = path.as_ref().to_string_lossy().to_string();
        let mode = load_workspace_settings(&workspace)
            .map(|settings| PermissionMode::parse(&settings.permission_mode))
            .unwrap_or(PermissionMode::Balanced);
        let decision = PermissionRequest {
            mode,
            workspace: workspace.clone(),
            target_path: Some(path.as_ref().to_path_buf()),
            operation: OperationKind::OutsideWorkspaceAccess {
                path: path_str.clone(),
            },
        }
        .evaluate();
        let bundle = ApprovalStore::new(workspace)?.create(
            "Directory access",
            format!("Grant the agent access to {path_str}"),
            OperationKind::OutsideWorkspaceAccess {
                path: path_str.clone(),
            },
            decision,
            Vec::new(),
            Vec::new(),
            Some(serde_json::json!({ "grant_dir": path_str })),
        )?;
        self.events.emit(CoreEvent::ApprovalRequired {
            approval_id: bundle.id.clone(),
            risk: bundle.risk.clone(),
            summary: bundle.summary.clone(),
        });
        Ok(bundle)
    }

    pub fn list_granted_dirs(&self, workspace: impl AsRef<Path>) -> Result<Vec<PathBuf>> {
        Ok(load_workspace_settings(workspace.as_ref())?.granted_dirs)
    }

    /// Roll the workspace back to the checkpoint taken at the start of a run
    /// (destructive: discards changes made since that checkpoint).
    pub fn rollback_run(&self, workspace: impl AsRef<Path>, run_id: &str) -> Result<()> {
        checkpoint::restore(workspace.as_ref(), run_id)?;
        self.events.emit(CoreEvent::TaskProgress {
            task_id: run_id.to_string(),
            message: "Workspace rolled back to run checkpoint.".to_string(),
        });
        Ok(())
    }

    pub fn revoke_directory(
        &self,
        workspace: impl AsRef<Path>,
        path: impl AsRef<Path>,
    ) -> Result<()> {
        let mut settings = load_workspace_settings(workspace.as_ref())?;
        let target = path.as_ref().to_path_buf();
        let before = settings.granted_dirs.len();
        settings.granted_dirs.retain(|dir| dir != &target);
        if settings.granted_dirs.len() != before {
            save_workspace_settings(workspace.as_ref(), &settings)?;
        }
        Ok(())
    }

    fn grant_directory(&self, workspace: &Path, path: &str) -> Result<()> {
        let mut settings = load_workspace_settings(workspace)?;
        let dir = PathBuf::from(path);
        if !settings.granted_dirs.contains(&dir) {
            settings.granted_dirs.push(dir);
            save_workspace_settings(workspace, &settings)?;
        }
        Ok(())
    }

    fn resolve_approval(
        &self,
        workspace: impl AsRef<Path>,
        id: &str,
        decision: ApprovalDecision,
    ) -> Result<ApprovalBundle> {
        let bundle = ApprovalStore::new(workspace.as_ref().to_path_buf())?.resolve(id, decision)?;
        if bundle.status == ApprovalStatus::Approved {
            if let Some(payload) = &bundle.payload {
                let _ = trust_mcp_from_payload(workspace.as_ref(), payload)?;
            }
            if let OperationKind::OutsideWorkspaceAccess { path } = &bundle.operation {
                self.grant_directory(workspace.as_ref(), path)?;
            }
        }
        self.events.emit(CoreEvent::ApprovalResolved {
            approval_id: bundle.id.clone(),
            decision: format!("{:?}", bundle.status).to_lowercase(),
        });
        Ok(bundle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn api_can_open_workspace_create_session_and_write_file() {
        let temp = tempfile::tempdir().unwrap();
        let api = CoreApi::default();
        let state = api.open_workspace(temp.path()).unwrap();
        assert_eq!(state.sessions_count, 0);

        let session = api
            .create_session(
                temp.path(),
                "웹프론트엔드",
                Some("web_frontend".to_string()),
                None,
            )
            .unwrap();
        api.append_transcript(
            temp.path(),
            &session.id,
            TranscriptEntry {
                role: "user".to_string(),
                content: "안녕".to_string(),
                agent: Some("web_frontend".to_string()),
                model: None,
                run_id: None,
                created_at: Utc::now(),
            },
        )
        .unwrap();

        let outcome = api
            .write_file(
                temp.path(),
                FilePatch {
                    path: PathBuf::from("hello.txt"),
                    content: "안녕".to_string(),
                    expected_old_content: None,
                },
                PermissionMode::Balanced,
            )
            .unwrap();
        assert!(matches!(outcome, FileWriteOutcome::Written { .. }));
    }

    #[test]
    fn directory_access_grant_flow() {
        let temp = tempfile::tempdir().unwrap();
        let api = CoreApi::default();
        api.open_workspace(temp.path()).unwrap();
        let outside = temp.path().join("..").join("kkcode_sibling_grant");

        let bundle = api.request_directory_access(temp.path(), &outside).unwrap();
        // Pending only — not granted until approved.
        assert!(api.list_granted_dirs(temp.path()).unwrap().is_empty());

        api.approve(temp.path(), &bundle.id).unwrap();
        let granted = api.list_granted_dirs(temp.path()).unwrap();
        assert_eq!(granted.len(), 1);
        assert_eq!(
            granted[0],
            PathBuf::from(outside.to_string_lossy().to_string())
        );

        api.revoke_directory(temp.path(), &outside).unwrap();
        assert!(api.list_granted_dirs(temp.path()).unwrap().is_empty());
    }
}
