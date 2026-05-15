use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct CacheEntry {
    blocked: bool,
    reason: Option<String>,
    expires_at: Instant,
}

/// In-memory TTL cache for blocklist lookups.
#[derive(Debug, Clone)]
pub struct BlocklistCache {
    entries: HashMap<String, CacheEntry>,
    ttl: Duration,
}

impl BlocklistCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            entries: HashMap::new(),
            ttl,
        }
    }

    /// Returns `Some((blocked, reason))` if a fresh cache entry exists.
    pub fn get(&self, key: &str) -> Option<(bool, Option<String>)> {
        if let Some(e) = self.entries.get(key) {
            if Instant::now() < e.expires_at {
                return Some((e.blocked, e.reason.clone()));
            }
        }
        None
    }

    /// Inserts or updates an entry.
    pub fn set(&mut self, key: impl Into<String>, blocked: bool, reason: Option<String>) {
        self.entries.insert(
            key.into(),
            CacheEntry {
                blocked,
                reason,
                expires_at: Instant::now() + self.ttl,
            },
        );
    }
}
