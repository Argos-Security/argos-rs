use std::time::Duration;
use argos_sdk::domain::caching::BlocklistCache;

#[test]
fn test_miss_on_empty() {
    let cache = BlocklistCache::new(Duration::from_secs(60));
    assert!(cache.get("ip:1.2.3.4").is_none());
}

#[test]
fn test_hit_after_set() {
    let mut cache = BlocklistCache::new(Duration::from_secs(60));
    cache.set("ip:1.2.3.4", true, Some("test".into()));
    let result = cache.get("ip:1.2.3.4");
    assert!(result.is_some());
    let (blocked, reason) = result.unwrap();
    assert!(blocked);
    assert_eq!(reason.as_deref(), Some("test"));
}

#[test]
fn test_not_blocked_cached() {
    let mut cache = BlocklistCache::new(Duration::from_secs(60));
    cache.set("ip:5.6.7.8", false, None);
    let (blocked, _) = cache.get("ip:5.6.7.8").unwrap();
    assert!(!blocked);
}

#[test]
fn test_expired_entry_returns_none() {
    let mut cache = BlocklistCache::new(Duration::from_millis(1));
    cache.set("ip:1.2.3.4", true, None);
    std::thread::sleep(Duration::from_millis(5));
    assert!(cache.get("ip:1.2.3.4").is_none());
}

#[test]
fn test_overwrite() {
    let mut cache = BlocklistCache::new(Duration::from_secs(60));
    cache.set("ip:1.2.3.4", false, None);
    cache.set("ip:1.2.3.4", true, Some("auto-block".into()));
    let (blocked, reason) = cache.get("ip:1.2.3.4").unwrap();
    assert!(blocked);
    assert_eq!(reason.as_deref(), Some("auto-block"));
}
