use std::collections::HashMap;

use serde_json::Value;

use super::openapi_spec::OpenApiSpec;
use super::result::{SdkValidationResult, SdkValidationViolation};

/// Pure validator: given a parsed [OpenApiSpec] and a request
/// (method/path/body), return a [SdkValidationResult]. No I/O, no caching.
pub struct OpenApiValidator;

impl OpenApiValidator {
    pub fn validate(
        spec: &OpenApiSpec,
        method: &str,
        path: &str,
        _headers: &HashMap<String, String>,
        _query: &HashMap<String, String>,
        body: Option<&str>,
    ) -> SdkValidationResult {
        let normalized_method = method.to_lowercase();

        let matched = spec.paths.iter().find(|p| p.regex.is_match(path));
        let matched = match matched {
            Some(m) => m,
            None => {
                return SdkValidationResult {
                    valid: false,
                    route_matched: false,
                    matched_path: None,
                    violations: vec![SdkValidationViolation {
                        kind: "UNKNOWN_ROUTE".to_string(),
                        field: None,
                        message: "No route matched in spec".to_string(),
                        severity: 80,
                    }],
                };
            }
        };

        let operation = match matched.operations.get(&normalized_method) {
            Some(o) => o,
            None => {
                return SdkValidationResult {
                    valid: false,
                    route_matched: true,
                    matched_path: Some(matched.template.clone()),
                    violations: vec![SdkValidationViolation {
                        kind: "UNKNOWN_ROUTE".to_string(),
                        field: None,
                        message: format!(
                            "Method {} not allowed for {}",
                            method.to_uppercase(),
                            matched.template
                        ),
                        severity: 80,
                    }],
                };
            }
        };

        let mut violations = Vec::new();
        let has_json_body = operation
            .get("requestBody")
            .and_then(|rb| rb.get("content"))
            .and_then(|c| c.get("application/json"))
            .is_some();

        if has_json_body {
            if let Some(b) = body {
                if !b.is_empty() {
                    if let Err(e) = serde_json::from_str::<Value>(b) {
                        violations.push(SdkValidationViolation {
                            kind: "INVALID_BODY".to_string(),
                            field: None,
                            message: format!("Body is not valid JSON: {e}"),
                            severity: 50,
                        });
                    }
                }
            }
        }

        SdkValidationResult {
            valid: violations.is_empty(),
            route_matched: true,
            matched_path: Some(matched.template.clone()),
            violations,
        }
    }
}
