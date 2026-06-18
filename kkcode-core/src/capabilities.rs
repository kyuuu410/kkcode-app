use crate::agents::AgentProfile;
use crate::composer::ComposerOptions;
use crate::permissions::PermissionMode;
use crate::storage::{workspace_state_dir, APP_DIR_NAME};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityManifest {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub description: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerManifest>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpServerManifest {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolvedCapabilities {
    pub capability_ids: Vec<String>,
    pub skills: Vec<String>,
    pub tools: Vec<String>,
    pub mcp_servers: Vec<McpServerManifest>,
    pub plan_mode: bool,
    pub permission_mode: String,
    pub effort: String,
}

pub struct CapabilityRegistry {
    capabilities: Vec<CapabilityManifest>,
}

impl CapabilityRegistry {
    pub fn load(workspace: &Path) -> Result<Self> {
        let mut capabilities = built_in_capabilities();
        capabilities.extend(read_workspace_capabilities(workspace)?);
        capabilities.sort_by(|first, second| first.id.cmp(&second.id));
        capabilities.dedup_by(|first, second| first.id == second.id);
        Ok(Self { capabilities })
    }

    pub fn list(&self) -> Vec<CapabilityManifest> {
        self.capabilities.clone()
    }

    pub fn resolve(
        &self,
        agent: &AgentProfile,
        options: &ComposerOptions,
        workspace_permission_mode: &str,
    ) -> ResolvedCapabilities {
        let mut capability_ids = BTreeSet::new();
        let mut skills = agent.skills.iter().cloned().collect::<BTreeSet<_>>();
        let mut tools = agent.allowed_tools.iter().cloned().collect::<BTreeSet<_>>();
        let mut mcp_servers = Vec::new();

        for id in &options.capability_ids {
            if let Some(capability) = self.capabilities.iter().find(|item| &item.id == id) {
                capability_ids.insert(capability.id.clone());
                skills.extend(capability.skills.iter().cloned());
                tools.extend(capability.tools.iter().cloned());
                mcp_servers.extend(capability.mcp_servers.iter().cloned());
            }
        }

        let mut tools = tools.into_iter().collect::<Vec<_>>();
        if options.plan_mode {
            tools.retain(|tool| {
                matches!(
                    tool.as_str(),
                    "workspace.list_children" | "workspace.read_file" | "git.status"
                )
            });
            mcp_servers.clear();
        } else {
            for server in &mcp_servers {
                tools.push(format!("mcp.{}", server.id));
            }
        }
        tools.sort();
        tools.dedup();

        let permission_mode = if options.plan_mode {
            PermissionMode::ReadOnly.as_str().to_string()
        } else {
            options
                .permission_mode
                .clone()
                .unwrap_or_else(|| workspace_permission_mode.to_string())
        };

        ResolvedCapabilities {
            capability_ids: capability_ids.into_iter().collect(),
            skills: skills.into_iter().collect(),
            tools,
            mcp_servers,
            plan_mode: options.plan_mode,
            permission_mode,
            effort: options
                .effort
                .clone()
                .unwrap_or_else(|| "balanced".to_string()),
        }
    }
}

pub fn trust_mcp_server(workspace: &Path, server: &McpServerManifest) -> Result<()> {
    let mut trust = read_trust_store(workspace)?;
    trust.trusted_hashes.insert(command_hash(server));
    write_trust_store(workspace, &trust)
}

pub fn is_mcp_server_trusted(workspace: &Path, server: &McpServerManifest) -> Result<bool> {
    Ok(read_trust_store(workspace)?
        .trusted_hashes
        .contains(&command_hash(server)))
}

pub fn mcp_trust_payload(server: &McpServerManifest) -> serde_json::Value {
    serde_json::json!({
        "type": "trust_mcp_server",
        "server_id": server.id,
        "command_hash": command_hash(server),
    })
}

pub fn trust_mcp_from_payload(workspace: &Path, value: &serde_json::Value) -> Result<bool> {
    if value.get("type").and_then(|value| value.as_str()) != Some("trust_mcp_server") {
        return Ok(false);
    }
    let Some(hash) = value.get("command_hash").and_then(|value| value.as_str()) else {
        return Ok(false);
    };
    let mut trust = read_trust_store(workspace)?;
    trust.trusted_hashes.insert(hash.to_string());
    write_trust_store(workspace, &trust)?;
    Ok(true)
}

fn built_in_capabilities() -> Vec<CapabilityManifest> {
    vec![
        CapabilityManifest {
            id: "kkcode.workspace".to_string(),
            kind: "tool".to_string(),
            label: "Workspace".to_string(),
            description: "Read files and inspect workspace structure.".to_string(),
            skills: Vec::new(),
            tools: vec![
                "workspace.list_children".to_string(),
                "workspace.read_file".to_string(),
            ],
            mcp_servers: Vec::new(),
            triggers: vec!["file".to_string(), "workspace".to_string()],
            permissions: vec!["read_only".to_string()],
        },
        CapabilityManifest {
            id: "kkcode.code-edit".to_string(),
            kind: "tool".to_string(),
            label: "Code Edit".to_string(),
            description: "Write files in the current workspace with approval policy.".to_string(),
            skills: vec!["code-editing".to_string()],
            tools: vec!["workspace.write_file".to_string()],
            mcp_servers: Vec::new(),
            triggers: vec!["edit".to_string(), "fix".to_string()],
            permissions: vec!["balanced".to_string(), "review_all".to_string()],
        },
        CapabilityManifest {
            id: "kkcode.terminal".to_string(),
            kind: "tool".to_string(),
            label: "Terminal".to_string(),
            description: "Run approved terminal and git status commands.".to_string(),
            skills: vec!["command-runner".to_string()],
            tools: vec!["terminal.run".to_string(), "git.status".to_string()],
            mcp_servers: Vec::new(),
            triggers: vec![
                "test".to_string(),
                "build".to_string(),
                "command".to_string(),
            ],
            permissions: vec!["balanced".to_string(), "trusted".to_string()],
        },
        CapabilityManifest {
            id: "kkcode.frontend".to_string(),
            kind: "plugin".to_string(),
            label: "Frontend".to_string(),
            description: "Frontend implementation and UI review guidance.".to_string(),
            skills: vec!["frontend-developer".to_string(), "ui-ux".to_string()],
            tools: vec![
                "workspace.list_children".to_string(),
                "workspace.read_file".to_string(),
                "workspace.write_file".to_string(),
            ],
            mcp_servers: Vec::new(),
            triggers: vec!["react".to_string(), "css".to_string(), "ui".to_string()],
            permissions: vec!["balanced".to_string()],
        },
        CapabilityManifest {
            id: "kkcode.documents".to_string(),
            kind: "plugin".to_string(),
            label: "Documents".to_string(),
            description: "Document and attachment aware writing support.".to_string(),
            skills: vec!["documents".to_string(), "report-writing".to_string()],
            tools: vec!["workspace.read_file".to_string()],
            mcp_servers: Vec::new(),
            triggers: vec![
                "docx".to_string(),
                "pdf".to_string(),
                "markdown".to_string(),
            ],
            permissions: vec!["read_only".to_string(), "balanced".to_string()],
        },
    ]
}

fn read_workspace_capabilities(workspace: &Path) -> Result<Vec<CapabilityManifest>> {
    let dir = workspace.join(APP_DIR_NAME).join("capabilities");
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut capabilities = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.path().extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let content = fs::read_to_string(entry.path())?;
        if let Ok(capability) = serde_json::from_str::<CapabilityManifest>(&content) {
            if is_valid_capability_id(&capability.id) {
                capabilities.push(capability);
            }
        }
    }
    Ok(capabilities)
}

fn is_valid_capability_id(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct McpTrustStore {
    #[serde(default)]
    trusted_hashes: BTreeSet<String>,
}

fn read_trust_store(workspace: &Path) -> Result<McpTrustStore> {
    let path = trust_store_path(workspace);
    if !path.exists() {
        return Ok(McpTrustStore::default());
    }
    let content = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&content).unwrap_or_default())
}

fn write_trust_store(workspace: &Path, trust: &McpTrustStore) -> Result<()> {
    let path = trust_store_path(workspace);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_string_pretty(trust)?)?;
    Ok(())
}

fn trust_store_path(workspace: &Path) -> PathBuf {
    workspace_state_dir(workspace).join("trusted_mcp.json")
}

pub fn command_hash(server: &McpServerManifest) -> String {
    let mut hasher = Sha256::new();
    hasher.update(server.id.as_bytes());
    hasher.update(server.command.as_bytes());
    for arg in &server.args {
        hasher.update(arg.as_bytes());
    }
    for (key, value) in &server.env {
        hasher.update(key.as_bytes());
        hasher.update(value.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_workspace_capability() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join(".kkcode").join("capabilities");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("custom.json"),
            r#"{
                "id": "custom.docs",
                "kind": "plugin",
                "label": "Custom Docs",
                "description": "Custom document support",
                "skills": ["docs"],
                "tools": ["workspace.read_file"]
            }"#,
        )
        .unwrap();

        let registry = CapabilityRegistry::load(temp.path()).unwrap();
        assert!(registry.list().iter().any(|item| item.id == "custom.docs"));
    }
}
