use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    ReadOnly,
    Balanced,
    Trusted,
}

impl PermissionMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_lowercase().as_str() {
            "read_only" | "readonly" | "read-only" | "plan" => Self::ReadOnly,
            "trusted" => Self::Trusted,
            // Legacy `review_all` now folds into the autonomous default; per-action
            // review was replaced by workspace-boundary directory grants.
            _ => Self::Balanced,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Balanced => "balanced",
            Self::Trusted => "trusted",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    ReadFile,
    WriteFiles {
        count: usize,
    },
    DeleteFiles {
        count: usize,
    },
    RenameFiles {
        count: usize,
    },
    RunCommand {
        command: String,
    },
    NetworkAccess {
        target: String,
    },
    InstallDependency {
        command: String,
    },
    GitPush,
    GitForcePush,
    GitFork,
    PullRequest,
    McpInstall {
        server: String,
    },
    CredentialAccess {
        name: String,
    },
    OutsidePlanScope,
    /// The agent needs to read or write a path outside the workspace. This is
    /// always escalated to an explicit directory-grant approval regardless of
    /// permission mode (except Trusted, handled before evaluation).
    OutsideWorkspaceAccess {
        path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionRequest {
    pub mode: PermissionMode,
    pub workspace: PathBuf,
    pub target_path: Option<PathBuf>,
    pub operation: OperationKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionDecision {
    pub allowed: bool,
    pub requires_approval: bool,
    pub risk: String,
    pub reason: String,
}

impl PermissionRequest {
    pub fn evaluate(&self) -> PermissionDecision {
        if matches!(self.operation, OperationKind::OutsidePlanScope) {
            return approval("high", "plan 범위를 벗어난 작업은 승인 후 진행합니다.");
        }

        if let OperationKind::OutsideWorkspaceAccess { path } = &self.operation {
            return approval(
                "high",
                &format!("작업공간 밖 경로 접근은 디렉터리 승인이 필요합니다: {path}"),
            );
        }

        if let Some(target) = &self.target_path {
            if !is_inside_workspace(&self.workspace, target) {
                return approval(
                    "high",
                    "작업공간 밖 파일 접근 또는 수정은 명시 승인이 필요합니다.",
                );
            }
        }

        match self.mode {
            PermissionMode::ReadOnly => match self.operation {
                OperationKind::ReadFile => allow("low", "읽기 작업은 허용됩니다."),
                _ => block("medium", "Read Only 모드에서는 분석과 읽기만 허용됩니다."),
            },
            PermissionMode::Balanced => evaluate_balanced(&self.operation),
            PermissionMode::Trusted => evaluate_trusted(&self.operation),
        }
    }
}

fn evaluate_balanced(operation: &OperationKind) -> PermissionDecision {
    match operation {
        OperationKind::ReadFile => allow("low", "읽기 작업은 허용됩니다."),
        OperationKind::WriteFiles { count } if *count <= 20 => {
            allow("low", "작업공간 내부의 일반 파일 편집은 자동 허용됩니다.")
        }
        OperationKind::WriteFiles { .. } => {
            approval("medium", "대량 파일 변경은 승인이 필요합니다.")
        }
        OperationKind::RunCommand { command } if is_safe_readonly_command(command) => {
            allow("low", "안전한 조회 명령은 자동 허용됩니다.")
        }
        OperationKind::DeleteFiles { .. }
        | OperationKind::RenameFiles { .. }
        | OperationKind::NetworkAccess { .. }
        | OperationKind::InstallDependency { .. }
        | OperationKind::GitPush
        | OperationKind::GitForcePush
        | OperationKind::GitFork
        | OperationKind::PullRequest
        | OperationKind::McpInstall { .. }
        | OperationKind::CredentialAccess { .. } => {
            approval("high", "위험 작업은 승인 후 진행합니다.")
        }
        OperationKind::RunCommand { .. } => approval("medium", "명령 실행은 승인 후 진행합니다."),
        OperationKind::OutsidePlanScope => {
            approval("high", "plan 범위를 벗어난 작업은 승인 후 진행합니다.")
        }
        OperationKind::OutsideWorkspaceAccess { .. } => {
            approval("high", "작업공간 밖 접근은 디렉터리 승인이 필요합니다.")
        }
    }
}

fn evaluate_trusted(operation: &OperationKind) -> PermissionDecision {
    match operation {
        OperationKind::DeleteFiles { .. }
        | OperationKind::GitForcePush
        | OperationKind::GitPush
        | OperationKind::GitFork
        | OperationKind::PullRequest
        | OperationKind::CredentialAccess { .. }
        | OperationKind::McpInstall { .. }
        | OperationKind::NetworkAccess { .. } => approval(
            "high",
            "Trusted 모드에서도 고위험 작업은 승인이 필요합니다.",
        ),
        _ => allow("low", "Trusted 모드에서 일반 작업은 자동 허용됩니다."),
    }
}

fn is_safe_readonly_command(command: &str) -> bool {
    let command = command.trim().to_lowercase();
    let safe_prefixes = [
        "git status",
        "git diff",
        "git log",
        "cargo check",
        "cargo test --no-run",
        "npm run build",
        "npm test",
        "rg ",
        "dir",
        "ls",
    ];
    safe_prefixes
        .iter()
        .any(|prefix| command.starts_with(prefix))
}

pub fn is_inside_workspace(workspace: &Path, target: &Path) -> bool {
    let workspace = normalize_for_compare(workspace);
    let target = normalize_for_compare(target);
    target.starts_with(&workspace)
}

fn normalize_for_compare(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn allow(risk: &str, reason: &str) -> PermissionDecision {
    PermissionDecision {
        allowed: true,
        requires_approval: false,
        risk: risk.to_string(),
        reason: reason.to_string(),
    }
}

fn approval(risk: &str, reason: &str) -> PermissionDecision {
    PermissionDecision {
        allowed: false,
        requires_approval: true,
        risk: risk.to_string(),
        reason: reason.to_string(),
    }
}

fn block(risk: &str, reason: &str) -> PermissionDecision {
    PermissionDecision {
        allowed: false,
        requires_approval: false,
        risk: risk.to_string(),
        reason: reason.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balanced_allows_small_write() {
        let request = PermissionRequest {
            mode: PermissionMode::Balanced,
            workspace: PathBuf::from(r"C:\project"),
            target_path: Some(PathBuf::from(r"C:\project\src\main.rs")),
            operation: OperationKind::WriteFiles { count: 1 },
        };

        let decision = request.evaluate();
        assert!(decision.allowed);
        assert!(!decision.requires_approval);
    }

    #[test]
    fn balanced_requires_install_approval() {
        let request = PermissionRequest {
            mode: PermissionMode::Balanced,
            workspace: PathBuf::from(r"C:\project"),
            target_path: None,
            operation: OperationKind::InstallDependency {
                command: "npm install".to_string(),
            },
        };

        let decision = request.evaluate();
        assert!(!decision.allowed);
        assert!(decision.requires_approval);
    }

    #[test]
    fn read_only_blocks_write() {
        let request = PermissionRequest {
            mode: PermissionMode::ReadOnly,
            workspace: PathBuf::from(r"C:\project"),
            target_path: Some(PathBuf::from(r"C:\project\src\main.rs")),
            operation: OperationKind::WriteFiles { count: 1 },
        };

        let decision = request.evaluate();
        assert!(!decision.allowed);
        assert!(!decision.requires_approval);
    }
}
