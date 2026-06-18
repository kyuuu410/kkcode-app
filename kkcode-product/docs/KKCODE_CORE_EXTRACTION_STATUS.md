# KKcode Core 추출 현황

## 현재 상태

`kkcode-core` 1차 독립 crate를 생성했습니다.

제품 위치:

- `C:\Users\dlrbr\Desktop\KKcode\kkcode-core`

이번 단계의 목표는 기존 `DAACS_CLI` 코드에서 IDE가 공통으로 사용할 수 있는 순수 Core 계층을 먼저 분리하는 것이었습니다. CLI, Tauri, 터미널, 모델 실행, UI 렌더링 의존은 넣지 않았습니다.

## 포함된 모듈

- `commands`: IDE/CLI 어댑터가 호출할 단일 `CoreApi` command boundary
- `storage`: 전역 상태 디렉터리, 작업공간별 상태 디렉터리, 설정 저장/로드
- `events`: IDE/CLI 어댑터가 받을 수 있는 CoreEvent 타입과 이벤트 emitter
- `permissions`: Read Only, Review All, Balanced, Trusted 권한 정책
- `approvals`: Approval Bundle 생성, 조회, 승인/거절/수정요청 상태 저장
- `projects`: 최근 프로젝트, 즐겨찾기, 마지막 세션 정보 관리
- `sessions`: 프로젝트별 대화 세션, transcript, agent/model 메타데이터, memory 디렉터리 관리
- `workspace`: 작업공간 열기, `.git`, `SPEC.md`, `plan.md`, 세션 수 상태 확인
- `files`: 파일 목록, 읽기, 쓰기, 승인 기반 변경 payload 적용

## 중요한 설계 결정

- `.kkcode` 상태는 프로젝트 폴더 안에 만들지 않습니다.
- 작업공간별 상태는 OS 데이터 디렉터리 아래 `KKcode/workspaces/<name-hash>`에 저장합니다.
- `kkcode-core`는 UI를 모릅니다. IDE와 CLI는 Core API와 CoreEvent를 통해 연결합니다.
- 파일 변경은 권한 모드와 위험도에 따라 즉시 적용 또는 Approval Bundle로 분기합니다.
- 세션 메모리는 프로젝트별/세션별로 분리됩니다.

## 검증

staging crate:

- `cargo check --manifest-path target\kkcode-core-stage\Cargo.toml` 통과
- `cargo test --manifest-path target\kkcode-core-stage\Cargo.toml` 통과
- 11개 테스트 통과

제품 crate:

- `cargo check --manifest-path C:\Users\dlrbr\Desktop\KKcode\kkcode-core\Cargo.toml` 통과
- `cargo test --manifest-path C:\Users\dlrbr\Desktop\KKcode\kkcode-core\Cargo.toml` 통과
- 12개 테스트 통과

## 1차 command boundary

`CoreApi`를 추가했습니다. IDE와 CLI는 내부 모듈을 직접 호출하지 않고 아래 command boundary를 우선 사용합니다.

- `open_workspace(path)`
- `list_projects()`
- `pin_project(path, pinned)`
- `forget_project(path)`
- `list_sessions(workspace)`
- `active_or_create_session(workspace, title)`
- `create_session(workspace, title, agent, model)`
- `switch_session(workspace, id_or_title)`
- `rename_session(workspace, id, title)`
- `delete_session(workspace, id)`
- `append_transcript(workspace, session_id, entry)`
- `read_transcript(workspace, session_id)`
- `list_files(workspace, relative)`
- `read_file(workspace, relative)`
- `write_file(workspace, patch, mode)`
- `get_approval_queue(workspace)`
- `approve(workspace, id)`
- `reject(workspace, id, note)`
- `request_changes(workspace, id, message)`
- `apply_approved_file_payload(workspace, approval_id)`

`CoreApi`는 중요한 상태 변화에 대해 `CoreEvent`를 방출합니다.

- 작업공간 열림
- 파일 변경
- 승인 필요
- 승인 처리 완료

## 다음 단계

다음 단계는 `DAACS_CLI`와 기존 Tauri reference app이 이 `kkcode-core`를 참조하도록 얇은 어댑터를 만드는 것입니다.

우선순위는 아래 순서가 맞습니다.

1. `kkcode-core` public API를 IDE에서 호출하기 쉬운 command boundary로 고정
2. 기존 Tauri reference app의 파일/세션/프로젝트/승인 로직을 `kkcode-core` 호출로 교체
3. CLI의 `.kkcode` 세션/메모리 경로 계산을 `kkcode-core::storage`와 `kkcode-core::sessions`로 교체
4. Code-OSS fork 쪽 extension host 또는 native bridge에서 호출할 API surface 확정
5. agent/model/MCP/runtime 계층을 2차 Core 추출 대상으로 분리
