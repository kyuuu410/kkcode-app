/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import './media/kkcodeProjectPanel.css';

import * as dom from '../../../../base/browser/dom.js';
import { DisposableStore } from '../../../../base/common/lifecycle.js';
import { Codicon } from '../../../../base/common/codicons.js';
import { ThemeIcon } from '../../../../base/common/themables.js';
import { localize } from '../../../../nls.js';
import { IContextMenuService } from '../../../../platform/contextview/browser/contextView.js';
import { IConfigurationService } from '../../../../platform/configuration/common/configuration.js';
import { IContextKeyService } from '../../../../platform/contextkey/common/contextkey.js';
import { IInstantiationService } from '../../../../platform/instantiation/common/instantiation.js';
import { IKeybindingService } from '../../../../platform/keybinding/common/keybinding.js';
import { IOpenerService } from '../../../../platform/opener/common/opener.js';
import { IThemeService } from '../../../../platform/theme/common/themeService.js';
import { IHoverService } from '../../../../platform/hover/browser/hover.js';
import { IViewletViewOptions } from '../../../browser/parts/views/viewsViewlet.js';
import { ViewPane } from '../../../browser/parts/views/viewPane.js';
import { IViewDescriptorService } from '../../../common/views.js';
import { IKKcodeProjectEntry, IKKcodeProjectPanelService } from '../common/kkcodeAgentConsole.js';

export class KKcodeProjectPanelView extends ViewPane {

	static readonly ID = 'workbench.view.kkcode.projects.list';

	private readonly renderDisposables = this._register(new DisposableStore());
	private contentElement: HTMLElement | undefined;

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
		@IKKcodeProjectPanelService private readonly projectPanelService: IKKcodeProjectPanelService,
	) {
		super(options, keybindingService, contextMenuService, configurationService, contextKeyService, viewDescriptorService, instantiationService, openerService, themeService, hoverService);
		this._register(this.projectPanelService.onDidChange(() => this.renderProjects()));
	}

	protected override renderBody(container: HTMLElement): void {
		super.renderBody(container);
		this.contentElement = dom.append(container, dom.$('.kkcode-project-panel'));
		this.renderProjects();
	}

	protected override layoutBody(height: number, width: number): void {
		super.layoutBody(height, width);
		if (this.contentElement) {
			this.contentElement.style.height = `${height}px`;
			this.contentElement.style.width = `${width}px`;
		}
	}

	private renderProjects(): void {
		if (!this.contentElement) {
			return;
		}

		this.renderDisposables.clear();
		dom.clearNode(this.contentElement);
		this.renderProjectPanelHeader(this.contentElement);

		const list = dom.append(this.contentElement, dom.$('.kkcode-project-panel__list'));
		const loading = dom.append(list, dom.$('.kkcode-project-panel__empty'));
		loading.textContent = localize('kkcode.projects.loading', '프로젝트를 불러오는 중입니다.');

		this.projectPanelService.getState().then(state => {
			if (!this.contentElement) {
				return;
			}
			dom.clearNode(list);
			if (state.projects.length === 0) {
				this.renderEmpty(list);
				return;
			}
			for (const project of state.projects) {
				this.renderProjectItem(list, project);
			}
		});
	}

	private renderProjectPanelHeader(container: HTMLElement): void {
		const header = dom.append(container, dom.$('.kkcode-project-panel__header'));
		const title = dom.append(header, dom.$('.kkcode-project-panel__title'));
		title.textContent = localize('kkcode.projects.header', '프로젝트');

		const actions = dom.append(header, dom.$('.kkcode-project-panel__actions'));
		const openButton = dom.append(actions, dom.$<HTMLButtonElement>('button.kkcode-project-panel__button'));
		openButton.type = 'button';
		openButton.textContent = localize('kkcode.projects.openFolder', '폴더 열기');
		this.renderDisposables.add(dom.addDisposableListener(openButton, dom.EventType.CLICK, () => {
			this.projectPanelService.openFolderPicker();
		}));
	}

	private renderEmpty(container: HTMLElement): void {
		const empty = dom.append(container, dom.$('.kkcode-project-panel__empty'));
		const icon = dom.append(empty, dom.$('.kkcode-project-panel__empty-icon'));
		icon.classList.add(...ThemeIcon.asClassNameArray(Codicon.folderOpened));
		const title = dom.append(empty, dom.$('.kkcode-project-panel__empty-title'));
		title.textContent = localize('kkcode.projects.emptyTitle', '열린 프로젝트가 없습니다.');
		const description = dom.append(empty, dom.$('.kkcode-project-panel__empty-description'));
		description.textContent = localize('kkcode.projects.emptyDescription', '폴더를 열면 최근 프로젝트와 함께 이곳에서 이동할 수 있습니다.');
	}

	private renderProjectItem(container: HTMLElement, project: IKKcodeProjectEntry): void {
		const item = dom.append(container, dom.$('.kkcode-project-panel__item'));
		item.classList.toggle('is-active', project.status === 'active');
		item.classList.toggle('is-pinned', project.pinned);

		const main = dom.append(item, dom.$('.kkcode-project-panel__item-main'));
		const icon = dom.append(main, dom.$('.kkcode-project-panel__item-icon'));
		icon.classList.add(...ThemeIcon.asClassNameArray(project.kind === 'workspace' ? Codicon.rootFolderOpened : Codicon.folderOpened));

		const labels = dom.append(main, dom.$('.kkcode-project-panel__labels'));
		const name = dom.append(labels, dom.$('.kkcode-project-panel__name'));
		name.textContent = project.name;
		const path = dom.append(labels, dom.$('.kkcode-project-panel__path'));
		path.textContent = project.pathLabel;

		const meta = dom.append(item, dom.$('.kkcode-project-panel__meta'));
		const status = dom.append(meta, dom.$(`.kkcode-project-panel__status.kkcode-project-panel__status--${project.status}`));
		status.textContent = this.getStatusLabel(project.status);

		const pin = dom.append(meta, dom.$<HTMLButtonElement>('button.kkcode-project-panel__pin'));
		pin.type = 'button';
		pin.title = project.pinned ? localize('kkcode.projects.unpin', '즐겨찾기 해제') : localize('kkcode.projects.pin', '즐겨찾기');
		pin.classList.add(...ThemeIcon.asClassNameArray(project.pinned ? Codicon.starFull : Codicon.starEmpty));
		this.renderDisposables.add(dom.addDisposableListener(pin, dom.EventType.CLICK, event => {
			event.stopPropagation();
			this.projectPanelService.togglePinned(project.id);
		}));

		this.renderDisposables.add(dom.addDisposableListener(item, dom.EventType.CLICK, () => {
			this.projectPanelService.openProject(project.id);
		}));
	}

	private getStatusLabel(status: IKKcodeProjectEntry['status']): string {
		switch (status) {
			case 'active': return localize('kkcode.projects.statusActive', '현재');
			case 'running': return localize('kkcode.projects.statusRunning', '작업 중');
			case 'done': return localize('kkcode.projects.statusDone', '완료');
			case 'idle': return localize('kkcode.projects.statusIdle', '대기');
		}
	}
}
