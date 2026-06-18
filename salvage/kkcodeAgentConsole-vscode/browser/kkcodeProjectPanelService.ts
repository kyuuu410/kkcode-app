/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { Emitter } from '../../../../base/common/event.js';
import { Disposable } from '../../../../base/common/lifecycle.js';
import { IStorageService, StorageScope, StorageTarget } from '../../../../platform/storage/common/storage.js';
import { isRecentFolder, isRecentWorkspace, IWorkspacesService } from '../../../../platform/workspaces/common/workspaces.js';
import { IWorkspaceContextService, WorkbenchState } from '../../../../platform/workspace/common/workspace.js';
import { IHostService } from '../../../services/host/browser/host.js';
import { ICommandService } from '../../../../platform/commands/common/commands.js';
import { IKKcodeProjectEntry, IKKcodeProjectPanelService, IKKcodeProjectPanelState } from '../common/kkcodeAgentConsole.js';

const PINNED_PROJECTS_STORAGE_KEY = 'kkcode.projects.pinned.v1';

interface StoredPinnedProjects {
	readonly ids: readonly string[];
}

export class KKcodeProjectPanelService extends Disposable implements IKKcodeProjectPanelService {

	declare readonly _serviceBrand: undefined;

	private readonly _onDidChange = this._register(new Emitter<void>());
	readonly onDidChange = this._onDidChange.event;

	constructor(
		@IStorageService private readonly storageService: IStorageService,
		@IWorkspacesService private readonly workspacesService: IWorkspacesService,
		@IWorkspaceContextService private readonly workspaceContextService: IWorkspaceContextService,
		@IHostService private readonly hostService: IHostService,
		@ICommandService private readonly commandService: ICommandService,
	) {
		super();
		this._register(this.workspacesService.onDidChangeRecentlyOpened(() => this._onDidChange.fire()));
		this._register(this.workspaceContextService.onDidChangeWorkspaceFolders(() => this._onDidChange.fire()));
	}

	async getState(): Promise<IKKcodeProjectPanelState> {
		const pinnedIds = new Set(this.loadPinnedProjects().ids);
		const entries = new Map<string, IKKcodeProjectEntry>();
		const current = this.getCurrentProject();

		if (current) {
			entries.set(current.id, {
				...current,
				status: 'active',
				pinned: pinnedIds.has(current.id),
			});
		}

		const recentlyOpened = await this.workspacesService.getRecentlyOpened();
		for (const recent of recentlyOpened.workspaces) {
			const entry = isRecentFolder(recent)
				? this.createProjectEntry(recent.folderUri, recent.label, 'folder', pinnedIds)
				: isRecentWorkspace(recent)
					? this.createProjectEntry(recent.workspace.configPath, recent.label, 'workspace', pinnedIds)
					: undefined;

			if (!entry || entries.has(entry.id)) {
				continue;
			}
			entries.set(entry.id, entry);
		}

		const projects = [...entries.values()].sort((a, b) => {
			if (a.status === 'active') {
				return -1;
			}
			if (b.status === 'active') {
				return 1;
			}
			if (a.pinned !== b.pinned) {
				return a.pinned ? -1 : 1;
			}
			return a.name.localeCompare(b.name);
		});

		return {
			currentProjectId: current?.id,
			projects,
		};
	}

	async openProject(projectId: string): Promise<void> {
		const state = await this.getState();
		const project = state.projects.find(candidate => candidate.id === projectId);
		if (!project) {
			return;
		}

		if (project.kind === 'workspace') {
			await this.hostService.openWindow([{ workspaceUri: project.uri }], { forceReuseWindow: true });
			return;
		}

		await this.hostService.openWindow([{ folderUri: project.uri }], { forceReuseWindow: true });
	}

	async openFolderPicker(): Promise<void> {
		await this.commandService.executeCommand('workbench.action.files.openFolder');
	}

	async togglePinned(projectId: string): Promise<void> {
		const pinned = this.loadPinnedProjects();
		const ids = new Set(pinned.ids);
		if (ids.has(projectId)) {
			ids.delete(projectId);
		} else {
			ids.add(projectId);
		}
		this.storageService.store(PINNED_PROJECTS_STORAGE_KEY, JSON.stringify({ ids: [...ids] }), StorageScope.APPLICATION, StorageTarget.USER);
		this._onDidChange.fire();
	}

	private getCurrentProject(): IKKcodeProjectEntry | undefined {
		if (this.workspaceContextService.getWorkbenchState() === WorkbenchState.EMPTY) {
			return undefined;
		}

		const workspace = this.workspaceContextService.getWorkspace();
		const folder = workspace.folders[0];
		if (folder) {
			return {
				id: folder.uri.toString(),
				name: folder.name,
				pathLabel: this.toPathLabel(folder.uri),
				uri: folder.uri,
				kind: 'folder',
				status: 'active',
				pinned: false,
			};
		}

		if (workspace.configuration) {
			return {
				id: workspace.configuration.toString(),
				name: workspace.name || 'Workspace',
				pathLabel: this.toPathLabel(workspace.configuration),
				uri: workspace.configuration,
				kind: 'workspace',
				status: 'active',
				pinned: false,
			};
		}

		return undefined;
	}

	private createProjectEntry(uri: IKKcodeProjectEntry['uri'], label: string | undefined, kind: IKKcodeProjectEntry['kind'], pinnedIds: Set<string>): IKKcodeProjectEntry {
		const id = uri.toString();
		const pathLabel = this.toPathLabel(uri);
		return {
			id,
			name: label || this.basename(pathLabel),
			pathLabel,
			uri,
			kind,
			status: 'idle',
			pinned: pinnedIds.has(id),
		};
	}

	private loadPinnedProjects(): StoredPinnedProjects {
		const raw = this.storageService.get(PINNED_PROJECTS_STORAGE_KEY, StorageScope.APPLICATION);
		if (!raw) {
			return { ids: [] };
		}
		try {
			const parsed = JSON.parse(raw) as StoredPinnedProjects;
			return { ids: Array.isArray(parsed.ids) ? parsed.ids : [] };
		} catch {
			return { ids: [] };
		}
	}

	private toPathLabel(uri: IKKcodeProjectEntry['uri']): string {
		return uri.scheme === 'file' ? uri.fsPath : uri.toString();
	}

	private basename(pathLabel: string): string {
		const normalized = pathLabel.replace(/\\/g, '/');
		return normalized.split('/').filter(Boolean).pop() || pathLabel;
	}
}
