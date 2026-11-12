//! `gui-ssh` daemon entry point.

mod act;
mod audit;
mod auth;
mod connect;
mod doctor;
mod guard;
mod hostcheck;
mod install;
mod serve;
mod session;
mod snapshot;
mod token;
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
    /// Print the auth token (creating it if missing); `/ws` and `/mcp` require it.
    Token {
        /// Print the watch-only token instead: it opens a view-only `/ws` and nothing else.
        #[arg(long)]
        watch: bool,
    },
    /// Run Agent actions given as JSON, e.g. '{"action":"left_click","coordinate":[640,400]}'.
    Act {
        #[arg(required = true)]
        actions: Vec<String>,
    },
    /// Install the daemon for this user on the Target: binary, Viewer, desktop file, systemd unit.
    Install {
        /// Built Viewer to copy (must contain index.html).
        #[arg(long, default_value = "web/dist")]
        web_dir: PathBuf,
        /// Also enable the service so it starts with the graphical session.
        #[arg(long)]
        enable: bool,
    },
    /// Remove what `install` wrote (keeps the auth token and the portal grant).
    Uninstall,
    /// Print the Agent's recent actions from the audit log on this machine.
    Log(audit::LogArgs),
    /// Run on your machine: start the daemon on a Target over ssh, forward its port, open the Viewer.
    Connect(connect::Args),
    /// Run on your machine: check each layer `connect` needs (ssh config, name, link, host key,
    /// login, the Target's install and network settings) and print the fix for the first broken one.
    Doctor(doctor::Args),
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
        Command::Token { watch } => {
            let path = if watch { token::watch_path()? } else { token::default_path()? };
            println!("{}", token::load_or_create(&path)?);
            Ok(())
        }
        Command::Act { actions } => act::run(&actions).await,
        Command::Install { web_dir, enable } => install::install(&web_dir, enable),
        Command::Uninstall => install::uninstall(),
        Command::Log(args) => audit::show(args).await,
        Command::Connect(args) => connect::run(args).await,
        Command::Doctor(args) => doctor::run(args).await,
    }
}
