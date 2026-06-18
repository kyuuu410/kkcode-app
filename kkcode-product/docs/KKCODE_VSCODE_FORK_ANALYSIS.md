# KKcode VS Code Fork 분석 메모

이 문서는 CodeGraph로 `microsoft/vscode` 소스를 인덱싱한 뒤, KKcode IDE를 Code-OSS 포크 기반으로 만들기 위해 확인한 커스터마이징 진입점을 정리한 것이다.

## 분석 환경

- VS Code 소스: `C:\tmp\kkcode-vscode-analysis\vscode`
- CodeGraph 소스: `C:\tmp\kkcode-repo-analysis\codegraph`
- 인덱스 위치: `C:\tmp\kkcode-vscode-analysis\vscode\.codegraph`
- 인덱싱 결과: 10,530개 파일, 312,688개 노드, 302,437개 기본 edge
- 상태 확인 결과: 10,568개 파일, 312,688개 노드, 979,336개 edge, DB 약 664.8MB

## 핵심 판단

KKcode IDE는 VS Code를 겉으로 흉내내는 방향보다 Code-OSS를 포크해서 필요한 기능을 교체하는 방향이 맞다. 이유는 명확하다.

- 파일 탐색기, 편집기, 탭, diff, 검색, 터미널, Git, 설정, 단축키는 VS Code가 이미 제품급으로 갖고 있다.
- 현재 KKcode Tauri IDE에서 가장 문제가 많았던 지점도 대부분 VS Code가 이미 해결한 영역이다.
- KKcode가 차별화해야 할 부분은 workbench 자체가 아니라 AI 콘솔, 에이전트 런타임, 프로젝트/세션, 도구/MCP, 승인, SPEC/plan/workflow다.
- 최신 VS Code 소스에는 `chat`, `agentSessions`, `languageModelTools`, `MCP`, `tool approval` 관련 구조가 이미 들어가 있어 KKcode Core 연결 지점으로 쓸 수 있다.

## 브랜딩 및 제품 설정

첫 커스터마이징은 `product.json`과 패키징 메타데이터부터 시작해야 한다.

주요 파일:

- `product.json`
- `package.json`
- `resources/`
- `build/`

`product.json`에서 우선 바꿀 값:

- `nameShort`: `KKcode`
- `nameLong`: `KKcode`
- `applicationName`: `kkcode`
- `dataFolderName`: `.kkcode`
- `sharedDataFolderName`: `.kkcode-shared`
- `serverDataFolderName`: `.kkcode-server`
- `urlProtocol`: `kkcode`
- Windows App ID, mutex, shell name 계열 값
- 아이콘 리소스
- Microsoft/Copilot/GitHub Copilot 기본값 제거 또는 KKcode 기본값으로 교체

주의할 점:

- Microsoft Visual Studio Code 브랜드, 아이콘, Marketplace 사용 정책은 그대로 가져가면 안 된다.
- Code-OSS MIT 라이선스는 활용 가능하지만, 배포명과 서비스 연동은 KKcode 자체 정책으로 분리해야 한다.

## Workbench 레이아웃

VS Code 전체 화면 구조는 `Layout`과 각 Part가 담당한다.

주요 파일:

- `src/vs/workbench/browser/workbench.ts`
- `src/vs/workbench/browser/layout.ts`
- `src/vs/workbench/browser/parts/activitybar/activitybarPart.ts`
- `src/vs/workbench/browser/parts/sidebar/sidebarPart.ts`
- `src/vs/workbench/browser/parts/panel/panelPart.ts`
- `src/vs/workbench/browser/parts/editor/editorPart.ts`
- `src/vs/workbench/browser/parts/auxiliarybar/auxiliaryBarPart.ts`
- `src/vs/workbench/browser/parts/titlebar/titlebarPart.ts`

CodeGraph에서 확인한 핵심 클래스:

- `Layout`: `src/vs/workbench/browser/layout.ts:140`
- `Workbench`: `src/vs/workbench/browser/workbench.ts:67`

KKcode 적용 방향:

- VS Code 기본 workbench는 최대한 유지한다.
- 오른쪽 또는 보조 사이드바에 KKcode AI 콘솔을 기본 배치한다.
- 하단 panel은 기존 Terminal/Problems/Output 구조를 그대로 활용한다.
- 프로젝트 런처와 대화 세션 목록은 별도 view container로 등록한다.

## Explorer / 파일 트리

현재 Tauri IDE에서 직접 구현하던 파일 탐색기는 버리고 VS Code Explorer를 기준으로 간다.

주요 파일:

- `src/vs/workbench/contrib/files/browser/explorerViewlet.ts`
- `src/vs/workbench/contrib/files/browser/views/explorerView.ts`
- `src/vs/workbench/contrib/files/browser/views/explorerViewer.ts`
- `src/vs/workbench/contrib/files/common/explorerModel.ts`
- `src/vs/workbench/contrib/files/browser/fileActions.ts`
- `src/vs/workbench/contrib/files/browser/fileCommands.ts`
- `src/vs/workbench/contrib/files/browser/files.contribution.ts`

CodeGraph에서 확인한 핵심 클래스:

- `ExplorerView`: `src/vs/workbench/contrib/files/browser/views/explorerView.ts:154`
- `ExplorerItem`: `src/vs/workbench/contrib/files/common/explorerModel.ts:89`
- `ExplorerModel`: `src/vs/workbench/contrib/files/common/explorerModel.ts:26`
- `ExplorerService`: `src/vs/workbench/contrib/files/browser/explorerService.ts:32`

KKcode 적용 방향:

- 전체 파일 표시, 폴더 접기/펼치기, 우클릭 메뉴, 정렬, 아이콘은 VS Code 기본 구현을 사용한다.
- KKcode 전용 파일 메뉴는 Explorer action/command로 추가한다.
- `SPEC.md`, `plan.md`, workflow 산출물은 Explorer decoration 또는 badge로 표시한다.

## Terminal / PTY

터미널은 포크 전환의 가장 큰 이득이다. 직접 xterm/PTY를 붙이는 대신 VS Code Integrated Terminal을 사용한다.

주요 파일:

- `src/vs/workbench/contrib/terminal/browser/terminal.contribution.ts`
- `src/vs/workbench/contrib/terminal/browser/terminalService.ts`
- `src/vs/workbench/contrib/terminal/browser/terminalInstance.ts`
- `src/vs/workbench/contrib/terminal/browser/terminalProcessManager.ts`
- `src/vs/workbench/contrib/terminal/browser/terminalGroup.ts`
- `src/vs/workbench/contrib/terminal/browser/terminalView.ts`
- `src/vs/workbench/contrib/terminal/browser/xterm/xtermTerminal.ts`
- `src/vs/platform/terminal/node/ptyService.ts`

CodeGraph에서 확인한 핵심 클래스:

- `TerminalService`: `src/vs/workbench/contrib/terminal/browser/terminalService.ts:66`
- `TerminalInstance`: `src/vs/workbench/contrib/terminal/browser/terminalInstance.ts:139`
- `TerminalProcessManager`: `src/vs/workbench/contrib/terminal/browser/terminalProcessManager.ts:74`
- `XtermTerminal`: `src/vs/workbench/contrib/terminal/browser/xterm/xtermTerminal.ts:108`

중요 호출 지점:

- `terminal.contribution.ts`에서 터미널 서비스와 view container 등록
- `TerminalService.createTerminal`: `src/vs/workbench/contrib/terminal/browser/terminalService.ts:975`
- `TerminalInstance.attachToElement`: `src/vs/workbench/contrib/terminal/browser/terminalInstance.ts:1052`
- `TerminalInstance.sendText`: `src/vs/workbench/contrib/terminal/browser/terminalInstance.ts:1377`
- `XtermTerminal.attachToElement`: `src/vs/workbench/contrib/terminal/browser/xterm/xtermTerminal.ts:489`

KKcode 적용 방향:

- `codex`, `claude`, `gemini` 원본 CLI는 VS Code terminal profile 또는 KKcode command로 실행한다.
- Raw CLI 콘솔을 별도 pseudo-terminal로 재구현하지 않는다.
- KKcode managed agent console은 터미널이 아니라 Chat/AgentSessions 쪽에 붙인다.

## Chat / Agent Sessions

KKcode가 가장 많이 수정해야 할 영역이다.

주요 파일:

- `src/vs/workbench/contrib/chat/browser/chat.contribution.ts`
- `src/vs/workbench/contrib/chat/browser/chat.view.contribution.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatWidget.ts`
- `src/vs/workbench/contrib/chat/browser/widget/input/chatInputPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/input/chatModelPicker.ts`
- `src/vs/workbench/contrib/chat/browser/agentSessions/agentSessions.contribution.ts`
- `src/vs/workbench/contrib/chat/browser/agentSessions/agentSessionsModel.ts`
- `src/vs/workbench/contrib/chat/browser/agentSessions/agentSessionsService.ts`
- `src/vs/workbench/contrib/chat/browser/agentSessions/agentSessionsViewer.ts`
- `src/vs/workbench/contrib/chat/browser/agentSessions/agentHost/agentHostSessionHandler.ts`
- `src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingServiceImpl.ts`

CodeGraph에서 확인한 핵심 클래스:

- `ChatWidget`: `src/vs/workbench/contrib/chat/browser/widget/chatWidget.ts:209`
- `AgentSessionsModel`: `src/vs/workbench/contrib/chat/browser/agentSessions/agentSessionsModel.ts:449`
- `ChatEditingService`: `src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingServiceImpl.ts:49`

KKcode 적용 방향:

- VS Code의 chat UI와 agent session UI를 최대한 활용한다.
- Copilot 전제는 제거하고 KKcode Core의 세션/에이전트 모델로 교체한다.
- 대화 탭 하나가 하나의 KKcode agent session이 되도록 매핑한다.
- 에이전트 선택, 모델 선택, 세션 복원, 메모리 삭제, 파일 첨부는 Chat input/action layer에 붙인다.
- 응답 중 이벤트는 chat content part로 표시한다.

## Tool / MCP / Approval

VS Code 최신 소스에는 이미 도구 승인 구조가 있다. KKcode의 Balanced/Trusted/Review All 정책을 여기에 연결할 수 있다.

주요 파일:

- `src/vs/workbench/api/common/extHostLanguageModelTools.ts`
- `src/vs/workbench/contrib/chat/browser/tools/languageModelToolsService.ts`
- `src/vs/workbench/contrib/chat/browser/tools/languageModelToolsConfirmationService.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/toolInvocationParts/`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatMcpServersInteractionContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/aiCustomization/mcpListWidget.ts`
- `src/vs/workbench/contrib/chat/browser/aiCustomization/pluginListWidget.ts`

CodeGraph에서 확인한 핵심 클래스:

- `Tool`: `src/vs/workbench/api/common/extHostLanguageModelTools.ts:26`
- `LanguageModelToolsConfirmationService`: `src/vs/workbench/contrib/chat/browser/tools/languageModelToolsConfirmationService.ts:219`

중요 정책 지점:

- Tool confirmation은 session/workspace/profile 범위로 승인 저장 가능
- pre-execution, post-execution approval 구분이 있음
- 서버 단위 도구 승인도 가능

KKcode 적용 방향:

- KKcode MCP/Skills/Plugin 패널은 VS Code chat customization 구조를 기반으로 만든다.
- KKcode Core 도구 호출은 LanguageModelTool 형태로 노출한다.
- 위험도 판단은 KKcode Core가 하고, UI는 `LanguageModelToolsConfirmationService` 계열을 재사용하거나 확장한다.
- `Read Only`, `Review All`, `Balanced`, `Trusted` 권한 모드는 tool confirmation scope와 workspace trust 정책으로 연결한다.

## Chat Editing / 파일 변경 표시

사용자가 요구한 “명령 실행함”, “파일 수정함”, “검증 중” 같은 중간 진행 표시는 chat content part와 chat editing 영역에 붙이는 것이 맞다.

주요 파일:

- `src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingServiceImpl.ts`
- `src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingSession.ts`
- `src/vs/workbench/contrib/chat/browser/chatEditing/chatEditingModifiedFileEntry.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatWorkspaceEditContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatToolInputOutputContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatTaskContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatProgressContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatThinkingContentPart.ts`
- `src/vs/workbench/contrib/chat/browser/widget/chatContentParts/chatTodoListWidget.ts`

KKcode 적용 방향:

- CoreEvent를 그대로 채팅에 뿌리지 말고 제품용 이벤트로 축약한다.
- 예: `명령 3개 실행`, `파일 4개 수정`, `검증 통과`, `승인 필요`
- 세부 로그는 접기 가능한 상세 영역에 둔다.
- 파일 변경은 VS Code diff/editor service와 연결한다.

## Extension / Marketplace / Plugin

주요 파일:

- `product.json`
- `src/vs/platform/extensionManagement/`
- `src/vs/workbench/services/extensionManagement/`
- `src/vs/workbench/contrib/extensions/`
- `src/vs/workbench/contrib/chat/browser/pluginInstallService.ts`
- `src/vs/workbench/contrib/chat/browser/pluginSources.ts`

주의할 점:

- Microsoft Marketplace는 공식 VS Code 배포 전제와 연결되어 있다.
- KKcode는 Open VSX 또는 자체 plugin registry를 우선 검토해야 한다.
- Codex/Claude용 plugins/skills/MCP는 VS Code extension과 별도 계층으로 둬야 한다.

## 빌드/개발 명령

`package.json` 기준 주요 명령:

- 의존성 설치: `npm install`
- 클라이언트 컴파일: `npm run compile-client`
- 전체 컴파일: `npm run compile`
- watch: `npm run watch`
- Electron 실행: `npm run electron`
- web 빌드: `npm run compile-web`
- 빌드용 컴파일: `npm run compile-build`

주의할 점:

- VS Code 빌드는 무겁다. 4코어/6GB RAM 이상, 실사용은 8GB 이상을 요구한다.
- Windows에서는 경로, node 버전, native module 빌드가 자주 막힐 수 있으므로 먼저 순정 Code-OSS 빌드가 되는지 확인해야 한다.

## KKcode Fork 1차 작업 순서

1. `vscode` 포크 저장소를 별도 경로에 만든다.
2. 순정 Code-OSS 의존성 설치와 컴파일이 되는지 확인한다.
3. `product.json`에서 KKcode 브랜딩만 최소 변경한다.
4. 앱 이름/데이터 폴더/URL protocol/아이콘을 바꾼 상태로 실행한다.
5. 오른쪽 보조 사이드바에 KKcode 전용 view container를 추가한다.
6. KKcode Core와 통신하는 workbench service 인터페이스를 추가한다.
7. 기존 Tauri IDE의 AI 콘솔 기능을 VS Code chat/agentSessions 구조로 옮긴다.
8. 터미널은 VS Code terminal profile/action으로 codex/claude/gemini를 띄우는 방식으로 통합한다.
9. MCP/Skills/Plugin 관리는 chat customization 또는 별도 view로 만든다.
10. SPEC/plan/workflow UI는 chat editing + custom view 조합으로 붙인다.

## KKcode Core 연결 방식

권장 구조:

- Code-OSS workbench는 UI shell
- KKcode Core는 별도 local service 또는 extension host service
- UI는 typed API와 event stream으로 Core와 통신

필요한 Core API:

- `listProjects`
- `openProject`
- `listSessions`
- `openSession`
- `sendAgentMessage`
- `startWorkflow`
- `listTools`
- `requestToolCall`
- `approveToolCall`
- `listApprovals`
- `getPlanState`
- `runPlanTask`

필요한 이벤트:

- `AgentMessageStarted`
- `AgentMessageDelta`
- `AgentMessageCompleted`
- `ToolCallStarted`
- `ToolCallFinished`
- `CommandStarted`
- `CommandFinished`
- `FileChanged`
- `PatchProposed`
- `ApprovalRequired`
- `WorkflowTaskStarted`
- `WorkflowTaskCompleted`

## 당장 결론

KKcode IDE를 제품화하려면 현재 Tauri UI를 계속 고치는 것보다 Code-OSS 포크로 넘어가는 것이 맞다. CodeGraph 분석 기준으로 보면, KKcode가 직접 구현해야 할 것은 “IDE 기본기”가 아니라 다음 네 가지다.

- KKcode Core를 VS Code workbench service로 연결
- KKcode 에이전트 세션을 VS Code chat/agentSessions UI에 연결
- KKcode 도구/MCP/승인 정책을 VS Code language model tools/confirmation 구조에 연결
- SPEC/plan/workflow를 VS Code editor/diff/chat editing 구조에 연결

이 방식이면 터미널, 파일 탐색기, 탭, diff, 설정 같은 문제를 다시 직접 만들 필요가 없다.
