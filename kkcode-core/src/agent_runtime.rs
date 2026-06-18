use crate::agents::{find_agent, AgentProfile};
use crate::attachments::AttachmentStore;
use crate::capabilities::{CapabilityRegistry, ResolvedCapabilities};
use crate::checkpoint;
use crate::composer::ComposerOptions;
use crate::events::{CoreEvent, EventEmitter, EventSink};
use crate::memory::{self, RunMemoryRecord};
use crate::model_client::{execute_model, truncate_chars, ModelInvocation, ModelProvider};
use crate::permissions::PermissionMode;
use crate::sessions::{ConversationSessionStore, PersistedRunEvent, TranscriptEntry};
use crate::storage::load_workspace_settings;
use crate::tool_gateway::{ToolCall, ToolGateway};
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use uuid::Uuid;

const MAX_AGENT_TOOL_ROUNDS: usize = 3;
const MAX_AGENT_TOOL_CALLS: usize = 12;
const MAX_REPEATED_TOOL_CALLS: usize = 2;
const MAX_TOOL_OUTPUT_CHARS: usize = 24_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRuntimeRequest {
    pub workspace: PathBuf,
    pub session_id: String,
    pub run_id: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub composer_options: ComposerOptions,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRuntimeResponse {
    pub content: String,
    pub agent: String,
    pub model: String,
}

#[derive(Debug, Deserialize)]
struct ToolCallPlan {
    #[serde(default)]
    calls: Vec<ToolCallRequest>,
}

#[derive(Debug, Deserialize)]
struct ToolCallRequest {
    tool: String,
    #[serde(default)]
    arguments: Value,
}

#[derive(Debug, Clone)]
struct HarnessLoopBudget {
    max_rounds: usize,
    max_tool_calls: usize,
    max_repeated_tool_calls: usize,
}

impl Default for HarnessLoopBudget {
    fn default() -> Self {
        Self {
            max_rounds: MAX_AGENT_TOOL_ROUNDS,
            max_tool_calls: MAX_AGENT_TOOL_CALLS,
            max_repeated_tool_calls: MAX_REPEATED_TOOL_CALLS,
        }
    }
}

#[derive(Debug)]
struct HarnessLoopState {
    budget: HarnessLoopBudget,
    used_tool_calls: usize,
    seen_tool_calls: HashMap<String, usize>,
}

impl HarnessLoopState {
    fn new(budget: HarnessLoopBudget) -> Self {
        Self {
            budget,
            used_tool_calls: 0,
            seen_tool_calls: HashMap::new(),
        }
    }

    fn reserve_tool_calls(&mut self, signatures: &[String]) -> Option<HarnessStopReason> {
        if self.used_tool_calls + signatures.len() > self.budget.max_tool_calls {
            return Some(HarnessStopReason::MaxToolCalls {
                used: self.used_tool_calls,
                requested: signatures.len(),
                max: self.budget.max_tool_calls,
            });
        }

        for signature in signatures {
            let seen = self.seen_tool_calls.get(signature).copied().unwrap_or(0);
            if seen >= self.budget.max_repeated_tool_calls {
                return Some(HarnessStopReason::RepeatedToolCall {
                    signature: signature.clone(),
                    max: self.budget.max_repeated_tool_calls,
                });
            }
        }

        self.used_tool_calls += signatures.len();
        for signature in signatures {
            *self.seen_tool_calls.entry(signature.clone()).or_insert(0) += 1;
        }
        None
    }
}

#[derive(Debug)]
enum HarnessStopReason {
    MaxRounds {
        max: usize,
    },
    MaxToolCalls {
        used: usize,
        requested: usize,
        max: usize,
    },
    RepeatedToolCall {
        signature: String,
        max: usize,
    },
}

impl HarnessStopReason {
    fn message(&self) -> String {
        match self {
            Self::MaxRounds { max } => {
                format!("Tool loop stopped after the maximum {max} rounds.")
            }
            Self::MaxToolCalls {
                used,
                requested,
                max,
            } => format!(
                "Tool loop stopped because the call budget was exceeded. used={used}, requested={requested}, max={max}."
            ),
            Self::RepeatedToolCall { signature, max } => format!(
                "Tool loop stopped because the same tool call repeated more than {max} times: {signature}"
            ),
        }
    }
}

pub struct AgentRuntime;

impl AgentRuntime {
    pub fn run(
        request: AgentRuntimeRequest,
        events: &EventEmitter,
    ) -> Result<AgentRuntimeResponse> {
        let settings = load_workspace_settings(&request.workspace)?;
        let agent = find_agent(
            request
                .agent
                .as_deref()
                .or(settings.default_agent.as_deref()),
        );
        let model = request
            .model
            .as_deref()
            .or(settings.default_model.as_deref())
            .or(Some(agent.default_model.as_str()));
        let provider = ModelProvider::parse(model);
        let model_label = provider.label();
        let run_id = request
            .run_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let store = ConversationSessionStore::new(request.workspace.clone())?;
        let registry = CapabilityRegistry::load(&request.workspace)?;
        let resolved_capabilities =
            registry.resolve(&agent, &request.composer_options, &settings.permission_mode);
        let permission_mode = PermissionMode::parse(&resolved_capabilities.permission_mode);
        let invocation = ModelInvocation {
            permission_mode,
            plan_mode: resolved_capabilities.plan_mode,
            // User-granted directories outside the workspace (see directory
            // access approvals) are surfaced to the CLI via --add-dir.
            extra_dirs: settings.granted_dirs.clone(),
        };
        let attachment_store = AttachmentStore::new(&request.workspace, &request.session_id)?;
        let attachment_previews =
            attachment_store.previews(&request.composer_options.attachment_ids)?;
        let run_events = EventEmitter::new(Arc::new(PersistingRunEventSink::new(
            events.clone(),
            request.workspace.clone(),
            request.session_id.clone(),
            run_id.clone(),
        )));

        run_events.emit(CoreEvent::AgentStarted {
            session_id: request.session_id.clone(),
            agent: agent.label.clone(),
            model: model_label.clone(),
        });

        // Reversibility safety net: snapshot the workspace before a run that may
        // modify files. Best-effort — never block a run on checkpointing.
        if !resolved_capabilities.plan_mode {
            if let Err(error) = checkpoint::create(&request.workspace, &run_id) {
                run_events.emit(CoreEvent::TaskProgress {
                    task_id: run_id.clone(),
                    message: format!("checkpoint skipped: {error}"),
                });
            }
        }

        store.append_transcript(
            &request.session_id,
            TranscriptEntry {
                role: "user".to_string(),
                content: request.content.clone(),
                agent: Some(agent.id.clone()),
                model: Some(model_label.clone()),
                run_id: Some(run_id.clone()),
                created_at: Utc::now(),
            },
        )?;

        // Agentic CLIs (claude/codex/gemini) run their OWN native tool loop, so
        // KKcode must not also inject its `kkcode-tool` protocol — that second
        // harness conflicts with the CLI's tools. Only raw/local providers
        // (`Custom`) drive KKcode's ToolGateway.
        let uses_native_tools = provider.runs_own_agent_loop();
        let role_prompt = if uses_native_tools {
            agent.role_prompt.clone()
        } else {
            build_role_prompt(&agent, &resolved_capabilities.tools)
        };
        let compiled_prompt = memory::compile_agent_prompt_for_run(
            &request.workspace,
            &request.session_id,
            &agent,
            &role_prompt,
            &request.content,
            &resolved_capabilities,
            &attachment_previews,
            &request.composer_options,
        )?;

        let initial_response = match execute_model(
            &provider,
            &request.workspace,
            &compiled_prompt.prompt,
            &invocation,
            &run_events,
        ) {
            Ok(response) => response,
            Err(error) => {
                finish_failed_run(
                    &store,
                    &request,
                    &run_id,
                    &agent,
                    &model_label,
                    &run_events,
                    &error.to_string(),
                )?;
                return Err(error);
            }
        };

        let response = if uses_native_tools {
            // The CLI already executed its own tools and returned a final
            // answer; strip any stray tool block defensively and use it as-is.
            strip_tool_blocks(&initial_response)
        } else {
            match run_tool_loop(
                &request.workspace,
                &resolved_capabilities,
                permission_mode,
                &invocation,
                &provider,
                initial_response,
                &run_events,
            ) {
                Ok(response) => response,
                Err(error) => {
                    finish_failed_run(
                        &store,
                        &request,
                        &run_id,
                        &agent,
                        &model_label,
                        &run_events,
                        &error.to_string(),
                    )?;
                    return Err(error);
                }
            }
        };

        store.append_transcript(
            &request.session_id,
            TranscriptEntry {
                role: "assistant".to_string(),
                content: response.clone(),
                agent: Some(agent.id.clone()),
                model: Some(model_label.clone()),
                run_id: Some(run_id.clone()),
                created_at: Utc::now(),
            },
        )?;

        run_events.emit(CoreEvent::TaskCompleted {
            task_id: run_id.clone(),
            summary: "에이전트 응답이 완료되었습니다.".to_string(),
        });

        let files = collect_run_files(&store, &request.session_id, &run_id)?;
        memory::record_run_memory(RunMemoryRecord {
            workspace: &request.workspace,
            session_id: &request.session_id,
            run_id: &run_id,
            agent_label: &agent.label,
            model_label: &model_label,
            user_message: &request.content,
            assistant_response: &response,
            status: "done",
            files: &files,
            error: None,
        })?;

        run_events.emit(CoreEvent::AgentMessage {
            session_id: request.session_id.clone(),
            agent: agent.label.clone(),
            content: response.clone(),
        });

        Ok(AgentRuntimeResponse {
            content: response,
            agent: agent.label,
            model: model_label,
        })
    }
}

struct PersistingRunEventSink {
    downstream: EventEmitter,
    workspace: PathBuf,
    session_id: String,
    run_id: String,
    sequence: AtomicU64,
}

impl PersistingRunEventSink {
    fn new(
        downstream: EventEmitter,
        workspace: PathBuf,
        session_id: String,
        run_id: String,
    ) -> Self {
        Self {
            downstream,
            workspace,
            session_id,
            run_id,
            sequence: AtomicU64::new(0),
        }
    }
}

impl EventSink for PersistingRunEventSink {
    fn emit(&self, event: CoreEvent) {
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(persisted) = persistable_event(&self.run_id, sequence, &event) {
            if let Ok(store) = ConversationSessionStore::new(self.workspace.clone()) {
                let _ = store.append_run_event(&self.session_id, persisted);
            }
        }
        self.downstream.emit(event);
    }
}

fn persistable_event(run_id: &str, sequence: u64, event: &CoreEvent) -> Option<PersistedRunEvent> {
    let (kind, phase, status, title, detail, files) = match event {
        CoreEvent::WorkspaceOpened { .. } | CoreEvent::AgentMessage { .. } => return None,
        CoreEvent::CommandOutput { .. } => return None,
        CoreEvent::AgentStarted { agent, model, .. } => (
            "request",
            "agent_started",
            "done",
            "Agent ready",
            format!("{agent} / {model}"),
            Vec::new(),
        ),
        CoreEvent::TaskStarted { title, agent, .. } => (
            "request",
            "task_started",
            "active",
            title.as_str(),
            format!("agent={agent}"),
            Vec::new(),
        ),
        CoreEvent::TaskProgress { message, .. } => (
            "request",
            "task_progress",
            "active",
            "Progress",
            message.clone(),
            Vec::new(),
        ),
        CoreEvent::TaskCompleted { summary, .. } => (
            "complete",
            "task_completed",
            "done",
            "Task completed",
            summary.clone(),
            Vec::new(),
        ),
        CoreEvent::TaskFailed { error, .. } => (
            "error",
            "task_failed",
            "failed",
            "Task failed",
            error.clone(),
            Vec::new(),
        ),
        CoreEvent::FileChanged { path, kind } => (
            "file",
            "file_changed",
            "done",
            "File changed",
            format!("{kind}: {path}"),
            vec![path.clone()],
        ),
        CoreEvent::PatchProposed {
            approval_id,
            summary,
        } => (
            "file",
            "patch_proposed",
            "active",
            "Patch proposed",
            format!("{approval_id}: {summary}"),
            Vec::new(),
        ),
        CoreEvent::ApprovalRequired {
            approval_id,
            risk,
            summary,
        } => (
            "check",
            "approval_required",
            "active",
            "Approval required",
            format!("{approval_id} / risk={risk}: {summary}"),
            Vec::new(),
        ),
        CoreEvent::ApprovalResolved {
            approval_id,
            decision,
        } => (
            "check",
            "approval_resolved",
            "done",
            "Approval resolved",
            format!("{approval_id}: {decision}"),
            Vec::new(),
        ),
        CoreEvent::CommandStarted { command, .. } => (
            "command",
            "command_started",
            "active",
            "Command started",
            command.clone(),
            Vec::new(),
        ),
        CoreEvent::CommandFinished { exit_code, .. } => (
            "command",
            "command_finished",
            "done",
            "Command finished",
            format!(
                "exit={}",
                exit_code.map_or("unknown".to_string(), |code| code.to_string())
            ),
            Vec::new(),
        ),
        CoreEvent::ToolCallRequested { tool, summary, .. } => (
            "tool",
            "tool_call_requested",
            "active",
            "Tool requested",
            format!("{tool}: {summary}"),
            Vec::new(),
        ),
        CoreEvent::ToolCallCompleted { result_summary, .. } => (
            "tool",
            "tool_call_completed",
            "done",
            "Tool completed",
            result_summary.clone(),
            Vec::new(),
        ),
        CoreEvent::GitOperationStarted { operation, .. } => (
            "command",
            "git_operation_started",
            "active",
            "Git operation started",
            operation.clone(),
            Vec::new(),
        ),
        CoreEvent::GitOperationCompleted { summary, .. } => (
            "command",
            "git_operation_completed",
            "done",
            "Git operation completed",
            summary.clone(),
            Vec::new(),
        ),
        CoreEvent::GitOperationFailed { error, .. } => (
            "error",
            "git_operation_failed",
            "failed",
            "Git operation failed",
            error.clone(),
            Vec::new(),
        ),
    };

    Some(PersistedRunEvent {
        run_id: run_id.to_string(),
        sequence,
        kind: kind.to_string(),
        phase: phase.to_string(),
        status: status.to_string(),
        title: title.to_string(),
        detail,
        files,
        raw_type: Some(phase.to_string()),
        created_at: Utc::now(),
    })
}

fn finish_failed_run(
    store: &ConversationSessionStore,
    request: &AgentRuntimeRequest,
    run_id: &str,
    agent: &AgentProfile,
    model_label: &str,
    events: &EventEmitter,
    error: &str,
) -> Result<()> {
    events.emit(CoreEvent::TaskFailed {
        task_id: run_id.to_string(),
        error: error.to_string(),
    });
    append_failed_assistant_turn(
        store,
        &request.session_id,
        Some(run_id.to_string()),
        &agent.id,
        model_label,
        error,
    )?;
    let files = collect_run_files(store, &request.session_id, run_id)?;
    memory::record_run_memory(RunMemoryRecord {
        workspace: &request.workspace,
        session_id: &request.session_id,
        run_id,
        agent_label: &agent.label,
        model_label,
        user_message: &request.content,
        assistant_response: error,
        status: "failed",
        files: &files,
        error: Some(error),
    })?;
    Ok(())
}

fn append_failed_assistant_turn(
    store: &ConversationSessionStore,
    session_id: &str,
    run_id: Option<String>,
    agent_id: &str,
    model_label: &str,
    error: &str,
) -> Result<()> {
    store.append_transcript(
        session_id,
        TranscriptEntry {
            role: "assistant".to_string(),
            content: format!("KKcode Core execution failed: {error}"),
            agent: Some(agent_id.to_string()),
            model: Some(model_label.to_string()),
            run_id,
            created_at: Utc::now(),
        },
    )
}

fn build_role_prompt(agent: &AgentProfile, allowed_tools: &[String]) -> String {
    format!(
        "{}\n\n[Tool use policy]\nWhen a tool is required, end the response with a single JSON block in this format:\n\n```kkcode-tool\n{{\"calls\":[{{\"tool\":\"workspace.read_file\",\"arguments\":{{\"path\":\"README.md\"}}}}]}}\n```\n\nDo not emit a tool block if you can answer or plan safely without tools.\nAvailable tools:\n{}",
        agent.role_prompt,
        allowed_tools
            .iter()
            .map(|tool| format!("- {tool}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

fn run_tool_loop(
    workspace: &Path,
    capabilities: &ResolvedCapabilities,
    permission_mode: PermissionMode,
    invocation: &ModelInvocation,
    provider: &ModelProvider,
    mut response: String,
    events: &EventEmitter,
) -> Result<String> {
    let mut loop_state = HarnessLoopState::new(HarnessLoopBudget::default());

    for round in 0..loop_state.budget.max_rounds {
        let Some(plan) = extract_tool_plan(&response) else {
            return Ok(strip_tool_blocks(&response));
        };

        let visible_response = strip_tool_blocks(&response);
        let signatures = plan
            .calls
            .iter()
            .map(|call| tool_signature(&call.tool, &call.arguments))
            .collect::<Vec<_>>();
        if let Some(reason) = loop_state.reserve_tool_calls(&signatures) {
            return Ok(append_harness_stop_note(
                &visible_response,
                &reason.message(),
            ));
        }

        let tool_result =
            execute_tool_plan(workspace, capabilities, permission_mode, &plan, events)?;
        let follow_up = format!(
            "[Previous answer]\n{}\n\n[Tool results]\n{}\n\nUse the tool results to write the final answer. Request another tool only if it is strictly required.",
            visible_response.trim(),
            truncate_chars(&tool_result, MAX_TOOL_OUTPUT_CHARS)
        );
        response = execute_model(provider, workspace, &follow_up, invocation, events)?;

        if round + 1 == loop_state.budget.max_rounds {
            let reason = HarnessStopReason::MaxRounds {
                max: loop_state.budget.max_rounds,
            };
            return Ok(append_harness_stop_note(
                &strip_tool_blocks(&response),
                &reason.message(),
            ));
        }
    }

    Ok(strip_tool_blocks(&response))
}

fn execute_tool_plan(
    workspace: &Path,
    capabilities: &ResolvedCapabilities,
    permission_mode: PermissionMode,
    plan: &ToolCallPlan,
    events: &EventEmitter,
) -> Result<String> {
    let mut output = String::from("[KKcode tool results]\n");
    let gateway = ToolGateway::new(
        workspace,
        permission_mode,
        capabilities.plan_mode,
        capabilities,
        events,
    );
    for call in &plan.calls {
        let receipt = gateway.execute(&ToolCall {
            tool: call.tool.clone(),
            arguments: call.arguments.clone(),
        });

        output.push_str(&format!("\n## {}\n", call.tool));
        output.push_str(&serde_json::to_string_pretty(&receipt)?);
        output.push('\n');
    }
    Ok(output)
}

fn collect_run_files(
    store: &ConversationSessionStore,
    session_id: &str,
    run_id: &str,
) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for event in store.read_run_events_for_run(session_id, run_id)? {
        for file in event.files {
            if seen.insert(file.clone()) {
                files.push(file);
            }
        }
    }
    Ok(files)
}

fn extract_tool_plan(text: &str) -> Option<ToolCallPlan> {
    for block in fenced_blocks(text, "kkcode-tool") {
        if let Ok(plan) = serde_json::from_str::<ToolCallPlan>(&block) {
            if !plan.calls.is_empty() {
                return Some(plan);
            }
        }
    }
    None
}

fn fenced_blocks(text: &str, language: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let start_marker = format!("```{language}");
    let mut rest = text;

    while let Some(start) = rest.find(&start_marker) {
        let after_start = &rest[start + start_marker.len()..];
        let after_newline = after_start.strip_prefix('\n').unwrap_or(after_start);
        if let Some(end) = after_newline.find("```") {
            blocks.push(after_newline[..end].trim().to_string());
            rest = &after_newline[end + 3..];
        } else {
            break;
        }
    }

    blocks
}

fn strip_tool_blocks(text: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    let marker = "```kkcode-tool";

    while let Some(start) = rest.find(marker) {
        output.push_str(&rest[..start]);
        let after_start = &rest[start + marker.len()..];
        if let Some(end) = after_start.find("```") {
            rest = &after_start[end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    output.push_str(rest);
    output.trim().to_string()
}

fn tool_signature(tool: &str, arguments: &Value) -> String {
    let arguments =
        serde_json::to_string(arguments).unwrap_or_else(|_| "<invalid-json>".to_string());
    format!("{tool}:{arguments}")
}

fn append_harness_stop_note(response: &str, message: &str) -> String {
    let response = response.trim();
    if response.is_empty() {
        format!("[Harness stopped]\n{message}")
    } else {
        format!("{response}\n\n[Harness stopped]\n{message}")
    }
}
