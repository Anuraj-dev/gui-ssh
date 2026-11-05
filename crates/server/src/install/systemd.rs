//! Thin wrapper over `systemctl --user`.

use std::process::{Command, Output};

use anyhow::{Context, Result, bail};

use super::paths::UNIT_NAME;

fn run(args: &[&str]) -> Result<Output> {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .context("run systemctl (is systemd available?)")
}

fn run_ok(args: &[&str]) -> Result<()> {
    let out = run(args)?;
    if out.status.success() {
        return Ok(());
    }
    bail!(
        "systemctl --user {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    )
}

pub fn daemon_reload() -> Result<()> {
    run_ok(&["daemon-reload"])
}

pub fn enable() -> Result<()> {
    run_ok(&["enable", UNIT_NAME])
}

pub fn restart() -> Result<()> {
    run_ok(&["restart", UNIT_NAME])
}

pub fn is_active() -> bool {
    run(&["is-active", "--quiet", UNIT_NAME]).is_ok_and(|o| o.status.success())
}

/// Stop and disable; harmless when the unit was never installed or is already stopped.
pub fn stop_and_disable() -> Result<()> {
    run(&["disable", "--now", UNIT_NAME])?;
    Ok(())
}
