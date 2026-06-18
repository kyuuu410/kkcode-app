use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ComposerOptions {
    #[serde(default)]
    pub plan_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default)]
    pub capability_ids: Vec<String>,
    #[serde(default)]
    pub attachment_ids: Vec<String>,
}

impl Default for ComposerOptions {
    fn default() -> Self {
        Self {
            plan_mode: false,
            permission_mode: Some("balanced".to_string()),
            effort: Some("balanced".to_string()),
            capability_ids: Vec::new(),
            attachment_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ComposerDefaults {
    pub plan_mode: bool,
    pub permission_mode: String,
    pub effort: String,
    pub capability_ids: Vec<String>,
}

impl Default for ComposerDefaults {
    fn default() -> Self {
        Self {
            plan_mode: false,
            permission_mode: "balanced".to_string(),
            effort: "balanced".to_string(),
            capability_ids: Vec::new(),
        }
    }
}
