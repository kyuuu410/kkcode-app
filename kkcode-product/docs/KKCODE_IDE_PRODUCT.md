# KKcode IDE Product

## 정체성

KKcode IDE는 코드 편집기, 터미널, AI 에이전트 런타임, SPEC/plan 기반 작업 관리, 세션 메모리, 검증/리뷰/복구를 하나의 작업공간에서 운영하는 독립 AI-native IDE다.

목표는 VSCode를 그대로 복제하는 것이 아니다. Codex/Claude Code의 빠른 작업 감각을 유지하면서, 계획 기반 오케스트레이션과 멀티에이전트 운영을 IDE 수준으로 시각화한다.

## 제품 원칙

- 채팅이 아니라 작업이 중심이다.
- 사용자 요청은 `SPEC.md`와 `plan.md`로 고정된다.
- 에이전트는 역할, 모델, 세션, 메모리, 도구 권한을 가진 작업 주체다.
- 사용자는 현재 task, 변경 파일, 실행 명령, 실패 원인, 승인 대기 항목을 항상 볼 수 있어야 한다.
- 기본 권한 모드는 `Balanced`다.
- GitHub 중심의 clone, fork, branch, commit, push, PR 흐름을 지원한다.
- 프로젝트 이동은 프로젝트 런처에서 자연스럽게 처리한다.

## 주요 구성

- KKcode Core: workflow, agent, session, memory, MCP, permission, approval, Git integration
- KKcode CLI: Core를 터미널 UX로 렌더링하는 어댑터
- KKcode IDE: Tauri + React + Monaco + xterm 기반 독립 앱

## 권한 모드

- Read Only: 읽기와 분석만 허용
- Review All: 모든 변경을 승인 후 적용
- Balanced: 일반 편집은 자동, 위험 작업은 승인 요청
- Trusted: 대부분 자동, 삭제/외부 경로/credential/Git push 같은 고위험 작업은 승인 요청

## GitHub 중심 작업

- 로컬 폴더 열기
- 새 프로젝트 생성
- GitHub SSH/HTTPS clone
- GitHub fork 후 열기
- task별 branch 생성
- 승인된 변경 commit
- 사용자 승인 후 push/PR 생성

## 성공 기준

- CLI와 IDE가 같은 Core 계약을 사용한다.
- `.kkcode` 상태가 프로젝트별로 독립된다.
- 모든 장기 작업은 event stream으로 UI에 표시된다.
- 승인 피로도를 줄이기 위해 파일별 diff 승인 대신 Approval Bundle을 사용한다.
