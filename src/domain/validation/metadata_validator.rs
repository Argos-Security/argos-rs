use std::collections::HashMap;

use crate::domain::errors::ArgosError;

/// Validate the metadata map before sending to the gateway.
pub fn validate_metadata(metadata: &HashMap<String, String>) -> Result<(), ArgosError> {
    for key in metadata.keys() {
        if key.trim().is_empty() {
            return Err(ArgosError::Validation(
                "Metadata key must not be empty".to_string(),
            ));
        }
    }
    for (key, value) in metadata {
        if value.len() > 1024 {
            return Err(ArgosError::Validation(format!(
                "Metadata value for '{}' exceeds 1 KB",
                key
            )));
        }
    }
    let total: usize = metadata.values().map(|v| v.len()).sum();
    if total > 16 * 1024 {
        return Err(ArgosError::Validation(
            "Total metadata size exceeds 16 KB".to_string(),
        ));
    }
    Ok(())
}
