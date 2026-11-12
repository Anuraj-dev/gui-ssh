//! Layers 3-4: a non-interactive ssh login (host key, then auth) that runs the Target probe.

use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::process::Command;

use crate::hostcheck::{self, Report};

#[derive(Debug, PartialEq, Eq)]
pub enum Login {
    Ok(Report),
    /// The saved key differs from the one the host presents: possibly another machine.
    KeyChanged,
    /// No saved key for this host (or alias).
    KeyUnknown,
    AuthDenied,
    Failed(String),
}

pub fn ssh_args(host: &str) -> Vec<String> {
    [
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ServerAliveInterval=5",
        "-o",
        "ServerAliveCountMax=3",
        "-T",
        host,
        &format!("sh -c '{}'", hostcheck::PROBE_SCRIPT),
    ]
    .map(String::from)
    .to_vec()
}

/// Bounds the whole login + probe: a slow jump host or a hung remote command must not stall
/// doctor. `kill_on_drop` ends ssh when the timeout drops the future. Long enough for ssh to
/// walk several dead addresses at ConnectTimeout=10 each and still report its own error.
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

pub async fn login_and_probe(host: &str) -> Result<Login> {
    let run = Command::new("ssh")
        .args(ssh_args(host))
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let Ok(out) = tokio::time::timeout(PROBE_TIMEOUT, run).await else {
        return Ok(Login::Failed(format!(
            "ssh login and Target probe did not finish in {}s",
            PROBE_TIMEOUT.as_secs()
        )));
    };
    let out = out.context("could not run `ssh`")?;
    Ok(classify(
        out.status.code(),
        &String::from_utf8_lossy(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
    ))
}

pub fn classify(code: Option<i32>, stdout: &str, stderr: &str) -> Login {
    if code == Some(0) {
        return Login::Ok(hostcheck::parse(stdout));
    }
    if stderr.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        Login::KeyChanged
    } else if stderr.contains("Host key verification failed") {
        Login::KeyUnknown
    } else if stderr.contains("Permission denied") {
        Login::AuthDenied
    } else {
        let last = stderr.lines().map(str::trim).rfind(|l| !l.is_empty());
        Login::Failed(last.unwrap_or("ssh exited without a message").to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_runs_as_one_quoted_remote_argument_without_a_tty() {
        let args = ssh_args("fedora-kde");
        assert_eq!(args.len(), 11);
        assert!(args.contains(&"BatchMode=yes".to_owned()) && args.contains(&"-T".to_owned()));
        assert_eq!(args[9], "fedora-kde");
        assert!(args[10].starts_with("sh -c '") && args[10].ends_with('\''));
    }

    #[test]
    fn ssh_failures_are_told_apart() {
        assert!(matches!(classify(Some(0), "bin=yes\n", ""), Login::Ok(r) if r.bin == Some(true)));
        let changed = "@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@\nHost key verification failed.\n";
        assert_eq!(classify(Some(255), "", changed), Login::KeyChanged);
        assert_eq!(
            classify(Some(255), "", "Host key verification failed.\n"),
            Login::KeyUnknown
        );
        assert_eq!(
            classify(Some(255), "", "raja@h: Permission denied (publickey).\n"),
            Login::AuthDenied
        );
        assert_eq!(
            classify(
                Some(255),
                "",
                "ssh: connect to host h port 22: Connection timed out\n"
            ),
            Login::Failed("ssh: connect to host h port 22: Connection timed out".into())
        );
    }
}
