/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

const CORE_HOST_URL = 'http://127.0.0.1:47851';

export interface CoreHostRawEvent {
	readonly type?: string;
	readonly [key: string]: unknown;
}

export interface CoreConversationSession {
	readonly id: string;
	readonly title: string;
	readonly workspace: string;
	readonly agent?: string;
	readonly model?: string;
	readonly created_at: string;
	readonly updated_at: string;
}

export interface CoreConversationIndex {
	readonly active_session_id?: string;
	readonly sessions: readonly CoreConversationSession[];
}

export interface CoreTranscriptEntry {
	readonly role: string;
	readonly content: string;
	readonly agent?: string;
	readonly model?: string;
	readonly run_id?: string;
	readonly created_at: string;
}

export interface CorePersistedRunEvent {
	readonly run_id: string;
	readonly sequence: number;
	readonly kind: string;
	readonly phase: string;
	readonly status: string;
	readonly title: string;
	readonly detail: string;
	readonly files?: readonly string[];
	readonly raw_type?: string;
	readonly created_at: string;
}

export interface CoreAgentRuntimeResponse {
	readonly content?: string;
	readonly agent?: string;
	readonly model?: string;
}

export interface CoreCapabilityManifest {
	readonly id: string;
	readonly kind: string;
	readonly label: string;
	readonly description: string;
	readonly skills?: readonly string[];
	readonly tools?: readonly string[];
	readonly triggers?: readonly string[];
	readonly permissions?: readonly string[];
}

export interface CoreAttachmentRef {
	readonly id: string;
	readonly kind: string;
	readonly source: string;
	readonly display_name: string;
	readonly mime: string;
	readonly size: number;
	readonly workspace_path?: string;
	readonly stored_path?: string;
}

export interface CoreComposerOptions {
	readonly plan_mode: boolean;
	readonly permission_mode: string;
	readonly effort: string;
	readonly capability_ids: readonly string[];
	readonly attachment_ids: readonly string[];
}

export interface CoreApprovalFile {
	readonly path: string;
	readonly change_kind: string;
	readonly diff?: string;
}

export interface CoreApprovalBundle {
	readonly id: string;
	readonly title: string;
	readonly summary: string;
	readonly risk: string;
	readonly operation?: unknown;
	readonly files: readonly CoreApprovalFile[];
	readonly commands: readonly string[];
	readonly created_at: string;
	readonly payload?: unknown;
}

export type CoreHostResponse<T> =
	| { readonly type: 'ok'; readonly data: T; readonly events?: readonly CoreHostRawEvent[] }
	| { readonly type: 'err'; readonly error?: string; readonly events?: readonly CoreHostRawEvent[] };

type CoreStreamLine =
	| { readonly type: 'run_started'; readonly run_id: string; readonly session_id: string }
	| { readonly type: 'event'; readonly run_id?: string; readonly event: CoreHostRawEvent }
	| { readonly type: 'done'; readonly run_id?: string; readonly data: CoreAgentRuntimeResponse }
	| { readonly type: 'err'; readonly run_id?: string; readonly error?: string };

export class KKcodeCoreClient {

	async listCapabilities(workspace: string): Promise<readonly CoreCapabilityManifest[]> {
		return this.request<readonly CoreCapabilityManifest[]>({ type: 'list_capabilities', workspace });
	}

	async listSessions(workspace: string): Promise<CoreConversationIndex> {
		return this.request<CoreConversationIndex>({ type: 'list_sessions', workspace });
	}

	async createSession(workspace: string, title: string, agent?: string, model?: string): Promise<CoreConversationSession> {
		return this.request<CoreConversationSession>({ type: 'create_session', workspace, title, agent, model });
	}

	async switchSession(workspace: string, idOrTitle: string): Promise<CoreConversationSession> {
		return this.request<CoreConversationSession>({ type: 'switch_session', workspace, id_or_title: idOrTitle });
	}

	async renameSession(workspace: string, sessionId: string, title: string): Promise<CoreConversationSession> {
		return this.request<CoreConversationSession>({ type: 'rename_session', workspace, session_id: sessionId, title });
	}

	async deleteSession(workspace: string, sessionId: string): Promise<void> {
		await this.request<void>({ type: 'delete_session', workspace, session_id: sessionId });
	}

	async readTranscript(workspace: string, sessionId: string): Promise<readonly CoreTranscriptEntry[]> {
		return this.request<readonly CoreTranscriptEntry[]>({ type: 'read_transcript', workspace, session_id: sessionId });
	}

	async readRunEvents(workspace: string, sessionId: string): Promise<readonly CorePersistedRunEvent[]> {
		return this.request<readonly CorePersistedRunEvent[]>({ type: 'read_run_events', workspace, session_id: sessionId });
	}

	async clearTranscript(workspace: string, sessionId: string): Promise<void> {
		await this.request<void>({ type: 'clear_transcript', workspace, session_id: sessionId });
	}

	async addAttachment(workspace: string, sessionId: string, path: string): Promise<CoreAttachmentRef> {
		return this.request<CoreAttachmentRef>({ type: 'add_attachment', workspace, session_id: sessionId, path });
	}

	async removeAttachment(workspace: string, sessionId: string, attachmentId: string): Promise<void> {
		await this.request<void>({ type: 'remove_attachment', workspace, session_id: sessionId, attachment_id: attachmentId });
	}

	async readAttachments(workspace: string, sessionId: string): Promise<readonly CoreAttachmentRef[]> {
		return this.request<readonly CoreAttachmentRef[]>({ type: 'read_attachments', workspace, session_id: sessionId });
	}

	async sendMessage(workspace: string, sessionId: string, agent: string | undefined, model: string | undefined, content: string, composerOptions: CoreComposerOptions): Promise<{ readonly data: CoreAgentRuntimeResponse; readonly events: readonly CoreHostRawEvent[] }> {
		const response = await this.requestWithEvents<CoreAgentRuntimeResponse>({
			type: 'send_message',
			workspace,
			session_id: sessionId,
			agent,
			model,
			composer_options: composerOptions,
			content,
		});
		return {
			data: response.data,
			events: response.events ?? [],
		};
	}

	async sendMessageStream(
		workspace: string,
		sessionId: string,
		agent: string | undefined,
		model: string | undefined,
		content: string,
		composerOptions: CoreComposerOptions,
		onEvent: (runId: string | undefined, event: CoreHostRawEvent) => void,
		onRunStarted?: (runId: string) => void,
	): Promise<{ readonly runId?: string; readonly data: CoreAgentRuntimeResponse }> {
		const response = await fetch(CORE_HOST_URL, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				type: 'send_message_stream',
				workspace,
				session_id: sessionId,
				agent,
				model,
				composer_options: composerOptions,
				content,
			}),
		});
		if (!response.ok) {
			throw new Error(`KKcode Core HTTP ${response.status}`);
		}
		if (!response.body) {
			const fallback = await this.sendMessage(workspace, sessionId, agent, model, content, composerOptions);
			for (const event of fallback.events) {
				onEvent(undefined, event);
			}
			return { data: fallback.data };
		}

		const reader = response.body.getReader();
		const decoder = new TextDecoder();
		let pending = '';
		let runId: string | undefined;
		while (true) {
			const { value, done } = await reader.read();
			if (done) {
				break;
			}
			pending += decoder.decode(value, { stream: true });
			const lines = pending.split(/\r?\n/);
			pending = lines.pop() ?? '';
			for (const line of lines) {
				const result = this.handleStreamLine(line, runId, onEvent, onRunStarted);
				if (result) {
					runId = result.runId ?? runId;
					return result;
				}
				runId = this.readRunIdFromLine(line) ?? runId;
			}
		}

		const result = this.handleStreamLine(pending, runId, onEvent, onRunStarted);
		if (result) {
			return result;
		}
		throw new Error('KKcode Core stream ended without a final response.');
	}

	async listApprovals(workspace: string): Promise<readonly CoreApprovalBundle[]> {
		return this.request<readonly CoreApprovalBundle[]>({ type: 'get_approval_queue', workspace });
	}

	async approve(workspace: string, approvalId: string): Promise<CoreApprovalBundle> {
		return this.request<CoreApprovalBundle>({ type: 'approve', workspace, approval_id: approvalId });
	}

	async reject(workspace: string, approvalId: string, note?: string): Promise<CoreApprovalBundle> {
		return this.request<CoreApprovalBundle>({ type: 'reject', workspace, approval_id: approvalId, note });
	}

	async requestChanges(workspace: string, approvalId: string, message: string): Promise<CoreApprovalBundle> {
		return this.request<CoreApprovalBundle>({ type: 'request_changes', workspace, approval_id: approvalId, message });
	}

	async applyApprovedFilePayload(workspace: string, approvalId: string): Promise<readonly string[]> {
		return this.request<readonly string[]>({ type: 'apply_approved_file_payload', workspace, approval_id: approvalId });
	}

	async requestDirectoryAccess(workspace: string, path: string): Promise<CoreApprovalBundle> {
		return this.request<CoreApprovalBundle>({ type: 'request_directory_access', workspace, path });
	}

	async listGrantedDirs(workspace: string): Promise<readonly string[]> {
		return this.request<readonly string[]>({ type: 'list_granted_dirs', workspace });
	}

	async revokeDirectory(workspace: string, path: string): Promise<void> {
		await this.request<void>({ type: 'revoke_directory', workspace, path });
	}

	async rollbackRun(workspace: string, runId: string): Promise<void> {
		await this.request<void>({ type: 'rollback_run', workspace, run_id: runId });
	}

	private handleStreamLine(
		line: string,
		currentRunId: string | undefined,
		onEvent: (runId: string | undefined, event: CoreHostRawEvent) => void,
		onRunStarted?: (runId: string) => void,
	): { readonly runId?: string; readonly data: CoreAgentRuntimeResponse } | undefined {
		const trimmed = line.trim();
		if (!trimmed) {
			return undefined;
		}
		const payload = JSON.parse(trimmed) as CoreStreamLine;
		if (payload.type === 'run_started') {
			onRunStarted?.(payload.run_id);
			return undefined;
		}
		if (payload.type === 'event') {
			onEvent(payload.run_id ?? currentRunId, payload.event);
			return undefined;
		}
		if (payload.type === 'err') {
			throw new Error(payload.error ?? 'Unknown KKcode Core stream error');
		}
		return { runId: payload.run_id ?? currentRunId, data: payload.data };
	}

	private readRunIdFromLine(line: string): string | undefined {
		const trimmed = line.trim();
		if (!trimmed) {
			return undefined;
		}
		const payload = JSON.parse(trimmed) as CoreStreamLine;
		if (payload.type === 'run_started') {
			return payload.run_id;
		}
		return payload.run_id;
	}

	private async request<T>(body: object): Promise<T> {
		const response = await this.requestWithEvents<T>(body);
		return response.data;
	}

	private async requestWithEvents<T>(body: object): Promise<{ readonly data: T; readonly events?: readonly CoreHostRawEvent[] }> {
		const response = await fetch(CORE_HOST_URL, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify(body),
		});
		const payload = await response.json() as CoreHostResponse<T>;
		if (!response.ok || payload.type === 'err') {
			throw new Error(payload.type === 'err' ? (payload.error ?? 'Unknown KKcode Core error') : `KKcode Core HTTP ${response.status}`);
		}
		return {
			data: payload.data,
			events: payload.events,
		};
	}
}
