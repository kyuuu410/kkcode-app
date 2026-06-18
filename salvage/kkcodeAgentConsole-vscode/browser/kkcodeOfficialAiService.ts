/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { Emitter } from '../../../../base/common/event.js';
import { Disposable } from '../../../../base/common/lifecycle.js';
import { URI } from '../../../../base/common/uri.js';
import { ICommandService } from '../../../../platform/commands/common/commands.js';
import { INotificationService } from '../../../../platform/notification/common/notification.js';
import { IOpenerService } from '../../../../platform/opener/common/opener.js';
import { IStorageService, StorageScope, StorageTarget } from '../../../../platform/storage/common/storage.js';
import { ProgressLocation } from '../../../../platform/progress/common/progress.js';
import { IExtensionsWorkbenchService } from '../../extensions/common/extensions.js';
import { IKKcodeOfficialAiProvider, IKKcodeOfficialAiProviderState, IKKcodeOfficialAiService, IKKcodeOfficialAiState, KKcodeOfficialAiProviderId, KKcodeOfficialAiProviderStatus } from '../common/kkcodeAgentConsole.js';
import { KKCODE_OFFICIAL_AI_PROVIDERS } from './kkcodeOfficialAiProviders.js';

const ACTIVE_PROVIDER_STORAGE_KEY = 'kkcode.officialAi.activeProvider';

export class KKcodeOfficialAiService extends Disposable implements IKKcodeOfficialAiService {

	declare readonly _serviceBrand: undefined;

	private readonly _onDidChange = this._register(new Emitter<IKKcodeOfficialAiState>());
	readonly onDidChange = this._onDidChange.event;

	private readonly transientStatus = new Map<KKcodeOfficialAiProviderId, { readonly status: KKcodeOfficialAiProviderStatus; readonly error?: string }>();

	constructor(
		@IStorageService private readonly storageService: IStorageService,
		@IExtensionsWorkbenchService private readonly extensionsWorkbenchService: IExtensionsWorkbenchService,
		@ICommandService private readonly commandService: ICommandService,
		@IOpenerService private readonly openerService: IOpenerService,
		@INotificationService private readonly notificationService: INotificationService,
	) {
		super();
		this._register(this.extensionsWorkbenchService.onChange(() => this.fireChange()));
	}

	async getState(): Promise<IKKcodeOfficialAiState> {
		await this.extensionsWorkbenchService.whenInitialized;
		const activeProviderId = this.getActiveProviderId();
		const providers = KKCODE_OFFICIAL_AI_PROVIDERS.map(provider => this.toProviderState(provider));
		return { activeProviderId, providers };
	}

	async openProvider(providerId: KKcodeOfficialAiProviderId): Promise<void> {
		const provider = this.getProvider(providerId);
		this.storeActiveProvider(provider.id);
		await this.installProvider(provider.id);

		this.setTransientStatus(provider.id, 'opening');
		let opened = false;
		for (const command of provider.openCommands) {
			try {
				await this.commandService.executeCommand(command);
				opened = true;
				break;
			} catch {
				// 공식 확장마다 command id가 다를 수 있으므로 다음 후보를 시도한다.
			}
		}

		if (!opened && provider.uriHandlers) {
			for (const handler of provider.uriHandlers) {
				try {
					await this.openerService.open(URI.parse(handler));
					opened = true;
					break;
				} catch {
					// URI handler는 확장 버전에 따라 없을 수 있다.
				}
			}
		}

		if (!opened) {
			try {
				await this.extensionsWorkbenchService.open(provider.extensionId);
				opened = true;
			} catch (error) {
				this.setTransientStatus(provider.id, 'error', this.toErrorMessage(error));
				this.notificationService.error(`${provider.label} 확장을 열 수 없습니다: ${this.toErrorMessage(error)}`);
				return;
			}
		}

		this.setTransientStatus(provider.id, 'installed');
	}

	async installProvider(providerId: KKcodeOfficialAiProviderId): Promise<void> {
		const provider = this.getProvider(providerId);
		await this.extensionsWorkbenchService.whenInitialized;
		if (this.isInstalled(provider.extensionId)) {
			this.setTransientStatus(provider.id, 'installed');
			return;
		}

		this.setTransientStatus(provider.id, 'installing');
		try {
			await this.extensionsWorkbenchService.install(provider.extensionId, {
				enable: true,
				justification: `${provider.label} 공식 확장을 KKcode AI 도구에서 실행하기 위해 설치합니다.`,
			}, ProgressLocation.Notification);
			this.setTransientStatus(provider.id, 'installed');
			this.notificationService.info(`${provider.label} 공식 확장을 설치했습니다.`);
		} catch (error) {
			const message = this.toErrorMessage(error);
			this.setTransientStatus(provider.id, 'error', message);
			this.notificationService.error(`${provider.label} 공식 확장 설치 실패: ${message}`);
			throw error;
		}
	}

	private toProviderState(provider: IKKcodeOfficialAiProvider): IKKcodeOfficialAiProviderState {
		const transient = this.transientStatus.get(provider.id);
		if (transient?.status === 'installing' || transient?.status === 'opening' || transient?.status === 'error') {
			return { ...provider, status: transient.status, lastError: transient.error };
		}
		return {
			...provider,
			status: this.isInstalled(provider.extensionId) ? 'installed' : 'missing',
		};
	}

	private isInstalled(extensionId: string): boolean {
		const normalized = extensionId.toLowerCase();
		return this.extensionsWorkbenchService.local.some(extension => extension.identifier.id.toLowerCase() === normalized);
	}

	private getProvider(providerId: KKcodeOfficialAiProviderId): IKKcodeOfficialAiProvider {
		const provider = KKCODE_OFFICIAL_AI_PROVIDERS.find(candidate => candidate.id === providerId);
		if (!provider) {
			throw new Error(`알 수 없는 KKcode 공식 AI provider입니다: ${providerId}`);
		}
		return provider;
	}

	private getActiveProviderId(): KKcodeOfficialAiProviderId {
		const stored = this.storageService.get(ACTIVE_PROVIDER_STORAGE_KEY, StorageScope.APPLICATION);
		if (stored === 'codex' || stored === 'claude' || stored === 'gemini') {
			return stored;
		}
		return 'codex';
	}

	private storeActiveProvider(providerId: KKcodeOfficialAiProviderId): void {
		this.storageService.store(ACTIVE_PROVIDER_STORAGE_KEY, providerId, StorageScope.APPLICATION, StorageTarget.USER);
		this.fireChange();
	}

	private setTransientStatus(providerId: KKcodeOfficialAiProviderId, status: KKcodeOfficialAiProviderStatus, error?: string): void {
		this.transientStatus.set(providerId, { status, error });
		this.fireChange();
	}

	private fireChange(): void {
		this.getState().then(state => this._onDidChange.fire(state));
	}

	private toErrorMessage(error: unknown): string {
		return error instanceof Error ? error.message : String(error);
	}
}
