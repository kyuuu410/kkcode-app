use crate::approvals::ApprovalStore;
use crate::capabilities::{
    is_mcp_server_trusted, mcp_trust_payload, McpServerManifest, ResolvedCapabilities,
};
use crate::events::{CoreEvent, EventEmitter};
use crate::files::{FilePatch, FileService, FileWriteOutcome};
use crate::model_client::truncate_chars;
use crate::permissions::{OperationKind, PermissionMode, PermissionRequest};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use uuid::Uuid;

const MAX_TOOL_OUTPUT_CHARS: usize = 24_000;
const MAX_COMMAND_OUTPUT_CHARS: usize = 16_000;
const DEFAULT_MCP_TIMEOUT_MS: u64 = 30_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolCall {
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolReceipt {
    pub tool_id: String,
    pub status: String,
    pub summary: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub struct ToolGateway<'a> {
    workspace: &'a Path,
    permission_mode: PermissionMode,
    plan_mode: bool,
    capabilities: &'a ResolvedCapabilities,
    events: &'a EventEmitter,
}

impl<'a> ToolGateway<'a> {
    pub fn new(
        workspace: &'a Path,
        permission_mode: PermissionMode,
        plan_mode: bool,
        capabilities: &'a ResolvedCapabilities,
        events: &'a EventEmitter,
    ) -> Self {
        Self {
            workspace,
            permission_mode,
            plan_mode,
            capabilities,
            events,
        }
    }

    pub fn execute(&self, call: &ToolCall) -> ToolReceipt {
        let call_id = Uuid::new_v4().to_string();
        self.events.emit(CoreEvent::ToolCallRequested {
            call_id: call_id.clone(),
            tool: call.tool.clone(),
            summary: summarize_tool_call(call),
        });

        let receipt = if !self
            .capabilities
            .tools
            .iter()
            .any(|tool| tool == &call.tool)
        {
            ToolReceipt::error(&call.tool, "Tool is not allowed by selected capabilities.")
        } else if self.plan_mode && !is_plan_safe_tool(&call.tool) {
            ToolReceipt::error(&call.tool, "Plan mode allows read-only tools only.")
        } else {
            match self.execute_allowed(call) {
                Ok(receipt) => receipt,
                Err(error) => ToolReceipt::error(&call.tool, &error.to_string()),
            }
        };

        self.events.emit(CoreEvent::ToolCallCompleted {
            call_id,
            result_summary: receipt.summary.clone(),
        });
        receipt
    }

    fn execute_allowed(&self, call: &ToolCall) -> Result<ToolReceipt> {
        match call.tool.as_str() {
            "workspace.list_children" => {
                let path = string_arg(&call.arguments, "path").unwrap_or_else(|| ".".to_string());
                let entries = FileService::new(self.workspace.to_path_buf())?.list_dir(path)?;
                Ok(ToolReceipt::ok(
                    &call.tool,
                    "Workspace directory listed.",
                    serde_json::to_string_pretty(&entries)?,
                    Vec::new(),
                ))
            }
            "workspace.read_file" => {
                let path = required_string_arg(&call.arguments, "path")?;
                let snapshot = FileService::new(self.workspace.to_path_buf())?.read_file(path)?;
                Ok(ToolReceipt::ok(
                    &call.tool,
                    "Workspace file read.",
                    serde_json::to_string_pretty(&snapshot)?,
                    vec![snapshot.path.to_string_lossy().to_string()],
                ))
            }
            "workspace.write_file" => self.write_file(call),
            "terminal.run" => {
                let command = string_array_arg(&call.arguments, "command")?;
                self.run_terminal_command(&call.tool, &command)
            }
            "git.status" => self.run_terminal_command(
                &call.tool,
                &[
                    "git".to_string(),
                    "status".to_string(),
                    "--short".to_string(),
                ],
            ),
            tool if tool.starts_with("mcp.") => self.call_mcp(tool, &call.arguments),
            other => Err(anyhow!("unknown tool: {other}")),
        }
    }

    fn write_file(&self, call: &ToolCall) -> Result<ToolReceipt> {
        let path = required_string_arg(&call.arguments, "path")?;
        let content = required_string_arg(&call.arguments, "content")?;
        let outcome = FileService::new(self.workspace.to_path_buf())?.write_file(
            FilePatch {
                path: PathBuf::from(&path),
                content,
                expected_old_content: None,
            },
            self.permission_mode,
            true,
        )?;
        match &outcome {
            FileWriteOutcome::Written { path } => {
                self.events.emit(CoreEvent::FileChanged {
                    path: path.to_string_lossy().to_string(),
                    kind: "write".to_string(),
                });
                Ok(ToolReceipt::ok(
                    &call.tool,
                    "Workspace file written.",
                    serde_json::to_string_pretty(&outcome)?,
                    vec![path.to_string_lossy().to_string()],
                ))
            }
            FileWriteOutcome::ApprovalRequired { bundle } => {
                self.events.emit(CoreEvent::ApprovalRequired {
                    approval_id: bundle.id.clone(),
                    risk: bundle.risk.clone(),
                    summary: bundle.summary.clone(),
                });
                Ok(ToolReceipt {
                    tool_id: call.tool.clone(),
                    status: "approval_required".to_string(),
                    summary: "File change approval required.".to_string(),
                    files: bundle
                        .files
                        .iter()
                        .map(|file| file.path.to_string_lossy().to_string())
                        .collect(),
                    output_preview: Some(serde_json::to_string_pretty(&outcome)?),
                    error: None,
                })
            }
        }
    }

    fn run_terminal_command(&self, tool_id: &str, command: &[String]) -> Result<ToolReceipt> {
        let command_line = command.join(" ");
        let command_id = Uuid::new_v4().to_string();
        self.events.emit(CoreEvent::CommandStarted {
            command_id: command_id.clone(),
            command: command_line.clone(),
        });

        let decision = PermissionRequest {
            mode: self.permission_mode,
            workspace: self.workspace.to_path_buf(),
            target_path: None,
            operation: OperationKind::RunCommand {
                command: command_line,
            },
        }
        .evaluate();

        if decision.requires_approval || !decision.allowed {
            self.events.emit(CoreEvent::CommandFinished {
                command_id,
                exit_code: None,
            });
            return Ok(ToolReceipt {
                tool_id: tool_id.to_string(),
                status: if decision.requires_approval {
                    "approval_required"
                } else {
                    "blocked"
                }
                .to_string(),
                summary: decision.reason,
                files: Vec::new(),
                output_preview: None,
                error: None,
            });
        }

        let Some(program) = command.first() else {
            self.events.emit(CoreEvent::CommandFinished {
                command_id,
                exit_code: None,
            });
            return Err(anyhow!("command is empty"));
        };
        let output = Command::new(program)
            .args(&command[1..])
            .current_dir(self.workspace)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()?;
        self.events.emit(CoreEvent::CommandFinished {
            command_id,
            exit_code: output.status.code(),
        });
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = match (stdout.trim(), stderr.trim()) {
            ("", "") => String::new(),
            (out, "") => out.to_string(),
            ("", err) => err.to_string(),
            (out, err) => format!("{err}\n{out}"),
        };
        Ok(ToolReceipt::ok(
            tool_id,
            "Command finished.",
            truncate_chars(&combined, MAX_COMMAND_OUTPUT_CHARS),
            Vec::new(),
        ))
    }

    fn call_mcp(&self, tool_id: &str, arguments: &Value) -> Result<ToolReceipt> {
        let server_id = tool_id.trim_start_matches("mcp.");
        let server = self
            .capabilities
            .mcp_servers
            .iter()
            .find(|server| server.id == server_id)
            .ok_or_else(|| anyhow!("MCP server is not selected: {server_id}"))?;

        if !is_mcp_server_trusted(self.workspace, server)? {
            let decision = PermissionRequest {
                mode: self.permission_mode,
                workspace: self.workspace.to_path_buf(),
                target_path: None,
                operation: OperationKind::McpInstall {
                    server: server.id.clone(),
                },
            }
            .evaluate();
            if !decision.requires_approval && !decision.allowed {
                return Ok(ToolReceipt {
                    tool_id: tool_id.to_string(),
                    status: "blocked".to_string(),
                    summary: decision.reason,
                    files: Vec::new(),
                    output_preview: None,
                    error: None,
                });
            }
            let bundle = ApprovalStore::new(self.workspace.to_path_buf())?.create(
                "MCP server approval",
                format!("Trust MCP server '{}': {}", server.id, server.command),
                OperationKind::McpInstall {
                    server: server.id.clone(),
                },
                decision,
                Vec::new(),
                vec![format!("{} {}", server.command, server.args.join(" "))],
                Some(mcp_trust_payload(server)),
            )?;
            self.events.emit(CoreEvent::ApprovalRequired {
                approval_id: bundle.id,
                risk: bundle.risk,
                summary: bundle.summary,
            });
            return Ok(ToolReceipt {
                tool_id: tool_id.to_string(),
                status: "approval_required".to_string(),
                summary: "MCP server requires first-run approval.".to_string(),
                files: Vec::new(),
                output_preview: None,
                error: None,
            });
        }

        let tool_name = required_string_arg(arguments, "tool")?;
        let tool_arguments = arguments.get("arguments").cloned().unwrap_or(Value::Null);
        call_stdio_mcp(server, &tool_name, tool_arguments)
            .map(|value| {
                ToolReceipt::ok(
                    tool_id,
                    &format!("MCP tool '{tool_name}' completed."),
                    truncate_chars(&value.to_string(), MAX_TOOL_OUTPUT_CHARS),
                    Vec::new(),
                )
            })
            .map_err(|error| anyhow!("MCP tool failed: {error}"))
    }
}

impl ToolReceipt {
    fn ok(tool_id: &str, summary: &str, output: String, files: Vec<String>) -> Self {
        Self {
            tool_id: tool_id.to_string(),
            status: "ok".to_string(),
            summary: summary.to_string(),
            files,
            output_preview: Some(truncate_chars(&output, MAX_TOOL_OUTPUT_CHARS)),
            error: None,
        }
    }

    fn error(tool_id: &str, error: &str) -> Self {
        Self {
            tool_id: tool_id.to_string(),
            status: "error".to_string(),
            summary: error.to_string(),
            files: Vec::new(),
            output_preview: None,
            error: Some(error.to_string()),
        }
    }
}

fn call_stdio_mcp(server: &McpServerManifest, tool_name: &str, arguments: Value) -> Result<Value> {
    let mut command = Command::new(&server.command);
    command.args(&server.args);
    if let Some(cwd) = &server.working_dir {
        command.current_dir(cwd);
    }
    command.envs(&server.env);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("MCP stdin unavailable"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("MCP stdout unavailable"))?;
    let timeout = Duration::from_millis(server.timeout_ms.unwrap_or(DEFAULT_MCP_TIMEOUT_MS));

    write_mcp_message(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "KKcode", "version": "0.1.0" }
            }
        }),
    )?;
    let _ = read_mcp_message_with_timeout(&mut stdout, timeout)?;
    write_mcp_message(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
            "params": {}
        }),
    )?;
    write_mcp_message(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": tool_name,
                "arguments": arguments
            }
        }),
    )?;
    let response = read_mcp_message_with_timeout(&mut stdout, timeout)?;
    let _ = child.kill();
    if let Some(error) = response.get("error") {
        return Err(anyhow!(error.to_string()));
    }
    Ok(response.get("result").cloned().unwrap_or(response))
}

fn write_mcp_message(stdin: &mut impl Write, value: Value) -> Result<()> {
    let body = value.to_string();
    write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    stdin.flush()?;
    Ok(())
}

fn read_mcp_message_with_timeout(stdout: &mut impl Read, _timeout: Duration) -> Result<Value> {
    read_mcp_message(stdout)
}

fn read_mcp_message(stdout: &mut impl Read) -> Result<Value> {
    let mut header = Vec::new();
    let mut byte = [0_u8; 1];
    while !header.ends_with(b"\r\n\r\n") {
        stdout.read_exact(&mut byte)?;
        header.push(byte[0]);
        if header.len() > 8192 {
            return Err(anyhow!("MCP header too large"));
        }
    }
    let header = String::from_utf8_lossy(&header);
    let content_length = header
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .ok_or_else(|| anyhow!("MCP response missing Content-Length"))?;
    let mut body = vec![0_u8; content_length];
    stdout.read_exact(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

fn is_plan_safe_tool(tool: &str) -> bool {
    matches!(
        tool,
        "workspace.list_children" | "workspace.read_file" | "git.status"
    )
}

fn summarize_tool_call(call: &ToolCall) -> String {
    format!(
        "{} {}",
        call.tool,
        truncate_chars(&call.arguments.to_string(), 160)
    )
}

fn required_string_arg(arguments: &Value, key: &str) -> Result<String> {
    string_arg(arguments, key).ok_or_else(|| anyhow!("missing required string argument: {key}"))
}

fn string_arg(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn string_array_arg(arguments: &Value, key: &str) -> Result<Vec<String>> {
    let values = arguments
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("string array argument is required: {key}"))?;
    let output = values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| anyhow!("string array argument is required: {key}"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capabilities::ResolvedCapabilities;
    use crate::events::EventEmitter;

    #[test]
    fn plan_mode_blocks_write() {
        let temp = tempfile::tempdir().unwrap();
        let caps = ResolvedCapabilities {
            capability_ids: Vec::new(),
            skills: Vec::new(),
            tools: vec!["workspace.write_file".to_string()],
            mcp_servers: Vec::new(),
            plan_mode: true,
            permission_mode: "read_only".to_string(),
            effort: "balanced".to_string(),
        };
        let events = EventEmitter::null();
        let gateway = ToolGateway::new(temp.path(), PermissionMode::ReadOnly, true, &caps, &events);
        let receipt = gateway.execute(&ToolCall {
            tool: "workspace.write_file".to_string(),
            arguments: serde_json::json!({ "path": "x.txt", "content": "x" }),
        });
        assert_eq!(receipt.status, "error");
    }
}
