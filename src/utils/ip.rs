/// Extract the real client IP from common forwarding headers.
///
/// Priority: `X-Forwarded-For` (first hop) → `X-Real-IP` → direct peer IP.
pub fn extract_client_ip(
    peer_addr: Option<&str>,
    x_forwarded_for: Option<&str>,
    x_real_ip: Option<&str>,
) -> String {
    // X-Forwarded-For may contain a comma-separated list; take the first
    if let Some(xff) = x_forwarded_for {
        let first = xff.split(',').next().unwrap_or("").trim();
        if !first.is_empty() {
            return first.to_string();
        }
    }

    if let Some(xri) = x_real_ip {
        let trimmed = xri.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    peer_addr.unwrap_or("unknown").to_string()
}
