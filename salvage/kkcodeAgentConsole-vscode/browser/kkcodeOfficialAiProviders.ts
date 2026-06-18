/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { IKKcodeOfficialAiProvider } from '../common/kkcodeAgentConsole.js';

export const KKCODE_OFFICIAL_AI_PROVIDERS: readonly IKKcodeOfficialAiProvider[] = [
	{
		id: 'codex',
		label: 'Codex',
		extensionId: 'OpenAI.chatgpt',
		description: 'OpenAI 공식 확장을 열어 IDE 안에서 Codex 작업을 진행합니다.',
		openCommands: [
			'chatgpt.openSidebar',
			'workbench.view.extension.codexSecondaryViewContainer',
			'workbench.view.extension.codexViewContainer',
		],
	},
	{
		id: 'claude',
		label: 'Claude',
		extensionId: 'anthropic.claude-code',
		description: 'Anthropic Claude Code 공식 확장을 열어 에디터 통합 작업을 진행합니다.',
		openCommands: [
			'claude-vscode.sidebar.open',
			'claude-vscode.editor.openLast',
			'claude-vscode.editor.open',
			'workbench.view.extension.claude-sidebar-secondary',
			'workbench.view.extension.claude-sidebar',
		],
		uriHandlers: [
			'vscode://anthropic.claude-code/open',
		],
	},
	{
		id: 'gemini',
		label: 'Gemini',
		extensionId: 'Google.geminicodeassist',
		description: 'Google Gemini Code Assist 공식 확장을 열어 Gemini 기반 개발 보조 기능을 사용합니다.',
		openCommands: [
			'geminicodeassist.openChat',
			'gemini.openChat',
			'geminiCodeAssist.openChat',
			'workbench.view.extension.gemini-code-assist',
			'workbench.view.extension.cloudcode',
		],
	},
];
