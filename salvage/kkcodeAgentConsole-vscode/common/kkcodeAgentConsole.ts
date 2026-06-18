/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { Event } from '../../../../base/common/event.js';
import { URI } from '../../../../base/common/uri.js';
import { localize2 } from '../../../../nls.js';
import { createDecorator } from '../../../../platform/instantiation/common/instantiation.js';

export const KKCODE_PROJECTS_CONTAINER_ID = 'workbench.view.kkcode.projects';
export const KKCODE_PROJECTS_VIEW_ID = 'workbench.view.kkcode.projects.list';
export const KKCODE_PROJECTS_TITLE = localize2('kkcode.projects.title', '프로젝트');
export const KKCODE_PROJECTS_VIEW_NAME = localize2('kkcode.projects.viewName', '프로젝트');

export const KKCODE_AI_TOOLS_CONTAINER_ID = 'workbench.view.kkcode.aiTools';
export const KKCODE_AI_TOOLS_VIEW_ID = 'workbench.view.kkcode.aiTools.providers';
export const KKCODE_AI_TOOLS_TITLE = localize2('kkcode.aiTools.title', 'AI 도구');
export const KKCODE_AI_TOOLS_VIEW_NAME = localize2('kkcode.aiTools.viewName', 'Codex / Claude / Gemini');

export const KKCODE_AGENT_CONSOLE_CONTAINER_ID = 'workbench.view.kkcode.agentConsole';
export const KKCODE_AGENT_CONSOLE_VIEW_ID = 'workbench.view.kkcode.agentConsole.sessions';
export const KKCODE_AGENT_CONSOLE_TITLE = localize2('kkcode.agentConsole.title', 'KKcode 에이전트');
export const KKCODE_AGENT_CONSOLE_VIEW_NAME = localize2('kkcode.agentConsole.viewName', '에이전트 대화');

export const IKKcodeProjectPanelService = createDecorator<IKKcodeProjectPanelService>('kkcodeProjectPanelService');
export const IKKcodeOfficialAiService = createDecorator<IKKcodeOfficialAiService>('kkcodeOfficialAiService');
export const IKKcodeAgentConsoleService = createDecorator<IKKcodeAgentConsoleService>('kkcodeAgentConsoleService');

export type KKcodeProjectStatus = 'active' | 'running' | 'done' | 'idle';
export type KKcodeProjectKind = 'folder' | 'workspace';

export interface IKKcodeProjectEntry {
	readonly id: string;
	readonly name: string;
	readonly pathLabel: string;
	readonly uri: URI;
	readonly kind: KKcodeProjectKind;
	readonly status: KKcodeProjectStatus;
	readonly pinned: boolean;
}

export interface IKKcodeProjectPanelState {
	readonly currentProjectId: string | undefined;
	readonly projects: readonly IKKcodeProjectEntry[];
}

export interface IKKcodeProjectPanelService {
	readonly _serviceBrand: undefined;
	readonly onDidChange: Event<void>;

	getState(): Promise<IKKcodeProjectPanelState>;
	openProject(projectId: string): Promise<void>;
	openFolderPicker(): Promise<void>;
	togglePinned(projectId: string): Promise<void>;
}

export type KKcodeOfficialAiProviderId = 'codex' | 'claude' | 'gemini';
export type KKcodeOfficialAiProviderStatus = 'installed' | 'missing' | 'installing' | 'opening' | 'error';

export interface IKKcodeOfficialAiProvider {
	readonly id: KKcodeOfficialAiProviderId;
	readonly label: string;
	readonly extensionId: string;
	readonly description: string;
	readonly openCommands: readonly string[];
	readonly uriHandlers?: readonly string[];
}

export interface IKKcodeOfficialAiProviderState extends IKKcodeOfficialAiProvider {
	readonly status: KKcodeOfficialAiProviderStatus;
	readonly lastError?: string;
}

export interface IKKcodeOfficialAiState {
	readonly activeProviderId: KKcodeOfficialAiProviderId;
	readonly providers: readonly IKKcodeOfficialAiProviderState[];
}

export interface IKKcodeOfficialAiService {
	readonly _serviceBrand: undefined;
	readonly onDidChange: Event<IKKcodeOfficialAiState>;

	getState(): Promise<IKKcodeOfficialAiState>;
	openProvider(providerId: KKcodeOfficialAiProviderId): Promise<void>;
	installProvider(providerId: KKcodeOfficialAiProviderId): Promise<void>;
}

export type KKcodeAgentId = 'web-frontend' | 'reviewer' | 'planner' | 'data-analyst' | 'document-writer' | 'pm' | 'general';
export type KKcodeModelId = 'codex' | 'claude' | 'gemini' | 'local';
export type KKcodePermissionMode = 'read_only' | 'balanced' | 'trusted';
export type KKcodeEffortId = 'low' | 'balanced' | 'high';
export type KKcodeSessionStatus = 'idle' | 'running' | 'done' | 'failed';
export type KKcodeMessageRole = 'user' | 'assistant' | 'system' | 'event';
export type KKcodeCoreEventKind = 'request' | 'command' | 'file' | 'check' | 'tool' | 'complete' | 'error';
export type KKcodeCoreConnectionStatus = 'connecting' | 'connected' | 'offline';

export interface IKKcodeAgentProfile {
	readonly id: KKcodeAgentId;
	readonly label: string;
	readonly description: string;
}

export interface IKKcodeModelProfile {
	readonly id: KKcodeModelId;
	readonly label: string;
	readonly description: string;
}

export interface IKKcodeCapabilityManifest {
	readonly id: string;
	readonly kind: 'skill' | 'tool' | 'mcp_server' | 'plugin' | string;
	readonly label: string;
	readonly description: string;
	readonly skills: readonly string[];
	readonly tools: readonly string[];
	readonly triggers: readonly string[];
	readonly permissions: readonly string[];
}

export interface IKKcodeComposerDefaults {
	readonly planMode: boolean;
	readonly permissionMode: KKcodePermissionMode;
	readonly effort: KKcodeEffortId;
	readonly capabilityIds: readonly string[];
}

export interface IKKcodeAttachmentRef {
	readonly id: string;
	readonly kind: 'text' | 'image' | 'binary' | string;
	readonly source: 'workspace' | 'external' | string;
	readonly displayName: string;
	readonly mime: string;
	readonly size: number;
	readonly workspacePath?: string;
	readonly storedPath?: string;
}

export interface IKKcodeComposerOptions {
	readonly planMode: boolean;
	readonly permissionMode: KKcodePermissionMode;
	readonly effort: KKcodeEffortId;
	readonly capabilityIds: readonly string[];
	readonly attachmentIds: readonly string[];
}

export interface IKKcodeCoreEvent {
	readonly id: string;
	readonly runId?: string;
	readonly rawType?: string;
	readonly kind: KKcodeCoreEventKind;
	readonly text: string;
	readonly files?: readonly string[];
	readonly createdAt: number;
}

export interface IKKcodeMessage {
	readonly id: string;
	readonly runId?: string;
	readonly role: KKcodeMessageRole;
	readonly agentId: KKcodeAgentId;
	readonly modelId: KKcodeModelId;
	readonly content: string;
	readonly createdAt: number;
	readonly events?: readonly IKKcodeCoreEvent[];
}

export interface IKKcodeConversationSession {
	readonly id: string;
	readonly title: string;
	readonly agentId: KKcodeAgentId;
	readonly modelId: KKcodeModelId;
	readonly status: KKcodeSessionStatus;
	readonly activeRunId?: string;
	readonly createdAt: number;
	readonly updatedAt: number;
	readonly messages: readonly IKKcodeMessage[];
}

export interface IKKcodeApprovalFile {
	readonly path: string;
	readonly changeKind: string;
	readonly diff?: string;
}

export interface IKKcodeApprovalItem {
	readonly id: string;
	readonly title: string;
	readonly summary: string;
	readonly risk: string;
	readonly kind: 'directory' | 'file' | 'generic';
	readonly targetPath?: string;
	readonly files: readonly IKKcodeApprovalFile[];
	readonly commands: readonly string[];
	readonly createdAt: number;
}

export interface IKKcodeAgentConsoleState {
	readonly workspaceName: string;
	readonly workspaceKey: string;
	readonly isWorkspaceOpen: boolean;
	readonly coreStatus: KKcodeCoreConnectionStatus;
	readonly lastCoreError: string | undefined;
	readonly agents: readonly IKKcodeAgentProfile[];
	readonly models: readonly IKKcodeModelProfile[];
	readonly capabilities: readonly IKKcodeCapabilityManifest[];
	readonly composerDefaults: IKKcodeComposerDefaults;
	readonly attachments: readonly IKKcodeAttachmentRef[];
	readonly grantedDirs: readonly string[];
	readonly activeSessionId: string | undefined;
	readonly sessions: readonly IKKcodeConversationSession[];
	readonly approvals: readonly IKKcodeApprovalItem[];
}

export interface IKKcodeAgentConsoleService {
	readonly _serviceBrand: undefined;
	readonly onDidChange: Event<IKKcodeAgentConsoleState>;
	readonly agents: readonly IKKcodeAgentProfile[];
	readonly models: readonly IKKcodeModelProfile[];

	getState(): IKKcodeAgentConsoleState;
	createSession(agentId?: KKcodeAgentId, title?: string, modelId?: KKcodeModelId): Promise<IKKcodeConversationSession>;
	selectSession(sessionId: string): void;
	renameSession(sessionId: string, title: string): void;
	deleteSession(sessionId: string): void;
	clearSession(sessionId: string): void;
	addAttachment(sessionId: string, source: 'workspace' | 'external'): Promise<void>;
	removeAttachment(sessionId: string, attachmentId: string): Promise<void>;
	requestDirectoryAccess(): Promise<void>;
	revokeDirectory(path: string): Promise<void>;
	rollbackRun(runId: string): Promise<void>;
	sendMessage(sessionId: string, content: string, agentId?: KKcodeAgentId, modelId?: KKcodeModelId, composerOptions?: IKKcodeComposerOptions): void;
	approveApproval(approvalId: string): void;
	rejectApproval(approvalId: string, note?: string): void;
	requestApprovalChanges(approvalId: string, message: string): void;
}
