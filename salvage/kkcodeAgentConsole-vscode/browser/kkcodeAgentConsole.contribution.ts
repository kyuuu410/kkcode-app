/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { Codicon } from '../../../../base/common/codicons.js';
import { ServicesAccessor } from '../../../../platform/instantiation/common/instantiation.js';
import { localize, localize2 } from '../../../../nls.js';
import { Action2, registerAction2 } from '../../../../platform/actions/common/actions.js';
import { InstantiationType, registerSingleton } from '../../../../platform/instantiation/common/extensions.js';
import { SyncDescriptor } from '../../../../platform/instantiation/common/descriptors.js';
import { Registry } from '../../../../platform/registry/common/platform.js';
import { registerIcon } from '../../../../platform/theme/common/iconRegistry.js';
import { ViewPaneContainer } from '../../../browser/parts/views/viewPaneContainer.js';
import { Extensions as ViewExtensions, IViewContainersRegistry, IViewDescriptor, IViewsRegistry, ViewContainer, ViewContainerLocation } from '../../../common/views.js';
import {
	IKKcodeAgentConsoleService,
	IKKcodeOfficialAiService,
	IKKcodeProjectPanelService,
	KKCODE_AGENT_CONSOLE_CONTAINER_ID,
	KKCODE_AGENT_CONSOLE_TITLE,
	KKCODE_AGENT_CONSOLE_VIEW_ID,
	KKCODE_AGENT_CONSOLE_VIEW_NAME,
	KKCODE_AI_TOOLS_CONTAINER_ID,
	KKCODE_AI_TOOLS_TITLE,
	KKCODE_AI_TOOLS_VIEW_ID,
	KKCODE_AI_TOOLS_VIEW_NAME,
	KKCODE_PROJECTS_CONTAINER_ID,
	KKCODE_PROJECTS_TITLE,
	KKCODE_PROJECTS_VIEW_ID,
	KKCODE_PROJECTS_VIEW_NAME,
} from '../common/kkcodeAgentConsole.js';
import { KKcodeAgentConsoleService } from './kkcodeAgentConsoleService.js';
import { KKcodeAgentConsoleView } from './kkcodeAgentConsoleView.js';
import { KKcodeOfficialAiService } from './kkcodeOfficialAiService.js';
import { KKcodeOfficialAiView } from './kkcodeOfficialAiView.js';
import { KKcodeProjectPanelService } from './kkcodeProjectPanelService.js';
import { KKcodeProjectPanelView } from './kkcodeProjectPanelView.js';

const projectsIcon = registerIcon(
	'kkcode-projects-view-icon',
	Codicon.rootFolderOpened,
	localize('kkcode.projects.icon', 'KKcode 프로젝트 패널 아이콘')
);

const aiToolsIcon = registerIcon(
	'kkcode-ai-tools-view-icon',
	Codicon.sparkle,
	localize('kkcode.aiTools.icon', 'KKcode AI 도구 아이콘')
);

const agentConsoleIcon = registerIcon(
	'kkcode-agent-console-view-icon',
	Codicon.chatSparkle,
	localize('kkcode.agentConsole.icon', 'KKcode 에이전트 대화 아이콘')
);

const viewContainersRegistry = Registry.as<IViewContainersRegistry>(ViewExtensions.ViewContainersRegistry);
const viewsRegistry = Registry.as<IViewsRegistry>(ViewExtensions.ViewsRegistry);

const kkcodeProjectsContainer: ViewContainer = viewContainersRegistry.registerViewContainer({
	id: KKCODE_PROJECTS_CONTAINER_ID,
	title: KKCODE_PROJECTS_TITLE,
	icon: projectsIcon,
	ctorDescriptor: new SyncDescriptor(ViewPaneContainer, [KKCODE_PROJECTS_CONTAINER_ID, { mergeViewWithContainerWhenSingleView: true }]),
	storageId: KKCODE_PROJECTS_CONTAINER_ID,
	hideIfEmpty: true,
	order: 0,
}, ViewContainerLocation.Sidebar);

const kkcodeAiToolsContainer: ViewContainer = viewContainersRegistry.registerViewContainer({
	id: KKCODE_AI_TOOLS_CONTAINER_ID,
	title: KKCODE_AI_TOOLS_TITLE,
	icon: aiToolsIcon,
	ctorDescriptor: new SyncDescriptor(ViewPaneContainer, [KKCODE_AI_TOOLS_CONTAINER_ID, { mergeViewWithContainerWhenSingleView: true }]),
	storageId: KKCODE_AI_TOOLS_CONTAINER_ID,
	hideIfEmpty: true,
	order: 1,
}, ViewContainerLocation.Sidebar);

const kkcodeAgentConsoleContainer: ViewContainer = viewContainersRegistry.registerViewContainer({
	id: KKCODE_AGENT_CONSOLE_CONTAINER_ID,
	title: KKCODE_AGENT_CONSOLE_TITLE,
	icon: agentConsoleIcon,
	ctorDescriptor: new SyncDescriptor(ViewPaneContainer, [KKCODE_AGENT_CONSOLE_CONTAINER_ID, { mergeViewWithContainerWhenSingleView: true }]),
	storageId: KKCODE_AGENT_CONSOLE_CONTAINER_ID,
	hideIfEmpty: true,
	order: 2,
}, ViewContainerLocation.AuxiliaryBar);

const projectViewDescriptor: IViewDescriptor = {
	id: KKCODE_PROJECTS_VIEW_ID,
	containerIcon: kkcodeProjectsContainer.icon,
	containerTitle: kkcodeProjectsContainer.title.value,
	singleViewPaneContainerTitle: kkcodeProjectsContainer.title.value,
	name: KKCODE_PROJECTS_VIEW_NAME,
	canToggleVisibility: false,
	canMoveView: true,
	ctorDescriptor: new SyncDescriptor(KKcodeProjectPanelView),
};

const aiToolsViewDescriptor: IViewDescriptor = {
	id: KKCODE_AI_TOOLS_VIEW_ID,
	containerIcon: kkcodeAiToolsContainer.icon,
	containerTitle: kkcodeAiToolsContainer.title.value,
	singleViewPaneContainerTitle: kkcodeAiToolsContainer.title.value,
	name: KKCODE_AI_TOOLS_VIEW_NAME,
	canToggleVisibility: false,
	canMoveView: true,
	ctorDescriptor: new SyncDescriptor(KKcodeOfficialAiView),
};

const kkcodeAgentConsoleViewDescriptor: IViewDescriptor = {
	id: KKCODE_AGENT_CONSOLE_VIEW_ID,
	containerIcon: kkcodeAgentConsoleContainer.icon,
	containerTitle: kkcodeAgentConsoleContainer.title.value,
	singleViewPaneContainerTitle: kkcodeAgentConsoleContainer.title.value,
	name: KKCODE_AGENT_CONSOLE_VIEW_NAME,
	canToggleVisibility: false,
	canMoveView: true,
	ctorDescriptor: new SyncDescriptor(KKcodeAgentConsoleView),
};

viewsRegistry.registerViews([projectViewDescriptor], kkcodeProjectsContainer);
viewsRegistry.registerViews([aiToolsViewDescriptor], kkcodeAiToolsContainer);
viewsRegistry.registerViews([kkcodeAgentConsoleViewDescriptor], kkcodeAgentConsoleContainer);

registerSingleton(IKKcodeProjectPanelService, KKcodeProjectPanelService, InstantiationType.Delayed);
registerSingleton(IKKcodeOfficialAiService, KKcodeOfficialAiService, InstantiationType.Delayed);
registerSingleton(IKKcodeAgentConsoleService, KKcodeAgentConsoleService, InstantiationType.Delayed);

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'kkcode.aiTools.open.codex',
			title: localize2('kkcode.aiTools.open.codex', 'KKcode: Codex 열기'),
			f1: true,
			category: localize2('kkcode.category', 'KKcode'),
		});
	}

	override async run(accessor: ServicesAccessor): Promise<void> {
		await accessor.get(IKKcodeOfficialAiService).openProvider('codex');
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'kkcode.aiTools.open.claude',
			title: localize2('kkcode.aiTools.open.claude', 'KKcode: Claude 열기'),
			f1: true,
			category: localize2('kkcode.category', 'KKcode'),
		});
	}

	override async run(accessor: ServicesAccessor): Promise<void> {
		await accessor.get(IKKcodeOfficialAiService).openProvider('claude');
	}
});

registerAction2(class extends Action2 {
	constructor() {
		super({
			id: 'kkcode.aiTools.open.gemini',
			title: localize2('kkcode.aiTools.open.gemini', 'KKcode: Gemini 열기'),
			f1: true,
			category: localize2('kkcode.category', 'KKcode'),
		});
	}

	override async run(accessor: ServicesAccessor): Promise<void> {
		await accessor.get(IKKcodeOfficialAiService).openProvider('gemini');
	}
});
