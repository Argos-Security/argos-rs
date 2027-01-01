use std::collections::HashMap;

use serde_json::{json, Map, Value};

use crate::domain::errors::ArgosError;

use super::payload_builder::iso_now;

type Payload = HashMap<String, Value>;

const CONSUMED_FLAT_KEYS: &[&str] = &[
    "event_type",
    "eventType",
    "type",
    "method",
    "http_method",
    "path",
    "url",
    "timestamp",
    "ip",
    "client_ip",
    "ip_address",
    "user_id",
    "userId",
    "user",
    "user_agent",
    "userAgent",
    "ua",
    "session_id",
    "sessionId",
    "body",
    "data",
];

/// Pure transformation: fills in `env_id`, `client_ip`, `externalID`
/// from the payload + the caller-supplied environment_id.
pub fn normalize_metadata(
    payload: &Payload,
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
        let ip = ["ip", "client_ip", "ip_address"]
            .iter()
            .filter_map(|k| payload.get(*k).and_then(|v| v.as_str()))
            .find(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                payload
                    .get("actor")
                    .and_then(|a| a.as_object())
                    .and_then(|a| a.get("ip"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            });
        if let Some(ip) = ip {
            m.insert("client_ip".into(), ip);
        }
    }

    if !m.contains_key("externalID") && !m.contains_key("external_id") {
        let user_id = payload
            .get("user_id")
            .and_then(|v| v.as_str())
            .or_else(|| {
                payload
                    .get("actor")
                    .and_then(|a| a.as_object())
                    .and_then(|a| a.get("user_id"))
                    .and_then(|v| v.as_str())
            })
            .unwrap_or("anonymous");
        m.insert("externalID".into(), user_id.to_string());
    }

    m
}

/// Normalises a caller payload into the strict v2 shape required by
/// `services/ingestion/internal/domain/event.go`:
/// `event.type`, `event.method`, `event.path`, `actor.ip`.
///
/// Flat convenience payloads (`event_type`, `user_id`, `ip`, …) are accepted.
/// A payload that cannot be normalised returns `ArgosError::Validation` naming
/// the missing field.
pub fn normalize_payload(
    payload: &Payload,
    metadata: &HashMap<String, String>,
) -> Result<Payload, ArgosError> {
    let obj: Map<String, Value> = payload
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let normalized = if obj.get("event").map(Value::is_object).unwrap_or(false) {
        from_structured(&obj, metadata)?
    } else {
        from_flat(&obj, metadata)?
    };

    Ok(normalized.into_iter().collect())
}

fn from_structured(
    obj: &Map<String, Value>,
    metadata: &HashMap<String, String>,
) -> Result<Map<String, Value>, ArgosError> {
    let mut event = obj
        .get("event")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    for field in ["type", "method", "path"] {
        let value = non_empty(event.get(field)).ok_or_else(|| {
            ArgosError::Validation(format!("missing required field: event.{field}"))
        })?;
        event.insert(field.to_string(), Value::String(value));
    }
    event
        .entry("timestamp")
        .or_insert_with(|| Value::String(iso_now()));

    let mut actor = obj
        .get("actor")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let ip = non_empty(actor.get("ip"))
        .or_else(|| non_empty(obj.get("ip")))
        .or_else(|| non_empty(obj.get("client_ip")))
        .or_else(|| metadata.get("client_ip").cloned())
        .ok_or_else(|| ArgosError::Validation("missing required field: actor.ip".into()))?;
    actor.insert("ip".into(), Value::String(ip));

    let data = obj
        .get("data")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let performance = obj
        .get("performance")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut out = Map::new();
    out.insert(
        "schema_version".into(),
        obj.get("schema_version").cloned().unwrap_or(json!(2)),
    );
    out.insert("event".into(), Value::Object(event));
    out.insert("actor".into(), Value::Object(actor));
    out.insert("data".into(), Value::Object(data));
    out.insert("performance".into(), Value::Object(performance));
    Ok(out)
}

fn from_flat(
    obj: &Map<String, Value>,
    metadata: &HashMap<String, String>,
) -> Result<Map<String, Value>, ArgosError> {
    let event_type = non_empty(obj.get("event_type"))
        .or_else(|| non_empty(obj.get("eventType")))
        .or_else(|| non_empty(obj.get("type")))
        .ok_or_else(|| {
            ArgosError::Validation(
                "missing required field: event.type (supply event_type, or send a \
                 structured payload with event.type)"
                    .into(),
            )
        })?;

    let method = non_empty(obj.get("method"))
        .or_else(|| non_empty(obj.get("http_method")))
        .unwrap_or_else(|| "POST".into());
    let path = non_empty(obj.get("path"))
        .or_else(|| non_empty(obj.get("url")))
        .unwrap_or_else(|| "/".into());
    let ip = non_empty(obj.get("ip"))
        .or_else(|| non_empty(obj.get("client_ip")))
        .or_else(|| non_empty(obj.get("ip_address")))
        .or_else(|| metadata.get("client_ip").cloned())
        .unwrap_or_else(|| "0.0.0.0".into());
    let user_id = non_empty(obj.get("user_id"))
        .or_else(|| non_empty(obj.get("userId")))
        .or_else(|| non_empty(obj.get("user")))
        .unwrap_or_else(|| "anonymous".into());
    let ua = non_empty(obj.get("user_agent"))
        .or_else(|| non_empty(obj.get("userAgent")))
        .or_else(|| non_empty(obj.get("ua")))
        .unwrap_or_default();
    let session = non_empty(obj.get("session_id")).or_else(|| non_empty(obj.get("sessionId")));
    let timestamp = non_empty(obj.get("timestamp")).unwrap_or_else(iso_now);

    let mut data = obj
        .get("data")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(body) = obj.get("body").and_then(Value::as_str) {
        data.insert("body".into(), Value::String(body.to_string()));
    }
    let extras: Map<String, Value> = obj
        .iter()
        .filter(|(k, _)| {
            !CONSUMED_FLAT_KEYS.contains(&k.as_str()) && k.as_str() != "schema_version"
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !extras.is_empty() {
        data.insert("fields".into(), Value::Object(extras));
    }

    let mut actor = Map::new();
    actor.insert("ip".into(), Value::String(ip));
    actor.insert("user_id".into(), Value::String(user_id));
    actor.insert("ua".into(), Value::String(ua));
    if let Some(session) = session {
        actor.insert("session_id".into(), Value::String(session));
    }

    let mut event = Map::new();
    event.insert("type".into(), Value::String(event_type));
    event.insert("method".into(), Value::String(method));
    event.insert("path".into(), Value::String(path));
    event.insert("timestamp".into(), Value::String(timestamp));

    let mut out = Map::new();
    out.insert(
        "schema_version".into(),
        obj.get("schema_version").cloned().unwrap_or(json!(2)),
    );
    out.insert("event".into(), Value::Object(event));
    out.insert("actor".into(), Value::Object(actor));
    out.insert("data".into(), Value::Object(data));
    out.insert("performance".into(), Value::Object(Map::new()));
    Ok(out)
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}
