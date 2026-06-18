# KKcode Agent Console 통합 현황

## 목표

KKcode IDE는 Code-OSS 기반 기본 개발 UX를 유지하면서 우측 보조 사이드바에 KKcode Agent Console을 배치합니다.

이 패널은 Antigravity식 Agent Manager와 Codex/Claude 앱의 프로젝트별 대화 세션 관리를 결합하는 영역입니다.

## 구현 원칙

- VS Code Explorer, Editor, Terminal, Git, Diff, MCP 기반은 최대한 재사용합니다.
- KKcode 고유 기능은 독립 contribution으로 둡니다.
- 한 파일에 기능을 몰아넣지 않고 `common`, `browser`, `media`로 나눕니다.
- Agent Console은 초기에는 shell만 두고, 이후 `kkcode-core::CoreApi`와 연결합니다.

## 추가된 Code-OSS 모듈

제품 fork 위치:

- `src/vs/workbench/contrib/kkcodeAgentConsole/common/kkcodeAgentConsole.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentConsole.contribution.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentConsoleView.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/media/kkcodeAgentConsole.css`

Workbench 진입점:

- `src/vs/workbench/workbench.common.main.ts`

## 현재 동작 범위

- 우측 Auxiliary Bar에 `KKcode` view container 등록
- 내부 view로 `Agent Console` 등록
- 대화 세션 탭, 빈 대화 상태, 입력창, 권한 모드 표시, 전송 버튼 shell 구성
- 실제 세션/에이전트/Core 연결은 다음 단계

## 다음 연결 단계

1. Code-OSS extension host 또는 native bridge에서 `kkcode-core::CoreApi` 호출 경로 만들기
2. `list_sessions`, `create_session`, `read_transcript`, `append_transcript`를 Agent Console view model에 연결
3. `CoreEvent`를 Agent Console timeline으로 축약 표시
4. 파일 링크 클릭 시 VS Code editor open API로 중앙 에디터 열기
5. MCP/Approval/Git 이벤트는 기존 Code-OSS UI와 연결

## 검증 상태

- 파일 구조와 workbench import 반영 완료
- `npm run compile-check-ts-native`는 현재 `kkcode-ide`에 `node_modules`가 없어 실행 불가
- 전체 타입 검증은 Code-OSS 의존성 설치 후 진행 필요

