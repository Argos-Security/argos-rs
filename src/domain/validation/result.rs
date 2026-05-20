use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SdkValidationViolation {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub message: String,
    pub severity: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SdkValidationResult {
    pub valid: bool,
    pub route_matched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_path: Option<String>,
    pub violations: Vec<SdkValidationViolation>,
}
