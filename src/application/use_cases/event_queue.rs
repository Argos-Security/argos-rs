use std::collections::VecDeque;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::domain::configuration::ArgosConfig;
use crate::domain::models::Event;
use crate::ports::outbound::Diagnostics;

use super::ingest_event::{IngestEventUseCase, Metadata, Payload};

struct QueuedEvent {
    payload: Payload,
    metadata: Metadata,
}

/// In-process event queue with bounded size. Owns the deque and delegates
/// the actual ingest work to [IngestEventUseCase] one event at a time.
pub struct EventQueueUseCase {
    config: ArgosConfig,
    ingest: Arc<IngestEventUseCase>,
    diag: Arc<dyn Diagnostics>,
    queue: Mutex<VecDeque<QueuedEvent>>,
}

impl EventQueueUseCase {
    pub fn new(
        config: ArgosConfig,
        ingest: Arc<IngestEventUseCase>,
        diag: Arc<dyn Diagnostics>,
    ) -> Self {
        Self {
            config,
            ingest,
            diag,
            queue: Mutex::new(VecDeque::new()),
        }
    }

    pub async fn enqueue(&self, payload: Payload, metadata: Option<Metadata>) {
        let mut q = self.queue.lock().await;
        if q.len() >= self.config.queue_size {
            q.pop_front();
        }
        q.push_back(QueuedEvent {
            payload,
            metadata: metadata.unwrap_or_default(),
        });
    }

    pub async fn flush(&self) -> Vec<Event> {
        let drained: Vec<QueuedEvent> = {
            let mut q = self.queue.lock().await;
            q.drain(..).collect()
        };
        let mut out = Vec::new();
        for ev in drained {
            match self.ingest.execute(ev.payload, Some(ev.metadata)).await {
                Ok(e) => out.push(e),
                Err(e) => self
                    .diag
                    .warn(&format!("[Argos] flush_queue ingest error: {e}")),
            }
        }
        out
    }
}
