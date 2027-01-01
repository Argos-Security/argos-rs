use std::sync::Arc;

use tokio::sync::Mutex;

use crate::application::services::ResponseInterpreter;
use crate::domain::caching::BlocklistCache;
use crate::domain::errors::ArgosError;
use crate::domain::models::BlockStatus;
use crate::domain::resilience::CircuitBreaker;
use crate::ports::outbound::{ArgosTransport, TransportRequest};

pub struct CheckAccessUseCase {
    transport: Arc<dyn ArgosTransport>,
    cache: Arc<Mutex<BlocklistCache>>,
    breaker: Arc<Mutex<CircuitBreaker>>,
}

impl CheckAccessUseCase {
    pub fn new(
        transport: Arc<dyn ArgosTransport>,
        cache: Arc<Mutex<BlocklistCache>>,
        breaker: Arc<Mutex<CircuitBreaker>>,
    ) -> Self {
        Self {
            transport,
            cache,
            breaker,
        }
    }

    pub async fn is_ip_blocked(&self, ip: &str) -> Result<(bool, Option<String>), ArgosError> {
        self.query(
            format!("ip:{ip}"),
            format!("/api/v1/admin/blocklist/ip/check?ip={}", url_encode(ip)),
        )
        .await
    }

    pub async fn is_user_blocked(
        &self,
        user_id: &str,
    ) -> Result<(bool, Option<String>), ArgosError> {
        self.query(
            format!("user:{user_id}"),
            format!(
                "/api/v1/admin/blocklist/user/check?user_id={}",
                url_encode(user_id)
            ),
        )
        .await
    }

    pub async fn check_access(
        &self,
        ip: Option<&str>,
        user_id: Option<&str>,
    ) -> Result<BlockStatus, ArgosError> {
        let mut status = BlockStatus::default();
        if let Some(ip) = ip {
            if let Ok((blocked, reason)) = self.is_ip_blocked(ip).await {
                if blocked {
                    status.ip_blocked = true;
                    status.ip_reason = reason.clone();
                    status.blocked = true;
                    status.block_reason = reason;
                }
            }
        }
        if let Some(uid) = user_id {
            if let Ok((blocked, reason)) = self.is_user_blocked(uid).await {
                if blocked {
                    status.user_blocked = true;
                    status.user_reason = reason.clone();
                    status.blocked = true;
                    if status.block_reason.is_none() {
                        status.block_reason = reason;
                    }
                }
            }
        }
        Ok(status)
    }

    async fn query(
        &self,
        cache_key: String,
        endpoint: String,
    ) -> Result<(bool, Option<String>), ArgosError> {
        if let Some(cached) = self.cache.lock().await.get(&cache_key) {
            return Ok(cached);
        }
        if self.breaker.lock().await.is_open() {
            return Ok((false, None));
        }
        match self
            .transport
            .send(TransportRequest::new(reqwest::Method::GET, endpoint))
            .await
        {
            Ok(res) => match ResponseInterpreter::interpret(res) {
                Ok(text) => {
                    let v: serde_json::Value =
                        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
                    let blocked = v.get("blocked").and_then(|x| x.as_bool()).unwrap_or(false);
                    let reason = v
                        .get("reason")
                        .and_then(|x| x.as_str())
                        .map(|s| s.to_string());
                    self.cache
                        .lock()
                        .await
                        .set(cache_key, blocked, reason.clone());
                    Ok((blocked, reason))
                }
                Err(_) => Ok((false, None)),
            },
            Err(_) => Ok((false, None)),
        }
    }
}

fn url_encode(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
                vec![c]
            } else {
                format!("%{:02X}", c as u32).chars().collect()
            }
        })
        .collect()
}
