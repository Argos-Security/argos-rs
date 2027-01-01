mod support;

use argos_sdk::{ArgosClient, ArgosConfig};
use support::StrictServer;

async fn make_client(server: &StrictServer) -> ArgosClient {
    ArgosClient::new(
        ArgosConfig::new("test_api_key")
            .base_url(&server.base_url)
            .environment_id("00000000-0000-0000-0000-000000000000")
            .auto_block_on_block(false),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn block_ip_and_user_return_entries() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let ip = client
        .block_ip(
            "203.0.113.9",
            "00000000-0000-0000-0000-000000000000",
            Some("test"),
        )
        .await
        .unwrap();
    assert_eq!(ip.id.as_deref(), Some("blk_1"));
    assert_eq!(ip.entry_type.as_deref(), Some("ip"));

    let user = client
        .block_user("user-1", "00000000-0000-0000-0000-000000000000", None)
        .await
        .unwrap();
    assert_eq!(user.id.as_deref(), Some("blk_1"));
}

#[tokio::test]
async fn list_blocklist_returns_entries() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    let entries = client.get_blocklist().await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].value.as_deref(), Some("203.0.113.9"));
    assert_eq!(entries[0].reason.as_deref(), Some("test"));
}

#[tokio::test]
async fn unblock_succeeds() {
    let server = StrictServer::start().await;
    let client = make_client(&server).await;

    client.unblock("blk_1").await.unwrap();
}
