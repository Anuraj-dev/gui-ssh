//! `gui-ssh` daemon entry point.

mod act;
mod guard;
mod serve;
mod session;
mod snapshot;
mod viewer;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "SSH, but for the desktop")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the daemon: Viewer and MCP Agent surface on 127.0.0.1.
    Serve {
        #[arg(long, default_value_t = 7878)]
        port: u16,
        /// Directory holding the built Viewer (web/dist).
        #[arg(long, default_value = "web/dist")]
        web_dir: PathBuf,
    },
    /// Open a portal session, save one screen frame as JPEG, and exit.
    Snapshot {
        /// Output JPEG path.
        out: PathBuf,
    },
    /// Run Agent actions given as JSON, e.g. '{"action":"left_click","coordinate":[640,400]}'.
    Act {
        #[arg(required = true)]
        actions: Vec<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        // Plain text when logging to the journal or a file.
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .init();
    match Cli::parse().command {
        Command::Serve { port, web_dir } => serve::run(port, web_dir).await,
        Command::Snapshot { out } => snapshot::run(&out).await,
        Command::Act { actions } => act::run(&actions).await,
    }
}
