use crate::storage::{sanitize_path_component, workspace_state_dir};
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConversationSession {
    pub id: String,
    pub title: String,
    pub workspace: PathBuf,
    pub agent: Option<String>,
    pub model: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ConversationIndex {
    pub active_session_id: Option<String>,
    pub sessions: Vec<ConversationSession>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranscriptEntry {
    pub role: String,
    pub content: String,
    pub agent: Option<String>,
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SessionState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_profile: Option<String>,
    #[serde(default)]
    pub user_preferences: Vec<String>,
    #[serde(default)]
    pub active_goals: Vec<String>,
    #[serde(default)]
    pub stable_facts: Vec<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub recent_results: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpisodeEntry {
    pub run_id: String,
    pub agent: String,
    pub model: String,
    pub prompt_summary: String,
    pub response_summary: String,
    pub status: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedRunEvent {
    pub run_id: String,
    pub sequence: u64,
    pub kind: String,
    pub phase: String,
    pub status: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_type: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub struct ConversationSessionStore {
    workspace: PathBuf,
    root: PathBuf,
}

impl ConversationSessionStore {
    pub fn new(workspace: impl Into<PathBuf>) -> Result<Self> {
        let workspace = workspace.into();
        let root = workspace_state_dir(&workspace).join("sessions");
        fs::create_dir_all(&root)?;
        Ok(Self { workspace, root })
    }

    pub fn index(&self) -> Result<ConversationIndex> {
        self.load_index()
    }

    pub fn active_or_create(&self, title: Option<&str>) -> Result<ConversationSession> {
        let index = self.load_index()?;
        if let Some(active_id) = index.active_session_id {
            if let Some(session) = index
                .sessions
                .into_iter()
                .find(|session| session.id == active_id)
            {
                return Ok(session);
            }
        }

        self.create(title.unwrap_or("session"), None, None)
    }

    pub fn create(
        &self,
        title: &str,
        agent: Option<String>,
        model: Option<String>,
    ) -> Result<ConversationSession> {
        let mut index = self.load_index()?;
        let now = Utc::now();
        let id = build_session_id(now, title);
        let session = ConversationSession {
            id: id.clone(),
            title: title.to_string(),
            workspace: self.workspace.clone(),
            agent,
            model,
            created_at: now,
            updated_at: now,
        };

        fs::create_dir_all(self.memory_dir(&id))?;
        fs::create_dir_all(self.runs_dir(&id))?;
        index.active_session_id = Some(id);
        index.sessions.push(session.clone());
        self.save_index(&index)?;
        Ok(session)
    }

    pub fn switch(&self, id_or_title: &str) -> Result<ConversationSession> {
        let mut index = self.load_index()?;
        let session = index
            .sessions
            .iter()
            .find(|session| session.id == id_or_title || session.title == id_or_title)
            .cloned()
            .ok_or_else(|| anyhow!("session not found: {}", id_or_title))?;
        index.active_session_id = Some(session.id.clone());
        self.save_index(&index)?;
        Ok(session)
    }

    pub fn rename(&self, id: &str, title: &str) -> Result<ConversationSession> {
        let mut index = self.load_index()?;
        let session = index
            .sessions
            .iter_mut()
            .find(|session| session.id == id)
            .ok_or_else(|| anyhow!("session not found: {}", id))?;
        session.title = title.to_string();
        session.updated_at = Utc::now();
        let output = session.clone();
        self.save_index(&index)?;
        Ok(output)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let mut index = self.load_index()?;
        index.sessions.retain(|session| session.id != id);
        if index.active_session_id.as_deref() == Some(id) {
            index.active_session_id = index.sessions.first().map(|session| session.id.clone());
        }

        let target = self.session_dir(id);
        if target.exists() {
            remove_session_dir_safely(&self.root, &target)?;
        }
        self.save_index(&index)?;
        Ok(())
    }

    pub fn append_transcript(&self, session_id: &str, entry: TranscriptEntry) -> Result<()> {
        let dir = self.session_dir(session_id);
        fs::create_dir_all(dir.join("memory"))?;
        fs::create_dir_all(dir.join("runs"))?;
        append_jsonl(&dir.join("transcript.jsonl"), &entry)?;
        self.touch(session_id)?;
        Ok(())
    }

    pub fn read_transcript(&self, session_id: &str) -> Result<Vec<TranscriptEntry>> {
        read_jsonl(&self.session_dir(session_id).join("transcript.jsonl"))
    }

    pub fn clear_transcript(&self, session_id: &str) -> Result<()> {
        let path = self.session_dir(session_id).join("transcript.jsonl");
        if path.exists() {
            fs::remove_file(path)?;
        }
        let memory = self.memory_dir(session_id);
        if memory.exists() {
            fs::remove_dir_all(memory)?;
        }
        let runs = self.runs_dir(session_id);
        if runs.exists() {
            fs::remove_dir_all(runs)?;
        }
        let attachments = self.attachments_dir(session_id);
        if attachments.exists() {
            fs::remove_dir_all(attachments)?;
        }
        self.touch(session_id)?;
        Ok(())
    }

    pub fn memory_dir(&self, session_id: &str) -> PathBuf {
        self.session_dir(session_id).join("memory")
    }

    pub fn runs_dir(&self, session_id: &str) -> PathBuf {
        self.session_dir(session_id).join("runs")
    }

    pub fn attachments_dir(&self, session_id: &str) -> PathBuf {
        self.session_dir(session_id).join("attachments")
    }

    pub fn read_session_state(&self, session_id: &str) -> Result<SessionState> {
        let path = self.memory_dir(session_id).join("session_state.json");
        if !path.exists() {
            return Ok(SessionState::default());
        }
        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content).unwrap_or_default())
    }

    pub fn save_session_state(&self, session_id: &str, state: &SessionState) -> Result<()> {
        let dir = self.memory_dir(session_id);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("session_state.json"),
            serde_json::to_string_pretty(state)?,
        )?;
        self.touch(session_id)?;
        Ok(())
    }

    pub fn append_episode(&self, session_id: &str, entry: EpisodeEntry) -> Result<()> {
        let dir = self.memory_dir(session_id);
        fs::create_dir_all(&dir)?;
        append_jsonl(&dir.join("episodes.jsonl"), &entry)?;
        self.touch(session_id)?;
        Ok(())
    }

    pub fn read_episodes(&self, session_id: &str) -> Result<Vec<EpisodeEntry>> {
        read_jsonl(&self.memory_dir(session_id).join("episodes.jsonl"))
    }

    pub fn append_run_event(&self, session_id: &str, event: PersistedRunEvent) -> Result<()> {
        let dir = self.run_dir(session_id, &event.run_id);
        fs::create_dir_all(&dir)?;
        append_jsonl(&dir.join("events.jsonl"), &event)?;
        self.touch(session_id)?;
        Ok(())
    }

    pub fn read_run_events(&self, session_id: &str) -> Result<Vec<PersistedRunEvent>> {
        let runs = self.runs_dir(session_id);
        if !runs.exists() {
            return Ok(Vec::new());
        }

        let mut entries = Vec::new();
        for entry in fs::read_dir(runs)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            entries.extend(read_jsonl::<PersistedRunEvent>(
                &entry.path().join("events.jsonl"),
            )?);
        }
        entries.sort_by(|first, second| {
            first
                .created_at
                .cmp(&second.created_at)
                .then(first.sequence.cmp(&second.sequence))
        });
        Ok(entries)
    }

    pub fn read_run_events_for_run(
        &self,
        session_id: &str,
        run_id: &str,
    ) -> Result<Vec<PersistedRunEvent>> {
        read_jsonl(&self.run_dir(session_id, run_id).join("events.jsonl"))
    }

    fn touch(&self, session_id: &str) -> Result<()> {
        let mut index = self.load_index()?;
        if let Some(session) = index
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        {
            session.updated_at = Utc::now();
        }
        self.save_index(&index)
    }

    fn load_index(&self) -> Result<ConversationIndex> {
        let path = self.index_path();
        if !path.exists() {
            return Ok(ConversationIndex::default());
        }

        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content).unwrap_or_default())
    }

    fn save_index(&self, index: &ConversationIndex) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::write(self.index_path(), serde_json::to_string_pretty(index)?)?;
        Ok(())
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.json")
    }

    fn session_dir(&self, id: &str) -> PathBuf {
        self.root.join(sanitize_session_id(id))
    }

    fn run_dir(&self, session_id: &str, run_id: &str) -> PathBuf {
        self.runs_dir(session_id)
            .join(sanitize_path_component(run_id))
    }
}

fn build_session_id(created_at: DateTime<Utc>, title: &str) -> String {
    let timestamp = created_at.format("%Y%m%d%H%M%S").to_string();
    let safe_title = sanitize_path_component(title);
    let suffix = Uuid::new_v4().to_string()[..8].to_string();
    format!("{}-{}-{}", timestamp, safe_title, suffix)
}

fn sanitize_session_id(value: &str) -> String {
    sanitize_path_component(value)
}

fn remove_session_dir_safely(root: &Path, target: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let target = target.canonicalize()?;
    if !target.starts_with(&root) {
        return Err(anyhow!("session directory safety check failed"));
    }
    fs::remove_dir_all(target)?;
    Ok(())
}

fn append_jsonl<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())?;
    Ok(())
}

fn read_jsonl<T>(path: &Path) -> Result<Vec<T>>
where
    T: for<'de> Deserialize<'de>,
{
    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = fs::read_to_string(path)?;
    let mut entries = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        entries.push(serde_json::from_str(line)?);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_create_and_read_transcript() {
        let temp = tempfile::tempdir().unwrap();
        let store = ConversationSessionStore::new(temp.path()).unwrap();
        let session = store
            .create("review", Some("reviewer".to_string()), None)
            .unwrap();
        store
            .append_transcript(
                &session.id,
                TranscriptEntry {
                    role: "user".to_string(),
                    content: "hello".to_string(),
                    agent: Some("reviewer".to_string()),
                    model: None,
                    run_id: None,
                    created_at: Utc::now(),
                },
            )
            .unwrap();

        let entries = store.read_transcript(&session.id).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].content, "hello");
    }

    #[test]
    fn can_store_session_state_episode_and_run_events() {
        let temp = tempfile::tempdir().unwrap();
        let store = ConversationSessionStore::new(temp.path()).unwrap();
        let session = store
            .create("memory", Some("general".to_string()), None)
            .unwrap();

        let state = SessionState {
            recent_results: vec!["completed first run".to_string()],
            updated_at: Some(Utc::now()),
            ..SessionState::default()
        };
        store.save_session_state(&session.id, &state).unwrap();
        assert_eq!(
            store
                .read_session_state(&session.id)
                .unwrap()
                .recent_results,
            vec!["completed first run".to_string()]
        );

        store
            .append_episode(
                &session.id,
                EpisodeEntry {
                    run_id: "run-a".to_string(),
                    agent: "general".to_string(),
                    model: "codex".to_string(),
                    prompt_summary: "hello".to_string(),
                    response_summary: "done".to_string(),
                    status: "done".to_string(),
                    files: vec!["README.md".to_string()],
                    error: None,
                    created_at: Utc::now(),
                    updated_at: Utc::now(),
                },
            )
            .unwrap();
        assert_eq!(store.read_episodes(&session.id).unwrap().len(), 1);

        store
            .append_run_event(
                &session.id,
                PersistedRunEvent {
                    run_id: "run-a".to_string(),
                    sequence: 1,
                    kind: "request".to_string(),
                    phase: "agent_started".to_string(),
                    status: "done".to_string(),
                    title: "Agent started".to_string(),
                    detail: "general / codex".to_string(),
                    files: Vec::new(),
                    raw_type: Some("agent_started".to_string()),
                    created_at: Utc::now(),
                },
            )
            .unwrap();
        assert_eq!(store.read_run_events(&session.id).unwrap().len(), 1);

        store.clear_transcript(&session.id).unwrap();
        assert!(store.read_episodes(&session.id).unwrap().is_empty());
        assert!(store.read_run_events(&session.id).unwrap().is_empty());
    }
}
