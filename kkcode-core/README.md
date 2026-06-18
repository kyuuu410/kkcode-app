# kkcode-core

`kkcode-core`는 KKcode IDE와 CLI가 공유할 Rust 기반 엔진이다.

## 담당 범위

- workspace 상태
- 프로젝트별 세션/메모리
- 에이전트 런타임
- 모델 CLI provider
- MCP/도구 호출
- 권한 모드와 승인 번들
- Git/GitHub 통합
- SPEC/plan/workflow 엔진
- CoreEvent 스트림

## 경계

`kkcode-core`는 UI를 직접 알면 안 된다.

금지:

- Tauri command 직접 의존
- Code-OSS UI 직접 의존
- CLI 출력 포맷 직접 의존
- terminal/editor/explorer 직접 구현

허용:

- typed API
- event stream
- 파일/세션/승인/Git/도구 도메인 로직
- 모델 CLI 실행 adapter

## 다음 작업

DAACS_CLI에서 Core 후보 모듈을 가져와 crate 구조를 만든다.
