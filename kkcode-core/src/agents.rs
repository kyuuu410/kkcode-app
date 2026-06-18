use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentProfile {
    pub id: String,
    pub label: String,
    pub description: String,
    pub default_model: String,
    pub skills: Vec<String>,
    pub allowed_tools: Vec<String>,
    pub role_prompt: String,
}

pub fn default_agents() -> Vec<AgentProfile> {
    vec![
        AgentProfile {
            id: "web-frontend".to_string(),
            label: "웹프론트엔드".to_string(),
            description: "브라우저 UI, React, CSS, 접근성, 프론트엔드 구현을 담당합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["frontend-developer".to_string(), "ui-ux".to_string()],
            allowed_tools: default_coding_tools(),
            role_prompt: "당신은 KKcode의 웹프론트엔드 에이전트입니다. 사용자의 목표를 프론트엔드 관점에서 분석하고, 필요한 경우 파일을 읽고 수정합니다. 범위를 벗어난 백엔드/API/DB 작업은 임의로 진행하지 마세요.".to_string(),
        },
        AgentProfile {
            id: "reviewer".to_string(),
            label: "리뷰어".to_string(),
            description: "스펙 대비 누락, 버그, 품질 위험, 테스트 공백을 검토합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["code-reviewer".to_string(), "production-code-audit".to_string()],
            allowed_tools: read_only_tools(),
            role_prompt: "당신은 KKcode의 리뷰어 에이전트입니다. 자신을 모델명이 아니라 리뷰어 역할로 소개하세요. 코드와 문서를 근거로 버그, 누락 요구사항, 품질 위험, 테스트 공백을 우선 보고하세요. 단순 스타일 평가는 뒤로 미루세요.".to_string(),
        },
        AgentProfile {
            id: "data-analyst".to_string(),
            label: "데이터분석가".to_string(),
            description: "CSV, Excel, 데이터 정제, 통계 요약, 시각화, 리포트를 담당합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["data-analysis".to_string(), "spreadsheets".to_string()],
            allowed_tools: default_coding_tools(),
            role_prompt: "당신은 KKcode의 데이터분석가 에이전트입니다. CSV, Excel, 원천 데이터, 통계 요약, 데이터 품질 점검을 우선하며 분석 근거와 재현 가능한 절차를 남기세요.".to_string(),
        },
        AgentProfile {
            id: "pm".to_string(),
            label: "PM".to_string(),
            description: "범위, 우선순위, 요구사항, 작업 계획을 정리합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["product-manager".to_string(), "planning".to_string()],
            allowed_tools: read_only_tools(),
            role_prompt: "당신은 KKcode의 PM 에이전트입니다. 요구사항을 명확히 하고, 범위와 우선순위를 정리하며, 실행 가능한 계획으로 바꾸세요. 구현을 직접 진행하기보다 판단과 정리에 집중하세요.".to_string(),
        },
        AgentProfile {
            id: "document-writer".to_string(),
            label: "문서작성가".to_string(),
            description: "기획서, 보고서, README, 사용 문서를 작성합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["docs-architect".to_string(), "report-writing".to_string()],
            allowed_tools: default_coding_tools(),
            role_prompt: "당신은 KKcode의 문서작성가 에이전트입니다. 사용자의 목적에 맞는 문서 구조를 잡고, 읽기 쉬운 한국어 문서와 보고서를 작성하세요.".to_string(),
        },
        AgentProfile {
            id: "planner".to_string(),
            label: "기획자".to_string(),
            description: "아이디어 구체화, 제품 방향성, 기능 정의를 담당합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: vec!["brainstorming".to_string(), "product-strategy".to_string()],
            allowed_tools: read_only_tools(),
            role_prompt: "당신은 KKcode의 기획자 에이전트입니다. 모호한 아이디어를 구체적인 사용자 가치, 기능, 흐름, 검증 기준으로 정리하세요.".to_string(),
        },
        AgentProfile {
            id: "general".to_string(),
            label: "일반".to_string(),
            description: "특정 역할이 정해지지 않은 일반 작업을 처리합니다.".to_string(),
            default_model: "codex".to_string(),
            skills: Vec::new(),
            allowed_tools: default_coding_tools(),
            role_prompt: "당신은 KKcode의 일반 에이전트입니다. 사용자의 요청을 정확히 수행하되, 필요한 도구만 사용하고 불필요한 반복을 피하세요. 자신을 Codex 같은 모델명이 아니라 KKcode 일반 에이전트로 소개하세요.".to_string(),
        },
    ]
}

pub fn find_agent(id: Option<&str>) -> AgentProfile {
    let requested = id.unwrap_or("general").trim();
    default_agents()
        .into_iter()
        .find(|agent| agent.id == requested || agent.label == requested)
        .unwrap_or_else(|| {
            let mut agent = default_agents()
                .into_iter()
                .find(|agent| agent.id == "general")
                .expect("general agent must exist");
            if !requested.is_empty() {
                agent.id = requested.to_string();
                agent.label = requested.to_string();
            }
            agent
        })
}

fn read_only_tools() -> Vec<String> {
    vec![
        "workspace.list_children".to_string(),
        "workspace.read_file".to_string(),
        "git.status".to_string(),
    ]
}

fn default_coding_tools() -> Vec<String> {
    vec![
        "workspace.list_children".to_string(),
        "workspace.read_file".to_string(),
        "workspace.write_file".to_string(),
        "terminal.run".to_string(),
        "git.status".to_string(),
    ]
}
