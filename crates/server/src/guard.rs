//! Request guards against other web pages in the operator's browser.
//!
//! Binding to 127.0.0.1 is not enough: a site can rebind its own hostname to 127.0.0.1 and then
//! reach the daemon as same-origin. Its requests still carry its own name in `Host`, so only
//! loopback names are served.

use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Middleware for the whole router: refuses any request whose `Host` is not a loopback name.
pub async fn loopback_host_only(request: Request, next: Next) -> Response {
    match host(request.headers()) {
        Some(h) if is_loopback_host(h) => next.run(request).await,
        _ => (StatusCode::FORBIDDEN, "Host must be localhost, 127.0.0.1, or [::1]").into_response(),
    }
}

/// True when the WebSocket comes from the Viewer page itself: loopback `Host`, and `Origin` is
/// that same host. WebSockets bypass CORS, so this is what keeps other pages from connecting.
pub fn is_viewer_origin(headers: &HeaderMap) -> bool {
    match (headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()), host(headers)) {
        (Some(origin), Some(host)) => is_loopback_host(host) && origin == format!("http://{host}"),
        _ => false,
    }
}

fn host(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::HOST).and_then(|v| v.to_str().ok())
}

/// `localhost`, `127.0.0.1`, or `[::1]`, with an optional numeric port.
fn is_loopback_host(host: &str) -> bool {
    let (name, rest) = match host.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some(parts) => parts,
            None => return false,
        },
        None => host.find(':').map_or((host, ""), |i| host.split_at(i)),
    };
    let port_ok = match rest.strip_prefix(':') {
        Some(port) => !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()),
        None => rest.is_empty(),
    };
    // "::1" can only come from the bracketed form: an unbracketed one fails the port check.
    port_ok && (name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1" || name == "::1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(origin: Option<&str>, host: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_str(host).unwrap());
        if let Some(o) = origin {
            h.insert(header::ORIGIN, HeaderValue::from_str(o).unwrap());
        }
        h
    }

    #[test]
    fn loopback_hosts_are_accepted_with_or_without_port() {
        for h in ["localhost", "localhost:7878", "LOCALHOST:7878", "127.0.0.1:7878", "127.0.0.1", "[::1]:7878", "[::1]"] {
            assert!(is_loopback_host(h), "{h}");
        }
    }

    #[test]
    fn rebound_and_malformed_hosts_are_refused() {
        for h in [
            "rebind.example:7878",
            "rebind.example",
            "localhost.rebind.example:7878",
            "127.0.0.1.nip.io:7878",
            "127.0.0.2:7878",
            "0.0.0.0:7878",
            "::1",
            "[::1",
            "[::2]:7878",
            "localhost:",
            "localhost:78a8",
            "localhost:7878:1",
            "",
        ] {
            assert!(!is_loopback_host(h), "{h}");
        }
    }

    #[test]
    fn only_the_viewer_page_origin_may_open_the_websocket() {
        assert!(is_viewer_origin(&headers(Some("http://localhost:7878"), "localhost:7878")));
        assert!(is_viewer_origin(&headers(Some("http://127.0.0.1:7878"), "127.0.0.1:7878")));
        assert!(!is_viewer_origin(&headers(Some("https://evil.example"), "localhost:7878")));
        assert!(!is_viewer_origin(&headers(Some("http://localhost:3000"), "localhost:7878")));
        assert!(!is_viewer_origin(&headers(None, "localhost:7878")));
        // DNS rebinding: the page's own name, now resolving to 127.0.0.1, is "same origin".
        assert!(!is_viewer_origin(&headers(Some("http://rebind.example:7878"), "rebind.example:7878")));
    }
}
