# Code-OSS MCP 확인 결과

## 결론

Code-OSS에는 MCP 관련 구조가 이미 들어가 있습니다.

따라서 KKcode IDE에서 MCP를 새로 처음부터 만드는 방향은 비효율적입니다. 방향은 아래가 맞습니다.

- Code-OSS의 MCP 관리 UI, MCP server registry, MCP gateway, tool call UI를 최대한 활용한다.
- KKcode Agent Runtime은 VS Code MCP gateway를 통해 필요한 도구 목록과 호출 경로를 받는다.
- KKcode Core는 MCP 서버 설치/등록/credential/네트워크 호출을 권한 정책과 Approval Bundle로 감싼다.

## 확인된 주요 위치

### Workbench MCP 기여 영역

- `src/vs/workbench/contrib/mcp/browser/mcp.contribution.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpCommands.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpDiscovery.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpGatewayService.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpServerEditor.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpServersView.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpToolCallUI.ts`
- `src/vs/workbench/contrib/mcp/browser/mcpWorkbenchService.ts`

### MCP 공통 타입/레지스트리

- `src/vs/workbench/contrib/mcp/common/mcpConfiguration.ts`
- `src/vs/workbench/contrib/mcp/common/mcpGatewayService.ts`
- `src/vs/workbench/contrib/mcp/common/mcpLanguageModelToolContribution.ts`
- `src/vs/workbench/contrib/mcp/common/mcpRegistry.ts`
- `src/vs/workbench/contrib/mcp/common/mcpRegistryTypes.ts`
- `src/vs/workbench/contrib/mcp/common/mcpServer.ts`
- `src/vs/workbench/contrib/mcp/common/mcpServerRequestHandler.ts`

### Workbench MCP 관리 서비스

- `src/vs/workbench/services/mcp/browser/mcpGalleryManifestService.ts`
- `src/vs/workbench/services/mcp/browser/mcpWorkbenchManagementService.ts`
- `src/vs/workbench/services/mcp/common/mcpWorkbenchManagementService.ts`

### Copilot CLI MCP bridge 참고 코드

- `extensions/copilot/src/extension/chatSessions/copilotcli/node/mcpHandler.ts`

이 파일은 VS Code MCP gateway를 통해 등록된 MCP 서버를 CLI 세션에 HTTP MCP 서버 설정으로 넘기는 구조를 보여줍니다. KKcode의 raw Codex/Claude/Gemini 연결이나 managed agent runtime도 이 패턴을 참고할 수 있습니다.

## KKcode에 필요한 연결 방식

1. Code-OSS MCP 관리 UI를 KKcode Tools/Extensions 메뉴로 노출
2. MCP 서버 설치/등록/수정은 `kkcode-core`의 permission/approval 정책으로 감싸기
3. Agent Runtime이 요청 시점에 사용 가능한 MCP tool 목록을 조회
4. 모델 응답에서 tool call 계획이 나오면 CoreEvent로 표시
5. 사용 권한이 필요한 MCP 호출은 Approval Bundle로 묶기
6. MCP 결과를 agent runtime에 재주입
7. tool call 결과와 파일 변경 이벤트를 AI 콘솔 timeline에 축약 표시

## 주의점

- MCP는 에이전트 성능을 자동으로 올리는 기능이 아니라 도구 연결 레이어입니다.
- 모든 요청에 MCP를 강제로 쓰면 오히려 느려지고 UX가 나빠집니다.
- 필요한 도구만 선택적으로 노출하고, 위험한 도구는 권한 모드와 승인 흐름으로 제어해야 합니다.

