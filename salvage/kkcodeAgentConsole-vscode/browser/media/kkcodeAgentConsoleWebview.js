(function () {
	'use strict';

	const vscode = acquireVsCodeApi();
	const root = document.getElementById('root');
	let state = undefined;
	let draft = '';
	let sessionSelectionKey = undefined;
	let selectedAgentId = undefined;
	let selectedModelId = undefined;
	let sessionFilter = '';
	let composerMenuOpen = false;
	let capabilityMenuOpen = false;
	let planMode = false;
	let permissionMode = 'balanced';
	let effort = 'balanced';
	let selectedCapabilities = new Set();
	let expandedEvents = new Set();

	window.setInterval(updateLiveActivity, 1000);

	window.addEventListener('message', event => {
		const message = event.data;
		if (!message || !message.type) {
			return;
		}
		if (message.type === 'state' || message.type === 'run_updated' || message.type === 'core_status_changed' || message.type === 'approval_updated') {
			const shouldStickToBottom = isNearRunsBottom();
			state = message.state;
			syncSelectionToState();
			render();
			restoreRunsScroll(shouldStickToBottom);
		}
	});

	vscode.postMessage({ type: 'ready' });

	function syncSelectionToState() {
		if (!state) {
			return;
		}
		const key = state.activeSessionId || 'no-session';
		const active = state.activeSession;
		if (sessionSelectionKey !== key) {
			selectedAgentId = active?.agentId || firstAgentId();
			selectedModelId = active?.modelId || firstModelId();
			const defaults = state.composerDefaults || {};
			planMode = Boolean(defaults.planMode);
			permissionMode = defaults.permissionMode || 'balanced';
			effort = defaults.effort || 'balanced';
			selectedCapabilities = new Set(defaults.capabilityIds || []);
			composerMenuOpen = false;
			capabilityMenuOpen = false;
			sessionSelectionKey = key;
		}
		selectedAgentId = selectedAgentId || firstAgentId();
		selectedModelId = selectedModelId || firstModelId();
		if (!hasModel(selectedModelId)) {
			selectedModelId = firstModelId();
		}
	}

	function render() {
		if (!root || !state) {
			return;
		}

		root.textContent = '';
		const app = element('main', 'kk-app');
		app.appendChild(renderRail());
		app.appendChild(renderConsole());
		root.appendChild(app);
		updateLiveActivity();
	}

	function runsElement() {
		return root?.querySelector('.kk-runs');
	}

	function isNearRunsBottom() {
		const runs = runsElement();
		if (!runs) {
			return true;
		}
		const distance = runs.scrollHeight - runs.scrollTop - runs.clientHeight;
		return distance < 48;
	}

	function restoreRunsScroll(shouldStickToBottom) {
		const runs = runsElement();
		if (!runs || !shouldStickToBottom) {
			return;
		}
		runs.scrollTop = runs.scrollHeight;
	}

	function renderRail() {
		const rail = element('aside', 'kk-rail');
		const brand = element('div', 'kk-brand');
		brand.appendChild(element('div', 'kk-brand-mark', 'K'));
		const brandText = element('div');
		brandText.appendChild(element('div', 'kk-brand-name', 'KKcode'));
		brandText.appendChild(element('div', 'kk-brand-subtitle', '에이전트 콘솔'));
		brand.appendChild(brandText);
		rail.appendChild(brand);

		const newButton = element('button', 'kk-primary', '새 작업');
		newButton.type = 'button';
		newButton.addEventListener('click', () => vscode.postMessage({
			type: 'create_session',
			agentId: selectedAgentId,
			modelId: selectedModelId,
		}));
		rail.appendChild(newButton);

		const search = element('input', 'kk-search');
		search.placeholder = '세션 검색...';
		search.value = sessionFilter;
		search.addEventListener('input', event => {
			sessionFilter = event.target.value;
			render();
		});
		rail.appendChild(search);

		rail.appendChild(element('div', 'kk-section-title', '작업공간'));
		rail.appendChild(element('div', 'kk-workspace', state.isWorkspaceOpen ? state.workspaceName : '열린 작업공간 없음'));

		rail.appendChild(element('div', 'kk-section-title', '세션'));
		const sessions = (state.sessions || []).filter(session => {
			const query = sessionFilter.trim().toLowerCase();
			return !query
				|| session.title.toLowerCase().includes(query)
				|| agentLabel(session.agentId).toLowerCase().includes(query)
				|| modelLabel(session.modelId).toLowerCase().includes(query);
		});
		if (sessions.length === 0) {
			rail.appendChild(element('div', 'kk-empty-small', sessionFilter ? '검색 결과 없음' : '세션 없음'));
		}
		for (const session of sessions) {
			const button = element('button', `kk-session${session.id === state.activeSessionId ? ' active' : ''}`);
			button.type = 'button';
			button.appendChild(element('span', 'kk-session-title', session.title));
			button.appendChild(element('span', 'kk-session-meta', `${agentLabel(session.agentId)} / ${modelLabel(session.modelId)}`));
			button.addEventListener('click', () => vscode.postMessage({ type: 'select_session', sessionId: session.id }));
			rail.appendChild(button);
		}
		return rail;
	}

	function renderConsole() {
		const console = element('section', 'kk-console');
		const header = element('header', 'kk-header');
		const titleBox = element('div', 'kk-titlebox');
		titleBox.appendChild(element('div', 'kk-workspace', state.activeSession ? state.activeSession.title : state.workspaceName));
		titleBox.appendChild(element('h1', undefined, '에이전트 콘솔'));
		header.appendChild(titleBox);
		header.appendChild(element('div', `kk-status ${state.coreStatus}`, statusLabel(state.coreStatus)));
		console.appendChild(header);

		const runs = element('div', 'kk-runs');
		if (!state.activeSession) {
			appendLooseApprovals(runs);
			runs.appendChild(element('div', 'kk-empty', state.isWorkspaceOpen ? '새 작업을 시작하세요.' : '에이전트 콘솔을 사용하려면 작업공간을 여세요.'));
		} else if (!state.runs || state.runs.length === 0) {
			appendLooseApprovals(runs);
			runs.appendChild(element('div', 'kk-empty', '요청을 보내면 작업 흐름이 여기에 표시됩니다.'));
		} else {
			appendLooseApprovals(runs);
			for (const run of state.runs) {
				runs.appendChild(renderRun(run));
			}
		}
		console.appendChild(runs);
		console.appendChild(renderComposer());
		return console;
	}

	function appendLooseApprovals(container) {
		const attached = new Set();
		for (const run of state.runs || []) {
			for (const approval of run.approvals || []) {
				attached.add(approval.id);
			}
		}
		const loose = (state.approvals || []).filter(approval => !attached.has(approval.id));
		if (loose.length === 0) {
			return;
		}
		const section = element('section', 'kk-global-approvals');
		section.appendChild(element('div', 'kk-card-kicker', '대기 중인 승인'));
		for (const approval of loose) {
			section.appendChild(renderApproval(approval));
		}
		container.appendChild(section);
	}

	function renderRun(run) {
		const card = element('article', `kk-run ${run.status}`);

		if (run.prompt) {
			const requestRow = element('section', 'kk-chat-row user');
			const request = element('div', 'kk-chat-bubble user');
			request.appendChild(element('div', 'kk-card-body', run.prompt));
			const attachments = renderRunAttachmentStrip(run);
			if (attachments) {
				request.appendChild(attachments);
			}
			requestRow.appendChild(request);
			card.appendChild(requestRow);
		}

		const stream = element('section', 'kk-agent-stream');
		const streamHeader = element('div', 'kk-agent-stream-header');
		const statePill = element('span', `kk-run-state ${run.status}`, runStateLabel(run.status));
		if (run.status === 'running') {
			statePill.dataset.liveElapsed = String(run.createdAt || Date.now());
			statePill.dataset.livePrefix = '진행 중';
		}
		const workLabel = element('span', 'kk-agent-worktime', streamWorkLabel(run));
		if (run.status === 'running') {
			workLabel.dataset.liveElapsed = String(run.createdAt || Date.now());
			workLabel.dataset.liveSuffix = '동안 작업 중입니다';
		}
		streamHeader.appendChild(workLabel);
		streamHeader.appendChild(statePill);
		if (run.status === 'done' || run.status === 'failed') {
			const rollback = element('button', 'kk-run-action', '되돌리기');
			rollback.type = 'button';
			rollback.title = '이 작업 시작 전 체크포인트로 작업공간을 되돌립니다.';
			rollback.addEventListener('click', () => {
				const confirmed = window.confirm('이 작업을 되돌릴까요? 체크포인트 이후의 변경 내용은 버려집니다.');
				if (confirmed) {
					vscode.postMessage({ type: 'rollback_run', runId: run.runId });
				}
			});
			streamHeader.appendChild(rollback);
		}
		stream.appendChild(streamHeader);

		if (run.status === 'running') {
			stream.appendChild(renderLiveActivity(run));
		}

		const allEvents = run.events || [];
		const collapsed = !expandedEvents.has(run.runId);
		if (allEvents.length > 0) {
			stream.appendChild(renderEventsSummary(run, allEvents, collapsed));
		}
		if (!collapsed && allEvents.length > 0) {
			const list = element('ol', 'kk-timeline');
			for (const event of allEvents) {
				const row = element('li', `kk-event ${event.status} ${event.kind || 'event'}`);
				row.appendChild(renderEventMarker());
				const body = element('div', 'kk-event-body');
				body.appendChild(element('div', 'kk-event-label', event.label));
				const detail = renderEventDetail(event, run);
				if (detail) {
					body.appendChild(detail);
				}
				row.appendChild(body);
				list.appendChild(row);
			}
			stream.appendChild(list);
		}

		if (run.files && run.files.length > 0) {
			const files = element('div', 'kk-files');
			for (const file of run.files) {
				const chip = element('button', 'kk-file-chip', file);
				chip.type = 'button';
				chip.title = file;
				chip.addEventListener('click', () => vscode.postMessage({ type: 'open_file', path: file }));
				files.appendChild(chip);
			}
			stream.appendChild(files);
		}

		for (const approval of run.approvals || []) {
			stream.appendChild(renderApproval(approval));
		}

		if (run.summary) {
			const summary = element('section', 'kk-summary');
			summary.appendChild(element('div', 'kk-card-body', run.summary));
			stream.appendChild(summary);
		}
		card.appendChild(stream);
		return card;
	}

	function renderEventsSummary(run, events, collapsed) {
		const summary = element('div', 'kk-events-summary');
		const text = element('span', 'kk-events-summary-text', formatEventsSummary(events));
		summary.appendChild(text);

		const toggle = element('button', 'kk-events-toggle', collapsed ? `작업 이벤트 ${events.length}개 펼치기` : '작업 이벤트 접기');
		toggle.type = 'button';
		toggle.addEventListener('click', () => {
			if (collapsed) {
				expandedEvents.add(run.runId);
			} else {
				expandedEvents.delete(run.runId);
			}
			render();
		});
		summary.appendChild(toggle);
		return summary;
	}

	function formatEventsSummary(events) {
		const commandCount = events.filter(event => event.kind === 'command' || commandTextFromDetail(event.detail)).length;
		const toolCount = events.filter(event => event.kind === 'tool').length;
		const fileCount = events.filter(event => event.kind === 'file').length;
		const parts = [];
		if (commandCount) {
			parts.push(`명령 ${commandCount}`);
		}
		if (toolCount) {
			parts.push(`도구 ${toolCount}`);
		}
		if (fileCount) {
			parts.push(`파일 ${fileCount}`);
		}
		return parts.length > 0 ? parts.join(' · ') : '진행 이벤트';
	}

	function renderRunAttachmentStrip(run) {
		const runs = state.runs || [];
		const latestRunId = runs[runs.length - 1]?.runId;
		const attachments = state.attachments || [];
		if (run.runId !== latestRunId || attachments.length === 0) {
			return undefined;
		}
		const strip = element('div', 'kk-user-attachments');
		for (const attachment of attachments) {
			const chip = element('span', 'kk-user-attachment');
			chip.title = attachment.workspacePath || attachment.storedPath || attachment.displayName;
			chip.appendChild(element('span', 'kk-user-attachment-icon', attachment.kind === 'image' ? 'IMG' : 'FILE'));
			chip.appendChild(element('span', 'kk-user-attachment-name', attachment.displayName));
			strip.appendChild(chip);
		}
		return strip;
	}

	function streamWorkLabel(run) {
		if (run.status === 'running') {
			const elapsed = formatElapsed(Date.now() - (run.createdAt || Date.now()));
			return `${elapsed} 동안 작업 중입니다`;
		}
		if (run.status === 'failed') {
			return '작업이 실패했습니다';
		}
		if (run.status === 'waitingApproval') {
			return '승인이 필요한 작업입니다';
		}
		const elapsed = formatElapsed((run.updatedAt || Date.now()) - (run.createdAt || Date.now()));
		return `${elapsed} 동안 작업했습니다`;
	}

	function renderLiveActivity(run) {
		const activity = element('section', 'kk-live-activity');
		const glyph = element('span', 'kk-live-glyph');
		glyph.appendChild(element('span', 'kk-live-ring'));
		glyph.appendChild(element('span', 'kk-live-core'));
		activity.appendChild(glyph);

		const copy = element('div', 'kk-live-copy');
		copy.appendChild(element('div', 'kk-live-title', '에이전트가 작업 중입니다'));
		const phrase = element('div', 'kk-live-phrase');
		phrase.dataset.livePhrase = 'true';
		phrase.dataset.liveKind = latestActiveKind(run);
		phrase.dataset.liveSeed = String(hashCode(run.runId));
		phrase.textContent = livePhrase(phrase.dataset.liveKind, Number(phrase.dataset.liveSeed));
		copy.appendChild(phrase);
		activity.appendChild(copy);

		const elapsed = element('span', 'kk-live-elapsed');
		elapsed.dataset.liveElapsed = String(run.createdAt || Date.now());
		elapsed.dataset.livePrefix = '';
		elapsed.textContent = formatElapsed(Date.now() - (run.createdAt || Date.now()));
		activity.appendChild(elapsed);
		activity.appendChild(element('span', 'kk-live-scan'));
		return activity;
	}

	function renderEventMarker() {
		const marker = element('span', 'kk-event-marker');
		marker.appendChild(element('span', 'kk-event-orbit'));
		marker.appendChild(element('span', 'kk-event-core'));
		return marker;
	}

	function renderEventDetail(event, run) {
		const detail = element('div', 'kk-event-detail');
		const text = visibleEventDetail(event);
		const commandText = event.kind === 'command' && !/^exit=/i.test(text) ? text : commandTextFromDetail(text);
		if (event.status === 'active') {
			const live = element('span', 'kk-event-live');
			live.dataset.livePhrase = 'true';
			live.dataset.liveKind = event.kind || latestActiveKind(run);
			live.dataset.liveSeed = String(hashCode(`${run.runId}-${event.id}`));
			live.textContent = livePhrase(live.dataset.liveKind, Number(live.dataset.liveSeed));
			detail.appendChild(live);
			if (commandText) {
				detail.appendChild(renderCommandLine(commandText, true));
			} else if (text) {
				detail.appendChild(element('span', 'kk-event-detail-muted', ` - ${truncateDetail(text)}`));
			}
			return detail;
		}
		if (commandText) {
			detail.appendChild(renderCommandLine(commandText, false));
			return detail;
		}
		if (text) {
			detail.textContent = truncateDetail(text);
			return detail;
		}
		return undefined;
	}

	function visibleEventDetail(event) {
		const detail = String(event.detail || '').trim();
		if (!detail || detail === event.label || isGenericEventDetail(detail)) {
			return '';
		}
		return detail;
	}

	function isGenericEventDetail(detail) {
		return /^(command_execution|mcp_tool_call|tool_call|tool|command|exec|shell)$/i.test(String(detail).trim());
	}

	function commandTextFromDetail(detail) {
		const trimmed = String(detail || '').trim();
		if (!trimmed || isGenericEventDetail(trimmed) || /^exit=/i.test(trimmed)) {
			return '';
		}
		const prefixed = trimmed.match(/^(command_execution|run_command|shell|bash|exec)\s*:\s*(.+)$/i);
		if (prefixed?.[2]?.trim()) {
			return prefixed[2].trim();
		}
		return '';
	}

	function renderCommandLine(commandText, active) {
		const command = element('div', `kk-command-line${active ? ' active' : ''}`);
		command.appendChild(element('span', 'kk-command-glyph', '>'));
		command.appendChild(element('span', 'kk-command-text', truncateDetail(commandText)));
		return command;
	}

	function renderApproval(approval) {
		const card = element('section', 'kk-approval');
		card.appendChild(element('div', 'kk-card-kicker', approval.kind === 'directory' ? '폴더 권한 승인 필요' : '승인 필요'));
		card.appendChild(element('div', 'kk-approval-title', approval.title));
		card.appendChild(element('div', 'kk-approval-summary', approval.targetPath || approval.summary || approval.risk));

		const actions = element('div', 'kk-actions');
		if (approval.files && approval.files.length > 0) {
			const diff = element('button', 'kk-secondary', '변경사항 보기');
			diff.type = 'button';
			diff.addEventListener('click', () => vscode.postMessage({ type: 'open_diff', approvalId: approval.id, path: approval.files && approval.files[0] ? approval.files[0].path : undefined }));
			actions.appendChild(diff);
		}

		const changes = element('button', 'kk-secondary', '수정 요청');
		changes.type = 'button';
		changes.addEventListener('click', () => {
			const message = window.prompt('원하는 수정 내용을 적어주세요.', approval.summary || '');
			if (message && message.trim()) {
				vscode.postMessage({ type: 'request_changes', approvalId: approval.id, message: message.trim() });
			}
		});
		actions.appendChild(changes);

		const reject = element('button', 'kk-secondary', '거절');
		reject.type = 'button';
		reject.addEventListener('click', () => vscode.postMessage({ type: 'reject', approvalId: approval.id }));
		actions.appendChild(reject);

		const approve = element('button', 'kk-send', approval.kind === 'directory' ? '폴더 승인' : '승인');
		approve.type = 'button';
		approve.addEventListener('click', () => vscode.postMessage({ type: 'approve', approvalId: approval.id }));
		actions.appendChild(approve);

		card.appendChild(actions);
		return card;
	}

	function renderComposer() {
		const form = element('form', 'kk-composer');
		const shell = element('div', 'kk-composer-shell');

		const attachments = renderAttachmentChips();
		if (attachments) {
			shell.appendChild(attachments);
		}

		const input = element('textarea', 'kk-input');
		input.placeholder = 'KKcode에게 작업을 요청하세요...';
		input.rows = 3;
		input.value = draft;
		input.addEventListener('input', event => {
			draft = event.target.value;
		});
		input.addEventListener('keydown', event => {
			if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
				event.preventDefault();
				submit(input);
			}
		});
		shell.appendChild(input);

		const footer = element('div', 'kk-composer-footer');
		const left = element('div', 'kk-composer-left');
		const addButton = element('button', `kk-icon-button${composerMenuOpen ? ' active' : ''}`, '+');
		addButton.type = 'button';
		addButton.title = '파일, 권한, 플러그인 추가';
		addButton.addEventListener('click', () => {
			composerMenuOpen = !composerMenuOpen;
			render();
		});
		left.appendChild(addButton);
		left.appendChild(renderPermissionSelect());
		footer.appendChild(left);

		const controls = element('div', 'kk-selectors');
		controls.appendChild(renderAgentSelect());
		controls.appendChild(renderModelSelect());
		controls.appendChild(renderEffortSelect());
		const send = element('button', 'kk-send kk-send-round', '전송');
		send.type = 'submit';
		controls.appendChild(send);
		footer.appendChild(controls);
		shell.appendChild(footer);

		if (composerMenuOpen) {
			shell.appendChild(renderComposerMenu());
		}
		if (capabilityMenuOpen) {
			shell.appendChild(renderCapabilityPanel());
		}

		form.appendChild(shell);
		form.addEventListener('submit', event => {
			event.preventDefault();
			submit(input);
		});
		return form;
	}

	function renderAttachmentChips() {
		const attachments = state.attachments || [];
		const selected = [...selectedCapabilities];
		const grantedDirs = state.grantedDirs || [];
		if (attachments.length === 0 && selected.length === 0 && grantedDirs.length === 0 && !planMode) {
			return undefined;
		}
		const row = element('div', 'kk-attachment-row');
		if (planMode) {
			row.appendChild(element('span', 'kk-context-chip active', '플랜 모드'));
		}
		for (const capabilityId of selected) {
			const capability = capabilityById(capabilityId);
			row.appendChild(element('span', 'kk-context-chip', capability ? capability.label : capabilityId));
		}
		for (const dir of grantedDirs) {
			const chip = element('span', 'kk-attachment-chip kk-grant-chip');
			chip.title = dir;
			chip.appendChild(element('span', 'kk-attachment-name', `권한: ${basename(dir)}`));
			const remove = element('button', 'kk-attachment-remove', 'x');
			remove.type = 'button';
			remove.title = '폴더 권한 해제';
			remove.addEventListener('click', () => vscode.postMessage({
				type: 'revoke_directory',
				path: dir,
			}));
			chip.appendChild(remove);
			row.appendChild(chip);
		}
		for (const attachment of attachments) {
			const chip = element('span', 'kk-attachment-chip');
			chip.title = attachment.workspacePath || attachment.storedPath || attachment.displayName;
			chip.appendChild(element('span', 'kk-attachment-name', attachment.displayName));
			const remove = element('button', 'kk-attachment-remove', 'x');
			remove.type = 'button';
			remove.title = '첨부 제거';
			remove.addEventListener('click', () => vscode.postMessage({
				type: 'remove_attachment',
				sessionId: state.activeSessionId,
				attachmentId: attachment.id,
			}));
			chip.appendChild(remove);
			row.appendChild(chip);
		}
		return row;
	}

	function renderComposerMenu() {
		const menu = element('div', 'kk-composer-menu');
		const workspaceFile = menuButton('작업공간 파일 추가', '경로 참조');
		workspaceFile.addEventListener('click', () => {
			composerMenuOpen = false;
			vscode.postMessage({ type: 'add_attachment', sessionId: state.activeSessionId, source: 'workspace' });
		});
		menu.appendChild(workspaceFile);

		const externalFile = menuButton('외부 파일 추가', '세션에 복사');
		externalFile.addEventListener('click', () => {
			composerMenuOpen = false;
			vscode.postMessage({ type: 'add_attachment', sessionId: state.activeSessionId, source: 'external' });
		});
		menu.appendChild(externalFile);

		menu.appendChild(element('div', 'kk-menu-divider'));

		const grantFolder = menuButton('외부 폴더 권한', `${(state.grantedDirs || []).length}개 승인됨`);
		grantFolder.addEventListener('click', () => {
			composerMenuOpen = false;
			vscode.postMessage({ type: 'request_directory_access' });
		});
		menu.appendChild(grantFolder);

		menu.appendChild(element('div', 'kk-menu-divider'));

		const plan = menuToggle('플랜 모드', '읽기 전용으로 계획만 세웁니다', planMode, value => {
			planMode = value;
			if (planMode) {
				permissionMode = 'read_only';
			}
			render();
		});
		menu.appendChild(plan);

		const capabilities = menuButton('플러그인 / MCP / 스킬', `${selectedCapabilities.size}개 선택됨`);
		capabilities.addEventListener('click', () => {
			capabilityMenuOpen = !capabilityMenuOpen;
			render();
		});
		menu.appendChild(capabilities);
		return menu;
	}

	function renderCapabilityPanel() {
		const panel = element('div', 'kk-capability-panel');
		panel.appendChild(element('div', 'kk-panel-title', '사용할 기능'));
		const capabilities = state.capabilities || [];
		if (capabilities.length === 0) {
			panel.appendChild(element('div', 'kk-empty-small', '등록된 기능이 없습니다.'));
			return panel;
		}
		for (const capability of capabilities) {
			const row = element('label', 'kk-capability-row');
			const checkbox = element('input');
			checkbox.type = 'checkbox';
			checkbox.checked = selectedCapabilities.has(capability.id);
			checkbox.addEventListener('change', event => {
				if (event.target.checked) {
					selectedCapabilities.add(capability.id);
				} else {
					selectedCapabilities.delete(capability.id);
				}
				render();
			});
			row.appendChild(checkbox);
			const body = element('span', 'kk-capability-copy');
			body.appendChild(element('span', 'kk-capability-label', capability.label));
			body.appendChild(element('span', 'kk-capability-desc', capability.description));
			row.appendChild(body);
			panel.appendChild(row);
		}
		return panel;
	}

	function renderPermissionSelect() {
		const select = element('select', 'kk-select kk-permission-select');
		select.ariaLabel = '권한 모드';
		const entries = [
			['읽기 전용', 'read_only'],
			['균형', 'balanced'],
			['신뢰', 'trusted'],
		];
		for (const [label, value] of entries) {
			select.appendChild(option(label, value));
		}
		select.value = planMode ? 'read_only' : permissionMode;
		select.disabled = planMode;
		select.addEventListener('change', event => {
			permissionMode = event.target.value;
		});
		return select;
	}

	function renderAgentSelect() {
		const select = element('select', 'kk-select');
		select.ariaLabel = '에이전트';
		for (const agent of state.agents || []) {
			const node = option(agent.label, agent.id);
			node.title = agent.description;
			select.appendChild(node);
		}
		select.value = selectedAgentId || firstAgentId();
		select.addEventListener('change', event => {
			selectedAgentId = event.target.value;
		});
		return select;
	}

	function renderModelSelect() {
		const select = element('select', 'kk-select');
		select.ariaLabel = '모델';
		for (const model of state.models || []) {
			const node = option(model.label, model.id);
			node.title = model.description;
			select.appendChild(node);
		}
		select.value = selectedModelId || firstModelId();
		select.addEventListener('change', event => {
			selectedModelId = event.target.value;
		});
		return select;
	}

	function renderEffortSelect() {
		const select = element('select', 'kk-select kk-effort-select');
		select.ariaLabel = '추론 강도';
		for (const [label, value] of [['낮음', 'low'], ['균형', 'balanced'], ['높음', 'high']]) {
			select.appendChild(option(label, value));
		}
		select.value = effort;
		select.addEventListener('change', event => {
			effort = event.target.value;
		});
		return select;
	}

	function submit(input) {
		const content = input.value.trim();
		if (!content) {
			return;
		}
		const attachmentIds = (state.attachments || []).map(attachment => attachment.id);
		vscode.postMessage({
			type: 'send_message',
			sessionId: state.activeSessionId,
			content,
			agentId: selectedAgentId || firstAgentId(),
			modelId: selectedModelId || firstModelId(),
			composerOptions: {
				planMode,
				permissionMode: planMode ? 'read_only' : permissionMode,
				effort,
				capabilityIds: [...selectedCapabilities],
				attachmentIds,
			},
		});
		draft = '';
		input.value = '';
		composerMenuOpen = false;
		capabilityMenuOpen = false;
	}

	function menuButton(label, detail) {
		const button = element('button', 'kk-menu-button');
		button.type = 'button';
		button.appendChild(element('span', 'kk-menu-label', label));
		if (detail) {
			button.appendChild(element('span', 'kk-menu-detail', detail));
		}
		return button;
	}

	function menuToggle(label, detail, checked, onChange) {
		const row = element('button', 'kk-menu-button kk-menu-toggle');
		row.type = 'button';
		const copy = element('span');
		copy.appendChild(element('span', 'kk-menu-label', label));
		copy.appendChild(element('span', 'kk-menu-detail', detail));
		row.appendChild(copy);
		const toggle = element('span', `kk-toggle${checked ? ' checked' : ''}`);
		toggle.appendChild(element('span', 'kk-toggle-knob'));
		row.appendChild(toggle);
		row.addEventListener('click', () => onChange(!checked));
		return row;
	}

	function capabilityById(id) {
		return (state.capabilities || []).find(capability => capability.id === id);
	}

	function element(tag, className, text) {
		const node = document.createElement(tag);
		if (className) {
			node.className = className;
		}
		if (text !== undefined) {
			node.textContent = String(text);
		}
		return node;
	}

	function option(label, value) {
		const node = element('option', undefined, label);
		node.value = value;
		return node;
	}

	function firstAgentId() {
		return state?.agents?.[0]?.id || 'web-frontend';
	}

	function firstModelId() {
		return state?.models?.[0]?.id || 'codex';
	}

	function hasModel(modelId) {
		return Boolean((state?.models || []).some(model => model.id === modelId));
	}

	function agentLabel(agentId) {
		return (state?.agents || []).find(agent => agent.id === agentId)?.label || String(agentId || 'general');
	}

	function modelLabel(modelId) {
		const local = (state?.models || []).find(model => model.id === modelId)?.label;
		if (local) {
			return local;
		}
		if (modelId === 'claude') {
			return 'Claude';
		}
		if (modelId === 'gemini') {
			return 'Gemini';
		}
		return String(modelId || 'codex');
	}

	function statusLabel(status) {
		if (status === 'connected') {
			return 'Core 연결됨';
		}
		if (status === 'connecting') {
			return '연결 중';
		}
		return 'Core 오프라인';
	}

	function runStateLabel(status) {
		if (status === 'running') {
			return '진행 중';
		}
		if (status === 'waitingApproval') {
			return '승인 대기';
		}
		if (status === 'failed') {
			return '실패';
		}
		if (status === 'done') {
			return '완료';
		}
		return '대기';
	}

	function updateLiveActivity() {
		const now = Date.now();
		document.querySelectorAll('[data-live-phrase="true"]').forEach(node => {
			const kind = node.dataset.liveKind || 'thinking';
			const seed = Number(node.dataset.liveSeed || 0);
			node.textContent = livePhrase(kind, seed);
		});
		document.querySelectorAll('[data-live-elapsed]').forEach(node => {
			const startedAt = Number(node.dataset.liveElapsed || now);
			const prefix = node.dataset.livePrefix;
			const suffix = node.dataset.liveSuffix;
			const elapsed = formatElapsed(now - startedAt);
			if (suffix) {
				node.textContent = `${elapsed} ${suffix}`;
				return;
			}
			node.textContent = prefix ? `${prefix} - ${elapsed}` : elapsed;
		});
	}

	function livePhrase(kind, seed) {
		const phrases = livePhrases(kind);
		const index = Math.abs(Math.floor(Date.now() / 1800) + seed) % phrases.length;
		return phrases[index];
	}

	function livePhrases(kind) {
		if (kind === 'command') {
			return ['명령을 실행하는 중', '명령 출력 확인 중', '실행 결과 정리 중'];
		}
		if (kind === 'tool') {
			return ['도구 호출 중', '도구 결과 대기 중', '결과를 정리하는 중'];
		}
		if (kind === 'file') {
			return ['파일 변경 확인 중', '수정 내용을 준비 중', '변경 파일 추적 중'];
		}
		if (kind === 'request') {
			return ['요청을 읽는 중', '다음 단계를 계획 중', '컨텍스트 준비 중'];
		}
		return ['작업 계획 중', '프로젝트 맥락 확인 중', '답변 구성 중'];
	}

	function latestActiveKind(run) {
		const events = run.events || [];
		for (let index = events.length - 1; index >= 0; index--) {
			if (events[index].status === 'active') {
				return events[index].kind || 'thinking';
			}
		}
		return 'thinking';
	}

	function truncateDetail(value) {
		const text = String(value || '').trim();
		return text.length > 420 ? `${text.slice(0, 420)}...` : text;
	}

	function formatElapsed(duration) {
		const seconds = Math.max(1, Math.floor(duration / 1000));
		if (seconds < 60) {
			return `${seconds}s`;
		}
		const minutes = Math.floor(seconds / 60);
		const rest = seconds % 60;
		return `${minutes}m ${rest}s`;
	}

	function hashCode(value) {
		let hash = 0;
		const text = String(value || '');
		for (let index = 0; index < text.length; index++) {
			hash = ((hash << 5) - hash) + text.charCodeAt(index);
			hash |= 0;
		}
		return hash;
	}

	function shortId(value) {
		return String(value || '').slice(0, 8);
	}

	function formatTime(value) {
		return new Date(value || Date.now()).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
	}

	function basename(path) {
		const normalized = String(path || '').replace(/\\/g, '/').replace(/\/+$/, '');
		return normalized.split('/').pop() || normalized || '폴더';
	}
}());
