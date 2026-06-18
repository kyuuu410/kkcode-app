# KKcode IDE 구현 상태

## 기준

KKcode IDE는 Code-OSS를 기반으로 만든다. Git, 파일 탐색기, 에디터, 터미널, 검색, diff, SCM 같은 기본 IDE 기능은 새로 만들지 않고 Code-OSS의 기존 구현을 최대한 유지한다.

KKcode가 직접 추가하는 핵심 영역은 오른쪽 Agent Console, 프로젝트별 대화 세션, CoreEvent 기반 진행 표시, 이후 SPEC/plan 워크플로우 진입점이다.

## 완료된 단계

### 1. Code-OSS 빌드 환경 기준 검증

- Code-OSS 루트의 `.nvmrc` 기준 Node 버전은 `22.22.1`이다.
- 현재 시스템 기본 Node `25.8.1`에서는 의존성 설치가 깨졌다.
- `nvm install 22.22.1` 및 `nvm use 22.22.1`로 기준 버전을 맞췄다.
- `npm install`은 네이티브 모듈 빌드에서 Visual Studio C++ Build Tools 감지 문제로 실패했다.
- TypeScript 검증 목적의 개발 의존성은 `npm install --ignore-scripts --legacy-peer-deps`로 확보했다.
- `npm.cmd run compile-check-ts-native` 통과.

### 2. VS Code 기반 UI 골격 정렬

- `src/vs/workbench/workbench.common.main.ts`에 KKcode Agent Console contribution을 등록했다.
- Agent Console은 Code-OSS의 `ViewContainerLocation.AuxiliaryBar`에 붙는다.
- 별도 Tauri식 화면 레이아웃이 아니라 VS Code workbench view 방식으로 등록한다.
- CSS는 `var(--vscode-...)` 테마 토큰만 사용한다.
- 그라데이션, 과한 카드 UI, AI 느낌의 독자 디자인은 배제했다.

### 3. 프로젝트별 세션 상태 모델

- `IKKcodeAgentConsoleService`를 추가했다.
- 세션 상태는 `StorageScope.WORKSPACE`에 저장한다.
- 따라서 프로젝트/작업공간마다 Agent Console 대화 목록과 메시지가 분리된다.
- 작업공간 이름, 작업공간 키, 활성 세션, 세션 목록을 `IKKcodeProjectState`로 표현한다.

### 4. Agent Console 세션 연결

- 새 대화 생성, 세션 선택, 이름 변경, 비우기, 삭제 흐름을 추가했다.
- 기본 에이전트는 웹프론트엔드, 리뷰어, 기획자, 데이터분석가, 문서작성가로 구성했다.
- 모델 선택 UI는 codex, claude, gemini, local을 제공한다.
- 현재 단계에서는 실제 외부 모델 실행이 아니라, 세션/메시지/상태 저장과 Core 연결 지점을 먼저 고정했다.

### 5. CoreEvent 진행 표시

- 메시지 안에 진행 이벤트를 함께 담을 수 있는 `IKKcodeCoreEvent` 구조를 추가했다.
- 이벤트 종류는 request, command, file, check, tool, complete, error로 시작한다.
- UI에서는 과한 로그가 아니라 메시지 아래의 짧은 진행 목록으로 표시한다.
- 현재는 로컬 echo 응답에서 request/check/complete 이벤트를 표시한다.

### 6. 브랜딩/패키징/회귀 검증

- 최종 브랜딩 전체 치환은 아직 하지 않는다. 사용자가 정한 원칙대로 브랜딩은 마무리 작업으로 남긴다.
- 현재 단계의 회귀 기준은 Code-OSS TypeScript 검증이다.
- 검증 명령: `npm.cmd run compile-check-ts-native`
- 결과: 통과.

## 현재 변경 파일

- `src/vs/workbench/workbench.common.main.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/common/kkcodeAgentConsole.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentConsole.contribution.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentConsoleService.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentConsoleView.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/kkcodeAgentProfiles.ts`
- `src/vs/workbench/contrib/kkcodeAgentConsole/browser/media/kkcodeAgentConsole.css`

## 남은 전제 조건

네이티브 모듈까지 포함한 완전한 Code-OSS 실행/패키징 검증을 하려면 Windows 빌드 도구가 정리돼야 한다.

- Visual Studio Build Tools의 `Desktop development with C++` 워크로드 필요
- `@vscode/sqlite3` 같은 네이티브 모듈 rebuild 가능해야 함
- 그 이후 `npm install`을 스크립트 포함 모드로 다시 검증해야 함

## 다음 권장 작업

1. 실제 Core runtime 호출을 Agent Console service 뒤에 붙인다.
2. 로컬 echo 응답을 제거하고 모델 실행 이벤트를 `IKKcodeCoreEvent`로 변환한다.
3. Agent Console 세션을 Code-OSS Chat/Agent Sessions 기존 모델과 더 깊게 연결할지 결정한다.
4. SPEC/plan 워크플로우 시작 버튼과 진행 뷰를 별도 contribution으로 추가한다.

