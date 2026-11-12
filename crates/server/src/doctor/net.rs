//! Layers 1-2: what `ssh` will dial (from `ssh -G`), what that name resolves to, and whether each
//! address answers on the ssh port. Every resolved address is probed: mDNS can return a stale or
//! container-bridge address next to the real one.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tokio::net::TcpStream;
use tokio::process::Command;

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(6);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

/// The parts of the effective ssh config that decide where and how `ssh <host>` connects.
#[derive(Debug, PartialEq, Eq)]
pub struct SshTarget {
    pub hostname: String,
    pub port: u16,
    pub key_alias: Option<String>,
    /// `any`, `inet`, or `inet6`.
    pub address_family: String,
    /// `ProxyJump` or `ProxyCommand`: ssh reaches the Target through something else, so probing
    /// its address from here says nothing.
    pub proxy: Option<String>,
}

impl SshTarget {
    pub fn hostname_is_ip(&self) -> bool {
        self.hostname.parse::<IpAddr>().is_ok()
    }
}

pub async fn ssh_config(host: &str) -> Result<SshTarget> {
    let out = Command::new("ssh")
        .args(["-G", host])
        .output()
        .await
        .context("could not run `ssh -G` (is OpenSSH installed and on PATH?)")?;
    if !out.status.success() {
        bail!(
            "`ssh -G {host}` failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    parse_ssh_g(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_ssh_g(out: &str) -> Result<SshTarget> {
    let mut hostname = None;
    let mut port = 22;
    let mut key_alias = None;
    let mut address_family = "any".to_owned();
    let mut proxy = None;
    for line in out.lines() {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        match key {
            "hostname" => hostname = Some(value.to_owned()),
            "port" => port = value.parse().context("ssh -G printed a bad port")?,
            "hostkeyalias" if value != "none" => key_alias = Some(value.to_owned()),
            "addressfamily" => address_family = value.to_owned(),
            "proxyjump" | "proxycommand" if value != "none" => {
                proxy = Some(format!("{key} {value}"));
            }
            _ => {}
        }
    }
    Ok(SshTarget {
        hostname: hostname.context("ssh -G printed no hostname")?,
        port,
        key_alias,
        address_family,
        proxy,
    })
}

/// Resolve with the system resolver (so `.local` goes through nss-mdns, as it does for ssh).
pub async fn resolve(target: &SshTarget) -> Result<Vec<SocketAddr>> {
    let lookup = tokio::net::lookup_host((target.hostname.as_str(), target.port));
    let addrs: Vec<SocketAddr> = tokio::time::timeout(RESOLVE_TIMEOUT, lookup)
        .await
        .map_err(|_| anyhow::anyhow!("timed out after {}s", RESOLVE_TIMEOUT.as_secs()))??
        .collect();
    let mut seen = Vec::new();
    for a in addrs {
        if !seen.contains(&a) {
            seen.push(a);
        }
    }
    Ok(seen)
}

/// Whether ssh would even try this address, given `AddressFamily`.
pub fn family_allows(family: &str, addr: &SocketAddr) -> bool {
    match family {
        "inet" => addr.is_ipv4(),
        "inet6" => addr.is_ipv6(),
        _ => true,
    }
}

/// A link-local IPv6 address with no interface scope cannot be dialed.
pub fn unscoped_link_local(addr: &SocketAddr) -> bool {
    matches!(addr, SocketAddr::V6(v6) if v6.ip().is_unicast_link_local() && v6.scope_id() == 0)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    Open,
    /// EHOSTUNREACH/ENETUNREACH: no ARP/ND answer or no route. The host is not on the link.
    NoRoute,
    /// Host up, nothing on the port.
    Refused,
    /// Packets vanish: firewall drop, or the host is asleep.
    Timeout,
    Other(String),
}

impl Reach {
    pub fn explain(&self) -> String {
        match self {
            Reach::Open => "ssh port open".into(),
            Reach::NoRoute => {
                "no route to host: nothing answers on the link at this address".into()
            }
            Reach::Refused => "connection refused: the host is up but sshd is not listening".into(),
            Reach::Timeout => format!(
                "no answer in {}s: a firewall drops the port, or the host is asleep",
                CONNECT_TIMEOUT.as_secs()
            ),
            Reach::Other(e) => e.clone(),
        }
    }
}

pub async fn probe(addr: SocketAddr) -> Reach {
    match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
        Err(_) => Reach::Timeout,
        Ok(Ok(_)) => Reach::Open,
        Ok(Err(e)) => classify(&e),
    }
}

pub fn classify(e: &io::Error) -> Reach {
    match e.kind() {
        io::ErrorKind::ConnectionRefused => Reach::Refused,
        io::ErrorKind::HostUnreachable | io::ErrorKind::NetworkUnreachable => Reach::NoRoute,
        io::ErrorKind::TimedOut => Reach::Timeout,
        _ => Reach::Other(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddrV6};

    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn parses_effective_ssh_config() {
        let t = parse_ssh_g(
            "user raja\nhostname 192.168.0.107\nport 22\naddressfamily inet\nhostkeyalias fedora-kde\n",
        )
        .unwrap();
        assert_eq!(t.hostname, "192.168.0.107");
        assert_eq!(t.key_alias.as_deref(), Some("fedora-kde"));
        assert_eq!(t.address_family, "inet");
        assert!(t.hostname_is_ip());

        let plain = parse_ssh_g("hostname fedora.local\nport 2222\naddressfamily any\n").unwrap();
        assert_eq!(plain.port, 2222);
        assert_eq!(plain.key_alias, None);
        assert!(!plain.hostname_is_ip());
        assert_eq!(plain.proxy, None);
        assert!(parse_ssh_g("port 22\n").is_err());

        let jumped = parse_ssh_g("hostname 10.0.0.5\nport 22\nproxyjump bastion\n").unwrap();
        assert_eq!(jumped.proxy.as_deref(), Some("proxyjump bastion"));
        let none = parse_ssh_g("hostname h\nport 22\nproxycommand none\n").unwrap();
        assert_eq!(none.proxy, None);
    }

    #[test]
    fn address_family_and_link_local_filters() {
        let v4: SocketAddr = (Ipv4Addr::new(192, 168, 0, 107), 22).into();
        let ll: SocketAddr =
            SocketAddrV6::new("fe80::dfba:de60:4e66:fca9".parse().unwrap(), 22, 0, 0).into();
        let ll_scoped: SocketAddr =
            SocketAddrV6::new("fe80::dfba:de60:4e66:fca9".parse().unwrap(), 22, 0, 5).into();
        assert!(family_allows("inet", &v4) && !family_allows("inet", &ll));
        assert!(family_allows("any", &ll));
        assert!(unscoped_link_local(&ll));
        assert!(!unscoped_link_local(&ll_scoped) && !unscoped_link_local(&v4));
    }

    #[test]
    fn connect_errors_map_to_layers() {
        use io::ErrorKind::*;
        assert_eq!(classify(&io::Error::from(HostUnreachable)), Reach::NoRoute);
        assert_eq!(
            classify(&io::Error::from(NetworkUnreachable)),
            Reach::NoRoute
        );
        assert_eq!(
            classify(&io::Error::from(ConnectionRefused)),
            Reach::Refused
        );
        assert_eq!(classify(&io::Error::from(TimedOut)), Reach::Timeout);
    }

    #[tokio::test]
    async fn probe_tells_open_from_refused() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = l.local_addr().unwrap();
        assert_eq!(probe(addr).await, Reach::Open);
        // Bound but not listening: refused, and no parallel test can take the port meanwhile.
        let held = tokio::net::TcpSocket::new_v4().unwrap();
        held.bind((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
        assert_eq!(probe(held.local_addr().unwrap()).await, Reach::Refused);
    }
}
