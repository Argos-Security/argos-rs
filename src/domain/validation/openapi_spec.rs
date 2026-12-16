use std::collections::HashMap;

use regex::Regex;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct CompiledPath {
    pub template: String,
    pub regex: Regex,
    pub operations: HashMap<String, Value>,
}

/// Parsed, ready-to-use OpenAPI document. Built once via [OpenApiSpec::parse]
/// from the raw envelope returned by the gateway, then consumed by
/// [crate::domain::validation::OpenApiValidator].
#[derive(Debug, Clone)]
pub struct OpenApiSpec {
    pub paths: Vec<CompiledPath>,
}

impl OpenApiSpec {
    /// Parse a raw OpenAPI document string. Returns `Err` on parse failure;
    /// returns an empty `OpenApiSpec` if the document has no `paths`.
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.trim().is_empty() {
            return Err("empty openapi spec".to_string());
        }
        let doc: Value =
            serde_json::from_str(raw).map_err(|e| format!("failed to parse spec: {e}"))?;

        let mut compiled = Vec::new();
        if let Some(paths) = doc.get("paths").and_then(|v| v.as_object()) {
            for (template, item) in paths {
                let pattern = template_to_regex(template);
                let regex = Regex::new(&pattern)
                    .map_err(|e| format!("invalid path pattern {template}: {e}"))?;
                let mut operations = HashMap::new();
                if let Some(obj) = item.as_object() {
                    for (op_name, op_value) in obj {
                        operations.insert(op_name.to_lowercase(), op_value.clone());
                    }
                }
                compiled.push(CompiledPath {
                    template: template.clone(),
                    regex,
                    operations,
                });
            }
        }
        Ok(OpenApiSpec { paths: compiled })
    }
}

fn template_to_regex(template: &str) -> String {
    let param_re = Regex::new(r"\{[^}]+\}").unwrap();
    let pattern = param_re.replace_all(template, "([^/]+)");
    format!("^{pattern}$")
}
