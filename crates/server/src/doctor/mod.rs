//! `gui-ssh doctor <ssh-host>`: runs on the operator's machine. Walks the layers `connect`
//! depends on, in order (ssh config, name, link, host key and login, the Target's install and
//! host settings), stops at the first broken one, and prints the fix. Read-only on both ends.

mod link;
mod net;
mod ssh;

use std::net::IpAddr;

use anyhow::{Result, bail};
use clap::Args as ClapArgs;

use link::Verdict;
use net::{Reach, SshTarget};
use ssh::Login;

#[derive(ClapArgs)]
pub struct Args {
    /// SSH destination of the Target, as given to `gui-ssh connect`.
    host: String,
}

#[derive(Default)]
struct Out {
    warnings: usize,
}

impl Out {
    fn ok(&self, layer: &str, detail: &str) {
        println!("ok    {layer:<8} {detail}");
    }
    fn warn(&mut self, layer: &str, detail: &str, fix: &str) {
        self.warnings += 1;
        println!("warn  {layer:<8} {detail}");
        print_fix(fix);
    }
    fn fail(&self, layer: &str, detail: &str, fix: &str) -> Result<()> {
        println!("FAIL  {layer:<8} {detail}");
        print_fix(fix);
        bail!("{layer} check failed for this Target")
    }
}

fn print_fix(fix: &str) {
    for line in fix.lines() {
        println!("        {line}");
    }
}

/// The name ssh files the host key under: the alias as is, else the HostName, bracketed with
/// the port when it is not 22.
fn known_hosts_name(t: &SshTarget) -> String {
    match &t.key_alias {
        Some(a) => a.clone(),
        None if t.port != 22 => format!("[{}]:{}", t.hostname, t.port),
        None => t.hostname.clone(),
    }
}

const FINGERPRINT_HINT: &str = "On the Target: ssh-keygen -lf /etc/ssh/ssh_host_<type>_key.pub, \
     with <type> the key type ssh shows (usually ed25519)";

pub async fn run(args: Args) -> Result<()> {
    let host = args.host.as_str();
    if host.starts_with('-') {
        bail!("`{host}` is not an ssh destination");
    }
    let mut out = Out::default();

    // Layer 1: what ssh will dial.
    let target = net::ssh_config(host).await?;
    let trust = match &target.key_alias {
        Some(a) => format!("host key pinned to alias `{a}`"),
        None => "host key tied to the address".into(),
    };
    out.ok(
        "config",
        &format!("{host} -> {}:{} ({trust})", target.hostname, target.port),
    );
    // ssh `Host` patterns and aliases match the host part, never `user@`.
    let alias = host.rsplit('@').next().unwrap_or(host);
    if target.hostname_is_ip() && target.key_alias.is_none() {
        let block = if alias.parse::<IpAddr>().is_ok() {
            format!(
                "in ~/.ssh/config, give the Target a name and use it instead of the IP:\n\
                 Host <name>\n    HostName {}\n    HostKeyAlias <name>\n\
                 then re-label the key you already trust for the IP (if any) under the name:",
                target.hostname
            )
        } else {
            format!(
                "in ~/.ssh/config under `Host {alias}`: HostKeyAlias {alias}\nthen re-label the key you already trust for the IP:"
            )
        };
        // Printed into a sed replacement: anything but a plain word stays a placeholder.
        let plain = alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        let name = if alias.parse::<IpAddr>().is_ok() || !plain {
            "<name>"
        } else {
            alias
        };
        out.warn(
            "config",
            "HostName is a raw IP with no HostKeyAlias: if DHCP moves the Target, ssh both misses it and re-asks to trust it",
            &format!(
                "{block}\n\
                 ssh-keygen -F '{}' | grep -v '^[#@]' | sed 's/^[^ ]*/{name}/' >> ~/.ssh/known_hosts\n\
                 (no output means no key is trusted yet: `ssh {host}` once and compare the fingerprint first)",
                known_hosts_name(&target)
            ),
        );
    }

    if let Some(proxy) = &target.proxy {
        // The address is dialed by the jump host, not by us: layers 2-3 would only mislead.
        out.ok(
            "link",
            &format!("reached through `{proxy}`: name and link checks skipped"),
        );
    } else {
        // Layer 2: name -> addresses.
        let addrs = match net::resolve(&target).await {
            Ok(a) if !a.is_empty() => a,
            Ok(_) | Err(_) => {
                let fix = if target.hostname.ends_with(".local") {
                    "mDNS: avahi-daemon must run on the Target, and nss-mdns on this machine.\n\
                     A stable alternative: join both machines to Tailscale and use the MagicDNS name."
                } else {
                    "check the HostName in ~/.ssh/config, or use the Target's Tailscale name"
                };
                return out.fail(
                    "resolve",
                    &format!("`{}` does not resolve", target.hostname),
                    fix,
                );
            }
        };

        // Layer 3: each address ssh would dial, on the ssh port.
        let mut probed = Vec::new();
        for addr in &addrs {
            if !net::family_allows(&target.address_family, addr) {
                continue;
            }
            if net::unscoped_link_local(addr) {
                out.warn(
                    "link",
                    &format!(
                        "{} is link-local without an interface: ssh may try it first and fail",
                        addr.ip()
                    ),
                    &format!("in ~/.ssh/config under `Host {alias}`: AddressFamily inet"),
                );
                continue;
            }
            let reach = net::probe(*addr).await;
            if reach == Reach::Open {
                out.ok("link", &format!("{} {}", addr.ip(), reach.explain()));
            } else {
                println!("      {:<8} {} {}", "link", addr.ip(), reach.explain());
            }
            probed.push(reach);
        }
        match link::verdict(&probed, &target) {
            Verdict::Unreachable { fix } => {
                return out.fail("link", "no address answers on the ssh port", &fix);
            }
            Verdict::Reachable { some_dead: true } => out.warn(
                "link",
                &format!("`{}` resolves to addresses that do not answer: ssh may pick a dead one", target.hostname),
                "on the Target, restrict avahi to the LAN interface (the Target section below has the exact command)",
            ),
            Verdict::Reachable { some_dead: false } => {}
        }
    }

    // Layer 4: host key, login, and the Target's own state.
    let key_name = known_hosts_name(&target);
    let report = match ssh::login_and_probe(host).await? {
        Login::Ok(r) => r,
        Login::KeyChanged => {
            return out.fail(
                "hostkey",
                &format!("the key saved for `{key_name}` differs from the one presented: this may be a different machine"),
                &format!(
                    "Do not bypass this. {FINGERPRINT_HINT}.\n\
                     Only if it matches what ssh shows: ssh-keygen -R '{key_name}', then `ssh {host}` once and accept."
                ),
            );
        }
        Login::KeyUnknown => {
            return out.fail(
                "hostkey",
                &format!("no saved host key for `{key_name}`"),
                &format!(
                    "run `ssh {host}` once interactively and accept the key only if its fingerprint matches.\n\
                     {FINGERPRINT_HINT}."
                ),
            );
        }
        Login::AuthDenied => {
            return out.fail(
                "login",
                "no key was accepted in a non-interactive login",
                &format!(
                    "check IdentityFile for `Host {alias}` and that its .pub is in ~/.ssh/authorized_keys on the Target.\n\
                     A passphrase key must be loaded first: ssh-add <IdentityFile>. Password-only logins cannot work\n\
                     unattended; install a key with `ssh-copy-id {host}`."
                ),
            );
        }
        Login::Failed(msg) => {
            return out.fail(
                "login",
                &msg,
                &format!("run `ssh -v {host} true` to see where it stops"),
            );
        }
    };
    out.ok(
        "login",
        &format!("host key verified for `{key_name}`, non-interactive login works"),
    );

    match (report.bin, report.unit) {
        (Some(true), Some(true)) => out.ok(
            "target",
            &format!(
                "gui-ssh installed, service {}",
                report.active.as_deref().unwrap_or("state unknown")
            ),
        ),
        _ => {
            return out.fail(
                "target",
                "gui-ssh is not installed on the Target",
                "on the Target, in a checkout: cargo build --release && target/release/gui-ssh install --enable",
            );
        }
    }
    for (problem, fix) in report.warnings() {
        out.warn("target", &problem, &format!("on the Target:\n{fix}"));
    }

    println!(
        "\n{}: gui-ssh connect {host}",
        if out.warnings == 0 {
            "ready".to_owned()
        } else {
            format!("reachable with {} warning(s)", out.warnings)
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_hosts_name_follows_ssh() {
        let mut t = SshTarget {
            hostname: "192.168.0.107".into(),
            port: 22,
            key_alias: None,
            address_family: "any".into(),
            proxy: None,
        };
        assert_eq!(known_hosts_name(&t), "192.168.0.107");
        t.port = 2222;
        assert_eq!(known_hosts_name(&t), "[192.168.0.107]:2222");
        t.key_alias = Some("fedora-kde".into());
        assert_eq!(known_hosts_name(&t), "fedora-kde");
    }
}
