use crate::agents::AgentProfile;
use crate::attachments::AttachmentPreview;
use crate::capabilities::ResolvedCapabilities;
use crate::composer::ComposerOptions;
use crate::sessions::{ConversationSessionStore, EpisodeEntry, SessionState, TranscriptEntry};
use anyhow::Result;
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const RECENT_TRANSCRIPT_ENTRIES: usize = 8;
const RESPONSE_SNIPPET_CHARS: usize = 1_200;
const USER_SNIPPET_CHARS: usize = 500;
const RECENT_RESULTS_LIMIT: usize = 20;
const EPISODE_HISTORY_LIMIT: usize = 80;
const MAX_CURRENT_REQUEST_CHARS: usize = 24_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptBudget {
    pub session_state_chars: usize,
    pub episodes_chars: usize,
    pub recent_transcript_chars: usize,
    pub migration_memory_chars: usize,
    pub current_request_chars: usize,
}

impl Default for PromptBudget {
    fn default() -> Self {
        Self {
            session_state_chars: 3_000,
            episodes_chars: 3_000,
            recent_transcript_chars: 3_000,
            migration_memory_chars: 2_000,
            current_request_chars: MAX_CURRENT_REQUEST_CHARS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptBudgetReport {
    pub section: String,
    pub chars: usize,
    pub max_chars: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptContext {
    pub prompt: String,
    pub budget_report: Vec<PromptBudgetReport>,
}

pub struct PromptContextBuilder<'a> {
    workspace: &'a Path,
    session_id: &'a str,
    agent_label: &'a str,
    role_prompt: &'a str,
    skills: &'a [String],
    allowed_tools: &'a [String],
    user_message: &'a str,
    budget: PromptBudget,
    extra_sections: Vec<(String, String)>,
}

impl<'a> PromptContextBuilder<'a> {
    pub fn new(
        workspace: &'a Path,
        session_id: &'a str,
        agent_label: &'a str,
        role_prompt: &'a str,
        user_message: &'a str,
    ) -> Self {
        Self {
            workspace,
            session_id,
            agent_label,
            role_prompt,
            skills: &[],
            allowed_tools: &[],
            user_message,
            budget: PromptBudget::default(),
            extra_sections: Vec::new(),
        }
    }

    pub fn skills(mut self, skills: &'a [String]) -> Self {
        self.skills = skills;
        self
    }

    pub fn allowed_tools(mut self, allowed_tools: &'a [String]) -> Self {
        self.allowed_tools = allowed_tools;
        self
    }

    pub fn budget(mut self, budget: PromptBudget) -> Self {
        self.budget = budget;
        self
    }

    pub fn extra_section(mut self, title: impl Into<String>, content: impl Into<String>) -> Self {
        self.extra_sections.push((title.into(), content.into()));
        self
    }

    pub fn build(self) -> Result<PromptContext> {
        let store = ConversationSessionStore::new(self.workspace.to_path_buf())?;
        let mut sections = Vec::new();
        let mut report = Vec::new();

        sections.push(self.stable_prefix());

        let session_state = format_session_state(&store.read_session_state(self.session_id)?);
        push_budgeted_section(
            &mut sections,
            &mut report,
            "Session state",
            &session_state,
            self.budget.session_state_chars,
            true,
        );

        let episodes = format_recent_episodes(&store.read_episodes(self.session_id)?);
        push_budgeted_section(
            &mut sections,
            &mut report,
            "Recent episodes",
            &episodes,
            self.budget.episodes_chars,
            true,
        );

        let migration_memory = migration_memory_section(&store, self.session_id, self.agent_label)?;
        push_budgeted_section(
            &mut sections,
            &mut report,
            "Legacy memory fallback",
            &migration_memory,
            self.budget.migration_memory_chars,
            true,
        );

        for (title, content) in self.extra_sections {
            push_budgeted_section(&mut sections, &mut report, &title, &content, 4_000, false);
        }

        let recent = recent_transcript_section(&store, self.session_id, self.user_message)?;
        push_budgeted_section(
            &mut sections,
            &mut report,
            "Recent transcript",
            &recent,
            self.budget.recent_transcript_chars,
            true,
        );

        let current_request = limit_with_marker(
            self.user_message,
            self.budget.current_request_chars,
            TruncationSide::Head,
        );
        report.push(PromptBudgetReport {
            section: "Current request".to_string(),
            chars: char_count(&current_request),
            max_chars: self.budget.current_request_chars,
            truncated: current_request != self.user_message,
        });
        sections.push(format!("[Current request]\n{current_request}"));

        Ok(PromptContext {
            prompt: format!(
                "{}\n\nUse the saved session context only as background. Do not repeat old work unless the current request asks for it.",
                sections.join("\n\n")
            ),
            budget_report: report,
        })
    }

    fn stable_prefix(&self) -> String {
        format!(
            "[Stable prefix]\nYou are the KKcode `{}` agent. Do not introduce yourself as the underlying model name.\n\n[Agent role]\n{}\n\n[Tool policy]\nOnly request tools when they are needed. If a tool is needed, emit a final fenced kkcode-tool JSON block exactly once.\nAvailable tools:\n{}\n\n[Skill manifest]\n{}\n\n[Workspace]\n{}",
            self.agent_label,
            self.role_prompt.trim(),
            format_allowed_tools(self.allowed_tools),
            format_skill_manifest(self.skills),
            self.workspace.display()
        )
    }
}

pub fn compile_agent_prompt(
    workspace: &Path,
    session_id: &str,
    agent_label: &str,
    role_prompt: &str,
    user_message: &str,
) -> Result<String> {
    Ok(PromptContextBuilder::new(
        workspace,
        session_id,
        agent_label,
        role_prompt,
        user_message,
    )
    .build()?
    .prompt)
}

pub fn compile_agent_prompt_for_agent(
    workspace: &Path,
    session_id: &str,
    agent: &AgentProfile,
    role_prompt: &str,
    user_message: &str,
) -> Result<PromptContext> {
    PromptContextBuilder::new(
        workspace,
        session_id,
        &agent.label,
        role_prompt,
        user_message,
    )
    .skills(&agent.skills)
    .allowed_tools(&agent.allowed_tools)
    .build()
}

pub fn compile_agent_prompt_for_run(
    workspace: &Path,
    session_id: &str,
    agent: &AgentProfile,
    role_prompt: &str,
    user_message: &str,
    resolved: &ResolvedCapabilities,
    attachments: &[AttachmentPreview],
    options: &ComposerOptions,
) -> Result<PromptContext> {
    PromptContextBuilder::new(
        workspace,
        session_id,
        &agent.label,
        role_prompt,
        user_message,
    )
    .skills(&resolved.skills)
    .allowed_tools(&resolved.tools)
    .extra_section(
        "Composer options",
        format_composer_options(options, resolved),
    )
    .extra_section("Attachments", format_attachments(attachments))
    .build()
}

pub fn record_turn_memory(
    workspace: &Path,
    session_id: &str,
    agent_label: &str,
    user_message: &str,
    assistant_response: &str,
) -> Result<()> {
    record_run_memory(RunMemoryRecord {
        workspace,
        session_id,
        run_id: "legacy",
        agent_label,
        model_label: "unknown",
        user_message,
        assistant_response,
        status: "done",
        files: &[],
        error: None,
    })
}

pub struct RunMemoryRecord<'a> {
    pub workspace: &'a Path,
    pub session_id: &'a str,
    pub run_id: &'a str,
    pub agent_label: &'a str,
    pub model_label: &'a str,
    pub user_message: &'a str,
    pub assistant_response: &'a str,
    pub status: &'a str,
    pub files: &'a [String],
    pub error: Option<&'a str>,
}

pub fn record_run_memory(record: RunMemoryRecord<'_>) -> Result<()> {
    let store = ConversationSessionStore::new(record.workspace.to_path_buf())?;
    let now = Utc::now();
    let prompt_summary = compact_text(record.user_message, USER_SNIPPET_CHARS);
    let response_summary = compact_text(record.assistant_response, RESPONSE_SNIPPET_CHARS);

    store.append_episode(
        record.session_id,
        EpisodeEntry {
            run_id: record.run_id.to_string(),
            agent: record.agent_label.to_string(),
            model: record.model_label.to_string(),
            prompt_summary: prompt_summary.clone(),
            response_summary: response_summary.clone(),
            status: record.status.to_string(),
            files: record.files.to_vec(),
            error: record.error.map(str::to_string),
            created_at: now,
            updated_at: now,
        },
    )?;

    let mut state = store.read_session_state(record.session_id)?;
    state.recent_results.push(format!(
        "{} / {} / {}: {} => {}",
        record.agent_label, record.model_label, record.status, prompt_summary, response_summary
    ));
    if state.recent_results.len() > RECENT_RESULTS_LIMIT {
        state.recent_results = state
            .recent_results
            .split_off(state.recent_results.len() - RECENT_RESULTS_LIMIT);
    }
    state.updated_at = Some(now);
    store.save_session_state(record.session_id, &state)?;
    Ok(())
}

fn format_allowed_tools(tools: &[String]) -> String {
    if tools.is_empty() {
        return "- none declared".to_string();
    }
    tools
        .iter()
        .map(|tool| format!("- {tool}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_skill_manifest(skills: &[String]) -> String {
    if skills.is_empty() {
        return "- none".to_string();
    }
    skills
        .iter()
        .map(|skill| format!("- id: {skill}, hash: {}", short_hash(skill)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_composer_options(options: &ComposerOptions, resolved: &ResolvedCapabilities) -> String {
    let selected_capabilities = if resolved.capability_ids.is_empty() {
        "none".to_string()
    } else {
        resolved.capability_ids.join(", ")
    };
    let requested_capabilities = if options.capability_ids.is_empty() {
        "none".to_string()
    } else {
        options.capability_ids.join(", ")
    };
    format!(
        "plan_mode: {}\npermission_mode: {}\neffort: {}\nrequested_capabilities: {}\nresolved_capabilities: {}",
        resolved.plan_mode,
        resolved.permission_mode,
        resolved.effort,
        requested_capabilities,
        selected_capabilities
    )
}

fn format_attachments(attachments: &[AttachmentPreview]) -> String {
    if attachments.is_empty() {
        return String::new();
    }

    attachments
        .iter()
        .map(|preview| {
            let attachment = &preview.attachment;
            let location = attachment
                .workspace_path
                .as_ref()
                .or(attachment.stored_path.as_ref())
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_else(|| "<unknown>".to_string());
            let text = preview
                .text_preview
                .as_deref()
                .map(|value| format!("\npreview:\n{}", compact_text(value, 1_200)))
                .unwrap_or_default();
            format!(
                "- id={} kind={} source={} name={} mime={} size={} path={}{}",
                attachment.id,
                attachment.kind,
                attachment.source,
                attachment.display_name,
                attachment.mime,
                attachment.size,
                location,
                text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn short_hash(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    let digest = hasher.finalize();
    digest[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

fn format_session_state(state: &SessionState) -> String {
    let mut lines = Vec::new();
    if let Some(project_profile) = state.project_profile.as_deref() {
        lines.push(format!("project_profile: {project_profile}"));
    }
    push_list(&mut lines, "user_preferences", &state.user_preferences);
    push_list(&mut lines, "active_goals", &state.active_goals);
    push_list(&mut lines, "stable_facts", &state.stable_facts);
    push_list(&mut lines, "open_questions", &state.open_questions);
    push_list(&mut lines, "recent_results", &state.recent_results);
    lines.join("\n")
}

fn push_list(lines: &mut Vec<String>, label: &str, values: &[String]) {
    if values.is_empty() {
        return;
    }
    lines.push(format!("{label}:"));
    for value in values {
        lines.push(format!("- {}", compact_text(value, 500)));
    }
}

fn format_recent_episodes(entries: &[EpisodeEntry]) -> String {
    let mut recent = entries
        .iter()
        .rev()
        .take(EPISODE_HISTORY_LIMIT)
        .collect::<Vec<_>>();
    recent.reverse();
    recent
        .into_iter()
        .map(|entry| {
            let files = if entry.files.is_empty() {
                String::new()
            } else {
                format!(" files={}", entry.files.join(", "))
            };
            let error = entry
                .error
                .as_deref()
                .map(|error| format!(" error={}", compact_text(error, 300)))
                .unwrap_or_default();
            format!(
                "- run={} status={} agent={} model={} prompt={} result={}{}{}",
                entry.run_id,
                entry.status,
                entry.agent,
                entry.model,
                compact_text(&entry.prompt_summary, 250),
                compact_text(&entry.response_summary, 400),
                files,
                error
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn recent_transcript_section(
    store: &ConversationSessionStore,
    session_id: &str,
    current_request: &str,
) -> Result<String> {
    let mut entries = store.read_transcript(session_id)?;
    if entries
        .last()
        .is_some_and(|entry| entry.role == "user" && entry.content == current_request)
    {
        entries.pop();
    }

    let recent = entries
        .into_iter()
        .rev()
        .take(RECENT_TRANSCRIPT_ENTRIES)
        .collect::<Vec<TranscriptEntry>>()
        .into_iter()
        .rev()
        .map(|entry| {
            let owner = [entry.agent, entry.model]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" / ");
            let meta = if owner.is_empty() {
                String::new()
            } else {
                format!(" ({owner})")
            };
            format!(
                "{}{}: {}",
                entry.role,
                meta,
                compact_text(&entry.content, 700)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    Ok(recent)
}

fn migration_memory_section(
    store: &ConversationSessionStore,
    session_id: &str,
    agent: &str,
) -> Result<String> {
    let files = [
        session_summary_path(store, session_id),
        shared_memory_path(store, session_id),
        agent_memory_path(store, session_id, agent),
    ];
    let mut content = Vec::new();
    for path in files {
        if path.exists() {
            content.push(fs::read_to_string(path)?);
        }
    }
    Ok(content.join("\n\n"))
}

fn push_budgeted_section(
    sections: &mut Vec<String>,
    report: &mut Vec<PromptBudgetReport>,
    title: &str,
    content: &str,
    max_chars: usize,
    keep_tail: bool,
) {
    if content.trim().is_empty() {
        return;
    }
    let side = if keep_tail {
        TruncationSide::Tail
    } else {
        TruncationSide::Head
    };
    let trimmed = limit_with_marker(content, max_chars, side);
    report.push(PromptBudgetReport {
        section: title.to_string(),
        chars: char_count(&trimmed),
        max_chars,
        truncated: trimmed != content,
    });
    sections.push(format!("[{title}]\n{trimmed}"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TruncationSide {
    Head,
    Tail,
}

fn limit_with_marker(text: &str, max_chars: usize, side: TruncationSide) -> String {
    if char_count(text) <= max_chars {
        return text.to_string();
    }
    let marker = "\n[...truncated...]\n";
    let keep = max_chars.saturating_sub(char_count(marker)).max(1);
    match side {
        TruncationSide::Head => {
            let kept = text.chars().take(keep).collect::<String>();
            format!("{kept}{marker}")
        }
        TruncationSide::Tail => {
            let len = char_count(text);
            let kept = text
                .chars()
                .skip(len.saturating_sub(keep))
                .collect::<String>();
            format!("{marker}{kept}")
        }
    }
}

fn session_summary_path(store: &ConversationSessionStore, session_id: &str) -> PathBuf {
    store.memory_dir(session_id).join("session_summary.md")
}

fn shared_memory_path(store: &ConversationSessionStore, session_id: &str) -> PathBuf {
    store.memory_dir(session_id).join("shared.md")
}

fn agent_memory_path(store: &ConversationSessionStore, session_id: &str, agent: &str) -> PathBuf {
    store
        .memory_dir(session_id)
        .join(format!("{}.md", sanitize_memory_name(agent)))
}

fn sanitize_memory_name(value: &str) -> String {
    let mut output = String::new();
    let mut last_dash = false;

    for ch in value.trim().chars() {
        if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
            output.push(ch);
            last_dash = false;
        } else if !last_dash {
            output.push('-');
            last_dash = true;
        }
    }

    let output = output.trim_matches(['-', '_']).to_string();
    if output.is_empty() {
        "default".to_string()
    } else {
        output
    }
}

fn compact_text(text: &str, max_chars: usize) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    limit_with_marker(&normalized, max_chars, TruncationSide::Head)
}

fn char_count(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::TranscriptEntry;

    #[test]
    fn prompt_builder_uses_budgeted_sections_and_skips_current_user_duplicate() {
        let temp = tempfile::tempdir().unwrap();
        let store = ConversationSessionStore::new(temp.path()).unwrap();
        let session = store
            .create("test", Some("general".to_string()), None)
            .unwrap();
        store
            .append_transcript(
                &session.id,
                TranscriptEntry {
                    role: "user".to_string(),
                    content: "old request".to_string(),
                    agent: Some("general".to_string()),
                    model: Some("codex".to_string()),
                    run_id: Some("run-old".to_string()),
                    created_at: Utc::now(),
                },
            )
            .unwrap();
        store
            .append_transcript(
                &session.id,
                TranscriptEntry {
                    role: "user".to_string(),
                    content: "current request".to_string(),
                    agent: Some("general".to_string()),
                    model: Some("codex".to_string()),
                    run_id: Some("run-current".to_string()),
                    created_at: Utc::now(),
                },
            )
            .unwrap();

        let prompt = PromptContextBuilder::new(
            temp.path(),
            &session.id,
            "General",
            "Role",
            "current request",
        )
        .budget(PromptBudget {
            recent_transcript_chars: 500,
            ..PromptBudget::default()
        })
        .build()
        .unwrap()
        .prompt;

        assert!(prompt.contains("old request"));
        assert!(!prompt.contains("user (general / codex): current request"));
    }

    #[test]
    fn record_run_memory_updates_state_and_episode() {
        let temp = tempfile::tempdir().unwrap();
        let store = ConversationSessionStore::new(temp.path()).unwrap();
        let session = store
            .create("test", Some("general".to_string()), None)
            .unwrap();

        record_run_memory(RunMemoryRecord {
            workspace: temp.path(),
            session_id: &session.id,
            run_id: "run-a",
            agent_label: "General",
            model_label: "Codex",
            user_message: "please do work",
            assistant_response: "done",
            status: "done",
            files: &["README.md".to_string()],
            error: None,
        })
        .unwrap();

        assert_eq!(store.read_episodes(&session.id).unwrap().len(), 1);
        assert_eq!(
            store
                .read_session_state(&session.id)
                .unwrap()
                .recent_results
                .len(),
            1
        );
    }
}
