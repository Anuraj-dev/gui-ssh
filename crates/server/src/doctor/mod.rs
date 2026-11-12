//! `gui-ssh doctor <ssh-host>`: runs on the operator's machine. Walks the layers `connect`
//! depends on, in order (ssh config, name, link, host key and login, the Target's install and
//! host settings), stops at the first broken one, and prints the fix. Read-only on both ends.

mod net;
mod ssh;

use anyhow::{Result, bail};
use clap::Args as ClapArgs;

use net::Reach;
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
        out.warn(
            "config",
            "HostName is a raw IP with no HostKeyAlias: if DHCP moves the Target, ssh both misses it and re-asks to trust it",
            &format!(
                "in ~/.ssh/config under `Host {alias}`: HostKeyAlias {alias}\n\
                 then save the key under the alias once (keyscan also prints `#` comment lines; drop them):\n\
                 ssh-keyscan -t ed25519 {} 2>/dev/null | grep -v '^#' | sed 's/^[^ ]*/{alias}/' >> ~/.ssh/known_hosts\n\
                 (compare its fingerprint with `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` on the Target first)",
                target.hostname
            ),
        );
    }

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

    // Layer 3: each address on the ssh port.
    let mut reachable = Vec::new();
    let mut no_route = false;
    for addr in &addrs {
        if !net::family_allows(&target.address_family, addr) {
            continue;
        }
        if net::unscoped_link_local(addr) {
            out.warn(
                "link",
                &format!("{} is link-local without an interface: ssh may try it first and fail", addr.ip()),
                &format!("in ~/.ssh/config under `Host {alias}`: AddressFamily inet"),
            );
            continue;
        }
        let reach = net::probe(*addr).await;
        no_route |= reach == Reach::NoRoute;
        if reach == Reach::Open {
            out.ok("link", &format!("{} {}", addr.ip(), reach.explain()));
            reachable.push(*addr);
        } else {
            println!("      {:<8} {} {}", "link", addr.ip(), reach.explain());
        }
    }
    if reachable.is_empty() {
        let mut fix = String::new();
        if no_route {
            fix.push_str(
                "If the Target is awake and on this network, its Wi-Fi power save is the usual cause (ARP goes unanswered).\n\
                 On the Target: sudo iw dev <wifi device> set power_save off   (then `gui-ssh install` shows the lasting fix)\n",
            );
        }
        if target.hostname_is_ip() {
            fix.push_str(&format!(
                "{} is a fixed IP and DHCP may have moved the Target: find it with `avahi-resolve -4 -n <its-hostname>.local`,\n\
                 then update HostName (with HostKeyAlias set, trust carries over).",
                target.hostname
            ));
        } else {
            fix.push_str("Wake the Target (any input), and check it is on the same network or on Tailscale.");
        }
        return out.fail("link", "no address answers on the ssh port", &fix);
    }
    if reachable.len() < addrs.len() && target.hostname.ends_with(".local") {
        out.warn(
            "link",
            &format!("`{}` resolves to addresses that do not answer: ssh may pick a dead one", target.hostname),
            "on the Target, restrict avahi to the LAN interface (the Target section below has the exact command)",
        );
    }

    // Layer 4: host key, login, and the Target's own state.
    let key_name = target.key_alias.as_deref().unwrap_or(&target.hostname);
    let report = match ssh::login_and_probe(host).await? {
        Login::Ok(r) => r,
        Login::KeyChanged => {
            return out.fail(
                "hostkey",
                &format!("the key saved for `{key_name}` differs from the one presented: this may be a different machine"),
                &format!(
                    "Do not bypass this. On the Target, read its fingerprint: ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub\n\
                     Only if it matches what ssh shows: ssh-keygen -R {key_name}, then `ssh {host}` once and accept."
                ),
            );
        }
        Login::KeyUnknown => {
            return out.fail(
                "hostkey",
                &format!("no saved host key for `{key_name}`"),
                &format!(
                    "run `ssh {host}` once interactively and accept the key only if its fingerprint matches\n\
                     `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` on the Target."
                ),
            );
        }
        Login::AuthDenied => {
            return out.fail(
                "login",
                "the Target refused this machine's keys",
                &format!(
                    "check IdentityFile for `Host {alias}` and that its .pub is in ~/.ssh/authorized_keys on the Target"
                ),
            );
        }
        Login::Failed(msg) => {
            return out.fail("login", &msg, &format!("run `ssh -v {host} true` to see where it stops"));
        }
    };
    out.ok("login", &format!("host key verified for `{key_name}`, non-interactive login works"));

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
