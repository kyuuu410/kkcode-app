/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import * as dom from '../../../../base/browser/dom.js';
import { FileAccess } from '../../../../base/common/network.js';
import { isEqualOrParent, joinPath } from '../../../../base/common/resources.js';
import { URI } from '../../../../base/common/uri.js';
import { generateUuid } from '../../../../base/common/uuid.js';
import { IConfigurationService } from '../../../../platform/configuration/common/configuration.js';
import { IContextKeyService } from '../../../../platform/contextkey/common/contextkey.js';
import { IContextMenuService } from '../../../../platform/contextview/browser/contextView.js';
import { IHoverService } from '../../../../platform/hover/browser/hover.js';
import { IInstantiationService } from '../../../../platform/instantiation/common/instantiation.js';
import { IKeybindingService } from '../../../../platform/keybinding/common/keybinding.js';
import { IOpenerService } from '../../../../platform/opener/common/opener.js';
import { IThemeService } from '../../../../platform/theme/common/themeService.js';
import { IWorkspaceContextService, WorkbenchState } from '../../../../platform/workspace/common/workspace.js';
import { IViewletViewOptions } from '../../../browser/parts/views/viewsViewlet.js';
import { ViewPane } from '../../../browser/parts/views/viewPane.js';
import { IViewDescriptorService } from '../../../common/views.js';
import { IEditorService } from '../../../services/editor/common/editorService.js';
import { IOverlayWebview, IWebviewService, WebviewContentPurpose } from '../../webview/browser/webview.js';
import { asWebviewUri, webviewGenericCspSource } from '../../webview/common/webview.js';
import {
	IKKcodeAgentConsoleService,
	IKKcodeAgentConsoleState,
	IKKcodeApprovalItem,
	IKKcodeComposerOptions,
	IKKcodeConversationSession,
	IKKcodeCoreEvent,
	IKKcodeMessage,
	KKcodeAgentId,
	KKCODE_AGENT_CONSOLE_VIEW_ID,
	KKcodeModelId,
} from '../common/kkcodeAgentConsole.js';

type WebviewHostMessage =
	| { readonly type: 'state'; readonly state: IKKcodeAgentConsoleWebviewState }
	| { readonly type: 'core_status_changed'; readonly state: IKKcodeAgentConsoleWebviewState }
	| { readonly type: 'approval_updated'; readonly state: IKKcodeAgentConsoleWebviewState };

type WebviewClientMessage =
	| { readonly type: 'ready' }
	| { readonly type: 'create_session'; readonly agentId?: KKcodeAgentId; readonly modelId?: KKcodeModelId; readonly title?: string }
	| { readonly type: 'select_session'; readonly sessionId: string }
	| { readonly type: 'send_message'; readonly sessionId?: string; readonly content: string; readonly agentId?: KKcodeAgentId; readonly modelId?: KKcodeModelId; readonly composerOptions?: IKKcodeComposerOptions }
	| { readonly type: 'add_attachment'; readonly sessionId?: string; readonly source: 'workspace' | 'external' }
	| { readonly type: 'remove_attachment'; readonly sessionId?: string; readonly attachmentId: string }
	| { readonly type: 'request_directory_access' }
	| { readonly type: 'revoke_directory'; readonly path: string }
	| { readonly type: 'rollback_run'; readonly runId: string }
	| { readonly type: 'approve'; readonly approvalId: string }
	| { readonly type: 'reject'; readonly approvalId: string }
	| { readonly type: 'request_changes'; readonly approvalId: string; readonly message: string }
	| { readonly type: 'open_file'; readonly path: string }
	| { readonly type: 'open_diff'; readonly approvalId: string; readonly path?: string };

interface IKKcodeAgentConsoleWebviewState extends IKKcodeAgentConsoleState {
	readonly runs: readonly IKKcodeRunCardViewModel[];
	readonly activeSession?: IKKcodeConversationSession;
}

interface IKKcodeRunCardViewModel {
	readonly runId: string;
	readonly sessionId: string;
	readonly agentId: KKcodeAgentId;
	readonly modelId: KKcodeModelId;
	readonly prompt: string;
	readonly status: 'idle' | 'running' | 'waitingApproval' | 'done' | 'failed';
	readonly events: readonly IKKcodeRunEventViewModel[];
	readonly summary?: string;
	readonly approvals: readonly IKKcodeApprovalItem[];
	readonly files: readonly string[];
	readonly createdAt: number;
	readonly updatedAt: number;
}

interface IKKcodeRunEventViewModel {
	readonly id: string;
	readonly kind: string;
	readonly label: string;
	readonly detail: string;
	readonly status: 'done' | 'active' | 'pending' | 'failed';
	readonly createdAt: number;
}

export class KKcodeAgentConsoleView extends ViewPane {

	static readonly ID = KKCODE_AGENT_CONSOLE_VIEW_ID;

	private containerElement: HTMLElement | undefined;
	private webview: IOverlayWebview | undefined;

	constructor(
		options: IViewletViewOptions,
		@IKeybindingService keybindingService: IKeybindingService,
		@IContextMenuService contextMenuService: IContextMenuService,
		@IConfigurationService configurationService: IConfigurationService,
		@IContextKeyService contextKeyService: IContextKeyService,
		@IViewDescriptorService viewDescriptorService: IViewDescriptorService,
		@IInstantiationService instantiationService: IInstantiationService,
		@IOpenerService openerService: IOpenerService,
		@IThemeService themeService: IThemeService,
		@IHoverService hoverService: IHoverService,
		@IKKcodeAgentConsoleService private readonly agentConsoleService: IKKcodeAgentConsoleService,
		@IWebviewService private readonly webviewService: IWebviewService,
		@IEditorService private readonly editorService: IEditorService,
		@IWorkspaceContextService private readonly workspaceContextService: IWorkspaceContextService,
	) {
		super(options, keybindingService, contextMenuService, configurationService, contextKeyService, viewDescriptorService, instantiationService, openerService, themeService, hoverService);
		this._register(this.agentConsoleService.onDidChange(() => this.postState('state')));
		this._register(this.onDidChangeBodyVisibility(visible => {
			if (visible) {
				this.ensureWebview();
				this.postState('state');
			}
		}));
	}

	protected override renderBody(container: HTMLElement): void {
		super.renderBody(container);
		this.containerElement = dom.append(container, dom.$('.kkcode-agent-console-webview-host'));
		this.ensureWebview();
	}

	protected override layoutBody(height: number, width: number): void {
		super.layoutBody(height, width);
		if (this.containerElement) {
			this.containerElement.style.width = `${width}px`;
			this.containerElement.style.height = `${height}px`;
		}
		if (this.containerElement) {
			this.webview?.setAnchorElement(this.containerElement);
		}
	}

	override focus(): void {
		super.focus();
		this.webview?.focus();
	}

	private ensureWebview(): void {
		if (!this.containerElement) {
			return;
		}

		if (!this.webview) {
			const mediaRoot = FileAccess.asFileUri('vs/workbench/contrib/kkcodeAgentConsole/browser/media');
			const webview = this._register(this.webviewService.createWebviewOverlay({
				providedViewType: KKCODE_AGENT_CONSOLE_VIEW_ID,
				title: 'KKcode Agent Console',
				options: {
					purpose: WebviewContentPurpose.WebviewView,
					enableFindWidget: false,
					retainContextWhenHidden: false,
				},
				contentOptions: {
					allowScripts: true,
					localResourceRoots: [mediaRoot],
				},
				extension: undefined,
			}));

			this.webview = webview;
			this._register(webview.onMessage(({ message }) => this.handleWebviewMessage(message as WebviewClientMessage)));
			webview.setHtml(this.renderWebviewHtml(webview, mediaRoot));
		}

		this.webview.claim(this, dom.getWindow(this.element), undefined);
		dom.setParentFlowTo(this.webview.container, this.containerElement);
		this.webview.setAnchorElement(this.containerElement);
		this.postState('state');
	}

	private renderWebviewHtml(webview: IOverlayWebview, mediaRoot: URI): string {
		const nonce = generateUuid();
		const scriptUri = asWebviewUri(joinPath(mediaRoot, 'kkcodeAgentConsoleWebview.js')).toString(true);
		const styleUri = asWebviewUri(joinPath(mediaRoot, 'kkcodeAgentConsoleWebview.css')).toString(true);
		return `<!DOCTYPE html>
<html lang="ko">
<head>
	<meta charset="UTF-8">
	<meta name="viewport" content="width=device-width, initial-scale=1.0">
	<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${webviewGenericCspSource} data:; style-src ${webviewGenericCspSource}; script-src 'nonce-${nonce}' ${webviewGenericCspSource};">
	<link rel="stylesheet" href="${styleUri}">
	<title>KKcode Agent Console</title>
</head>
<body>
	<div id="root"></div>
	<script nonce="${nonce}" src="${scriptUri}"></script>
</body>
</html>`;
	}

	private async handleWebviewMessage(message: WebviewClientMessage): Promise<void> {
		switch (message.type) {
			case 'ready':
				this.postState('state');
				return;
			case 'create_session':
				await this.agentConsoleService.createSession(message.agentId, message.title, message.modelId);
				return;
			case 'select_session':
				this.agentConsoleService.selectSession(message.sessionId);
				return;
			case 'send_message': {
				const state = this.agentConsoleService.getState();
				const sessionId = message.sessionId ?? state.activeSessionId ?? state.sessions[0]?.id;
				if (sessionId) {
					this.agentConsoleService.sendMessage(sessionId, message.content, message.agentId, message.modelId, message.composerOptions);
					return;
				}
				const title = this.createSessionTitle(message.content);
				const session = await this.agentConsoleService.createSession(message.agentId, title, message.modelId);
				this.agentConsoleService.sendMessage(session.id, message.content, message.agentId, message.modelId, message.composerOptions);
				return;
			}
			case 'add_attachment': {
				const state = this.agentConsoleService.getState();
				const sessionId = message.sessionId ?? state.activeSessionId ?? state.sessions[0]?.id;
				if (sessionId) {
					await this.agentConsoleService.addAttachment(sessionId, message.source);
				}
				return;
			}
			case 'remove_attachment': {
				const state = this.agentConsoleService.getState();
				const sessionId = message.sessionId ?? state.activeSessionId ?? state.sessions[0]?.id;
				if (sessionId) {
					await this.agentConsoleService.removeAttachment(sessionId, message.attachmentId);
				}
				return;
			}
			case 'request_directory_access':
				await this.agentConsoleService.requestDirectoryAccess();
				return;
			case 'revoke_directory':
				await this.agentConsoleService.revokeDirectory(message.path);
				return;
			case 'rollback_run':
				await this.agentConsoleService.rollbackRun(message.runId);
				return;
			case 'approve':
				this.agentConsoleService.approveApproval(message.approvalId);
				return;
			case 'reject':
				this.agentConsoleService.rejectApproval(message.approvalId);
				return;
			case 'request_changes':
				this.agentConsoleService.requestApprovalChanges(message.approvalId, message.message);
				return;
			case 'open_file':
				await this.openWorkspaceFile(message.path);
				return;
			case 'open_diff':
				await this.openApprovalDiff(message.approvalId, message.path);
				return;
		}
	}

	private postState(type: WebviewHostMessage['type']): void {
		if (!this.webview) {
			return;
		}
		void this.webview.postMessage({ type, state: this.createWebviewState() } satisfies WebviewHostMessage);
	}

	private createSessionTitle(content: string): string {
		const normalized = content.replace(/\s+/g, ' ').trim();
		if (!normalized) {
			return '새 작업';
		}
		return normalized.length > 28 ? `${normalized.slice(0, 28)}...` : normalized;
	}

	private createWebviewState(): IKKcodeAgentConsoleWebviewState {
		const state = this.agentConsoleService.getState();
		const activeSession = state.sessions.find(session => session.id === state.activeSessionId) ?? state.sessions[0];
		return {
			...state,
			activeSession,
			runs: activeSession ? this.createRunCards(activeSession, state.approvals) : [],
		};
	}

	private createRunCards(session: IKKcodeConversationSession, approvals: readonly IKKcodeApprovalItem[]): readonly IKKcodeRunCardViewModel[] {
		const runs = new Map<string, {
			runId: string;
			agentId: KKcodeAgentId;
			modelId: KKcodeModelId;
			prompt: string;
			events: IKKcodeRunEventViewModel[];
			summary: string | undefined;
			files: Set<string>;
			createdAt: number;
			updatedAt: number;
			failed: boolean;
		}>();
		let pendingUser: IKKcodeMessage | undefined;

		for (const message of session.messages) {
			if (message.role === 'user') {
				pendingUser = message;
				continue;
			}
			if (message.role !== 'assistant') {
				continue;
			}

			const runId = this.getMessageRunId(message) ?? pendingUser?.id ?? message.id;
			let run = runs.get(runId);
			if (!run) {
				run = {
					runId,
					agentId: pendingUser?.agentId ?? message.agentId,
					modelId: pendingUser?.modelId ?? message.modelId,
					prompt: pendingUser?.content ?? '',
					events: [],
					summary: undefined,
					files: new Set<string>(),
					createdAt: pendingUser?.createdAt ?? message.createdAt,
					updatedAt: message.createdAt,
					failed: false,
				};
				runs.set(runId, run);
			}

			for (const event of message.events ?? []) {
				const mapped = this.toRunEvent(event);
				run.events.push(mapped);
				const file = this.getEventFile(event);
				if (file) {
					run.files.add(file);
				}
				if (mapped.status === 'failed') {
					run.failed = true;
				}
			}

			if (message.content.trim()) {
				run.summary = message.content;
				run.agentId = message.agentId;
				run.modelId = message.modelId;
				run.failed = run.failed || this.isFailureSummary(message.content);
			}
			run.updatedAt = Math.max(run.updatedAt, message.createdAt);
			pendingUser = undefined;
		}

		if (pendingUser) {
			const runId = session.activeRunId ?? pendingUser.id;
			runs.set(runId, {
				runId,
				agentId: pendingUser.agentId,
				modelId: pendingUser.modelId,
				prompt: pendingUser.content,
				events: [],
				summary: undefined,
				files: new Set<string>(),
				createdAt: pendingUser.createdAt,
				updatedAt: pendingUser.createdAt,
				failed: false,
			});
		}

		if (runs.size === 0 && session.messages.length === 0) {
			return [];
		}

		const cards = [...runs.values()].map(run => {
			const runApprovals = this.getApprovalsForRun(run, approvals);
			const summaryLooksFailed = this.isFailureSummary(run.summary);
			const hasUsableSummary = Boolean(run.summary?.trim()) && !summaryLooksFailed;
			const failed = summaryLooksFailed || (run.failed && !hasUsableSummary);
			const status = failed
				? 'failed'
				: runApprovals.length > 0
					? 'waitingApproval'
					: session.activeRunId === run.runId || session.status === 'running' && run.updatedAt === Math.max(...[...runs.values()].map(candidate => candidate.updatedAt))
						? 'running'
						: run.summary
							? 'done'
							: 'idle';
			return {
				runId: run.runId,
				sessionId: session.id,
				agentId: run.agentId,
				modelId: run.modelId,
				prompt: run.prompt,
				status,
				events: this.finalizeRunEvents(run.events, status, run.createdAt, run.updatedAt),
				summary: run.summary,
				approvals: runApprovals,
				files: [...new Set([...run.files, ...runApprovals.flatMap(approval => approval.files.map(file => file.path))])],
				createdAt: run.createdAt,
				updatedAt: run.updatedAt,
			} satisfies IKKcodeRunCardViewModel;
		});

		return cards.sort((first, second) => first.createdAt - second.createdAt);
	}

	private getApprovalsForRun(run: { readonly runId: string; readonly files: Set<string> }, approvals: readonly IKKcodeApprovalItem[]): readonly IKKcodeApprovalItem[] {
		const files = new Set([...run.files].map(file => file.replace(/\\/g, '/').toLowerCase()));
		return approvals.filter(approval => {
			if (approval.id.includes(run.runId)) {
				return true;
			}
			return approval.files.some(file => files.has(file.path.replace(/\\/g, '/').toLowerCase()));
		});
	}

	private getMessageRunId(message: IKKcodeMessage): string | undefined {
		return message.runId ?? message.events?.find(event => event.runId)?.runId;
	}

	private finalizeRunEvents(events: readonly IKKcodeRunEventViewModel[], status: IKKcodeRunCardViewModel['status'], createdAt: number, updatedAt: number): readonly IKKcodeRunEventViewModel[] {
		const baseEvents = events.length > 0 ? [...events] : [
			this.createSyntheticRunEvent('request', '요청 접수', '작업 요청을 전달했습니다.', 'done', createdAt),
		];

		if (status === 'running') {
			baseEvents.push(this.createSyntheticRunEvent('thinking', '응답 생성 중', '에이전트가 작업을 진행하고 있습니다.', 'active', updatedAt));
		} else if (status === 'failed' && !baseEvents.some(event => event.status === 'failed')) {
			baseEvents.push(this.createSyntheticRunEvent('failed', '작업 실패', '요청 처리 중 오류가 발생했습니다.', 'failed', updatedAt));
		} else if (status === 'done' && !baseEvents.some(event => event.kind === 'complete')) {
			baseEvents.push(this.createSyntheticRunEvent('complete', '작업 완료', `${this.formatElapsed(createdAt, updatedAt)} 동안 작업했습니다.`, 'done', updatedAt));
		}

		let lastActiveIndex = -1;
		for (let index = baseEvents.length - 1; index >= 0; index--) {
			if (baseEvents[index].status === 'active') {
				lastActiveIndex = index;
				break;
			}
		}
		return baseEvents.map((event, index) => {
			if (event.status === 'active' && (status !== 'running' || index !== lastActiveIndex)) {
				return { ...event, status: 'done' };
			}
			return event;
		});
	}

	private createSyntheticRunEvent(kind: string, label: string, detail: string, status: IKKcodeRunEventViewModel['status'], createdAt: number): IKKcodeRunEventViewModel {
		return {
			id: `${kind}-${createdAt}`,
			kind,
			label,
			detail,
			status,
			createdAt,
		};
	}

	private toRunEvent(event: IKKcodeCoreEvent): IKKcodeRunEventViewModel {
		const text = event.text.trim();
		const rawType = event.rawType ?? event.kind;
		const label = this.mapEventLabel(rawType, event.kind);
		const status = event.kind === 'error' || /failed|error|실패/i.test(text)
			? 'failed'
			: /started|requested|progress/i.test(rawType)
				? 'active'
				: 'done';
		return {
			id: event.id,
			kind: event.kind,
			label,
			detail: text,
			status,
			createdAt: event.createdAt,
		};
	}

	private mapEventLabel(rawType: string, kind: string): string {
		if (rawType === 'agent_started') {
			return '작업 준비 완료';
		}
		if (rawType === 'tool_call_requested') {
			return '도구 실행 요청';
		}
		if (rawType === 'tool_call_completed') {
			return '도구 실행 완료';
		}
		if (rawType === 'command_started') {
			return '명령 실행 중';
		}
		if (rawType === 'command_finished') {
			return '명령 실행 완료';
		}
		if (rawType === 'file_changed') {
			return '파일 수정됨';
		}
		if (rawType === 'task_progress') {
			return '진행 상황';
		}
		if (rawType === 'task_completed') {
			return '작업 완료';
		}
		if (rawType === 'task_failed') {
			return '작업 실패';
		}
		if (kind === 'error') {
			return '작업 실패';
		}
		if (kind === 'complete') {
			return '작업 완료';
		}
		if (kind === 'file') {
			return '파일 작업';
		}
		if (kind === 'tool') {
			return '도구 실행';
		}
		if (kind === 'command') {
			return '명령 실행';
		}
		return '진행 상황';
	}

	private getEventFile(event: IKKcodeCoreEvent): string | undefined {
		if (event.files?.length) {
			return event.files[0];
		}
		return event.rawType === 'file_changed' ? event.text.trim() : undefined;
	}

	private formatElapsed(start: number, end: number): string {
		const seconds = Math.max(1, Math.round((end - start) / 1000));
		return `${seconds}초`;
	}

	private isFailureSummary(summary: string | undefined): boolean {
		if (!summary) {
			return false;
		}
		const trimmed = summary.trim();
		return /^(kkcode core execution failed|model cli reported an error|model cli returned no parseable response|failed:|failure:|error:|exception:|unauthorized|invalid authentication|authentication credentials|401|작업 실패|실패:|오류:|인증 오류)/i.test(trimmed);
	}

	private async openWorkspaceFile(path: string): Promise<void> {
		const resource = this.resolveWorkspaceResource(path);
		if (!resource) {
			return;
		}
		await this.editorService.openEditor({ resource, options: { revealIfVisible: true } });
	}

	private async openApprovalDiff(approvalId: string, path?: string): Promise<void> {
		const approval = this.agentConsoleService.getState().approvals.find(candidate => candidate.id === approvalId);
		const file = path ? approval?.files.find(candidate => candidate.path === path) : approval?.files[0];
		if (!approval || !file) {
			return;
		}

		if (file.diff) {
			await this.editorService.openEditor({
				resource: URI.from({ scheme: 'untitled', path: `KKcode approval ${approval.id}.diff` }),
				label: `KKcode Approval Diff: ${file.path}`,
				contents: file.diff,
				languageId: 'diff',
				options: { pinned: true },
			});
			return;
		}

		await this.openWorkspaceFile(file.path);
	}

	private resolveWorkspaceResource(path: string): URI | undefined {
		const workspace = this.workspaceContextService.getWorkspace();
		if (this.workspaceContextService.getWorkbenchState() === WorkbenchState.EMPTY || workspace.folders.length === 0) {
			return undefined;
		}

		const root = workspace.folders[0].uri;
		const normalized = path.replace(/\\/g, '/');
		const resource = /^[a-zA-Z]:\//.test(normalized) || normalized.startsWith('/')
			? URI.file(path)
			: joinPath(root, ...normalized.split('/').filter(Boolean));

		if (!isEqualOrParent(resource, root, true)) {
			return undefined;
		}
		return resource;
	}
}
