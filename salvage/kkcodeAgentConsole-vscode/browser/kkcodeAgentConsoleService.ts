/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { Emitter } from '../../../../base/common/event.js';
import { Disposable, toDisposable } from '../../../../base/common/lifecycle.js';
import { isEqualOrParent } from '../../../../base/common/resources.js';
import { generateUuid } from '../../../../base/common/uuid.js';
import { IFileDialogService } from '../../../../platform/dialogs/common/dialogs.js';
import { IWorkspaceContextService, WorkbenchState } from '../../../../platform/workspace/common/workspace.js';
import { IKKcodeAgentConsoleService, IKKcodeAgentConsoleState, IKKcodeApprovalItem, IKKcodeAttachmentRef, IKKcodeCapabilityManifest, IKKcodeComposerDefaults, IKKcodeComposerOptions, IKKcodeConversationSession, IKKcodeCoreEvent, IKKcodeMessage, KKcodeAgentId, KKcodeCoreConnectionStatus, KKcodeCoreEventKind, KKcodeEffortId, KKcodeModelId, KKcodePermissionMode } from '../common/kkcodeAgentConsole.js';
import { KKCODE_AGENT_PROFILES, KKCODE_MODEL_PROFILES } from './kkcodeAgentProfiles.js';
import { CoreAgentRuntimeResponse, CoreApprovalBundle, CoreAttachmentRef, CoreCapabilityManifest, CoreComposerOptions, CoreConversationSession, CoreHostRawEvent, CorePersistedRunEvent, CoreTranscriptEntry, KKcodeCoreClient } from './kkcodeCoreClient.js';

interface StoredState {
	readonly activeSessionId?: string;
	readonly sessions: readonly IKKcodeConversationSession[];
	readonly approvals: readonly IKKcodeApprovalItem[];
	readonly capabilities: readonly IKKcodeCapabilityManifest[];
	readonly attachments: readonly IKKcodeAttachmentRef[];
	readonly grantedDirs: readonly string[];
	readonly composerDefaults: IKKcodeComposerDefaults;
}

export class KKcodeAgentConsoleService extends Disposable implements IKKcodeAgentConsoleService {

	declare readonly _serviceBrand: undefined;

	private readonly _onDidChange = this._register(new Emitter<IKKcodeAgentConsoleState>());
	readonly onDidChange = this._onDidChange.event;

	readonly agents = KKCODE_AGENT_PROFILES;
	readonly models = KKCODE_MODEL_PROFILES;

	private readonly coreClient = new KKcodeCoreClient();
	private cachedState: StoredState = {
		sessions: [],
		approvals: [],
		capabilities: [],
		attachments: [],
		grantedDirs: [],
		composerDefaults: this.defaultComposerDefaults(),
	};
	private coreStatus: KKcodeCoreConnectionStatus = 'connecting';
	private lastCoreError: string | undefined;

	constructor(
		@IWorkspaceContextService private readonly workspaceContextService: IWorkspaceContextService,
		@IFileDialogService private readonly fileDialogService: IFileDialogService,
	) {
		super();
		this._register(this.workspaceContextService.onDidChangeWorkspaceFolders(() => {
			this.cachedState = this.emptyStoredState();
			this.setCoreStatus('connecting');
			this.fireChange();
			void this.refreshFromCore();
		}));
		const approvalRefreshTimer = window.setInterval(() => void this.refreshApprovalsFromCore(), 15000);
		this._register(toDisposable(() => window.clearInterval(approvalRefreshTimer)));
		const reconnectTimer = window.setInterval(() => {
			if (this.coreStatus !== 'connected') {
				void this.refreshFromCore();
			}
		}, 5000);
		this._register(toDisposable(() => window.clearInterval(reconnectTimer)));
		void this.refreshFromCore();
	}

	getState(): IKKcodeAgentConsoleState {
		return {
			workspaceName: this.getWorkspaceName(),
			workspaceKey: this.getWorkspaceKey(),
			isWorkspaceOpen: this.workspaceContextService.getWorkbenchState() !== WorkbenchState.EMPTY,
			coreStatus: this.coreStatus,
			lastCoreError: this.lastCoreError,
			agents: this.agents,
			models: this.models,
			capabilities: this.cachedState.capabilities,
			composerDefaults: this.cachedState.composerDefaults,
			attachments: this.cachedState.attachments,
			grantedDirs: this.cachedState.grantedDirs,
			activeSessionId: this.cachedState.activeSessionId,
			sessions: this.cachedState.sessions,
			approvals: this.cachedState.approvals,
		};
	}

	async createSession(agentId: KKcodeAgentId = 'web-frontend', title?: string, modelId: KKcodeModelId = 'codex'): Promise<IKKcodeConversationSession> {
		const normalizedAgentId = this.normalizeAgentId(agentId);
		const normalizedModelId = this.normalizeModelId(modelId) ?? 'codex';
		const workspace = this.getWorkspacePath();
		const sessionTitle = title?.trim() || `${this.getAgentLabel(normalizedAgentId)} session`;
		if (!workspace) {
			this.setCoreStatus('offline', '에이전트 세션을 만들려면 작업공간을 먼저 여세요.');
			throw new Error('에이전트 세션을 만들려면 작업공간을 먼저 여세요.');
		}

		try {
			const session = await this.coreClient.createSession(workspace, sessionTitle, normalizedAgentId, this.toCoreModelId(normalizedModelId));
			const mapped = this.mapCoreSession(session, [], []);
			this.cachedState = {
				...this.cachedState,
				activeSessionId: mapped.id,
				sessions: [mapped, ...this.cachedState.sessions.filter(candidate => candidate.id !== mapped.id)],
				attachments: [],
			};
			this.setCoreStatus('connected');
			this.fireChange();
			return mapped;
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			throw error;
		}
	}

	selectSession(sessionId: string): void {
		if (!this.cachedState.sessions.some(session => session.id === sessionId)) {
			return;
		}
		this.cachedState = { ...this.cachedState, activeSessionId: sessionId };
		this.fireChange();

		const workspace = this.getWorkspacePath();
		if (workspace) {
			void this.coreClient.switchSession(workspace, sessionId).catch(() => undefined);
			void this.refreshAttachmentsFromCore(sessionId);
		}
	}

	renameSession(sessionId: string, title: string): void {
		const trimmed = title.trim();
		if (!trimmed) {
			return;
		}

		this.updateSession(sessionId, session => ({ ...session, title: trimmed, updatedAt: Date.now() }));

		const workspace = this.getWorkspacePath();
		if (workspace) {
			void this.coreClient.renameSession(workspace, sessionId, trimmed)
				.then(session => this.mergeRenamedSession(session))
				.catch(error => this.finishCoreFailure(sessionId, String(error)));
		}
	}

	deleteSession(sessionId: string): void {
		this.removeSession(sessionId);

		const workspace = this.getWorkspacePath();
		if (workspace) {
			void this.coreClient.deleteSession(workspace, sessionId)
				.then(() => this.refreshFromCore())
				.catch(() => undefined);
		}
	}

	clearSession(sessionId: string): void {
		this.updateSession(sessionId, session => ({ ...session, messages: [], status: 'idle', updatedAt: Date.now() }));

		const workspace = this.getWorkspacePath();
		if (workspace) {
			void this.coreClient.clearTranscript(workspace, sessionId)
				.then(() => this.refreshFromCore())
				.catch(error => this.finishCoreFailure(sessionId, String(error)));
		}
	}

	sendMessage(sessionId: string, content: string, agentId?: KKcodeAgentId, modelId?: KKcodeModelId, composerOptions?: IKKcodeComposerOptions): void {
		const trimmed = content.trim();
		if (!trimmed) {
			return;
		}

		const now = Date.now();
		const current = this.findSession(sessionId);
		const selectedAgentId = this.normalizeAgentId(agentId ?? current?.agentId ?? 'general');
		const selectedModelId = this.normalizeModelId(modelId ?? current?.modelId) ?? 'codex';
		this.updateSession(sessionId, session => {
			const userMessage = this.createMessage('user', selectedAgentId, selectedModelId, trimmed, now);
			return {
				...session,
				agentId: selectedAgentId,
				modelId: selectedModelId,
				status: 'running',
				activeRunId: undefined,
				updatedAt: now,
				messages: [...this.getConversationMessages(session.messages), userMessage],
			};
		});

		void this.sendMessageToCore(sessionId, trimmed, selectedAgentId, selectedModelId, this.normalizeComposerOptions(composerOptions));
	}

	async addAttachment(sessionId: string, source: 'workspace' | 'external'): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			this.setCoreStatus('offline', '첨부를 추가하려면 작업공간을 먼저 여세요.');
			this.fireChange();
			return;
		}

		const root = this.workspaceContextService.getWorkspace().folders[0]?.uri;
		const defaultUri = source === 'workspace' ? root : undefined;
		const picked = await this.fileDialogService.showOpenDialog({
			title: source === 'workspace' ? '작업공간 파일 추가' : '외부 파일 추가',
			canSelectFiles: true,
			canSelectFolders: false,
			canSelectMany: true,
			defaultUri,
		});
		if (!picked?.length) {
			return;
		}

		const files = source === 'workspace' && root
			? picked.filter(uri => uri.scheme === 'file' && isEqualOrParent(uri, root, true))
			: picked.filter(uri => uri.scheme === 'file');
		if (!files.length) {
			return;
		}

		try {
			for (const file of files) {
				await this.coreClient.addAttachment(workspace, sessionId, file.fsPath);
			}
			await this.refreshAttachmentsFromCore(sessionId);
			this.setCoreStatus('connected');
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	async removeAttachment(sessionId: string, attachmentId: string): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			return;
		}
		try {
			await this.coreClient.removeAttachment(workspace, sessionId, attachmentId);
			this.cachedState = {
				...this.cachedState,
				attachments: this.cachedState.attachments.filter(attachment => attachment.id !== attachmentId),
			};
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	async requestDirectoryAccess(): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			this.setCoreStatus('offline', '외부 폴더 권한을 승인하려면 작업공간을 먼저 여세요.');
			this.fireChange();
			return;
		}

		const picked = await this.fileDialogService.showOpenDialog({
			title: '외부 폴더 권한 승인',
			canSelectFiles: false,
			canSelectFolders: true,
			canSelectMany: false,
		});
		const folder = picked?.[0];
		if (!folder || folder.scheme !== 'file') {
			return;
		}

		try {
			await this.coreClient.requestDirectoryAccess(workspace, folder.fsPath);
			await this.refreshFromCore();
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	async revokeDirectory(path: string): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace || !path) {
			return;
		}
		try {
			await this.coreClient.revokeDirectory(workspace, path);
			this.cachedState = {
				...this.cachedState,
				grantedDirs: this.cachedState.grantedDirs.filter(dir => dir !== path),
			};
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	async rollbackRun(runId: string): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace || !runId) {
			return;
		}
		try {
			await this.coreClient.rollbackRun(workspace, runId);
			await this.refreshFromCore();
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	approveApproval(approvalId: string): void {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			return;
		}
		void this.coreClient.approve(workspace, approvalId)
			.then(() => this.coreClient.applyApprovedFilePayload(workspace, approvalId).catch(() => []))
			.then(() => this.refreshFromCore())
			.catch(error => this.setCoreStatus('offline', String(error)));
	}

	rejectApproval(approvalId: string, note?: string): void {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			return;
		}
		void this.coreClient.reject(workspace, approvalId, note)
			.then(() => this.refreshFromCore())
			.catch(error => this.setCoreStatus('offline', String(error)));
	}

	requestApprovalChanges(approvalId: string, message: string): void {
		const workspace = this.getWorkspacePath();
		if (!workspace || !message.trim()) {
			return;
		}
		void this.coreClient.requestChanges(workspace, approvalId, message.trim())
			.then(() => this.refreshFromCore())
			.catch(error => this.setCoreStatus('offline', String(error)));
	}

	private async refreshFromCore(): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			this.cachedState = this.emptyStoredState();
			this.setCoreStatus('offline', '열린 작업공간이 없습니다.');
			this.fireChange();
			return;
		}

		try {
			const index = await this.coreClient.listSessions(workspace);
			const [sessions, approvals, capabilities, grantedDirs] = await Promise.all([
				Promise.all(index.sessions.map(async session => {
					const [transcript, runEvents] = await Promise.all([
						this.coreClient.readTranscript(workspace, session.id),
						this.coreClient.readRunEvents(workspace, session.id),
					]);
					return this.mapCoreSession(session, transcript, runEvents);
				})),
				this.coreClient.listApprovals(workspace),
				this.coreClient.listCapabilities(workspace),
				this.coreClient.listGrantedDirs(workspace).catch(() => []),
			]);
			const sortedSessions = sessions.sort((first, second) => second.updatedAt - first.updatedAt);
			const activeSessionId = index.active_session_id ?? sortedSessions[0]?.id;
			const attachments = activeSessionId
				? await this.coreClient.readAttachments(workspace, activeSessionId).catch(() => [])
				: [];
			this.cachedState = {
				...this.cachedState,
				activeSessionId,
				sessions: sortedSessions,
				approvals: approvals.map(approval => this.mapApproval(approval)),
				capabilities: capabilities.map(capability => this.mapCapability(capability)),
				attachments: attachments.map(attachment => this.mapAttachment(attachment)),
				grantedDirs,
			};
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	private async refreshApprovalsFromCore(): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace || this.coreStatus === 'offline') {
			return;
		}

		try {
			const approvals = (await this.coreClient.listApprovals(workspace)).map(approval => this.mapApproval(approval));
			if (JSON.stringify(approvals) === JSON.stringify(this.cachedState.approvals)) {
				return;
			}
			this.cachedState = {
				...this.cachedState,
				approvals,
			};
			this.setCoreStatus('connected');
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	private async refreshAttachmentsFromCore(sessionId: string): Promise<void> {
		const workspace = this.getWorkspacePath();
		if (!workspace) {
			return;
		}
		try {
			const attachments = await this.coreClient.readAttachments(workspace, sessionId);
			this.cachedState = {
				...this.cachedState,
				attachments: attachments.map(attachment => this.mapAttachment(attachment)),
			};
			this.fireChange();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.fireChange();
		}
	}

	private async sendMessageToCore(sessionId: string, content: string, agentId?: KKcodeAgentId, modelId?: KKcodeModelId, composerOptions?: IKKcodeComposerOptions): Promise<void> {
		const session = this.findSession(sessionId);
		if (!session) {
			return;
		}
		const selectedAgentId = this.normalizeAgentId(agentId ?? session.agentId);
		const selectedModelId = this.normalizeModelId(modelId ?? session.modelId) ?? 'codex';

		const workspace = this.getWorkspacePath();
		if (!workspace) {
			this.finishCoreFailure(sessionId, '에이전트 요청을 보내려면 작업공간을 먼저 여세요.');
			return;
		}

		try {
			const response = await this.coreClient.sendMessageStream(
				workspace,
				session.id,
				selectedAgentId,
				this.toCoreModelId(selectedModelId),
				content,
				this.toCoreComposerOptions(composerOptions),
				(runId, event) => this.appendCoreEvent(sessionId, event, runId),
				runId => this.markRunStarted(sessionId, runId)
			);
			this.setCoreStatus('connected');
			this.finishCoreResponse(sessionId, response.data, [], response.runId);
			void this.refreshFromCore();
		} catch (error) {
			this.setCoreStatus('offline', this.formatCoreUnavailableError(error));
			this.finishCoreFailure(sessionId, this.formatCoreUnavailableError(error));
		}
	}

	private finishCoreResponse(sessionId: string, data: CoreAgentRuntimeResponse | undefined, rawEvents: readonly CoreHostRawEvent[], runId?: string): void {
		const now = Date.now();
		this.updateSession(sessionId, session => {
			if (session.status !== 'running') {
				return session;
			}

			const events = rawEvents
				.map((event, index) => this.toCoreEvent(event, now + index))
				.filter((event): event is IKKcodeCoreEvent => Boolean(event));
			const response = this.createMessage(
				'assistant',
				session.agentId,
				this.normalizeModelId(data?.model) ?? session.modelId,
				this.cleanDisplayContent(data?.content?.trim() || 'Empty response from KKcode Core.'),
				now,
				events,
				runId ?? session.activeRunId
			);

			return {
				...session,
				status: 'done',
				activeRunId: undefined,
				updatedAt: now,
				messages: [...this.getConversationMessages(session.messages), response],
			};
		});
	}

	private finishCoreFailure(sessionId: string, message: string): void {
		const now = Date.now();
		this.updateSession(sessionId, session => {
			const event = this.createEvent('error', message, now, session.activeRunId, 'task_failed');
			const response = this.createMessage('assistant', session.agentId, session.modelId, message, now, [event], session.activeRunId);
			return {
				...session,
				status: 'failed',
				activeRunId: undefined,
				updatedAt: now,
				messages: [...this.getConversationMessages(session.messages), response],
			};
		});
	}

	private markRunStarted(sessionId: string, runId: string): void {
		this.updateSession(sessionId, session => ({
			...session,
			activeRunId: runId,
		}));
	}

	private appendCoreEvent(sessionId: string, rawEvent: CoreHostRawEvent, runId?: string): void {
		const event = this.toCoreEvent(rawEvent, Date.now(), runId);
		if (!event) {
			return;
		}
		this.updateSession(sessionId, session => {
			const messages = this.getConversationMessages(session.messages);
			const lastMessage = messages[messages.length - 1];
			if (!lastMessage || lastMessage.role !== 'assistant' || lastMessage.content) {
				const eventMessage = this.createMessage('assistant', session.agentId, session.modelId, '', Date.now(), [event], runId ?? session.activeRunId);
				return {
					...session,
					activeRunId: runId ?? session.activeRunId,
					messages: [...messages, eventMessage],
				};
			}
			const updatedLastMessage: IKKcodeMessage = {
				...lastMessage,
				events: [...(lastMessage.events ?? []), event],
			};
			return {
				...session,
				activeRunId: runId ?? session.activeRunId,
				messages: [...messages.slice(0, -1), updatedLastMessage],
			};
		});
	}

	private mapCoreSession(session: CoreConversationSession, transcript: readonly CoreTranscriptEntry[], runEvents: readonly CorePersistedRunEvent[]): IKKcodeConversationSession {
		const previous = this.findSession(session.id);
		const eventsByRunId = this.groupPersistedRunEvents(runEvents);
		const messages = transcript
			.filter(entry => entry.role === 'user' || entry.role === 'assistant')
			.map(entry => this.mapTranscriptEntry(entry, session, eventsByRunId.get(entry.run_id ?? '') ?? []));
		const latestAgentId = this.findLatestTranscriptAgent(transcript);
		const latestModelId = this.findLatestTranscriptModel(transcript);

		return {
			id: session.id,
			title: session.title,
			agentId: latestAgentId ?? this.normalizeAgentId(session.agent ?? previous?.agentId ?? 'general'),
			modelId: latestModelId ?? this.normalizeModelId(session.model ?? previous?.modelId) ?? 'codex',
			status: previous?.status === 'running' ? 'running' : messages.length > 0 ? 'done' : 'idle',
			activeRunId: previous?.status === 'running' ? previous.activeRunId : undefined,
			createdAt: this.parseCoreTime(session.created_at),
			updatedAt: this.parseCoreTime(session.updated_at),
			messages: previous?.status === 'running' ? previous.messages : messages,
		};
	}

	private mapTranscriptEntry(entry: CoreTranscriptEntry, session: CoreConversationSession, runEvents: readonly IKKcodeCoreEvent[]): IKKcodeMessage {
		const role = entry.role === 'assistant' ? 'assistant' : 'user';
		return this.createMessage(
			role,
			this.normalizeAgentId(entry.agent ?? session.agent ?? 'general'),
			this.normalizeModelId(entry.model ?? session.model) ?? 'codex',
			this.cleanDisplayContent(entry.content),
			this.parseCoreTime(entry.created_at),
			role === 'assistant' ? runEvents : undefined,
			entry.run_id
		);
	}

	private mapApproval(approval: CoreApprovalBundle): IKKcodeApprovalItem {
		const directoryTarget = this.readDirectoryApprovalTarget(approval.operation);
		return {
			id: approval.id,
			title: approval.title,
			summary: approval.summary,
			risk: approval.risk,
			kind: directoryTarget ? 'directory' : approval.files.length > 0 ? 'file' : 'generic',
			targetPath: directoryTarget,
			files: approval.files.map(file => ({
				path: String(file.path),
				changeKind: file.change_kind,
				diff: file.diff,
			})),
			commands: approval.commands,
			createdAt: this.parseCoreTime(approval.created_at),
		};
	}

	private readDirectoryApprovalTarget(operation: unknown): string | undefined {
		if (!operation || typeof operation !== 'object') {
			return undefined;
		}
		const value = operation as { readonly outside_workspace_access?: { readonly path?: unknown } };
		const path = value.outside_workspace_access?.path;
		return typeof path === 'string' ? path : undefined;
	}

	private mapCapability(capability: CoreCapabilityManifest): IKKcodeCapabilityManifest {
		return {
			id: capability.id,
			kind: capability.kind,
			label: capability.label,
			description: capability.description,
			skills: capability.skills ?? [],
			tools: capability.tools ?? [],
			triggers: capability.triggers ?? [],
			permissions: capability.permissions ?? [],
		};
	}

	private mapAttachment(attachment: CoreAttachmentRef): IKKcodeAttachmentRef {
		return {
			id: attachment.id,
			kind: attachment.kind,
			source: attachment.source,
			displayName: attachment.display_name,
			mime: attachment.mime,
			size: attachment.size,
			workspacePath: attachment.workspace_path,
			storedPath: attachment.stored_path,
		};
	}

	private mergeSession(session: IKKcodeConversationSession): void {
		this.cachedState = {
			...this.cachedState,
			activeSessionId: this.cachedState.activeSessionId ?? session.id,
			sessions: [session, ...this.cachedState.sessions.filter(candidate => candidate.id !== session.id)],
		};
		this.fireChange();
	}

	private mergeRenamedSession(session: CoreConversationSession): void {
		const previous = this.findSession(session.id);
		if (!previous) {
			this.mergeSession(this.mapCoreSession(session, [], []));
			return;
		}
		this.mergeSession({
			...previous,
			title: session.title,
			agentId: this.normalizeAgentId(session.agent ?? previous.agentId),
			modelId: this.normalizeModelId(session.model ?? previous.modelId) ?? previous.modelId,
			createdAt: this.parseCoreTime(session.created_at),
			updatedAt: this.parseCoreTime(session.updated_at),
		});
	}

	private removeSession(sessionId: string): void {
		const sessions = this.cachedState.sessions.filter(session => session.id !== sessionId);
		const activeSessionId = this.cachedState.activeSessionId === sessionId ? sessions[0]?.id : this.cachedState.activeSessionId;
		this.cachedState = { ...this.cachedState, activeSessionId, sessions, attachments: [] };
		this.fireChange();
	}

	private findSession(sessionId: string): IKKcodeConversationSession | undefined {
		return this.cachedState.sessions.find(session => session.id === sessionId);
	}

	private findLatestTranscriptAgent(transcript: readonly CoreTranscriptEntry[]): KKcodeAgentId | undefined {
		for (const entry of [...transcript].reverse()) {
			if (entry.agent) {
				return this.normalizeAgentId(entry.agent);
			}
		}
		return undefined;
	}

	private findLatestTranscriptModel(transcript: readonly CoreTranscriptEntry[]): KKcodeModelId | undefined {
		for (const entry of [...transcript].reverse()) {
			const model = this.normalizeModelId(entry.model);
			if (model) {
				return model;
			}
		}
		return undefined;
	}

	private toCoreEvent(event: CoreHostRawEvent, createdAt: number, runId?: string): IKKcodeCoreEvent | undefined {
		const type = typeof event.type === 'string' ? event.type : '';
		const text = this.formatCoreEvent(event);
		if (!text) {
			return undefined;
		}
		return this.createEvent(this.mapCoreEventKind(type), text, createdAt, runId, type);
	}

	private groupPersistedRunEvents(events: readonly CorePersistedRunEvent[]): Map<string, readonly IKKcodeCoreEvent[]> {
		const grouped = new Map<string, IKKcodeCoreEvent[]>();
		for (const event of events) {
			const mapped = this.mapPersistedRunEvent(event);
			const list = grouped.get(event.run_id) ?? [];
			list.push(mapped);
			grouped.set(event.run_id, list);
		}
		for (const list of grouped.values()) {
			list.sort((first, second) => first.createdAt - second.createdAt);
		}
		return grouped;
	}

	private mapPersistedRunEvent(event: CorePersistedRunEvent): IKKcodeCoreEvent {
		return {
			id: `${event.run_id}-${event.sequence}`,
			runId: event.run_id,
			rawType: event.raw_type ?? event.phase,
			kind: this.normalizePersistedEventKind(event.kind),
			text: String(event.detail || event.title || event.phase),
			files: event.files,
			createdAt: this.parseCoreTime(event.created_at),
		};
	}

	private normalizePersistedEventKind(kind: string): KKcodeCoreEventKind {
		if (kind === 'request' || kind === 'command' || kind === 'file' || kind === 'check' || kind === 'tool' || kind === 'complete' || kind === 'error') {
			return kind;
		}
		return this.mapCoreEventKind(kind);
	}

	private formatCoreEvent(event: CoreHostRawEvent): string {
		switch (event.type) {
			case 'agent_started':
				return `${this.getAgentLabel(this.normalizeAgentId(String(event.agent ?? 'general')))} / ${this.getModelLabel(this.normalizeModelId(String(event.model ?? 'codex')) ?? 'codex')}`;
			case 'tool_call_requested':
				return String(event.tool ?? '도구');
			case 'tool_call_completed':
				return String(event.result_summary ?? '도구 실행이 완료되었습니다.');
			case 'command_started':
				return String(event.command ?? '');
			case 'command_output':
				return String(event.content ?? '').trim();
			case 'command_finished':
				return `exit=${String(event.exit_code ?? 'unknown')}`;
			case 'file_changed':
				return String(event.path ?? '');
			case 'task_progress':
				return String(event.message ?? '');
			case 'task_completed':
				return String(event.summary ?? '');
			case 'task_failed':
				return String(event.error ?? '');
			case 'agent_message':
				return '';
			default:
				return String(event.summary ?? event.message ?? event.error ?? '').trim();
		}
	}

	private mapCoreEventKind(type: string): KKcodeCoreEventKind {
		if (type.includes('command')) {
			return 'command';
		}
		if (type.includes('file') || type.includes('patch')) {
			return 'file';
		}
		if (type.includes('tool')) {
			return 'tool';
		}
		if (type.includes('failed') || type.includes('error')) {
			return 'error';
		}
		if (type.includes('completed') || type.includes('finished') || type.includes('resolved')) {
			return 'complete';
		}
		return 'request';
	}

	private cleanDisplayContent(content: string): string {
		const cleaned = content
			.split(/\r?\n/)
			.filter(line => {
				const trimmed = line.trim();
				return !trimmed.startsWith('OpenAI Codex v')
					&& !trimmed.startsWith('workdir:')
					&& !trimmed.startsWith('model:')
					&& !trimmed.startsWith('provider:')
					&& !trimmed.startsWith('approval:')
					&& !trimmed.startsWith('sandbox:')
					&& !trimmed.startsWith('reasoning effort:')
					&& !trimmed.startsWith('reasoning summaries:')
					&& !trimmed.startsWith('session id:')
					&& !trimmed.startsWith('20') && !trimmed.includes(' WARN ');
			})
			.join('\n')
			.trim();
		return this.collapseRepeatedContent(cleaned);
	}

	private collapseRepeatedContent(content: string): string {
		const lines = content.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
		if (lines.length < 2 || lines.length % 2 !== 0) {
			return content;
		}

		const half = lines.length / 2;
		const first = lines.slice(0, half).join('\n');
		const second = lines.slice(half).join('\n');
		return first === second ? first : content;
	}

	private createMessage(role: IKKcodeMessage['role'], agentId: KKcodeAgentId, modelId: IKKcodeMessage['modelId'], content: string, createdAt: number, events?: IKKcodeMessage['events'], runId?: string): IKKcodeMessage {
		return {
			id: generateUuid(),
			runId,
			role,
			agentId,
			modelId,
			content,
			createdAt,
			events: events?.map(event => ({ ...event, runId: event.runId ?? runId })),
		};
	}

	private createEvent(kind: KKcodeCoreEventKind, text: string, createdAt: number, runId?: string, rawType?: string): IKKcodeCoreEvent {
		return {
			id: generateUuid(),
			runId,
			rawType,
			kind,
			text,
			createdAt,
		};
	}

	private getConversationMessages(messages: readonly IKKcodeMessage[]): readonly IKKcodeMessage[] {
		return messages.filter(message => message.role === 'user' || message.role === 'assistant');
	}

	private emptyStoredState(): StoredState {
		return {
			sessions: [],
			approvals: [],
			capabilities: [],
			attachments: [],
			grantedDirs: [],
			composerDefaults: this.defaultComposerDefaults(),
		};
	}

	private defaultComposerDefaults(): IKKcodeComposerDefaults {
		return {
			planMode: false,
			permissionMode: 'balanced',
			effort: 'balanced',
			capabilityIds: [],
		};
	}

	private normalizeComposerOptions(options: IKKcodeComposerOptions | undefined): IKKcodeComposerOptions {
		const defaults = this.cachedState.composerDefaults;
		return {
			planMode: options?.planMode ?? defaults.planMode,
			permissionMode: this.normalizePermissionMode(options?.permissionMode ?? defaults.permissionMode),
			effort: this.normalizeEffort(options?.effort ?? defaults.effort),
			capabilityIds: [...new Set(options?.capabilityIds ?? defaults.capabilityIds)],
			attachmentIds: [...new Set(options?.attachmentIds ?? this.cachedState.attachments.map(attachment => attachment.id))],
		};
	}

	private toCoreComposerOptions(options: IKKcodeComposerOptions | undefined): CoreComposerOptions {
		const normalized = this.normalizeComposerOptions(options);
		return {
			plan_mode: normalized.planMode,
			permission_mode: normalized.permissionMode,
			effort: normalized.effort,
			capability_ids: normalized.capabilityIds,
			attachment_ids: normalized.attachmentIds,
		};
	}

	private normalizePermissionMode(value: string): KKcodePermissionMode {
		if (value === 'read_only' || value === 'trusted') {
			return value;
		}
		return 'balanced';
	}

	private normalizeEffort(value: string): KKcodeEffortId {
		if (value === 'low' || value === 'high') {
			return value;
		}
		return 'balanced';
	}

	private updateSession(sessionId: string, updater: (session: IKKcodeConversationSession) => IKKcodeConversationSession): void {
		let changed = false;
		const sessions = this.cachedState.sessions.map(session => {
			if (session.id !== sessionId) {
				return session;
			}
			changed = true;
			return updater(session);
		});
		if (changed) {
			this.cachedState = { ...this.cachedState, sessions };
			this.fireChange();
		}
	}

	private fireChange(): void {
		this._onDidChange.fire(this.getState());
	}

	private setCoreStatus(status: KKcodeCoreConnectionStatus, error?: string): void {
		this.coreStatus = status;
		this.lastCoreError = status === 'connected' || status === 'connecting' ? undefined : error;
	}

	private getWorkspaceName(): string {
		const workspace = this.workspaceContextService.getWorkspace();
		if (workspace.name) {
			return workspace.name;
		}
		if (workspace.folders.length > 0) {
			return workspace.folders[0].name;
		}
		return '열린 작업공간 없음';
	}

	private getWorkspaceKey(): string {
		const workspace = this.workspaceContextService.getWorkspace();
		if (workspace.folders.length > 0) {
			return workspace.folders.map(folder => folder.uri.toString()).join('|');
		}
		if (workspace.configuration) {
			return workspace.configuration.toString();
		}
		return 'empty-window';
	}

	private getWorkspacePath(): string | undefined {
		const workspace = this.workspaceContextService.getWorkspace();
		return workspace.folders[0]?.uri.fsPath;
	}

	private getAgentLabel(agentId: KKcodeAgentId): string {
		return this.agents.find(agent => agent.id === agentId)?.label ?? agentId;
	}

	private getModelLabel(modelId: KKcodeModelId): string {
		return this.models.find(model => model.id === modelId)?.label ?? modelId;
	}

	private toCoreModelId(modelId: KKcodeModelId): string | undefined {
		return modelId === 'local' ? undefined : modelId;
	}

	private normalizeAgentId(agentId: string): KKcodeAgentId {
		if (agentId === 'docs-writer') {
			return 'document-writer';
		}
		if (this.agents.some(agent => agent.id === agentId)) {
			return agentId as KKcodeAgentId;
		}
		return 'general';
	}

	private normalizeModelId(modelId: string | undefined): KKcodeModelId | undefined {
		if (modelId === 'claude' || modelId === 'gemini' || modelId === 'local') {
			return modelId;
		}
		if (modelId === 'codex' || !modelId) {
			return 'codex';
		}
		return 'codex';
	}

	private parseCoreTime(value: string): number {
		const parsed = Date.parse(value);
		return Number.isFinite(parsed) ? parsed : Date.now();
	}

	private formatCoreUnavailableError(error: unknown): string {
		return `KKcode Core Host에 연결할 수 없습니다. kkcode-core-host serve를 먼저 실행하세요.\n\n${String(error)}`;
	}
}
