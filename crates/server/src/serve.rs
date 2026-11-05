//! `gui-ssh serve`: the daemon. One portal session feeds the Agent surface (MCP at `/mcp`) and
//! the Viewer (page at `/`, stream at `/ws`). Listens on 127.0.0.1 only; reach it over `ssh -L`.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::Router;
use axum::middleware;
use axum::routing::get;
use gui_ssh_agent::AgentSurface;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use crate::auth::{self, Tokens};
use crate::{audit, guard, token};
use crate::session::Session;
use crate::viewer::{self, Hub};

pub async fn run(port: u16, web_dir: PathBuf) -> Result<()> {
    if !web_dir.join("index.html").is_file() {
        anyhow::bail!("{} has no index.html; build the Viewer with `npm run build` in web/", web_dir.display());
    }
    let token_path = token::default_path()?;
    let watch_path = token::watch_path()?;
    let tokens = Arc::new(Tokens {
        full: token::load_or_create(&token_path)?,
        watch: token::load_or_create(&watch_path)?,
    });
    anyhow::ensure!(tokens.full != tokens.watch, "{} and {} hold the same token; delete the watch one to regenerate it", token_path.display(), watch_path.display());
    tracing::info!("auth tokens loaded from {} and {} (print with `gui-ssh token [--watch]`)", token_path.display(), watch_path.display());
    let session = Session::open().await?;

    // Browsers send an Origin header and MCP clients do not: refusing every Origin keeps web pages
    // from calling the Agent surface on localhost. The default Host allowlist is loopback-only.
    let config = StreamableHttpServerConfig::default().enforce_origin_validation();
    let mcp_shutdown = config.cancellation_token.clone();
    let desktop = session.desktop();
    let mcp_desktop = desktop.clone();
    // Turn accessibility on now so the first ui_* call is quick; apps started earlier may need a restart to appear.
    let warm = desktop.clone();
    tokio::spawn(async move { warm.enable_accessibility().await });
    let mcp = StreamableHttpService::new(
        move || Ok(AgentSurface::new(mcp_desktop.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    );
    // A log that cannot start must not stop the daemon, but it must not fail silently either.
    if let Err(e) = audit::spawn(&desktop.activity()) {
        tracing::error!("Agent actions will not be recorded: {e:#}");
    }
    let hub = Hub {
        frames: session.frames(),
        input: session.input.clone(),
        control: session.control.clone(),
        activity: desktop.activity(),
        encoder: Default::default(),
        clipboard: session.clipboard.clone(),
    };
    let app = Router::new()
        .nest_service("/mcp", mcp)
        .route("/ws", get(viewer::upgrade))
        .with_state(hub)
        .fallback_service(ServeDir::new(&web_dir))
        // /ws and /mcp need the token; the static Viewer files stay open.
        .layer(middleware::from_fn_with_state(tokens, auth::require_token))
        // Outermost: a DNS-rebinding page must not read the Viewer, open /ws, or reach /mcp.
        .layer(middleware::from_fn(guard::loopback_host_only));

    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = TcpListener::bind(addr).await.with_context(|| format!("bind {addr}"))?;
    tracing::info!("listening on http://{addr} (Viewer at /, MCP at /mcp)");
    println!("gui-ssh serving on http://{addr}");

    let result = tokio::select! {
        r = axum::serve(listener, app) => r.context("HTTP server failed"),
        r = shutdown_signal() => r,
    };
    mcp_shutdown.cancel();
    session.close().await?;
    tracing::info!("stopped");
    result
}

async fn shutdown_signal() -> Result<()> {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    tokio::select! {
        r = tokio::signal::ctrl_c() => r?,
        _ = term.recv() => {}
    }
    tracing::info!("shutting down");
    Ok(())
}
