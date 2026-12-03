use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::decision::Decision;

/// Represents an event response from the Argos ingest API.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Event {
    pub id: Option<String>,
    pub event_id: Option<String>,
    pub session_id: Option<String>,
    pub environment_id: Option<String>,
    pub time: Option<String>,

    // The API may return the verdict in any of these field names.
    pub signal: Option<String>,
    pub verdict: Option<String>,
    #[serde(rename = "Verdict")]
    pub verdict_capital: Option<String>,

    pub payload: Option<HashMap<String, Value>>,
    pub decision: Option<Decision>,
    pub anomaly_score: Option<f64>,
    /// Contract `reason` field (also used for the BLOCK explanation).
    pub reason: Option<String>,
}

impl Event {
    /// Returns the normalised UPPER-CASE verdict string.
    /// Checks (in order): signal → verdict → Verdict → decision.verdict.
    pub fn get_verdict(&self) -> String {
        self.signal
            .as_deref()
            .or(self.verdict.as_deref())
            .or(self.verdict_capital.as_deref())
            .or(self.decision.as_ref().and_then(|d| d.verdict.as_deref()))
            .unwrap_or("")
            .to_uppercase()
    }

    pub fn is_blocked(&self) -> bool {
        self.get_verdict() == "BLOCK"
    }

    /// Explanation for the verdict, from the contract `reason` field or the
    /// nested decision.
    pub fn get_reason(&self) -> Option<String> {
        self.reason
            .clone()
            .or_else(|| self.decision.as_ref().and_then(|d| d.reason.clone()))
    }
}

/// Parse a raw JSON value into an `Event`, falling back to default.
pub fn normalize_event(value: &Value) -> Event {
    serde_json::from_value::<Event>(value.clone()).unwrap_or_default()
}
