/*---------------------------------------------------------------------------------------------
 *  Copyright (c) KKcode contributors. All rights reserved.
 *--------------------------------------------------------------------------------------------*/

import { IKKcodeAgentProfile, IKKcodeModelProfile } from '../common/kkcodeAgentConsole.js';

export const KKCODE_AGENT_PROFILES: readonly IKKcodeAgentProfile[] = [
	{
		id: 'web-frontend',
		label: '웹프론트엔드',
		description: '브라우저 UI, React, CSS, 접근성, 프론트엔드 구현을 담당합니다.',
	},
	{
		id: 'reviewer',
		label: '리뷰어',
		description: '스펙 대비 누락, 버그, 품질 위험, 테스트 공백을 검토합니다.',
	},
	{
		id: 'planner',
		label: '기획자',
		description: '아이디어 구체화, 제품 방향성, 기능 정의를 담당합니다.',
	},
	{
		id: 'data-analyst',
		label: '데이터분석가',
		description: 'CSV, Excel, 데이터 정제, 통계 요약, 시각화, 리포트를 담당합니다.',
	},
	{
		id: 'document-writer',
		label: '문서작성가',
		description: '기획서, 보고서, README, 사용 문서를 작성합니다.',
	},
	{
		id: 'pm',
		label: 'PM',
		description: '범위, 우선순위, 요구사항, 작업 계획을 정리합니다.',
	},
	{
		id: 'general',
		label: '일반',
		description: '특정 역할이 정해지지 않은 일반 작업을 처리합니다.',
	},
];

export const KKCODE_MODEL_PROFILES: readonly IKKcodeModelProfile[] = [
	{
		id: 'codex',
		label: 'Codex',
		description: 'Codex CLI 기반 코드 작업 모델입니다.',
	},
	{
		id: 'claude',
		label: 'Claude',
		description: 'Claude CLI 기반 장문 추론과 코드 작업 모델입니다.',
	},
	{
		id: 'gemini',
		label: 'Gemini',
		description: 'Gemini CLI 기반 범용 작업 모델입니다.',
	}
];
