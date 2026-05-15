//! Rocket 0.5 middleware via Fairing (feature = "rocket")
//!
//! # Usage
//! ```rust,ignore
//! use rocket::{launch, get, routes};
//! use argos_sdk::{ArgosClient, ArgosConfig};
//! use argos_sdk::middleware::rocket::ArgosFairing;
//!
//! #[launch]
//! async fn rocket() -> _ {
//!     let client = ArgosClient::new(ArgosConfig::new("YOUR_API_KEY")).await.unwrap();
//!     rocket::build()
//!         .attach(ArgosFairing::new(client))
//!         .mount("/", routes![index])
//! }
//! ```

use std::collections::HashMap;

use rocket::{
    fairing::{Fairing, Info, Kind},
    http::{ContentType, Status},
    request::{FromRequest, Outcome},
    Data, Request, Response,
};
use serde_json::json;

use crate::client::ArgosClient;
use crate::middleware::{build_payload, MiddlewareConfig, Mode};
use crate::utils::extract_client_ip;

pub struct ArgosFairing {
    client: ArgosClient,
    config: MiddlewareConfig,
}

impl ArgosFairing {
    pub fn new(client: ArgosClient) -> Self {
        Self { client, config: MiddlewareConfig::default() }
    }

    pub fn with_config(client: ArgosClient, config: MiddlewareConfig) -> Self {
        Self { client, config }
    }
}

#[rocket::async_trait]
impl Fairing for ArgosFairing {
    fn info(&self) -> Info {
        Info {
            name: "Argos Security",
            kind: Kind::Request | Kind::Response,
        }
    }

    async fn on_request(&self, req: &mut Request<'_>, _data: &mut Data<'_>) {
        let path = req.uri().path().to_string();

        if self.config.exclude_paths.iter().any(|p| path.starts_with(p.as_str())) {
            return;
        }

        let xff = req.headers().get_one("x-forwarded-for").map(|s| s.to_string());
        let xri = req.headers().get_one("x-real-ip").map(|s| s.to_string());
        let peer = req.client_ip().map(|ip| ip.to_string());
        let client_ip = extract_client_ip(peer.as_deref(), xff.as_deref(), xri.as_deref());

        let user_id = req.headers()
            .get_one(&self.config.identity_header)
            .unwrap_or("anonymous")
            .to_string();

        // Blocklist check — store result in request-local state
        if self.config.check_blocklist {
            if let Ok(status) = self.client.check_access(Some(&client_ip), Some(&user_id)).await {
                if status.blocked {
                    req.local_cache(|| ArgosBlockedState(true));
                    return;
                }
            }
        }

        // Build and ingest payload (async mode only in Fairing — sync happens in on_response)
        let headers: HashMap<String, String> = req.headers().iter()
            .map(|h| (h.name.to_string(), h.value.to_string()))
            .collect();

        let method  = req.method().to_string();
        let payload = build_payload(&method, &path, &client_ip, &user_id, headers, "", "");

        let mut metadata = HashMap::new();
        metadata.insert("source".into(), "middleware-rocket".into());
        metadata.insert("client_ip".into(), client_ip);

        let client2 = self.client.clone();
        tokio::spawn(async move {
            let _ = client2.ingest(
                payload.as_object().unwrap().iter().map(|(k,v)|(k.clone(),v.clone())).collect(),
                Some(metadata),
            ).await;
        });
    }

    async fn on_response<'r>(&self, req: &'r Request<'_>, res: &mut Response<'r>) {
        let blocked = req.local_cache(|| ArgosBlockedState(false)).0;
        if blocked {
            let body = json!({"error": "blocked", "reason": "blocked by Argos"}).to_string();
            res.set_status(Status::Forbidden);
            res.set_header(ContentType::JSON);
            res.set_raw_header("X-Argos-Verdict", "BLOCK");
            res.set_sized_body(body.len(), std::io::Cursor::new(body));
        } else {
            res.set_raw_header("X-Argos-Verdict", "ALLOW");
        }
    }
}

#[derive(Default, Clone, Copy)]
struct ArgosBlockedState(bool);
