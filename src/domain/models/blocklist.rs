use serde::{Deserialize, Serialize};

/// An entry in the Argos IP/user blocklist.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BlocklistEntry {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub entry_type: Option<String>,
    pub value: Option<String>,
    pub reason: Option<String>,
    pub environment_id: Option<String>,
    pub blocked_at: Option<String>,
    pub expires_at: Option<String>,
}

/// Aggregate of IP + user blocklist lookups for a single access check.
#[derive(Debug, Clone, Default)]
pub struct BlockStatus {
    pub blocked: bool,
    pub block_reason: Option<String>,
    pub ip_blocked: bool,
    pub ip_reason: Option<String>,
    pub user_blocked: bool,
    pub user_reason: Option<String>,
}
