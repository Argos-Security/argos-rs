use std::collections::HashMap;
use crate::errors::ArgosError;

/// Validate the metadata map before sending to the API.
/// Rules match the Python MetadataValidator.
pub fn validate_metadata(metadata: &HashMap<String, String>) -> Result<(), ArgosError> {
    // Keys must not be empty
    for key in metadata.keys() {
        if key.trim().is_empty() {
            return Err(ArgosError::Validation(
                "Metadata key must not be empty".to_string(),
            ));
        }
    }

    // Values must not exceed 1 KB each
    for (key, value) in metadata {
        if value.len() > 1024 {
            return Err(ArgosError::Validation(format!(
                "Metadata value for '{}' exceeds 1 KB",
                key
            )));
        }
    }

    // Total metadata size must not exceed 16 KB
    let total: usize = metadata.values().map(|v| v.len()).sum();
    if total > 16 * 1024 {
        return Err(ArgosError::Validation(
            "Total metadata size exceeds 16 KB".to_string(),
        ));
    }

    Ok(())
}
