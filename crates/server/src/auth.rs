//! Token check for the two routes that drive the desktop: `/mcp` (header `Authorization: Bearer`)
//! and `/ws` (query `?token=`, since browsers cannot set headers on a WebSocket). The static Viewer
//! files stay open: they hold no secret and are how the Viewer learns it needs one.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Middleware: 401 unless the request carries the token its route requires.
pub async fn require_token(State(token): State<Arc<str>>, request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let presented = if path == "/ws" {
        query_token(request.uri().query())
    } else if path == "/mcp" || path.starts_with("/mcp/") {
        bearer_token(request.headers())
    } else {
        return next.run(request).await;
    };
    match presented {
        Some(t) if constant_time_eq(t.as_bytes(), token.as_bytes()) => next.run(request).await,
        _ => (StatusCode::UNAUTHORIZED, "missing or wrong token").into_response(),
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then_some(token.trim())
}

/// The `token` parameter. Tokens are hex, so no percent-decoding is needed.
fn query_token(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|pair| pair.strip_prefix("token="))
}

/// Compares without stopping at the first difference. The length is not secret (always 64).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::HeaderValue;
    use axum::middleware;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    async fn status(uri: &str, authorization: Option<&str>) -> StatusCode {
        let app = Router::new()
            .route("/ws", get(|| async { "ws" }))
            .route("/mcp", get(|| async { "mcp" }))
            .route("/", get(|| async { "page" }))
            .layer(middleware::from_fn_with_state(Arc::<str>::from(TOKEN), require_token));
        let mut req = Request::builder().uri(uri);
        if let Some(v) = authorization {
            req = req.header(header::AUTHORIZATION, HeaderValue::from_str(v).unwrap());
        }
        app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap().status()
    }

    #[tokio::test]
    async fn mcp_needs_the_bearer_token() {
        assert_eq!(status("/mcp", Some(&format!("Bearer {TOKEN}"))).await, StatusCode::OK);
        assert_eq!(status("/mcp", Some(&format!("bearer {TOKEN}"))).await, StatusCode::OK);
        assert_eq!(status("/mcp", Some("Bearer nope")).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/mcp", Some(TOKEN)).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/mcp", Some(&format!("Basic {TOKEN}"))).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/mcp", None).await, StatusCode::UNAUTHORIZED);
        // The query token is for /ws only.
        assert_eq!(status(&format!("/mcp?token={TOKEN}"), None).await, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn ws_needs_the_query_token() {
        assert_eq!(status(&format!("/ws?token={TOKEN}"), None).await, StatusCode::OK);
        assert_eq!(status(&format!("/ws?x=1&token={TOKEN}"), None).await, StatusCode::OK);
        assert_eq!(status("/ws?token=nope", None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/ws?token=", None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/ws", None).await, StatusCode::UNAUTHORIZED);
        // The bearer header is for /mcp only.
        assert_eq!(status("/ws", Some(&format!("Bearer {TOKEN}"))).await, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn the_viewer_page_stays_open() {
        assert_eq!(status("/", None).await, StatusCode::OK);
    }

    #[test]
    fn comparison_checks_every_byte_and_the_length() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"", b"a"));
    }
}
