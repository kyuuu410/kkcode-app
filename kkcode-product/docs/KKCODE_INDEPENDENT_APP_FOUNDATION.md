# KKcode Independent App Foundation

## 결정

KKcode는 Code-OSS fork 안에 에이전트 콘솔을 얹는 방향을 장기 중심으로 삼지 않는다. 최종 제품은 독립 데스크톱 앱으로 설계한다.

Code-OSS 기반 `kkcode-ide`는 당분간 참고 구현, 실험장, 일부 기능 검증용으로 유지한다. 하지만 제품 UI의 기준은 독립앱에 둔다.

## 왜 독립앱인가

영상 레퍼런스의 핵심은 채팅창이 아니다. 사용자가 요청한 작업을 에이전트가 분석하고, 생각하고, 파일을 수정하고, 결과를 요약하고, 사용자가 승인하거나 수정 요청하는 전체 흐름이 한 화면에서 자연스럽게 보이는 작업 콘솔이다.

VS Code workbench contribution 안에서도 비슷한 UI를 만들 수는 있지만, 장기적으로는 다음 제약이 크다.

- 레이아웃, 타이포그래피, 사이드바 구조가 VS Code workbench 규칙에 강하게 묶인다.
- 에이전트 작업 패널을 제품의 중심 경험으로 만들기 어렵다.
- 프로젝트 런처, 작업 타임라인, 승인 카드, 파일 미리보기, 터미널, MCP 관리 화면을 하나의 제품 언어로 통합하기 어렵다.
- Code-OSS 업데이트와 제품 커스터마이징 비용이 계속 충돌한다.

따라서 KKcode는 `kkcode-core`를 제품 엔진으로 고정하고, 독립 데스크톱 앱이 이 엔진을 호출하는 구조로 간다.

## 제품 구조

```text
KKcode/
  kkcode-core/
    Rust 기반 제품 엔진

  apps/desktop/
    독립 데스크톱 앱
    Tauri + React + TypeScript

  kkcode-ide/
    Code-OSS fork
    참고 구현 및 호환성 실험장

  kkcode-product/
    제품 설계, UX 기준, 아키텍처 문서
```

## 권장 스택

1차 독립앱 스택은 다음으로 고정한다.

- Tauri: 데스크톱 shell, native command bridge, 보안 경계
- React: UI 구성
- TypeScript: frontend state, client contract
- Monaco Editor: 코드 편집기
- xterm: 터미널
- Rust `kkcode-core`: 세션, 에이전트, 승인, 파일, 프로젝트, 이벤트 스트림

Electron은 Code-OSS fork와 자연스럽지만, 독립앱으로 새로 설계할 경우 앱 크기와 제품 통제 면에서 Tauri가 더 유리하다. 기존 `kkcode-core`가 Rust인 점도 Tauri 선택을 뒷받침한다.

## 핵심 원칙

### 1. Core는 UI를 모른다

`kkcode-core`는 React, Tauri, Monaco, xterm, VS Code API를 몰라야 한다.

Core가 제공하는 것은 typed API와 event stream이다.

- workspace 열기
- session 생성/조회/삭제
- message 전송
- run event stream
- approval queue
- approve/reject/request changes
- file payload 적용
- git/workflow/mcp 상태 조회

### 2. UI의 기본 단위는 message가 아니라 run이다

에이전트 작업은 `run_id` 단위로 묶는다.

하나의 run은 다음 요소를 가진다.

- 사용자 요청
- 작업 상태 타임라인
- 생각/분석/도구 실행 이벤트
- 수정된 파일 또는 산출물
- 승인 필요 카드
- 최종 요약
- 후속 수정 요청 입력

따라서 UI는 일반 채팅 로그가 아니라 `RunCard` 목록을 중심으로 렌더링한다.

### 3. 승인 UX는 별도 목록이 아니라 작업 카드에 붙는다

승인은 사용자가 작업 맥락 안에서 판단해야 한다.

나쁜 구조:

- 우측 어딘가에 전역 approval queue만 표시
- 어떤 요청의 결과인지 사용자가 추적해야 함

좋은 구조:

- 특정 `RunCard` 아래에 `검토 필요` 카드 표시
- 변경 파일, 위험 이유, diff, 적용 범위를 함께 표시
- `승인`, `수정 요청`, `거절`, `diff 보기` 액션 제공

### 4. 중앙 결과 영역은 파일/산출물 뷰어다

독립앱의 화면은 좌측 콘솔 하나로 끝나지 않는다. 기본 구조는 다음과 같다.

```text
┌────────────────────────────────────────────────────────────┐
│ Top Bar: project, branch, model, permission mode            │
├───────────────┬──────────────────────────┬─────────────────┤
│ Project Rail  │ Agent Work Console       │ Artifact Viewer │
│ Sessions      │ Run timeline             │ Monaco/Diff     │
│ Files         │ Composer                 │ Preview         │
├───────────────┴──────────────────────────┴─────────────────┤
│ Terminal / Logs / Problems / MCP                            │
└────────────────────────────────────────────────────────────┘
```

영상의 우측 한글 편집기처럼, KKcode에서는 우측 또는 중앙 결과 영역이 코드 파일, diff, markdown preview, terminal output, generated artifact를 보여주는 역할을 한다.

### 5. Raw CLI와 Managed Agent는 분리한다

Codex, Claude Code, Gemini CLI 같은 원본 CLI를 그대로 쓰는 경험과 KKcode가 관리하는 에이전트 실행은 다르다.

- Managed Agent: `kkcode-core`의 session, memory, approvals, file payload, run timeline과 연결된다.
- Raw CLI: xterm 기반 터미널에서 원본 CLI를 거의 그대로 실행한다.

둘은 같은 제품 안에 있을 수 있지만, 같은 UI 모델로 섞지 않는다.

## 초기 화면 설계

### Project Rail

- 새 프로젝트
- 로컬 폴더 열기
- GitHub clone
- 최근 프로젝트
- 고정 프로젝트
- 세션 목록
- 도구/MCP
- 설정

### Agent Work Console

영상 레퍼런스의 좌측 앱을 KKcode식으로 재해석한 영역이다.

구성:

- 작업 제목
- 사용자 요청 카드
- run timeline
- event rows
- result summary
- approval card
- composer

이벤트 row 예시:

- `프로젝트 분석 완료`
- `12초 동안 생각 완료`
- `파일 수정 중...`
- `테스트 실행 중...`
- `검토 필요`
- `변경 적용 완료`

### Composer

하단 입력창은 단순 textarea가 아니다.

- 첨부 파일 chip
- 현재 열린 파일 chip
- 선택 영역 chip
- 작업 모드 chip: `확인 후 수정`, `바로 제안`, `계획 먼저`
- 모델 선택
- 권한 모드 표시
- 실행/중단 버튼

### Artifact Viewer

지원 우선순위:

1. Text/code editor: Monaco
2. Diff viewer: Monaco diff
3. Markdown preview
4. Image preview
5. Terminal output
6. PDF/document preview

## Core event taxonomy

독립앱 UI를 위해 Core event는 의미 있는 타입으로 정리되어야 한다.

초기 이벤트 타입:

- `run_started`
- `thought_started`
- `thought_finished`
- `analysis_started`
- `analysis_finished`
- `tool_started`
- `tool_finished`
- `file_change_proposed`
- `file_change_applied`
- `approval_requested`
- `approval_resolved`
- `summary`
- `run_failed`
- `run_finished`

현재 `kkcode-core-host`의 NDJSON stream은 시작점으로 충분하다. 다음 단계에서는 raw message를 UI에서 억지로 해석하지 않도록 Core 쪽 이벤트 의미를 더 명확히 해야 한다.

## 구현 순서

### 1단계: 앱 골격

- `apps/desktop` 생성
- Tauri + React + TypeScript 기본 앱 구성
- 앱 shell 레이아웃 구성
- `kkcode-core-host` 또는 Tauri command를 통해 Core API 연결
- session list/create/read/send smoke test

### 2단계: Inserty 스타일 Agent Console

- `RunCard` 렌더링
- event timeline 렌더링
- composer 구성
- approval card 연결
- run_id별 transcript grouping

### 3단계: Artifact Viewer

- Monaco editor 연결
- file open/read/write bridge
- diff viewer 연결
- run event에서 파일 변경 chip 클릭 시 viewer 열기

### 4단계: Workspace 기능

- 프로젝트 열기
- 파일 트리
- 터미널 xterm 연결
- git status
- 최근 프로젝트 저장

### 5단계: 고도화

- MCP/도구 관리
- workflow/plan panel
- memory/session inspector
- GitHub clone/fork/PR
- 문서/PDF preview

## 당장 버릴 것과 살릴 것

### 살릴 것

- `kkcode-core`
- `kkcode-core-host`
- session API
- transcript persistence
- `run_id`
- streaming event
- approval queue
- file payload approval flow
- `kkcode-ide`에서 검증한 console service/client 개념

### 버릴 것 또는 비중 축소

- VS Code workbench view 중심 UI
- VS Code CSS variable에 묶인 콘솔 스타일
- Code-OSS extension contribution을 제품 UI의 중심으로 보는 관점
- 단순 채팅 로그 중심 Agent Console

## 성공 기준

1차 성공 기준은 다음이다.

- 독립앱을 실행하면 프로젝트를 열 수 있다.
- 세션을 만들고 메시지를 보낼 수 있다.
- Core stream event가 UI timeline으로 표시된다.
- 하나의 요청이 `run_id` 기준으로 카드화된다.
- 승인이 필요한 작업은 해당 run 카드 안에서 검토할 수 있다.
- 파일 변경 결과를 중앙 viewer 또는 diff에서 볼 수 있다.

이 기준이 충족되면, KKcode는 더 이상 VS Code fork에 붙은 보조 AI 패널이 아니라 독립 AI-native IDE 제품으로 볼 수 있다.
