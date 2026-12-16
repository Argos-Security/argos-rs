use std::collections::HashMap;

use serde_json::{json, Value};

/// Constructs the `{payload, metadata}` packet that every framework
/// middleware ships to `/api/v1/ingest`. Pure — does not call HTTP.
///
/// Mirrors Python's `EventPayloadBuilder.build_packet`.
pub fn build_payload(
    method: &str,
    path: &str,
    client_ip: &str,
    user_id: &str,
    headers: HashMap<String, String>,
    body_str: &str,
    content_type: &str,
) -> Value {
    let is_ajax = headers
        .get("X-Requested-With")
        .map(|v| v == "XMLHttpRequest")
        .unwrap_or(false)
        || headers
            .get("Accept")
            .map(|v| v.contains("application/json"))
            .unwrap_or(false);

    let content_length: usize = headers
        .get("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(if body_str.is_empty() {
            0
        } else {
            body_str.len()
        });

    let ua = headers
        .get("user-agent")
        .or_else(|| headers.get("User-Agent"))
        .cloned()
        .unwrap_or_default();

    let mut data = json!({
        "headers": headers,
        "query": {},
        "content_length": content_length,
        "is_ajax": is_ajax,
    });

    if !body_str.is_empty() {
        data["body"] = Value::String(body_str.to_string());
        if content_type.contains("application/json") {
            if let Ok(parsed) = serde_json::from_str::<Value>(body_str) {
                data["json"] = parsed;
            }
        }
    }

    json!({
        "schema_version": 2,
        "event": {
            "type": "http_request",
            "method": method.to_uppercase(),
            "path": path,
            "timestamp": iso_now(),
        },
        "actor": {
            "user_id": user_id,
            "ip": client_ip,
            "ua": ua,
        },
        "data": data,
    })
}

pub(crate) fn iso_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (y, mo, d, h, mi, sec) = epoch_to_parts(secs);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, mi, sec)
}

fn epoch_to_parts(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let sec = secs % 60;
    let min = (secs / 60) % 60;
    let hour = (secs / 3600) % 24;
    let days = secs / 86400;
    let y400 = days / 146097;
    let rem = days % 146097;
    let y100 = (rem / 36524).min(3);
    let rem = rem - y100 * 36524;
    let y4 = rem / 1461;
    let rem = rem % 1461;
    let y1 = (rem / 365).min(3);
    let year = y400 * 400 + y100 * 100 + y4 * 4 + y1 + 1970;
    let yday = rem - y1 * 365;
    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let months: &[u64] = if is_leap {
        &[31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        &[31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month = 1u64;
    let mut d = yday;
    for &mdays in months {
        if d < mdays {
            break;
        }
        d -= mdays;
        month += 1;
    }
    (year, month, d + 1, hour, min, sec)
}
