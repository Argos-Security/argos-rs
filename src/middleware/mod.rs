/// Middleware implementations for each supported Rust web framework.
///
/// Each middleware is gated behind a Cargo feature flag:
///
/// | Feature    | Framework                       |
/// |------------|----------------------------------|
/// | `actix-web`| Actix-web 4 (Transform + Service)|
/// | `axum`     | Axum 0.7 (tower Layer)          |
/// | `rocket`   | Rocket 0.5 (Fairing)            |
/// | `warp`     | Warp 0.3 (Filter)               |
/// | `tide`     | Tide 0.16 (Middleware trait)    |
/// | `loco`     | Loco (re-uses axum layer)       |
/// | `poem`     | Poem 3 (Middleware trait)       |
/// | `salvo`    | Salvo 0.72 (Handler)            |

use std::collections::HashMap;
use serde_json::{json, Value};

#[cfg(feature = "actix-web")]
pub mod actix;

#[cfg(feature = "axum")]
pub mod axum;

#[cfg(feature = "loco")]
pub mod loco;

#[cfg(feature = "rocket")]
pub mod rocket;

#[cfg(feature = "warp")]
pub mod warp;

#[cfg(feature = "tide")]
pub mod tide;

#[cfg(feature = "poem")]
pub mod poem;

#[cfg(feature = "salvo")]
pub mod salvo;

// ─── Shared types ────────────────────────────────────────────────────────────

/// Whether to block the request inline (sync) or just log it (async).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Sync,
    Async,
}

/// Common middleware configuration shared by all framework adapters.
#[derive(Debug, Clone)]
pub struct MiddlewareConfig {
    pub mode:             Mode,
    pub include_headers:  bool,
    pub include_body:     bool,
    pub exclude_paths:    Vec<String>,
    pub check_blocklist:  bool,
    pub identity_header:  String,
}

impl Default for MiddlewareConfig {
    fn default() -> Self {
        Self {
            mode:            Mode::Sync,
            include_headers: true,
            include_body:    true,
            exclude_paths:   vec!["/health".into(), "/metrics".into()],
            check_blocklist: true,
            identity_header: "X-User-ID".into(),
        }
    }
}

impl MiddlewareConfig {
    pub fn new() -> Self { Self::default() }
    pub fn mode(mut self, m: Mode) -> Self { self.mode = m; self }
    pub fn include_body(mut self, v: bool) -> Self { self.include_body = v; self }
    pub fn check_blocklist(mut self, v: bool) -> Self { self.check_blocklist = v; self }
    pub fn exclude_paths(mut self, paths: Vec<String>) -> Self { self.exclude_paths = paths; self }
}

// ─── Shared payload builder ───────────────────────────────────────────────────
// Matches Python's EventPayloadBuilder.build_packet() exactly.

pub fn build_payload(
    method:       &str,
    path:         &str,
    client_ip:    &str,
    user_id:      &str,
    headers:      HashMap<String, String>,
    body_str:     &str,
    content_type: &str,
) -> Value {
    let is_ajax = headers.get("X-Requested-With").map(|v| v == "XMLHttpRequest").unwrap_or(false)
        || headers.get("Accept").map(|v| v.contains("application/json")).unwrap_or(false);

    let content_length: usize = headers.get("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(if body_str.is_empty() { 0 } else { body_str.len() });

    let ua = headers.get("user-agent")
        .or_else(|| headers.get("User-Agent"))
        .cloned()
        .unwrap_or_default();

    let mut data = json!({
        "headers": headers,
        "query": {},
        "content_length": content_length,
        "is_ajax": is_ajax,
    });

    // Include body string and optionally parsed JSON (same as Python)
    if !body_str.is_empty() {
        data["body"] = Value::String(body_str.to_string());
        if content_type.contains("application/json") {
            if let Ok(parsed) = serde_json::from_str::<Value>(body_str) {
                data["json"] = parsed;
            }
        }
    }

    json!({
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

fn iso_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    // Produce a basic ISO-8601 UTC string without pulling in chrono
    let s = secs;
    let (y, mo, d, h, mi, sec) = epoch_to_parts(s);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, mi, sec)
}

fn epoch_to_parts(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let sec  = secs % 60;
    let min  = (secs / 60) % 60;
    let hour = (secs / 3600) % 24;
    let days = secs / 86400;
    // Approximate calendar calculation (good enough for logging)
    let y400 = days / 146097;
    let rem  = days % 146097;
    let y100 = (rem / 36524).min(3);
    let rem  = rem - y100 * 36524;
    let y4   = rem / 1461;
    let rem  = rem % 1461;
    let y1   = (rem / 365).min(3);
    let year = y400 * 400 + y100 * 100 + y4 * 4 + y1 + 1970;
    let yday = rem - y1 * 365;
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let months: &[u64] = if is_leap {
        &[31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        &[31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month = 1u64;
    let mut d = yday;
    for &mdays in months {
        if d < mdays { break; }
        d -= mdays;
        month += 1;
    }
    (year, month, d + 1, hour, min, sec)
}
