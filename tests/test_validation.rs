use std::collections::HashMap;
use argos_sdk::validation::validate_metadata;

#[test]
fn test_valid_metadata_passes() {
    let mut m = HashMap::new();
    m.insert("client_ip".into(), "1.2.3.4".into());
    m.insert("source".into(), "test".into());
    assert!(validate_metadata(&m).is_ok());
}

#[test]
fn test_empty_key_fails() {
    let mut m = HashMap::new();
    m.insert("".into(), "value".into());
    assert!(validate_metadata(&m).is_err());
}

#[test]
fn test_value_exceeds_1kb_fails() {
    let mut m = HashMap::new();
    m.insert("key".into(), "x".repeat(1025));
    let err = validate_metadata(&m).unwrap_err();
    assert!(err.to_string().contains("1 KB"));
}

#[test]
fn test_total_size_exceeds_16kb_fails() {
    let mut m = HashMap::new();
    // 17 keys × 1 KB = 17 KB > 16 KB limit
    for i in 0..17 {
        m.insert(format!("key{}", i), "x".repeat(1000));
    }
    let err = validate_metadata(&m).unwrap_err();
    assert!(err.to_string().contains("16 KB"));
}

#[test]
fn test_empty_metadata_passes() {
    let m = HashMap::new();
    assert!(validate_metadata(&m).is_ok());
}
