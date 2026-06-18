# kkcode-core 추출 설계

## 목적

`DAACS_CLI`에 섞여 있는 Core 후보 코드를 제품용 `kkcode-core`로 분리한다.

목표는 단순 복사가 아니다. `kkcode-core`는 CLI, Tauri, Code-OSS UI를 모르는 독립 엔진이어야 한다. CLI와 IDE는 이 Core를 호출하는 어댑터가 된다.

## 현재 문제

### 1. 단일 Cargo에 모든 것이 섞여 있음

현재 `DAACS_CLI/Cargo.toml`에는 Core, CLI, TUI, Tauri bridge, provider, workflow, terminal 관련 의존성이 한 번에 들어 있다.

예:

- `clap`, `inquire`, `indicatif`, `console`, `colored`: CLI/UI 성격
- `ratatui`, `crossterm`: TUI 성격
- `portable-pty`: Tauri prototype terminal 성격
- `tokio`, `serde`, `anyhow`, `chrono`, `uuid`, `flume`: Core에서도 필요

분리 후에는 Core 의존성과 adapter 의존성을 나눠야 한다.

### 2. Core가 CLI 모듈을 직접 참조함

현재 Core 후보가 CLI에 의존하는 대표 지점:

- `src/core/api.rs`가 `crate::cli::conversation`을 사용
- `src/core/api.rs`의 `start_workflow`가 `crate::cli::run::start_new_project`를 직접 호출
- `src/core/agent_memory.rs`가 `crate::cli::conversation`을 사용
- `src/core/agent_runtime.rs`가 `crate::cli::conversation`을 사용
- `src/core/workspace.rs`가 `crate::cli::conversation`을 사용

이 구조는 제품 Core로 적합하지 않다. 세션/대화 저장소는 `cli`가 아니라 `core::sessions`로 이동해야 한다.

### 3. Core 후보에 깨진 한글 문자열이 많음

문제가 되는 영역:

- `src/core/agent_runtime.rs`
- `src/config/agents.rs`
- `src/core/permissions.rs`
- `src/core/files.rs`
- `src/core/workspace.rs`
- `src/mcp/mod.rs`
- `src/cli/conversation.rs`

이 문자열은 사용자 메시지, 에이전트 역할 계약, 도구 설명, 에러 메시지에 직접 들어간다. Core 추출 전후로 반드시 정상 한글로 복구하거나 외부 리소스로 분리해야 한다.

### 4. Workflow가 CLI logger/checkpoint에 의존함

현재 `src/graph/workflow.rs`는 `crate::logger`와 `crate::session::save_checkpoint`를 직접 호출한다.

제품 Core에서는 workflow가 UI logger를 호출하면 안 된다. 대신 `CoreEvent`를 방출하고, checkpoint 저장은 Core 내부 workflow store로 처리해야 한다.

### 5. Tauri prototype이 Core와 CLI를 섞어 호출함

`apps/desktop/src-tauri/src/main.rs`는 `KkcodeCore`를 호출하면서도 `kkcode::cli::conversation`을 직접 호출한다.

이 앱은 reference로 유지하되, 제품 기준 API 설계에는 포함하지 않는다.

## 목표 구조

제품 루트 기준 구조는 다음과 같다.

```text
KKcode/
  kkcode-core/
    Cargo.toml
    src/
      lib.rs
      api/
      agents/
      approvals/
      config/
      documents/
      events/
      files/
      git/
      memory/
      mcp/
      models/
      permissions/
      projects/
      sessions/
      skills/
      storage/
      workflow/
      workspace/
    resources/
      agents/
      prompts/
      defaults/
    tests/

  kkcode-core-host/
    Cargo.toml
    src/
      main.rs
      rpc.rs
      event_stream.rs

  kkcode-ide/
    Code-OSS fork

  kkcode-product/
    docs/
```

`kkcode-core-host`는 3단계에서 만들 대상이다. 2단계에서는 `kkcode-core`의 crate 구조와 API 계약만 확정한다.

## kkcode-core 모듈 설계

### api

역할:

- 외부 adapter가 호출하는 typed API facade

대표 API:

- `open_workspace(path)`
- `list_projects()`
- `pin_project(path)`
- `forget_project(path)`
- `list_sessions(workspace)`
- `create_session(workspace, title, agent, model)`
- `switch_session(workspace, id_or_title)`
- `read_transcript(workspace, session_id)`
- `send_message(workspace, session_id, agent, content, options, events)`
- `start_workflow(workspace, goal, options, events)`
- `get_plan_state(workspace)`
- `get_approval_queue(workspace)`
- `approve(workspace, id)`
- `reject(workspace, id, message)`
- `get_git_status(workspace)`

원칙:

- API는 UI 타입을 반환하지 않는다.
- 모든 장기 작업은 `CoreEvent`를 방출한다.

### workspace / storage / projects

가져올 후보:

- `src/core/storage.rs`
- `src/core/workspace.rs`
- `src/core/projects.rs`

수정 필요:

- 깨진 한글 에러 메시지 복구
- `workspace::open_workspace`에서 세션 수 계산 시 `core::sessions` 사용
- 프로젝트 상태 저장소는 계속 `~/.kkcode/workspaces/<name>-<hash>` 유지

### sessions

가져올 후보:

- `src/cli/conversation.rs`

이동 후 이름:

- `src/sessions/mod.rs`
- `src/sessions/transcript.rs`
- `src/sessions/index.rs`

수정 필요:

- `cli` 네임스페이스 제거
- 깨진 한글 메시지 복구
- `ConversationSession`, `ConversationIndex`, `ConversationTranscriptEntry`를 Core public type으로 승격

### memory

가져올 후보:

- `src/core/agent_memory.rs`
- `src/agents/agent_runtime.rs` 일부 memory helper

수정 필요:

- `cli::conversation` 참조를 `sessions`로 변경
- 에이전트별 memory 파일 정책 정리
- memory prompt 길이 제한 정책을 config로 이동

### agents

가져올 후보:

- `src/core/agent_runtime.rs`
- `src/config/agents.rs`
- `src/agents/engine.rs` 일부 라우팅 개념
- `src/agents/architect.rs` 일부 SPEC/plan 생성 prompt

수정 필요:

- agent default를 Rust string literal에서 `resources/agents/*.toml` 또는 `resources/agents/*.md`로 분리
- 깨진 한글 시스템 prompt 복구
- `AgentRuntime`은 workflow task 실행과 일반 AI Console 대화를 모두 지원해야 함
- 내부 도구 호출은 `ToolCallPlan`으로 typed 처리

유지할 방향:

- agent는 단순 skills 묶음이 아니라 역할, 모델, 메모리, 도구 권한, 출력 계약, 런타임 계약을 가진 작업 주체다.
- MCP는 무조건 쓰는 것이 아니라 필요할 때만 호출한다.

### models

가져올 후보:

- `src/clients/provider.rs`
- `src/clients/provider_impls.rs`
- `src/clients/cli_client.rs`
- `src/clients/cli_support.rs`
- `src/clients/glm_client.rs`
- `src/clients/deepseek_client.rs`

수정 필요:

- `logger` 직접 호출 제거
- 실행 이벤트는 `CoreEvent::CommandStarted/Output/Finished` 또는 `AgentRunProgress`로 방출
- managed AI console용 request/response 실행과 raw CLI terminal 실행을 명확히 분리

제외:

- `src/clients/persistent_session.rs`는 현재 방식 그대로 제품 Core에 넣지 않는다. 장기 PTY 기반 raw CLI는 Code-OSS Terminal 쪽에서 처리한다.

### mcp

가져올 후보:

- `src/mcp/mod.rs`

수정 필요:

- `clients::cli_support`에 대한 의존을 `models::cli_support` 또는 공용 process util로 이동
- 깨진 한글 메시지 복구
- catalog sync 같은 network 작업은 permission/approval 정책과 연결
- Codex/Claude MCP config 동기화는 Core 기능으로 유지하되 UI는 IDE에서 제공

### files

가져올 후보:

- `src/core/files.rs`

역할:

- AI와 workflow가 안전하게 workspace 파일을 읽고 쓰는 API

주의:

- IDE의 Explorer/Editor를 대체하지 않는다.
- Code-OSS는 자체 file service/editor를 사용한다.
- Core files API는 에이전트 도구와 approval payload 처리용이다.

수정 필요:

- 깨진 에러 메시지 복구
- 파일 크기 제한 정책 config화
- binary/text 판단을 명확히 유지

### permissions / approvals

가져올 후보:

- `src/core/permissions.rs`
- `src/core/approvals.rs`

수정 필요:

- 깨진 한글 reason 복구
- `PermissionRequest`에 workspace 외부 접근, network, install, credential, Git push/fork/PR 기준 유지
- approval bundle payload schema 안정화

### git

가져올 후보:

- `src/core/git.rs`

수정 필요:

- GitHub 관련 기능은 `gh` CLI 우선, token API fallback 정책 유지
- push/fork/PR은 approval과 연결
- Code-OSS Git UI와 충돌하지 않도록 Core는 AI workflow용 Git operation provider로 둠

### documents

가져올 후보:

- `src/document/spec_md.rs`
- `src/document/plan_md.rs`
- `src/document/review_md.rs`
- `src/document/test_report_md.rs`
- `src/document/release_gate_md.rs`
- `src/document/report_md.rs`

수정 필요:

- `plan_md.rs`가 `graph::state::Task`에 직접 묶여 있으므로 `workflow::Task` 타입으로 이동
- SPEC/plan markdown은 source of truth가 아니라 typed task state의 렌더링 결과로 유지

### workflow

가져올 후보:

- `src/graph/state.rs`
- `src/graph/workflow.rs`
- `src/graph/edge.rs`
- `src/graph/nodes/*`
- `src/graph/verifier/*`

수정 필요:

- `CLIState`를 제품 Core 타입으로 재설계
- `logger` 직접 호출 제거
- `session::save_checkpoint` 직접 호출 제거
- workflow checkpoint를 `storage/workflows` 아래로 이동
- `InterviewNode`는 CLI prompt에 의존하지 않는 headless workflow mode와 IDE interactive mode를 분리

권장 타입:

- `WorkflowRun`
- `WorkflowPhase`
- `WorkflowArtifact`
- `PlanTask`
- `TaskStatus`
- `AgentKind`
- `WorkflowCheckpoint`

### skills

가져올 후보:

- `src/skills/loader.rs`
- `src/skills/skill.rs`

수정 필요:

- `logger` 직접 호출 제거
- workspace/project/global skills lookup 경로 명확화
- Code-OSS extension에서 skills 상태를 보여줄 수 있게 summary API 제공

## 제외할 모듈

제품 Core로 옮기지 않는다.

- `src/ui/*`
- `src/tui/*`
- `src/cli/repl.rs`
- `src/cli/commands.rs`
- `src/cli/args.rs`
- `apps/desktop/*`
- `src/middleware/self_healing.rs` 현재 형태
- `src/clients/persistent_session.rs` 현재 형태
- `src/agents/task_runner.rs` 삭제된 구형 잔재
- `examples/*`, `src/bin/test_*`, 구형 `tests/*`

CLI는 나중에 `kkcode-cli` adapter로 다시 구성한다.

## Cargo 의존성 분리

### kkcode-core에 둘 의존성

필수:

- `tokio`
- `serde`
- `serde_json`
- `toml`
- `anyhow`
- `thiserror`
- `async-trait`
- `dirs`
- `uuid`
- `chrono`
- `flume`
- `git2`
- `sha2`
- `regex`
- `walkdir`
- `reqwest`

조건부/검토:

- `tree-sitter`, `tree-sitter-rust`, `tree-sitter-python`, `tree-sitter-typescript`
- `portable-pty`: Core host/raw terminal에는 필요할 수 있으나 Core 본체에는 넣지 않는 쪽이 우선

### kkcode-core에서 제외할 의존성

- `clap`
- `inquire`
- `indicatif`
- `console`
- `colored`
- `ratatui`
- `crossterm`
- Tauri 관련 의존성

## 추출 순서

### 1차: 순수 도메인 기반

1. `storage`
2. `permissions`
3. `events`
4. `approvals`
5. `projects`
6. `workspace`
7. `files`

이 단계는 외부 의존과 UI 의존이 적다.

### 2차: 세션/메모리

1. `cli::conversation`을 `sessions`로 이동
2. `agent_memory`를 `memory`로 이동
3. `workspace`와 `agent_runtime`이 `sessions`를 참조하도록 변경

### 3차: 모델/에이전트

1. `clients`를 `models`로 이동
2. logger 제거
3. `config::agents`를 resources 기반으로 정리
4. `agent_runtime` 이동
5. tool loop와 MCP 연결

### 4차: MCP/skills

1. `mcp`
2. `skills`
3. 외부 도구 동기화
4. catalog sync

### 5차: 문서/workflow

1. `documents`
2. `workflow` 타입 재설계
3. 기존 `graph` 노드 이식
4. checkpoint 저장소 이식
5. CoreEvent 기반 progress 전환

## 인코딩 복구 정책

단순히 깨진 문자열을 부분 수정하지 않는다. 다음 원칙으로 복구한다.

1. 사용자-facing 메시지는 `resources/messages/ko.toml` 후보로 분리한다.
2. agent default prompt는 `resources/agents/*.toml` 또는 `resources/agents/*.md`로 분리한다.
3. 코드 안에는 짧고 안정적인 key 또는 영어 내부 식별자만 둔다.
4. Core API error는 typed error + 한국어 표시 메시지로 분리한다.

우선순위:

1. `config/agents.rs`
2. `core/agent_runtime.rs`
3. `core/permissions.rs`
4. `core/files.rs`
5. `core/workspace.rs`
6. `mcp/mod.rs`
7. `sessions`

## 테스트 전략

### 단위 테스트

- workspace state dir가 프로젝트 밖에 생성되는지
- permission mode별 decision
- approval queue/approve/reject
- session create/switch/delete/rename
- transcript append/read
- memory prompt compile
- plan.md parse/render
- MCP call block parse/strip

### 통합 테스트

- `open_workspace -> create_session -> send_message` dry run
- `workspace.write_file` approval path
- `git.status` on non-git and git workspace
- `SPEC.md -> plan.md parse -> task state render`

### 제품 검증

- `kkcode-core`만 `cargo check`
- `kkcode-core-host`에서 JSON-RPC smoke test
- `kkcode-ide`에서 bridge 연결 smoke test

## 완료 기준

2단계는 다음 조건을 만족하면 완료다.

- `kkcode-core`로 가져갈 모듈과 제외할 모듈이 정리됨
- crate 구조가 정리됨
- 의존성 분리 기준이 정리됨
- 인코딩 복구 정책이 정리됨
- 추출 순서가 정리됨
- 다음 단계에서 실제 `kkcode-core` crate 생성을 시작할 수 있음

## 다음 단계

3단계가 아니라, 먼저 `2-실행 단계`로 실제 `kkcode-core` crate 골격을 만든다.

다음 작업:

1. `C:\Users\dlrbr\Desktop\KKcode\kkcode-core\Cargo.toml` 생성
2. `src/lib.rs`와 1차 도메인 모듈 골격 생성
3. `storage`, `permissions`, `events`, `approvals`, `projects`, `workspace`, `files` 이식
4. 깨진 메시지는 이식하면서 정상 한글로 복구
5. `cargo check` 통과
