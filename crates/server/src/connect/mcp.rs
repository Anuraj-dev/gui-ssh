//! Step 5: the `claude mcp add` command for this Target, printed or run (`--register-mcp`).

use std::process::Stdio;

use anyhow::{Result, bail};
use tokio::process::Command;

/// A valid MCP server name for `host`: `gui-ssh-<host>` with `user@` dropped and everything
/// outside `[A-Za-z0-9_-]` turned into single dashes.
pub fn server_name(host: &str) -> String {
    let host = host.rsplit('@').next().unwrap_or(host);
    let mut slug = String::new();
    for c in host.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "gui-ssh-target".into()
    } else {
        format!("gui-ssh-{slug}")
    }
}

pub fn mcp_url(local_port: u16) -> String {
    format!("http://localhost:{local_port}/mcp")
}

/// Arguments to `claude` for adding the server; `user_scope` adds `-s user`.
pub fn add_args(name: &str, url: &str, token: &str, user_scope: bool) -> Vec<String> {
    let mut args: Vec<String> = ["mcp", "add", "--transport", "http", name, url, "--header"]
        .map(String::from)
        .to_vec();
    args.push(format!("Authorization: Bearer {token}"));
    if user_scope {
        args.extend(["-s", "user"].map(String::from));
    }
    args
}

/// The command as the user would paste it.
pub fn display_add(name: &str, url: &str, token: &str) -> String {
    format!(
        "claude mcp add --transport http {name} {url} --header \"Authorization: Bearer {token}\""
    )
}

/// `--register-mcp`: replace any earlier registration of `name` at user scope.
pub async fn register(name: &str, url: &str, token: &str) -> Result<()> {
    // Not-found is expected on a first run, so the remove result is ignored.
    let _ = Command::new("claude")
        .args(["mcp", "remove", name, "-s", "user"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    let out = Command::new("claude")
        .args(add_args(name, url, token, true))
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("could not run `claude`: {e}"))?;
    if !out.status.success() {
        bail!(
            "`claude mcp add` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized() {
        assert_eq!(server_name("fedora-kde"), "gui-ssh-fedora-kde");
        assert_eq!(
            server_name("raja@my.host.example"),
            "gui-ssh-my-host-example"
        );
        assert_eq!(server_name("10.0.0.5"), "gui-ssh-10-0-0-5");
        assert_eq!(server_name("[::1]"), "gui-ssh-1");
        assert_eq!(server_name("a b/c"), "gui-ssh-a-b-c");
        assert_eq!(server_name("..."), "gui-ssh-target");
        assert_eq!(server_name("my_box"), "gui-ssh-my_box");
    }

    #[test]
    fn add_command_matches_the_documented_form() {
        let tok = "t".repeat(64);
        let name = server_name("fedora-kde");
        let url = mcp_url(7878);
        assert_eq!(
            display_add(&name, &url, &tok),
            format!(
                "claude mcp add --transport http gui-ssh-fedora-kde http://localhost:7878/mcp --header \"Authorization: Bearer {tok}\""
            )
        );
        let args = add_args(&name, &url, &tok, true);
        assert_eq!(
            &args[..6],
            [
                "mcp",
                "add",
                "--transport",
                "http",
                "gui-ssh-fedora-kde",
                "http://localhost:7878/mcp"
            ]
        );
        assert_eq!(args[7], format!("Authorization: Bearer {tok}"));
        assert_eq!(&args[8..], ["-s", "user"]);
        assert_eq!(add_args(&name, &url, &tok, false).len(), 8);
    }
}
