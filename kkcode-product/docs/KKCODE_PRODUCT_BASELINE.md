# KKcode 제품 기준선

## 목적

이 문서는 KKcode IDE 제품화 작업의 기준선을 고정한다. 앞으로의 작업은 기존 Tauri 프로토타입을 계속 고치는 방향이 아니라, Code-OSS 기반 독립 IDE와 분리된 `kkcode-core`를 만드는 방향으로 진행한다.

## 제품 정체성

KKcode는 단순 코딩 챗봇이 아니다.

KKcode는 Code-OSS/VS Code급 편집기 경험을 기반으로, 프로젝트별 대화 세션, 역할 에이전트, 메모리, MCP/도구, 권한 승인, Git, SPEC/plan/workflow를 통합하는 AI-native 개발 IDE다.

## 현재 작업 공간

### 원본/참고 저장소

- 경로: `C:\Users\dlrbr\Desktop\DAACS_CLI`
- 현재 브랜치: `codex/recover-kkcode`
- 현재 커밋: `ba15b1d`
- 역할: 기존 CLI, Core 후보, Tauri 프로토타입, 복구된 기능을 확인하는 원본/참고 저장소
- 상태: 대량 변경 상태. 기존 변경을 되돌리거나 정리하지 않는다.

이 저장소에서 가져갈 것은 기능과 설계이며, 앞으로의 제품 소스 기준은 `C:\Users\dlrbr\Desktop\KKcode` 아래로 둔다.

### 제품 루트

- 경로: `C:\Users\dlrbr\Desktop\KKcode`
- 역할: 앞으로 KKcode 제품 작업의 기준 루트

하위 구성:

- `kkcode-ide`: Code-OSS 기반 KKcode IDE 제품 소스
- `kkcode-core`: Rust Core 엔진을 분리해 넣을 대상. 현재 비어 있음
- `kkcode-product`: 제품 설계, 기준선, 분석 문서 저장소

### Code-OSS fork

- 경로: `C:\Users\dlrbr\Desktop\KKcode\kkcode-ide`
- 현재 브랜치: `main`
- 현재 커밋: `127d83ae`
- 상태: clean
- 역할: 최종 제품 IDE shell

이 저장소는 Explorer, Editor, Terminal, Diff, Settings, Git, Extension Host 같은 IDE 기본기를 직접 재구현하지 않고 활용하기 위한 기반이다.

### 제품 문서 저장소

- 경로: `C:\Users\dlrbr\Desktop\KKcode\kkcode-product`
- 현재 문서:
  - `KKCODE_CORE_API.md`
  - `KKCODE_DESKTOP_ARCHITECTURE.md`
  - `KKCODE_IDE_PRODUCT.md`
  - `KKCODE_IDE_UX.md`
  - `KKCODE_VSCODE_FORK_ANALYSIS.md`

기존 문서는 참고하되, 다음 단계에서 인코딩과 제품 방향을 재정리한다.

## CodeGraph 기준선

### DAACS_CLI

- 인덱스 위치: `C:\Users\dlrbr\Desktop\DAACS_CLI\.codegraph`
- 파일: 643개
- 노드: 5,514개
- 엣지: 11,142개
- DB 크기: 13.32 MB
- 분석 문서: `docs/KKCODE_DAACS_CLI_CODEGRAPH_ANALYSIS.md`

결론:

- `src/core/*`에는 이미 IDE 제품에 필요한 Core API 후보가 상당 부분 존재한다.
- `src/graph/*`, `src/document/*`에는 SPEC/plan/workflow 엔진 후보가 있다.
- `src/core/agent_runtime.rs`, `src/core/agent_memory.rs`, `src/mcp/*`에는 에이전트/메모리/MCP 도구 사용 기반이 있다.
- `apps/desktop/*`는 최종 제품 shell이 아니라 Tauri 프로토타입/reference로 둔다.

### Code-OSS

- 분석 대상: VS Code/Code-OSS clone
- 분석 문서: `docs/KKCODE_VSCODE_FORK_ANALYSIS.md`

결론:

- Explorer, Editor, Terminal, Diff, Settings는 Code-OSS 기본 구현을 사용한다.
- KKcode가 새로 만들어야 하는 것은 AI Console, Agent Sessions, Core bridge, MCP/Tools 관리, Approval Bundle, SPEC/plan workflow UI다.

## 제품 소스 기준

앞으로의 기준은 다음과 같다.

1. `DAACS_CLI`는 원본/참고 저장소다.
2. `kkcode-core`는 기존 Rust Core 기능을 정리해서 옮길 제품 Core다.
3. `kkcode-ide`는 Code-OSS fork 기반 제품 IDE다.
4. `kkcode-product`는 설계/분석/결정 문서의 기준 저장소다.
5. Tauri 앱은 제품 UI가 아니라 reference implementation으로 둔다.

## 가져갈 기능

DAACS_CLI에서 제품 Core로 가져갈 후보:

- 프로젝트 외부 상태 저장소: `src/core/storage.rs`
- workspace open/settings/registry: `src/core/workspace.rs`, `src/core/projects.rs`
- CoreEvent 계약: `src/core/events.rs`
- 권한 모드: `src/core/permissions.rs`
- 승인 번들: `src/core/approvals.rs`
- Git/GitHub 조작: `src/core/git.rs`
- 에이전트 런타임: `src/core/agent_runtime.rs`
- 에이전트 메모리: `src/core/agent_memory.rs`
- MCP 등록/호출/동기화: `src/mcp/mod.rs`
- SPEC/plan 문서 계약: `src/document/spec_md.rs`, `src/document/plan_md.rs`
- workflow 엔진: `src/graph/*`
- 모델 CLI provider: `src/clients/*`
- skills loader: `src/skills/*`
- agent config: `src/config/agents.rs`

## 버릴 것 또는 참고만 할 것

- `apps/desktop/*`: Tauri shell 전체
- 직접 구현한 파일 탐색기, 에디터, 터미널, 패널 레이아웃
- `src/tui/*`: CLI dashboard
- `src/ui/*`: CLI console/banner/prompt UI
- `src/cli/repl.rs`, `src/cli/commands.rs`: CLI 어댑터로는 유지 가능하지만 제품 IDE 기준은 아님

## 즉시 해결해야 할 리스크

### 1. 인코딩 손상

여러 Rust 소스와 제품 문서에서 한글 문자열이 깨져 있다. 이 문제는 에이전트 역할 prompt, 사용자 메시지, 이벤트 로그 품질에 직접 영향을 준다.

처리 방침:

- Core 추출 전에 깨진 문자열을 복구하거나 외부 seed 파일로 분리한다.
- agent 기본 설정은 Rust 코드에 직접 박지 않고 TOML/Markdown seed로 관리한다.

### 2. Core와 CLI/IDE 경계 혼재

예시:

- 세션 로직이 `src/cli/conversation.rs`에 있음
- `KkcodeCore::start_workflow`가 `crate::cli::run::start_new_project`를 직접 호출함
- Tauri command가 Core와 CLI 모듈을 섞어 직접 호출함

처리 방침:

- `kkcode-core`는 CLI/Tauri/UI를 모르면 안 된다.
- CLI와 IDE는 Core의 adapter가 되어야 한다.

### 3. Tauri UI에 제품 기능을 계속 붙이는 위험

터미널, 파일 탐색, diff, editor, panel docking은 VS Code가 이미 잘 해결한 영역이다.

처리 방침:

- Tauri 앱 고도화는 중단한다.
- Code-OSS fork 안에서 제품 UI를 만든다.

## 다음 단계

1. `kkcode-core` crate 구조 설계
2. Core로 옮길 모듈과 제외할 모듈 확정
3. 인코딩 손상 복구 계획 수립
4. Code-OSS extension/bridge 방식 결정
5. `kkcode-core-host` JSON-RPC/Event stream 계약 설계

## 완료 기준

0단계는 다음 조건을 만족하면 완료다.

- 현재 저장소 상태와 역할이 문서로 고정됨
- 제품 작업 기준 루트가 `C:\Users\dlrbr\Desktop\KKcode`로 고정됨
- DAACS_CLI는 원본/참고 저장소로 분류됨
- Code-OSS fork는 최종 IDE shell로 분류됨
- Tauri 앱은 reference로 분류됨
- 다음 단계가 `kkcode-core` 추출 설계임이 명확해짐
