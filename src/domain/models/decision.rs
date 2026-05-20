use serde::{Deserialize, Serialize};

/// A security decision / verdict from Argos.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Decision {
    pub verdict: Option<String>,
    pub reason: Option<String>,
}

impl Decision {
    pub fn is_block(&self) -> bool {
        self.verdict
            .as_deref()
            .map(|v| v.eq_ignore_ascii_case("BLOCK"))
            .unwrap_or(false)
    }
}
