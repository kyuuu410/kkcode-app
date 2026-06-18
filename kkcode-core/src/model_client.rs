use crate::events::{CoreEvent, EventEmitter};
use crate::permissions::PermissionMode;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

const MAX_EVENT_SUMMARY_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelProvider {
    Codex,
    Claude,
    Gemini,
    Custom(String),
}

impl ModelProvider {
    pub fn parse(value: Option<&str>) -> Self {
        let trimmed = value.unwrap_or("codex").trim();
        match trimmed.to_lowercase().as_str() {
            "claude" => Self::Claude,
            "gemini" => Self::Gemini,
            "codex" | "" => Self::Codex,
            _ => Self::Custom(trimmed.to_string()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Codex => "codex".to_string(),
            Self::Claude => "claude".to_string(),
            Self::Gemini => "gemini".to_string(),
            Self::Custom(value) => value.clone(),
        }
    }

    /// Whether this provider is a full agentic CLI that runs its OWN tool loop
    /// (file edits, shell, MCP) internally. For these, KKcode must NOT also run
    /// its `kkcode-tool` harness — that would be a conflicting second harness.
    /// Only raw/local providers (`Custom`) rely on KKcode's `ToolGateway`.
    pub fn runs_own_agent_loop(&self) -> bool {
        matches!(self, Self::Codex | Self::Claude | Self::Gemini)
    }
}

/// How KKcode's permission posture should be projected onto the underlying
/// agent CLI. This replaces the old blanket `--dangerously-*` bypass: each run
/// is now constrained by the session's permission mode and plan flag.
#[derive(Debug, Clone)]
pub struct ModelInvocation {
    pub permission_mode: PermissionMode,
    pub plan_mode: bool,
    /// Extra directories (outside the workspace) the user has granted, surfaced
    /// to the CLI so it may read/write there.
    pub extra_dirs: Vec<PathBuf>,
}

impl Default for ModelInvocation {
    fn default() -> Self {
        Self {
            permission_mode: PermissionMode::Balanced,
            plan_mode: false,
            extra_dirs: Vec::new(),
        }
    }
}

/// Raw result of streaming a model CLI subprocess.
struct CliOutput {
    stdout: String,
    stderr: String,
    code: Option<i32>,
}

/// Cross-line state kept while parsing a single streamed run. Used to defer
/// `FileChanged` until the edit's `tool_result` actually confirms success.
#[derive(Default)]
struct StreamState {
    /// tool_use_id -> target file path, for edit tools awaiting their result.
    pending_edits: HashMap<String, String>,
}

pub fn execute_model(
    provider: &ModelProvider,
    workspace: &Path,
    prompt: &str,
    invocation: &ModelInvocation,
    events: &EventEmitter,
) -> Result<String> {
    let (program, args) = command_for_provider(provider, invocation);
    let output = run_cli_streaming(provider, &program, &args, workspace, prompt, events)?;

    // The full stdout was accumulated while streaming live events. Extract the
    // final assistant message structurally (same parser the unit tests cover).
    let parsed = match provider {
        ModelProvider::Claude => extract_claude_result(&output.stdout),
        ModelProvider::Codex => extract_codex_message(&output.stdout).map(|text| (text, false)),
        _ => {
            let trimmed = output.stdout.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some((trimmed.to_string(), false))
            }
        }
    };

    match parsed {
        Some((_, true)) => Err(anyhow!(
            "model CLI reported an error: {} {:?}\n{}",
            program,
            args,
            truncate_chars(
                &combine_process_output(&output.stdout, &output.stderr),
                2_000
            )
        )),
        Some((text, false)) if !text.trim().is_empty() => Ok(text),
        _ => Err(anyhow!(
            "model CLI returned no parseable response: {} {:?} (exit={})\n{}",
            program,
            args,
            output
                .code
                .map_or_else(|| "unknown".to_string(), |code| code.to_string()),
            truncate_chars(
                &combine_process_output(&output.stdout, &output.stderr),
                2_000
            )
        )),
    }
    // Note: process exit code is intentionally not a hard gate. Agentic CLIs may
    // exit non-zero yet still emit a usable final message (and vice versa), so
    // the structured parse above is what decides success.
}

fn command_for_provider(
    provider: &ModelProvider,
    invocation: &ModelInvocation,
) -> (String, Vec<String>) {
    match provider {
        ModelProvider::Codex => build_cli_command(
            "codex",
            &["codex.exe", "codex.cmd", "codex.bat", "codex.ps1", "codex"],
            {
                let mut args = vec![
                    "exec".to_string(),
                    // Structured JSONL events instead of free-form prose.
                    "--json".to_string(),
                    "--skip-git-repo-check".to_string(),
                    // Sandbox scope derived from the session permission mode
                    // rather than an always-on bypass.
                    "-s".to_string(),
                    codex_sandbox(invocation).to_string(),
                ];
                args.extend(repeated_flag_dirs("--add-dir", &invocation.extra_dirs));
                args.push("-".to_string());
                args
            },
        ),
        ModelProvider::Claude => build_cli_command(
            "claude",
            &[
                "claude.exe",
                "claude.cmd",
                "claude.bat",
                "claude.ps1",
                "claude",
            ],
            {
                let mut args = vec![
                    "-p".to_string(),
                    "--output-format".to_string(),
                    "stream-json".to_string(),
                    "--verbose".to_string(),
                    // Permission posture derived from the session, not blanket skip.
                    "--permission-mode".to_string(),
                    claude_permission_mode(invocation).to_string(),
                ];
                args.extend(claude_add_dir_args(&invocation.extra_dirs));
                args
            },
        ),
        ModelProvider::Gemini => build_cli_command(
            "gemini",
            &[
                "gemini.exe",
                "gemini.cmd",
                "gemini.bat",
                "gemini.ps1",
                "gemini",
            ],
            // Permission posture derived from the session instead of blanket
            // `-y` (YOLO / auto-approve everything). `--sandbox` contains writes.
            {
                let mut args = vec![
                    "--sandbox".to_string(),
                    "--approval-mode".to_string(),
                    gemini_approval_mode(invocation).to_string(),
                ];
                args.extend(repeated_flag_dirs(
                    "--include-directories",
                    &invocation.extra_dirs,
                ));
                args
            },
        ),
        ModelProvider::Custom(raw) => {
            let parts = raw.split_whitespace().collect::<Vec<_>>();
            let program = parts.first().copied().unwrap_or(raw);
            let args = parts
                .iter()
                .skip(1)
                .map(|value| value.to_string())
                .collect();
            build_windows_command(program, args)
        }
    }
}

/// Map KKcode's permission mode onto claude's `--permission-mode`.
///
/// Plan mode and read-only collapse to claude's read-only `plan` mode. Full
/// `bypassPermissions` is reachable ONLY via the explicit `Trusted` mode.
/// Note: `acceptEdits` does NOT OS-sandbox to the workspace; cross-boundary
/// containment for claude relies on directory grants (`--add-dir`) via
/// `extra_dirs`, not on this flag.
fn claude_permission_mode(invocation: &ModelInvocation) -> &'static str {
    if invocation.plan_mode {
        return "plan";
    }
    match invocation.permission_mode {
        PermissionMode::ReadOnly => "plan",
        PermissionMode::Balanced => "acceptEdits",
        PermissionMode::Trusted => "bypassPermissions",
    }
}

/// Map KKcode's permission mode onto codex's `-s/--sandbox` policy.
fn codex_sandbox(invocation: &ModelInvocation) -> &'static str {
    if invocation.plan_mode {
        return "read-only";
    }
    match invocation.permission_mode {
        PermissionMode::ReadOnly => "read-only",
        PermissionMode::Balanced => "workspace-write",
        PermissionMode::Trusted => "danger-full-access",
    }
}

/// Map KKcode's permission mode onto gemini's `--approval-mode`
/// (default | auto_edit | yolo | plan).
fn gemini_approval_mode(invocation: &ModelInvocation) -> &'static str {
    if invocation.plan_mode {
        return "plan";
    }
    match invocation.permission_mode {
        PermissionMode::ReadOnly => "plan",
        PermissionMode::Balanced => "auto_edit",
        PermissionMode::Trusted => "yolo",
    }
}

/// claude's `--add-dir` is variadic (`--add-dir a b c`).
fn claude_add_dir_args(dirs: &[PathBuf]) -> Vec<String> {
    if dirs.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["--add-dir".to_string()];
    args.extend(dirs.iter().map(|dir| dir.to_string_lossy().to_string()));
    args
}

/// codex (`--add-dir`) and gemini (`--include-directories`) take one directory
/// per flag occurrence (`--flag a --flag b`).
fn repeated_flag_dirs(flag: &str, dirs: &[PathBuf]) -> Vec<String> {
    let mut args = Vec::new();
    for dir in dirs {
        args.push(flag.to_string());
        args.push(dir.to_string_lossy().to_string());
    }
    args
}

fn run_cli_streaming(
    provider: &ModelProvider,
    program: &str,
    args: &[String],
    workspace: &Path,
    input: &str,
    events: &EventEmitter,
) -> Result<CliOutput> {
    if !workspace.exists() {
        return Err(anyhow!("workspace does not exist: {}", workspace.display()));
    }

    let mut child = Command::new(program)
        .args(args)
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .spawn()
        .with_context(|| format!("failed to launch model CLI: {program}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
        stdin.flush()?;
        // Drop stdin so the CLI sees EOF and starts producing output.
    }

    // Drain stderr on a separate thread to avoid a pipe-full deadlock while we
    // block reading stdout line-by-line.
    let stderr_handle = child.stderr.take().map(|mut err| {
        thread::spawn(move || {
            let mut buffer = String::new();
            let _ = err.read_to_string(&mut buffer);
            buffer
        })
    });

    let mut stdout_buffer = String::new();
    let mut stream_state = StreamState::default();
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let line = match line {
                Ok(line) => line,
                Err(_) => break,
            };
            emit_stream_events(provider, &line, &mut stream_state, events);
            stdout_buffer.push_str(&line);
            stdout_buffer.push('\n');
        }
    }

    let status = child.wait()?;
    let stderr = stderr_handle
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();

    Ok(CliOutput {
        stdout: stdout_buffer,
        stderr,
        code: status.code(),
    })
}

/// Translate one streamed CLI event line into KKcode `CoreEvent`s so the run
/// timeline reflects the agent's real tool activity in real time.
fn emit_stream_events(
    provider: &ModelProvider,
    line: &str,
    state: &mut StreamState,
    events: &EventEmitter,
) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        return;
    };

    match provider {
        ModelProvider::Claude => emit_claude_event(&value, state, events),
        ModelProvider::Codex => emit_codex_event(&value, events),
        _ => {}
    }
}

fn emit_claude_event(value: &Value, state: &mut StreamState, events: &EventEmitter) {
    let event_type = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match event_type {
        "assistant" => {
            let Some(content) = value
                .get("message")
                .and_then(|message| message.get("content"))
                .and_then(Value::as_array)
            else {
                return;
            };
            for block in content {
                if block.get("type").and_then(Value::as_str) == Some("text") {
                    if let Some(text) = block.get("text").and_then(Value::as_str) {
                        let text = text.trim();
                        if !text.is_empty() {
                            events.emit(CoreEvent::TaskProgress {
                                task_id: "assistant_text".to_string(),
                                message: truncate_chars(text, MAX_EVENT_SUMMARY_CHARS),
                            });
                        }
                    }
                    continue;
                }
                if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                    continue;
                }
                let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                let call_id = block
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or(name)
                    .to_string();
                let input = block.get("input").cloned().unwrap_or(Value::Null);
                // Defer FileChanged until the matching tool_result confirms
                // success; a rejected/failed edit must not look applied.
                if is_file_editing_tool(name) {
                    if let Some(path) = tool_input_path(&input) {
                        state.pending_edits.insert(call_id.clone(), path);
                    }
                }
                events.emit(CoreEvent::ToolCallRequested {
                    call_id,
                    tool: name.to_string(),
                    summary: truncate_chars(&input.to_string(), MAX_EVENT_SUMMARY_CHARS),
                });
            }
        }
        "user" => {
            let Some(content) = value
                .get("message")
                .and_then(|message| message.get("content"))
                .and_then(Value::as_array)
            else {
                return;
            };
            for block in content {
                if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                    continue;
                }
                let call_id = block
                    .get("tool_use_id")
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string();
                let failed = block
                    .get("is_error")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                events.emit(CoreEvent::ToolCallCompleted {
                    call_id: call_id.clone(),
                    result_summary: truncate_chars(
                        &tool_result_text(block),
                        MAX_EVENT_SUMMARY_CHARS,
                    ),
                });
                // Confirm the deferred file change only when the edit succeeded.
                if let Some(path) = state.pending_edits.remove(&call_id) {
                    if !failed {
                        events.emit(CoreEvent::FileChanged {
                            path,
                            kind: "write".to_string(),
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

fn emit_codex_event(value: &Value, events: &EventEmitter) {
    let event_type = value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if event_type == "item.delta" || event_type == "item.updated" {
        if let Some(text) = codex_stream_text(value) {
            events.emit(CoreEvent::TaskProgress {
                task_id: "assistant_text".to_string(),
                message: truncate_chars(&text, MAX_EVENT_SUMMARY_CHARS),
            });
        }
        return;
    }
    if event_type != "item.started" && event_type != "item.completed" {
        return;
    }
    let Some(item) = value.get("item") else {
        return;
    };
    let item_type = item.get("type").and_then(Value::as_str).unwrap_or_default();
    if item_type.is_empty() || item_type == "agent_message" {
        if event_type == "item.completed" {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                let text = text.trim();
                if !text.is_empty() {
                    events.emit(CoreEvent::TaskProgress {
                        task_id: "assistant_text".to_string(),
                        message: truncate_chars(text, MAX_EVENT_SUMMARY_CHARS),
                    });
                }
            }
        }
        return; // final message is handled by the extractor, not as an event
    }
    let call_id = item
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or(item_type)
        .to_string();

    if event_type == "item.started" {
        if is_codex_command_item(item_type) {
            events.emit(CoreEvent::CommandStarted {
                command_id: call_id,
                command: codex_item_summary(item, item_type),
            });
        } else {
            events.emit(CoreEvent::ToolCallRequested {
                call_id,
                tool: codex_tool_label(item, item_type),
                summary: codex_item_summary(item, item_type),
            });
        }
        return;
    }

    if is_codex_command_item(item_type) {
        events.emit(CoreEvent::CommandFinished {
            command_id: call_id,
            exit_code: codex_exit_code(item),
        });
    } else {
        events.emit(CoreEvent::ToolCallCompleted {
            call_id,
            result_summary: codex_item_summary(item, item_type),
        });
        if item_type == "file_change" {
            if let Some(path) = tool_input_path(item) {
                events.emit(CoreEvent::FileChanged {
                    path,
                    kind: "write".to_string(),
                });
            }
        }
    }
}

fn is_codex_command_item(item_type: &str) -> bool {
    item_type.contains("command") || item_type.contains("shell") || item_type.contains("exec")
}

fn codex_tool_label(item: &Value, item_type: &str) -> String {
    item.get("name")
        .or_else(|| item.get("tool_name"))
        .or_else(|| item.get("tool"))
        .and_then(Value::as_str)
        .unwrap_or(item_type)
        .to_string()
}

fn codex_item_summary(item: &Value, fallback: &str) -> String {
    codex_value_summary(item, 0)
        .unwrap_or_else(|| truncate_chars(fallback, MAX_EVENT_SUMMARY_CHARS))
}

fn codex_value_summary(value: &Value, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }

    for key in [
        "command",
        "cmd",
        "text",
        "summary",
        "message",
        "query",
        "path",
        "file_path",
    ] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(truncate_chars(text, MAX_EVENT_SUMMARY_CHARS));
            }
        }
    }
    for key in ["args", "argv"] {
        if let Some(args) = value.get(key).and_then(Value::as_array) {
            let text = args
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            if !text.trim().is_empty() {
                return Some(truncate_chars(&text, MAX_EVENT_SUMMARY_CHARS));
            }
        }
    }

    for object_key in [
        "arguments",
        "input",
        "params",
        "call",
        "invocation",
        "tool_call",
        "function",
        "payload",
        "data",
        "action",
    ] {
        if let Some(nested) = value.get(object_key) {
            if let Some(summary) = codex_value_summary(nested, depth + 1) {
                return Some(summary);
            }
            if nested.is_object() || nested.is_array() {
                let text = nested.to_string();
                if !text.trim().is_empty() && text != "{}" && text != "[]" {
                    return Some(truncate_chars(&text, MAX_EVENT_SUMMARY_CHARS));
                }
            }
        }
    }

    // Tool names are useful only after inputs have been checked; otherwise
    // generic names like `command_execution` hide the actual command.
    for key in ["name", "tool_name", "tool"] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(truncate_chars(text, MAX_EVENT_SUMMARY_CHARS));
            }
        }
    }
    None
}

fn codex_exit_code(item: &Value) -> Option<i32> {
    item.get("exit_code")
        .and_then(Value::as_i64)
        .and_then(|code| i32::try_from(code).ok())
}

fn codex_stream_text(value: &Value) -> Option<String> {
    for key in ["text", "delta", "content"] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    let item = value.get("item")?;
    for key in ["text", "delta", "content"] {
        if let Some(text) = item.get(key).and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn is_file_editing_tool(name: &str) -> bool {
    matches!(name, "Edit" | "Write" | "MultiEdit" | "NotebookEdit")
}

fn tool_input_path(input: &Value) -> Option<String> {
    for key in ["file_path", "path", "notebook_path"] {
        if let Some(path) = input.get(key).and_then(Value::as_str) {
            return Some(path.to_string());
        }
    }
    None
}

fn tool_result_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        _ => "completed".to_string(),
    }
}

/// Parse `claude` JSON / stream-json: the `result` event holds the final
/// assistant text. Returns `(text, is_error)`.
fn extract_claude_result(stdout: &str) -> Option<(String, bool)> {
    let parse_object = |value: Value| -> Option<(String, bool)> {
        let object = value.as_object()?;
        if object.get("type").and_then(Value::as_str) != Some("result") {
            return None;
        }
        let is_error = object
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || object.get("subtype").and_then(Value::as_str) == Some("error");
        let text = object
            .get("result")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_default();
        Some((text, is_error))
    };

    for line in stdout.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            if let Some(result) = parse_object(value) {
                return Some(result);
            }
        }
    }

    if let Ok(value) = serde_json::from_str::<Value>(stdout.trim()) {
        if let Some(result) = parse_object(value) {
            return Some(result);
        }
    }
    None
}

/// Parse `codex exec --json`: the final answer is the last `item.completed`
/// event whose `item.type` is `agent_message`.
fn extract_codex_message(stdout: &str) -> Option<String> {
    let mut last_message: Option<String> = None;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some("item.completed") {
            continue;
        }
        let item = value.get("item");
        let item_type = item
            .and_then(|item| item.get("type"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if item_type == "agent_message" {
            if let Some(text) = item
                .and_then(|item| item.get("text"))
                .and_then(Value::as_str)
            {
                last_message = Some(text.to_string());
            }
        }
    }
    last_message.map(|text| text.trim().to_string())
}

fn build_cli_command(base: &str, candidates: &[&str], args: Vec<String>) -> (String, Vec<String>) {
    if cfg!(windows) {
        if let Some(found) = find_command_in_path(candidates) {
            return build_windows_command(&found, args);
        }
    }

    (base.to_string(), args)
}

fn build_windows_command(program: &str, args: Vec<String>) -> (String, Vec<String>) {
    if !cfg!(windows) {
        return (program.to_string(), args);
    }

    let lower = program.to_lowercase();
    if lower.ends_with(".cmd") || lower.ends_with(".bat") {
        let mut wrapped = vec!["/C".to_string(), program.to_string()];
        wrapped.extend(args);
        return ("cmd.exe".to_string(), wrapped);
    }

    if lower.ends_with(".ps1") {
        let mut wrapped = vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-File".to_string(),
            program.to_string(),
        ];
        wrapped.extend(args);
        return ("powershell.exe".to_string(), wrapped);
    }

    (program.to_string(), args)
}

fn find_command_in_path(candidates: &[&str]) -> Option<String> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for candidate in candidates {
            let full = dir.join(candidate);
            if full.exists() {
                return Some(full.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn combine_process_output(stdout: &str, stderr: &str) -> String {
    match (stdout.trim(), stderr.trim()) {
        ("", "") => String::new(),
        (out, "") => out.to_string(),
        ("", err) => err.to_string(),
        (out, err) => format!("{err}\n{out}"),
    }
}

pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    input.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_json_result() {
        let stdout = r#"{"type":"result","subtype":"success","is_error":false,"result":"pong","session_id":"abc"}"#;
        assert_eq!(
            extract_claude_result(stdout),
            Some(("pong".to_string(), false))
        );
    }

    #[test]
    fn flags_claude_error_envelope() {
        let stdout = r#"{"type":"result","subtype":"error","is_error":true,"result":"boom"}"#;
        assert_eq!(
            extract_claude_result(stdout),
            Some(("boom".to_string(), true))
        );
    }

    #[test]
    fn parses_codex_jsonl_final_message() {
        let stdout = concat!(
            "{\"type\":\"thread.started\",\"thread_id\":\"t1\"}\n",
            "{\"type\":\"turn.started\"}\n",
            "{\"type\":\"item.completed\",\"item\":{\"id\":\"i0\",\"type\":\"agent_message\",\"text\":\"pong\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{\"output_tokens\":5}}\n"
        );
        assert_eq!(extract_codex_message(stdout), Some("pong".to_string()));
    }

    #[test]
    fn codex_returns_last_agent_message() {
        let stdout = concat!(
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"first\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"second\"}}\n"
        );
        assert_eq!(extract_codex_message(stdout), Some("second".to_string()));
    }

    #[test]
    fn ignores_non_json_noise() {
        let stdout = "Reading prompt from stdin...\n{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"ok\"}}\n";
        assert_eq!(extract_codex_message(stdout), Some("ok".to_string()));
    }

    #[test]
    fn plan_mode_forces_read_only_posture() {
        let invocation = ModelInvocation {
            permission_mode: PermissionMode::Trusted,
            plan_mode: true,
            extra_dirs: Vec::new(),
        };
        assert_eq!(claude_permission_mode(&invocation), "plan");
        assert_eq!(codex_sandbox(&invocation), "read-only");
    }

    #[test]
    fn trusted_unlocks_full_access_only_without_plan() {
        let invocation = ModelInvocation {
            permission_mode: PermissionMode::Trusted,
            plan_mode: false,
            extra_dirs: Vec::new(),
        };
        assert_eq!(claude_permission_mode(&invocation), "bypassPermissions");
        assert_eq!(codex_sandbox(&invocation), "danger-full-access");
    }

    #[test]
    fn balanced_maps_to_scoped_write() {
        let invocation = ModelInvocation {
            permission_mode: PermissionMode::Balanced,
            plan_mode: false,
            extra_dirs: Vec::new(),
        };
        assert_eq!(claude_permission_mode(&invocation), "acceptEdits");
        assert_eq!(codex_sandbox(&invocation), "workspace-write");
    }

    fn collector() -> (
        EventEmitter,
        std::sync::Arc<std::sync::Mutex<Vec<CoreEvent>>>,
    ) {
        use crate::events::EventSink;
        use std::sync::{Arc, Mutex};
        struct Collector(Arc<Mutex<Vec<CoreEvent>>>);
        impl EventSink for Collector {
            fn emit(&self, event: CoreEvent) {
                self.0.lock().unwrap().push(event);
            }
        }
        let store = Arc::new(Mutex::new(Vec::new()));
        let emitter = EventEmitter::new(Arc::new(Collector(store.clone())));
        (emitter, store)
    }

    #[test]
    fn claude_file_change_emitted_only_after_successful_result() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let use_line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Write","input":{"file_path":"a.txt","content":"x"}}]}}"#;
        emit_stream_events(&ModelProvider::Claude, use_line, &mut state, &events);
        // The request is visible immediately, but FileChanged must wait.
        assert!(captured.lock().unwrap().iter().any(
            |event| matches!(event, CoreEvent::ToolCallRequested { tool, .. } if tool == "Write")
        ));
        assert!(!captured
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, CoreEvent::FileChanged { .. })));

        let result_line = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"ok"}]}}"#;
        emit_stream_events(&ModelProvider::Claude, result_line, &mut state, &events);
        assert!(captured
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, CoreEvent::FileChanged { path, .. } if path == "a.txt")));
    }

    #[test]
    fn claude_failed_edit_does_not_emit_file_change() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let use_line = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_9","name":"Edit","input":{"file_path":"b.txt"}}]}}"#;
        emit_stream_events(&ModelProvider::Claude, use_line, &mut state, &events);
        let failed = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_9","is_error":true,"content":"denied"}]}}"#;
        emit_stream_events(&ModelProvider::Claude, failed, &mut state, &events);
        assert!(!captured
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, CoreEvent::FileChanged { .. })));
    }

    #[test]
    fn codex_started_command_emits_live_command_event() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let started = r#"{"type":"item.started","item":{"id":"cmd-1","type":"command_execution","command":"git status --short"}}"#;
        emit_stream_events(&ModelProvider::Codex, started, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::CommandStarted { command, .. } if command == "git status --short")
        }));
    }

    #[test]
    fn codex_started_command_reads_nested_arguments() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let started = r#"{"type":"item.started","item":{"id":"cmd-2","type":"command_execution","arguments":{"command":"rg TODO src"}}}"#;
        emit_stream_events(&ModelProvider::Codex, started, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::CommandStarted { command, .. } if command == "rg TODO src")
        }));
    }

    #[test]
    fn codex_tool_call_prefers_arguments_over_generic_name() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let started = r#"{"type":"item.started","item":{"id":"tool-2","type":"mcp_tool_call","name":"command_execution","arguments":{"cmd":"Get-Content -LiteralPath README.md"}}}"#;
        emit_stream_events(&ModelProvider::Codex, started, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::ToolCallRequested { tool, summary, .. } if tool == "command_execution" && summary == "Get-Content -LiteralPath README.md")
        }));
    }

    #[test]
    fn codex_completed_tool_emits_completion_event() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let completed = r#"{"type":"item.completed","item":{"id":"tool-1","type":"web_search","summary":"searched docs"}}"#;
        emit_stream_events(&ModelProvider::Codex, completed, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::ToolCallCompleted { result_summary, .. } if result_summary == "searched docs")
        }));
    }

    #[test]
    fn codex_text_delta_emits_progress_event() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let delta = r#"{"type":"item.delta","item":{"type":"agent_message"},"delta":"부분 답변"}"#;
        emit_stream_events(&ModelProvider::Codex, delta, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::TaskProgress { message, .. } if message == "부분 답변")
        }));
    }

    #[test]
    fn claude_text_block_emits_progress_event() {
        let (events, captured) = collector();
        let mut state = StreamState::default();
        let line =
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"진행 중 답변"}]}}"#;
        emit_stream_events(&ModelProvider::Claude, line, &mut state, &events);
        assert!(captured.lock().unwrap().iter().any(|event| {
            matches!(event, CoreEvent::TaskProgress { message, .. } if message == "진행 중 답변")
        }));
    }

    #[test]
    fn gemini_modes_map_from_permission() {
        let plan = ModelInvocation {
            permission_mode: PermissionMode::Trusted,
            plan_mode: true,
            extra_dirs: Vec::new(),
        };
        assert_eq!(gemini_approval_mode(&plan), "plan");
        let trusted = ModelInvocation {
            permission_mode: PermissionMode::Trusted,
            plan_mode: false,
            extra_dirs: Vec::new(),
        };
        assert_eq!(gemini_approval_mode(&trusted), "yolo");
        let balanced = ModelInvocation {
            permission_mode: PermissionMode::Balanced,
            plan_mode: false,
            extra_dirs: Vec::new(),
        };
        assert_eq!(gemini_approval_mode(&balanced), "auto_edit");
    }

    #[test]
    fn only_custom_provider_uses_kkcode_tool_loop() {
        assert!(ModelProvider::Claude.runs_own_agent_loop());
        assert!(ModelProvider::Codex.runs_own_agent_loop());
        assert!(ModelProvider::Gemini.runs_own_agent_loop());
        assert!(!ModelProvider::Custom("x".into()).runs_own_agent_loop());
    }

    #[test]
    fn add_dir_helpers_format_per_provider() {
        let dirs = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        assert_eq!(claude_add_dir_args(&dirs), vec!["--add-dir", "/a", "/b"]);
        assert_eq!(
            repeated_flag_dirs("--add-dir", &dirs),
            vec!["--add-dir", "/a", "--add-dir", "/b"]
        );
        assert!(claude_add_dir_args(&[]).is_empty());
        assert!(repeated_flag_dirs("--include-directories", &[]).is_empty());
    }
}
