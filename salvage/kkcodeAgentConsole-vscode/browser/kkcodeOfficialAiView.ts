/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import './media/kkcodeOfficialAi.css';

import * as dom from '../../../../base/browser/dom.js';
import { Codicon } from '../../../../base/common/codicons.js';
import { DisposableStore } from '../../../../base/common/lifecycle.js';
import { ThemeIcon } from '../../../../base/common/themables.js';
import { localize } from '../../../../nls.js';
import { IConfigurationService } from '../../../../platform/configuration/common/configuration.js';
import { IContextKeyService } from '../../../../platform/contextkey/common/contextkey.js';
import { IContextMenuService } from '../../../../platform/contextview/browser/contextView.js';
import { IHoverService } from '../../../../platform/hover/browser/hover.js';
import { IInstantiationService } from '../../../../platform/instantiation/common/instantiation.js';
import { IKeybindingService } from '../../../../platform/keybinding/common/keybinding.js';
import { IOpenerService } from '../../../../platform/opener/common/opener.js';
import { IThemeService } from '../../../../platform/theme/common/themeService.js';
import { IViewletViewOptions } from '../../../browser/parts/views/viewsViewlet.js';
import { ViewPane } from '../../../browser/parts/views/viewPane.js';
import { IViewDescriptorService } from '../../../common/views.js';
import { IKKcodeOfficialAiProviderState, IKKcodeOfficialAiService } from '../common/kkcodeAgentConsole.js';

export class KKcodeOfficialAiView extends ViewPane {

	static readonly ID = 'workbench.view.kkcode.aiTools.providers';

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
		@IKKcodeOfficialAiService private readonly officialAiService: IKKcodeOfficialAiService,
	) {
		super(options, keybindingService, contextMenuService, configurationService, contextKeyService, viewDescriptorService, instantiationService, openerService, themeService, hoverService);
		this._register(this.officialAiService.onDidChange(() => this.renderProviders()));
	}

	protected override renderBody(container: HTMLElement): void {
		super.renderBody(container);
		this.contentElement = dom.append(container, dom.$('.kkcode-official-ai'));
		this.renderProviders();
	}

	protected override layoutBody(height: number, width: number): void {
		super.layoutBody(height, width);
		if (this.contentElement) {
			this.contentElement.style.height = `${height}px`;
			this.contentElement.style.width = `${width}px`;
		}
	}

	private renderProviders(): void {
		if (!this.contentElement) {
			return;
		}

		this.renderDisposables.clear();
		dom.clearNode(this.contentElement);
		this.renderAiToolsHeader(this.contentElement);

		const body = dom.append(this.contentElement, dom.$('.kkcode-official-ai__body'));
		const loading = dom.append(body, dom.$('.kkcode-official-ai__loading'));
		loading.textContent = localize('kkcode.aiTools.loading', '공식 AI 확장 상태를 확인하는 중입니다.');

		this.officialAiService.getState().then(state => {
			dom.clearNode(body);
			const providerList = dom.append(body, dom.$('.kkcode-official-ai__providers'));
			for (const provider of state.providers) {
				this.renderProvider(providerList, provider, provider.id === state.activeProviderId);
			}
		});
	}

	private renderAiToolsHeader(container: HTMLElement): void {
		const header = dom.append(container, dom.$('.kkcode-official-ai__header'));
		const titleGroup = dom.append(header, dom.$('.kkcode-official-ai__title-group'));
		const icon = dom.append(titleGroup, dom.$('.kkcode-official-ai__header-icon'));
		icon.classList.add(...ThemeIcon.asClassNameArray(Codicon.sparkle));
		const labels = dom.append(titleGroup, dom.$('.kkcode-official-ai__labels'));
		const title = dom.append(labels, dom.$('.kkcode-official-ai__title'));
		title.textContent = localize('kkcode.aiTools.header', '공식 AI 확장');
		const description = dom.append(labels, dom.$('.kkcode-official-ai__description'));
		description.textContent = localize('kkcode.aiTools.description', 'Codex, Claude, Gemini 공식 확장을 설치하고 엽니다.');
	}

	private renderProvider(container: HTMLElement, provider: IKKcodeOfficialAiProviderState, active: boolean): void {
		const item = dom.append(container, dom.$('.kkcode-official-ai__provider'));
		item.classList.toggle('is-active', active);
		item.classList.toggle('is-error', provider.status === 'error');

		const main = dom.append(item, dom.$('.kkcode-official-ai__provider-main'));
		const titleRow = dom.append(main, dom.$('.kkcode-official-ai__provider-title-row'));
		const name = dom.append(titleRow, dom.$('.kkcode-official-ai__provider-name'));
		name.textContent = provider.label;
		const status = dom.append(titleRow, dom.$(`.kkcode-official-ai__status.kkcode-official-ai__status--${provider.status}`));
		status.textContent = this.getStatusLabel(provider.status);
		const extensionId = dom.append(main, dom.$('.kkcode-official-ai__extension-id'));
		extensionId.textContent = provider.extensionId;
		const description = dom.append(main, dom.$('.kkcode-official-ai__provider-description'));
		description.textContent = provider.lastError || provider.description;

		const actions = dom.append(item, dom.$('.kkcode-official-ai__actions'));
		const openButton = dom.append(actions, dom.$<HTMLButtonElement>('button.kkcode-official-ai__button.kkcode-official-ai__button--primary'));
		openButton.type = 'button';
		openButton.textContent = provider.status === 'missing' ? localize('kkcode.aiTools.installAndOpen', '설치 후 열기') : localize('kkcode.aiTools.open', '열기');
		openButton.disabled = provider.status === 'installing' || provider.status === 'opening';
		this.renderDisposables.add(dom.addDisposableListener(openButton, dom.EventType.CLICK, () => {
			this.officialAiService.openProvider(provider.id);
		}));

		const installButton = dom.append(actions, dom.$<HTMLButtonElement>('button.kkcode-official-ai__button'));
		installButton.type = 'button';
		installButton.textContent = localize('kkcode.aiTools.install', '설치');
		installButton.disabled = provider.status !== 'missing' && provider.status !== 'error';
		this.renderDisposables.add(dom.addDisposableListener(installButton, dom.EventType.CLICK, () => {
			this.officialAiService.installProvider(provider.id);
		}));
	}

	private getStatusLabel(status: IKKcodeOfficialAiProviderState['status']): string {
		switch (status) {
			case 'installed': return localize('kkcode.aiTools.statusInstalled', '설치됨');
			case 'missing': return localize('kkcode.aiTools.statusMissing', '미설치');
			case 'installing': return localize('kkcode.aiTools.statusInstalling', '설치 중');
			case 'opening': return localize('kkcode.aiTools.statusOpening', '여는 중');
			case 'error': return localize('kkcode.aiTools.statusError', '오류');
		}
	}
}
