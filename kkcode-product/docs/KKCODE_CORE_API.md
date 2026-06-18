# KKcode Core API

## 목적

KKcode Core API는 CLI와 IDE가 공유하는 내부 계약이다. CLI는 이 API를 터미널로 렌더링하고, IDE는 같은 API를 GUI와 event stream으로 렌더링한다.

## Workspace

- `open_workspace(path) -> WorkspaceState`
- `get_workspace_settings(path) -> WorkspaceSettings`
- `set_permission_mode(path, mode) -> WorkspaceSettings`

`open_workspace`는 `.kkcode/sessions`, `.kkcode/memory`, `.kkcode/workflows`, `.kkcode/approvals`, `.kkcode/git`을 준비한다.

## Projects

- `list_projects() -> ProjectSummary[]`
- `pin_project(path) -> ProjectSummary`
- `forget_project(path) -> bool`

프로젝트 목록은 전역 `~/.kkcode/projects.json`에 저장한다.

## Permissions

- `evaluate_permission(mode, request) -> PermissionDecision`

권한 모드는 다음 네 가지다.

- ReadOnly
- ReviewAll
- Balanced
- Trusted

`Balanced`는 기본값이며 일반 workspace 편집은 자동 허용하고 위험 작업은 approval queue로 보낸다.

## Approvals

- `queue_approval(workspace, bundle) -> ApprovalBundle`
- `get_approval_queue(workspace) -> ApprovalBundle[]`
- `approve(workspace, id) -> ApprovalBundle`
- `reject(workspace, id, message?) -> ApprovalBundle`
- `request_changes(workspace, id, message) -> ApprovalBundle`

승인 기록은 `<workspace>/.kkcode/approvals/index.json`에 저장한다.

## Git

- `get_git_status(workspace) -> GitStatus`
- `clone_repository(url, destination, auth_mode)`
- `fork_repository(repo, account?, destination)`
- `create_branch(workspace, name)`
- `commit(workspace, message)`
- `push(workspace)`
- `open_pr(workspace, title, body) -> String`

Git 기본 조작은 시스템 `git`을 사용한다. GitHub fork/PR은 `gh` CLI를 우선 사용하고, fallback으로 GitHub token API를 사용한다.

## Sessions and Messages

- `list_sessions(workspace) -> ConversationIndex`
- `switch_session(workspace, id_or_title) -> ConversationSession`
- `send_message(workspace, session_id, agent?, content, events?) -> String`

메시지 기록은 프로젝트별 `.kkcode/sessions/<id>/transcript.jsonl`에 남긴다.

## Workflow and Plan

- `start_workflow(goal, workspace, events?)`
- `get_plan_state(workspace) -> Task[]`

장기 작업은 `CoreEvent`를 방출한다. IDE는 이를 timeline, progress, terminal/log panel에 표시한다.

## CoreEvent

대표 이벤트는 다음과 같다.

- TaskStarted
- TaskProgress
- TaskCompleted
- TaskFailed
- FileChanged
- PatchProposed
- ApprovalRequired
- ApprovalResolved
- CommandStarted
- CommandOutput
- CommandFinished
- AgentStarted
- AgentMessage
- ToolCallRequested
- ToolCallCompleted
- GitOperationStarted
- GitOperationCompleted
- GitOperationFailed
