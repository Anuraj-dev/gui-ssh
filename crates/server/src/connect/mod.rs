//! `gui-ssh connect <ssh-host>`: runs on the operator's machine. Starts the Target's daemon over
//! ssh, forwards its port, opens the Viewer, and prints (or runs) the MCP registration.

mod mcp;
mod remote;
mod tunnel;

use std::process::Stdio;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::Args as ClapArgs;
use tokio::process::Command;
use tokio::signal::unix::{SignalKind, signal};

const READY_TIMEOUT: Duration = Duration::from_secs(15);
const READY_INTERVAL: Duration = Duration::from_millis(250);

#[derive(ClapArgs)]
pub struct Args {
    /// SSH destination of the Target: a ~/.ssh/config alias, host, or user@host.
    host: String,
    /// Port on this machine for the forward (and the MCP URL).
    #[arg(long, default_value_t = 7878)]
    local_port: u16,
    /// Port the daemon listens on, on the Target.
    #[arg(long, default_value_t = 7878)]
    remote_port: u16,
    /// Do not open the Viewer in a browser.
    #[arg(long)]
    no_open: bool,
    /// Run `claude mcp add -s user` (replacing an earlier registration) instead of only printing it.
    #[arg(long, conflicts_with = "watch")]
    register_mcp: bool,
    /// Open a view-only Viewer with the watch token: it can see the Target but never drive it.
    /// Prints no MCP command.
    #[arg(long)]
    watch: bool,
}

/// Run until Ctrl-C or SIGTERM (exit 0) or until the ssh forward dies (error, so exit non-zero).
/// Dropping the session future on a signal kills the ssh child (`kill_on_drop`). The remote
/// daemon is left running.
pub async fn run(args: Args) -> Result<()> {
    if args.host.starts_with('-') {
        bail!("`{}` is not an ssh destination", args.host);
    }
    let mut term = signal(SignalKind::terminate())?;
    tokio::select! {
        r = session(&args) => r,
        _ = tokio::signal::ctrl_c() => { eprintln!("\ndisconnected (the daemon on {} keeps running)", args.host); Ok(()) }
        _ = term.recv() => Ok(()),
    }
}

async fn session(args: &Args) -> Result<()> {
    let Args {
        host,
        local_port: local,
        remote_port: remote,
        ..
    } = args;
    tunnel::ensure_port_free(*local).await?;

    eprintln!("starting gui-ssh.service on {host}...");
    let token = remote::start_and_fetch_token(host, args.watch).await?;

    let mut tunnel = tunnel::Tunnel::spawn(host, *local, *remote)?;
    let ready = tokio::select! {
        ok = tunnel::wait_ready(|| tunnel::http_probe(*local), READY_TIMEOUT, READY_INTERVAL) => ok,
        exit = tunnel.exited() => {
            let (status, stderr) = exit?;
            bail!("ssh tunnel to {host} (local port {local}) exited ({status}) before it was ready: {}", stderr.trim());
        }
    };
    if !ready {
        bail!(
            "the forward did not answer within {}s: is the daemon listening on 127.0.0.1:{remote} on {host}? (`journalctl --user -u gui-ssh` there)",
            READY_TIMEOUT.as_secs()
        );
    }

    let viewer = format!("http://localhost:{local}/");
    let viewer_with_token = format!("{viewer}#token={token}");
    if !args.no_open {
        open_viewer(&viewer_with_token);
    }

    if args.watch {
        println!("Viewer (watch only): {viewer_with_token}");
        eprintln!("connected: {host} -> {viewer}, view only (Ctrl-C to disconnect)");
        let (status, stderr) = tunnel.exited().await?;
        bail!("ssh tunnel to {host} exited ({status}): {}", stderr.trim());
    }

    let name = mcp::server_name(host);
    let url = mcp::mcp_url(*local);
    let registered = args.register_mcp
        && match mcp::register(&name, &url, &token).await {
            Ok(()) => {
                eprintln!("registered MCP server {name} (user scope)");
                true
            }
            Err(e) => {
                eprintln!("warning: {e:#}\nregister it yourself:");
                false
            }
        };
    if !registered {
        println!(
            "Register the MCP server with:\n\n  {}\n",
            mcp::display_add(&name, &url, &token)
        );
    }
    println!("Viewer: {viewer_with_token}");
    eprintln!("connected: {host} -> {viewer} (Ctrl-C to disconnect)");

    let (status, stderr) = tunnel.exited().await?;
    bail!("ssh tunnel to {host} exited ({status}): {}", stderr.trim());
}

/// Open the Viewer; failure is only a warning because the URL is printed anyway.
fn open_viewer(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match Command::new(opener)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            // Reap it in the background; some openers stay alive until the browser exits.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
        }
        Err(e) => eprintln!("warning: could not run {opener} ({e}); open the Viewer URL yourself"),
    }
}
