# KKcode 저장소 구조 기준

## 목적

이 문서는 KKcode 제품 작업의 실제 저장소 구조를 고정한다. 앞으로 작업자는 `DAACS_CLI`, `kkcode-core`, `kkcode-ide`, `kkcode-product`의 역할을 혼동하지 않아야 한다.

## 최상위 제품 루트

제품 작업 루트는 다음 경로다.

```text
C:\Users\dlrbr\Desktop\KKcode
```

구성은 다음과 같이 고정한다.

```text
KKcode/
  kkcode-core/      Rust 기반 KKcode 엔진
  kkcode-ide/       Code-OSS 기반 KKcode IDE
  kkcode-product/   제품 설계/분석/결정 문서
```

## 각 디렉터리 역할

### kkcode-core

역할:

- 에이전트 런타임
- 모델 CLI provider
- 세션/메모리
- MCP/도구 관리
- 권한/승인
- Git/GitHub 통합
- SPEC/plan/workflow 엔진
- CoreEvent 스트림

원칙:

- UI를 모르면 안 된다.
- Code-OSS, Tauri, CLI 출력 방식에 의존하지 않는다.
- CLI와 IDE는 `kkcode-core`를 호출하는 adapter다.
- 사용자-facing prompt/message는 가능한 한 Rust 코드에 직접 박지 않고 seed/config/resource 파일로 분리한다.

현재 상태:

- 비어 있음.
- 다음 단계에서 DAACS_CLI의 `src/core`, `src/mcp`, `src/config`, `src/clients`, `src/skills`, `src/document`, `src/graph` 중 제품에 필요한 모듈을 가져온다.

### kkcode-ide

역할:

- Code-OSS/VS Code 기반 독립 IDE shell
- Explorer, Editor, Terminal, Diff, Settings, Git, Extension Host 같은 IDE 기본 기능 제공
- KKcode AI Console, Agent Sessions, Tools/MCP, Approval, SPEC/plan workflow UI 제공

원칙:

- 파일 탐색기, 터미널, 에디터, diff viewer를 새로 만들지 않는다.
- VS Code 기본 구현을 최대한 활용한다.
- KKcode만의 차별 기능은 Core bridge와 UI contribution으로 붙인다.
- Tauri 프로토타입의 UI 문제를 반복하지 않는다.

현재 상태:

- Code-OSS clone.
- 현재 커밋 `127d83ae`.
- 현재 clean 상태.

### kkcode-product

역할:

- 제품 방향
- 아키텍처 결정
- UX 기준
- CodeGraph 분석
- Core/IDE bridge 설계
- 단계별 실행 계획

원칙:

- 중요한 결정은 먼저 문서화한다.
- 제품 방향이 바뀌면 이 폴더의 문서를 먼저 갱신한다.
- 실험 기록이 아니라 제품 결정 기록으로 관리한다.

## DAACS_CLI의 역할

`C:\Users\dlrbr\Desktop\DAACS_CLI`는 앞으로 제품 소스가 아니라 원본/참고 저장소다.

가져갈 것:

- 검증된 Core 후보 코드
- 기존 CLI workflow 동작
- 세션/메모리/에이전트/MCP 구현 아이디어
- CodeGraph 분석 결과

직접 이어서 고도화하지 않을 것:

- Tauri 앱 UI
- 직접 구현한 터미널
- 직접 구현한 파일 탐색기
- 직접 구현한 에디터
- CLI 전용 TUI/dashboard

## 작업 흐름 기준

앞으로 새 기능을 구현할 때 기준은 다음 순서다.

1. 제품 문서에 결정 기록
2. `kkcode-core`에 엔진/계약 구현
3. `kkcode-core-host` 또는 bridge로 IDE와 연결
4. `kkcode-ide`에서 Code-OSS UI에 붙임
5. 실제 제품 앱에서 검증

## 금지할 방향

- Tauri 앱을 최종 제품처럼 계속 고도화
- Code-OSS가 이미 해결한 터미널/파일탐색/에디터를 직접 재구현
- Core 코드가 Tauri command나 CLI 출력에 직접 의존
- 역할 에이전트 prompt를 깨진 한글 문자열로 Rust 코드 안에 계속 누적
- 제품 루트와 원본 DAACS_CLI를 혼용

## 다음 단계

다음 단계는 `kkcode-core` 추출 설계다.

확정해야 할 내용:

- `kkcode-core` crate 구조
- DAACS_CLI에서 가져올 모듈 목록
- 제외할 모듈 목록
- 인코딩 손상 복구 방식
- Core API와 CoreEvent를 IDE bridge에 노출하는 방식
