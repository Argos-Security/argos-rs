use std::collections::HashMap;

use serde_json::Value;

/// Pure transformation: fills in `env_id`, `client_ip`, `externalID`
/// from the payload + the caller-supplied environment_id.
pub fn normalize_metadata(
    payload: &HashMap<String, Value>,
    extra: Option<HashMap<String, String>>,
    environment_id: Option<&str>,
) -> HashMap<String, String> {
    let mut m = extra.unwrap_or_default();

    if !m.contains_key("env_id") {
        if let Some(eid) = environment_id {
            m.insert("env_id".into(), eid.to_string());
        }
    }

    if !m.contains_key("client_ip") {
        if let Some(actor) = payload.get("actor").and_then(|a| a.as_object()) {
            if let Some(ip) = actor.get("ip").and_then(|v| v.as_str()) {
                m.insert("client_ip".into(), ip.to_string());
            }
        }
    }

    if !m.contains_key("externalID") && !m.contains_key("external_id") {
        m.insert("externalID".into(), "anonymous".to_string());
    }

    m
}
