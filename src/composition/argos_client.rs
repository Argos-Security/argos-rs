use std::sync::Arc;

use tokio::sync::Mutex;

use crate::adapters::http::{HttpArgosTransport, HttpSpecSource};
use crate::application::services::SpecValidationService;
use crate::application::use_cases::{
    BlockEntityUseCase, CheckAccessUseCase, DetectEnvironmentUseCase, EventQueueUseCase,
    GetDecisionUseCase, HealthCheckUseCase, IngestEventUseCase,
};
use crate::domain::caching::BlocklistCache;
use crate::domain::configuration::ArgosConfig;
use crate::domain::errors::ArgosError;
use crate::domain::models::{BlockStatus, BlocklistEntry, Decision, Event};
use crate::domain::resilience::CircuitBreaker;
use crate::ports::outbound::{ArgosTransport, Diagnostics, LogDiagnostics};

type Payload = std::collections::HashMap<String, serde_json::Value>;
type Metadata = std::collections::HashMap<String, String>;

/// Composition root + facade. Wires every domain piece and every use case
/// behind a single, friendly surface for host apps and framework
/// middlewares.
///
/// Clone is O(1) — all state is reference-counted.
#[derive(Clone)]
pub struct ArgosClient {
    inner: Arc<Inner>,
}

struct Inner {
    config: ArgosConfig,
    env_id: Arc<std::sync::RwLock<Option<String>>>,
    spec_svc: Arc<SpecValidationService>,
    ingest: Arc<IngestEventUseCase>,
    check_access: Arc<CheckAccessUseCase>,
    block: Arc<BlockEntityUseCase>,
    get_decision: Arc<GetDecisionUseCase>,
    detect_env: Arc<DetectEnvironmentUseCase>,
    health: Arc<HealthCheckUseCase>,
    queue: Arc<EventQueueUseCase>,
}

impl ArgosClient {
    pub async fn new(config: ArgosConfig) -> Result<Self, ArgosError> {
        let diag: Arc<dyn Diagnostics> = Arc::new(LogDiagnostics);
        let http = reqwest::Client::builder().timeout(config.timeout).build()?;

        let env_id = Arc::new(std::sync::RwLock::new(config.environment_id.clone()));
        let breaker = Arc::new(Mutex::new(CircuitBreaker::new(
            config.circuit_breaker_threshold,
            config.circuit_breaker_timeout,
        )));
        let cache = Arc::new(Mutex::new(BlocklistCache::new(config.blocklist_cache_ttl)));

        let transport: Arc<dyn ArgosTransport> = Arc::new(HttpArgosTransport::new(
            config.clone(),
            http,
            breaker.clone(),
            env_id.clone(),
        ));

        let spec_source = Arc::new(HttpSpecSource::new(transport.clone()));
        let spec_svc = Arc::new(SpecValidationService::new(
            spec_source,
            None,
            diag.clone(),
            config.spec_cache_ttl,
        ));

        let block = Arc::new(BlockEntityUseCase::new(transport.clone()));
        let ingest = Arc::new(IngestEventUseCase::new(
            config.clone(),
            transport.clone(),
            spec_svc.clone(),
            cache.clone(),
            breaker.clone(),
            block.clone(),
            diag.clone(),
            env_id.clone(),
        ));
        let check_access = Arc::new(CheckAccessUseCase::new(
            transport.clone(),
            cache.clone(),
            breaker.clone(),
        ));
        let get_decision = Arc::new(GetDecisionUseCase::new(transport.clone()));
        let detect_env = Arc::new(DetectEnvironmentUseCase::new(
            transport.clone(),
            env_id.clone(),
            diag.clone(),
        ));
        let health = Arc::new(HealthCheckUseCase::new(transport.clone()));
        let queue = Arc::new(EventQueueUseCase::new(
            config.clone(),
            ingest.clone(),
            diag.clone(),
        ));

        let client = Self {
            inner: Arc::new(Inner {
                config,
                env_id,
                spec_svc,
                ingest,
                check_access,
                block,
                get_decision,
                detect_env,
                health,
                queue,
            }),
        };

        // Fire-and-forget bootstrap. Both are best-effort — failures get
        // logged but never block construction. Parity with Go SDK.
        let detect = client.inner.detect_env.clone();
        tokio::spawn(async move { detect.execute().await });
        let spec = client.inner.spec_svc.clone();
        tokio::spawn(async move { spec.initialize().await });

        Ok(client)
    }

    pub fn config(&self) -> &ArgosConfig {
        &self.inner.config
    }
    pub fn spec_validator(&self) -> &SpecValidationService {
        &self.inner.spec_svc
    }
    pub fn environment_id(&self) -> Option<String> {
        self.inner.env_id.read().unwrap().clone()
    }

    /// Manually trigger env_id detection.
    pub async fn initialize(&self) {
        self.inner.detect_env.execute().await;
    }

    pub async fn ingest(
        &self,
        payload: Payload,
        metadata: Option<Metadata>,
    ) -> Result<Event, ArgosError> {
        self.inner.ingest.execute(payload, metadata).await
    }

    pub async fn queue_event(&self, payload: Payload, metadata: Option<Metadata>) {
        self.inner.queue.enqueue(payload, metadata).await
    }
    pub async fn flush_queue(&self) -> Vec<Event> {
        self.inner.queue.flush().await
    }

    pub async fn is_blocked(&self, ip: &str) -> Result<(bool, Option<String>), ArgosError> {
        self.inner.check_access.is_ip_blocked(ip).await
    }
    pub async fn is_user_blocked(
        &self,
        user_id: &str,
    ) -> Result<(bool, Option<String>), ArgosError> {
        self.inner.check_access.is_user_blocked(user_id).await
    }
    pub async fn check_access(
        &self,
        ip: Option<&str>,
        user_id: Option<&str>,
    ) -> Result<BlockStatus, ArgosError> {
        self.inner.check_access.check_access(ip, user_id).await
    }

    pub async fn block_ip(
        &self,
        ip: &str,
        env_id: &str,
        reason: Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        self.inner.block.block_ip(ip, env_id, reason).await
    }
    pub async fn block_user(
        &self,
        user_id: &str,
        env_id: &str,
        reason: Option<&str>,
    ) -> Result<BlocklistEntry, ArgosError> {
        self.inner.block.block_user(user_id, env_id, reason).await
    }
    pub async fn unblock(&self, entry_id: &str) -> Result<(), ArgosError> {
        self.inner.block.unblock(entry_id).await
    }
    pub async fn get_blocklist(&self) -> Result<Vec<BlocklistEntry>, ArgosError> {
        self.inner.block.list().await
    }

    pub async fn get_decision(&self, event_id: &str) -> Result<Decision, ArgosError> {
        self.inner.get_decision.execute(event_id).await
    }
    pub async fn health_check(&self) -> bool {
        self.inner.health.execute().await
    }
}
