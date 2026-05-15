use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::models::decision::Decision;

/// Represents an event response from the Argos ingest API.
///
/// The API may return the verdict in different fields depending on the
/// response status and schema version.  `get_verdict()` checks all of them —
/// identical to Python's `normalize_event_response`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Event {
    pub id: Option<String>,
    pub event_id: Option<String>,
    pub session_id: Option<String>,
    pub environment_id: Option<String>,
    pub time: Option<String>,

    // Verdict may arrive in any of these three field names
    pub signal: Option<String>,
    pub verdict: Option<String>,
    #[serde(rename = "Verdict")]
    pub verdict_capital: Option<String>,

    pub payload: Option<HashMap<String, Value>>,
    pub decision: Option<Decision>,
    pub anomaly_score: Option<f64>,
}

impl Event {
    /// Returns the normalised UPPER-CASE verdict string.
    /// Checks: signal → verdict → Verdict → decision.verdict
    /// Matches Python's `normalize_event_response` and C#'s `GetVerdict()`.
    pub fn get_verdict(&self) -> String {
        let raw = self
            .signal
            .as_deref()
            .or(self.verdict.as_deref())
            .or(self.verdict_capital.as_deref())
            .or(self.decision.as_ref().and_then(|d| d.verdict.as_deref()))
            .unwrap_or("");
        raw.to_uppercase()
    }

    pub fn is_blocked(&self) -> bool {
        self.get_verdict() == "BLOCK"
    }
}

/// Parse a raw JSON value into an `Event`, falling back gracefully.
pub fn normalize_event(value: &Value) -> Event {
    // Try direct deserialization first
    if let Ok(ev) = serde_json::from_value::<Event>(value.clone()) {
        return ev;
    }
    // Return empty event — caller will set signal = BLOCK if needed
    Event::default()
}
