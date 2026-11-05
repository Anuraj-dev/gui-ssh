//! Token check for the two routes that drive the desktop: `/mcp` (header `Authorization: Bearer`)
//! and `/ws` (query `?token=`, since browsers cannot set headers on a WebSocket). The static Viewer
//! files stay open: they hold no secret and are how the Viewer learns it needs one.
//!
//! Two secrets exist. The full token opens both routes. The watch token opens `/ws` only, as a
//! view-only session: [`Access::Watch`] reaches the WebSocket handler, which refuses its input.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// The secrets this daemon accepts.
pub struct Tokens {
    pub full: String,
    pub watch: String,
}

/// What a `/ws` request's token allows. Added to the request as an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Full,
    /// Frames, driver status, and Agent actions only; no input and no control.
    Watch,
}

/// Middleware: 401 unless the request carries a token its route accepts.
pub async fn require_token(State(tokens): State<Arc<Tokens>>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let is_ws = path == "/ws";
    let presented = if is_ws {
        query_token(request.uri().query())
    } else if path == "/mcp" || path.starts_with("/mcp/") {
        bearer_token(request.headers())
    } else {
        return next.run(request).await;
    };
    let matches = |secret: &str| presented.is_some_and(|t| constant_time_eq(t.as_bytes(), secret.as_bytes()));
    // Both comparisons always run, so timing does not reveal which secret was close.
    let (full, watch) = (matches(&tokens.full), matches(&tokens.watch));
    let access = if full {
        Access::Full
    } else if watch && is_ws {
        Access::Watch
    } else {
        return (StatusCode::UNAUTHORIZED, "missing or wrong token").into_response();
    };
    request.extensions_mut().insert(access);
    next.run(request).await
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
    use axum::Extension;
    use axum::http::HeaderValue;
    use axum::middleware;
    use axum::routing::get;
    use tower::ServiceExt;

    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const WATCH: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    async fn respond(uri: &str, authorization: Option<&str>) -> Response {
        let tokens = Arc::new(Tokens { full: TOKEN.into(), watch: WATCH.into() });
        let app = Router::new()
            .route("/ws", get(|Extension(access): Extension<Access>| async move { format!("{access:?}") }))
            .route("/mcp", get(|| async { "mcp" }))
            .route("/", get(|| async { "page" }))
            .layer(middleware::from_fn_with_state(tokens, require_token));
        let mut req = Request::builder().uri(uri);
        if let Some(v) = authorization {
            req = req.header(header::AUTHORIZATION, HeaderValue::from_str(v).unwrap());
        }
        app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap()
    }

    async fn status(uri: &str, authorization: Option<&str>) -> StatusCode {
        respond(uri, authorization).await.status()
    }

    async fn access(uri: &str) -> String {
        let body = respond(uri, None).await.into_body();
        String::from_utf8(axum::body::to_bytes(body, 64).await.unwrap().to_vec()).unwrap()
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
    async fn the_watch_token_opens_ws_as_watch_and_never_mcp() {
        assert_eq!(access(&format!("/ws?token={TOKEN}")).await, "Full");
        assert_eq!(access(&format!("/ws?token={WATCH}")).await, "Watch");
        assert_eq!(status(&format!("/ws?token={WATCH}x"), None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/mcp", Some(&format!("Bearer {WATCH}"))).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status(&format!("/mcp?token={WATCH}"), None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/mcp/x", Some(&format!("Bearer {WATCH}"))).await, StatusCode::UNAUTHORIZED);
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
