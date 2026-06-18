# KKcode Desktop Architecture

## Stack

- Tauri
- React
- TypeScript
- Monaco Editor
- xterm

## Directory

```text
apps/desktop
  package.json
  index.html
  src/
    App.tsx
    main.tsx
    styles.css
    types.ts
  src-tauri/
    Cargo.toml
    tauri.conf.json
    src/main.rs
```

## UI Panels

- ProjectLauncher
- WorkspaceExplorer
- EditorArea
- AgentPanel
- PlanPanel
- ApprovalPanel
- TerminalPanel
- TimelinePanel

## Tauri Command Boundary

Tauri commands는 Core API를 감싼다.

- `open_workspace`
- `list_projects`
- `set_permission_mode`
- `get_approval_queue`
- `approve`
- `reject`
- `request_changes`
- `get_git_status`
- `clone_repository`
- `fork_repository`
- `send_message`
- `start_workflow`
- `get_plan_state`

## Event Stream

장기 작업은 한 번의 응답으로 끝내지 않는다.

1. React가 Tauri command를 호출한다.
2. Rust Core가 작업을 시작한다.
3. Core가 `CoreEvent`를 방출한다.
4. Tauri가 frontend event로 전달한다.
5. React가 timeline, progress, terminal panel, approval panel을 업데이트한다.

## 구현 원칙

- IDE UI는 ANSI 로그를 파싱하지 않는다.
- CLI와 IDE는 같은 Core API를 사용한다.
- `.kkcode` 내부 파일은 사용자가 직접 편집하는 대상이 아니라 IDE 상태 저장소다.
- Git push, fork, PR, MCP 설치, 외부 경로 수정은 반드시 권한 평가를 거친다.
