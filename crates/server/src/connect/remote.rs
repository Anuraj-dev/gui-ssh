//! Step 1: one `ssh` call that starts the Target's systemd unit and prints the auth token (or the
//! watch-only token for `--watch`).

use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

const SERVICE: &str = "gui-ssh.service";

/// What runs on the Target, up to the `token` command; `ssh_args` appends the options and the closing quote. One quoted argument so any login shell (bash, zsh, fish) passes it
/// through unchanged; `sh` expands `$HOME`. `XDG_RUNTIME_DIR` is set for non-login ssh sessions.
const REMOTE_SCRIPT_START: &str = "sh -c 'export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}; \
systemctl --user start gui-ssh.service && \"$HOME/.local/bin/gui-ssh\" token";

/// Arguments for the system `ssh` (respects `~/.ssh/config`, keys, ProxyJump). `watch` asks for
/// the watch-only token instead of the full one.
pub fn ssh_args(host: &str, watch: bool) -> Vec<String> {
    let script = format!("{REMOTE_SCRIPT_START}{}'", if watch { " --watch" } else { "" });
    ["-o", "ConnectTimeout=15", host, &script]
        .map(String::from)
        .to_vec()
}

/// Run the one ssh call and return the validated token.
pub async fn start_and_fetch_token(host: &str, watch: bool) -> Result<String> {
    let out = Command::new("ssh")
        .args(ssh_args(host, watch))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // Stderr stays captured: a password/passphrase prompt goes to /dev/tty, not here.
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .context("could not run `ssh` (is OpenSSH installed and on PATH?)")?;
    interpret(
        host,
        out.status.code(),
        &String::from_utf8_lossy(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
    )
}

/// Turn the ssh call's outcome into a token or a message that says what to do next.
fn interpret(host: &str, code: Option<i32>, stdout: &str, stderr: &str) -> Result<String> {
    let stderr = stderr.trim();
    match code {
        Some(0) => parse_token(stdout),
        Some(255) => bail!(
            "ssh to {host} failed: {stderr}\nrun `gui-ssh doctor {host}` to see which layer is broken and how to fix it"
        ),
        // `systemctl` exits 5 when the unit does not exist.
        Some(5) => unit_missing(host),
        Some(_) if stderr.contains(SERVICE) && stderr.contains("not found") => unit_missing(host),
        // `sh` exits 127 when the binary is not there.
        Some(126 | 127) => bail!(
            "gui-ssh is not installed at ~/.local/bin/gui-ssh on {host}: run `gui-ssh install` on the Target\n{stderr}"
        ),
        other => bail!(
            "starting {SERVICE} or reading the token on {host} failed (exit {}): {stderr}",
            other.map_or_else(|| "signal".into(), |c| c.to_string())
        ),
    }
}

fn unit_missing(host: &str) -> Result<String> {
    bail!("{SERVICE} is not installed on {host}: run `gui-ssh install` on the Target")
}

/// The token is the last non-empty stdout line (login banners may precede it): 64 hex chars.
fn parse_token(stdout: &str) -> Result<String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("");
    if is_token(line) {
        Ok(line.to_owned())
    } else {
        // The malformed value is deliberately not echoed: it may still be a secret.
        bail!(
            "`gui-ssh token` on the Target did not print a 64-character hex token (got {} chars)",
            line.len()
        )
    }
}

fn is_token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn ssh_args_keep_host_and_script_as_single_arguments() {
        let args = ssh_args("fedora-kde", false);
        assert_eq!(args[2], "fedora-kde");
        assert_eq!(args.len(), 4);
        assert!(args[3].contains("systemctl --user start gui-ssh.service"));
        assert!(args[3].ends_with("/.local/bin/gui-ssh\" token'"), "{}", args[3]);
    }

    #[test]
    fn watch_asks_for_the_watch_token_inside_the_quoted_script() {
        let args = ssh_args("fedora-kde", true);
        assert_eq!(args.len(), 4);
        assert!(args[3].ends_with("/.local/bin/gui-ssh\" token --watch'"), "{}", args[3]);
    }

    #[test]
    fn token_is_last_nonempty_line() {
        let out = format!("Welcome!\n{TOKEN}\n\n");
        assert_eq!(interpret("h", Some(0), &out, "").unwrap(), TOKEN);
    }

    #[test]
    fn malformed_tokens_are_rejected_without_echoing_them() {
        for bad in [
            "",
            "abc",
            &TOKEN[..63],
            &format!("{TOKEN}0"),
            &TOKEN.replace('0', "g"),
        ] {
            let err = interpret("h", Some(0), bad, "").unwrap_err().to_string();
            assert!(err.contains("64-character hex token"), "{err}");
            assert!(bad.is_empty() || !err.contains(bad), "{err}");
        }
    }

    #[test]
    fn failures_get_actionable_messages() {
        let ssh = interpret("h", Some(255), "", "Connection refused\n")
            .unwrap_err()
            .to_string();
        assert!(ssh.contains("ssh to h failed") && ssh.contains("Connection refused"));
        assert!(ssh.contains("gui-ssh doctor h"), "{ssh}");
        let unit = interpret(
            "h",
            Some(5),
            "",
            "Failed to start gui-ssh.service: Unit gui-ssh.service not found.",
        )
        .unwrap_err()
        .to_string();
        assert!(unit.contains("gui-ssh install"), "{unit}");
        let bin = interpret("h", Some(127), "", "sh: gui-ssh: not found")
            .unwrap_err()
            .to_string();
        assert!(bin.contains("gui-ssh install"), "{bin}");
        let other = interpret("h", Some(1), "", "boom").unwrap_err().to_string();
        assert!(other.contains("exit 1") && other.contains("boom"));
    }
}
