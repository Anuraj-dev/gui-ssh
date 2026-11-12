//! Target readiness outside gui-ssh itself: the install, sshd, Wi-Fi power save, and what avahi
//! publishes. Each of these has made a working Target unreachable in practice:
//! - Wi-Fi power save drops unicast and ARP replies, so the Target goes "No route to host" while
//!   mDNS (multicast) still answers.
//! - avahi publishes every interface by default, so with Docker bridges up `<host>.local` can
//!   resolve to a container bridge address that no other machine can reach.
//!
//! One POSIX `sh` script gathers the facts, so `install` runs it locally and `doctor` runs it over
//! ssh. Nothing here changes the host: fixes that need root are printed for the user to run.

use std::process::Command;

use anyhow::{Context, Result, bail};

/// No single quotes anywhere: `doctor` wraps it in `sh -c '...'` for the remote login shell.
pub const PROBE_SCRIPT: &str = "export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}; \
[ -x \"$HOME/.local/bin/gui-ssh\" ] && echo bin=yes || echo bin=no; \
[ -f \"${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/gui-ssh.service\" ] && echo unit=yes || echo unit=no; \
echo active=$(systemctl --user is-active gui-ssh.service 2>/dev/null); \
if systemctl is-active -q sshd.service 2>/dev/null || systemctl is-active -q ssh.service 2>/dev/null; \
then echo sshd=active; else echo sshd=inactive; fi; \
echo avahi=$(systemctl is-active avahi-daemon.service 2>/dev/null); \
grep -Eq \"^[[:space:]]*(allow|deny)-interfaces[[:space:]]*=[[:space:]]*[^[:space:]]\" /etc/avahi/avahi-daemon.conf 2>/dev/null \
&& echo avahi_restricted=yes; \
for i in /sys/class/net/docker* /sys/class/net/br-* /sys/class/net/virbr* /sys/class/net/podman*; do \
[ -e \"$i\" ] && echo bridges=yes && break; done; \
set -- $(ip route show default 2>/dev/null); [ \"$4\" = dev ] && echo lan=$5; \
command -v nmcli >/dev/null 2>&1 && nmcli -t -f TYPE,DEVICE,UUID connection show --active 2>/dev/null | \
while IFS=: read -r type dev uuid; do [ \"$type\" = 802-11-wireless ] && \
echo wifi=$dev $uuid $(nmcli -g 802-11-wireless.powersave connection show $uuid 2>/dev/null); done; \
true";

/// What `PROBE_SCRIPT` reported. Missing lines stay `None`/empty rather than guessing.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub bin: Option<bool>,
    pub unit: Option<bool>,
    /// `systemctl --user is-active gui-ssh.service` output, e.g. `active`, `inactive`.
    pub active: Option<String>,
    pub sshd: Option<bool>,
    pub avahi_active: bool,
    /// avahi has an `allow-interfaces` or `deny-interfaces` list; without one it publishes every
    /// interface.
    pub avahi_restricted: bool,
    pub bridges: bool,
    /// Interface of the default route.
    pub lan: Option<String>,
    pub wifi: Vec<Wifi>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Wifi {
    pub device: String,
    pub uuid: String,
    /// NetworkManager's `802-11-wireless.powersave`: `default`, `ignore`, `disable`, `enable`.
    pub powersave: String,
}

impl Wifi {
    /// Only an explicit `disable` is safe: `default` follows NetworkManager's global setting,
    /// which is power save on for most distributions.
    pub fn power_save_off(&self) -> bool {
        matches!(self.powersave.as_str(), "disable" | "2")
    }

    pub fn fix(&self) -> String {
        format!(
            "sudo nmcli connection modify {} 802-11-wireless.powersave 2   # persists\n\
             sudo iw dev {} set power_save off   # applies now without dropping Wi-Fi",
            self.uuid, self.device
        )
    }
}

impl Report {
    /// avahi answers `<host>.local` with container bridge addresses too.
    pub fn avahi_leaks_bridges(&self) -> bool {
        self.avahi_active && self.bridges && !self.avahi_restricted
    }

    pub fn avahi_fix(&self) -> String {
        let lan = self.lan.as_deref().unwrap_or("<LAN interface>");
        format!(
            "sudo sed -i 's/^#\\?[[:space:]]*allow-interfaces[[:space:]]*=.*/allow-interfaces={lan}/' /etc/avahi/avahi-daemon.conf\n\
             sudo systemctl restart avahi-daemon\n\
             ({lan} carries the default route; if that is a VPN, use the interface on the shared LAN instead)"
        )
    }

    /// Human-readable problems with their fixes, in the order a user should address them.
    pub fn warnings(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if self.sshd == Some(false) {
            out.push((
                "sshd is not running: nothing can reach this machine over ssh".into(),
                "sudo systemctl enable --now sshd".into(),
            ));
        }
        for w in self.wifi.iter().filter(|w| !w.power_save_off()) {
            out.push((
                format!(
                    "Wi-Fi power save is `{}` on {}: the link stalls and can stop answering ARP (\"No route to host\")",
                    w.powersave, w.device
                ),
                w.fix(),
            ));
        }
        if self.avahi_leaks_bridges() {
            out.push((
                "avahi publishes container bridge addresses: `<host>.local` can resolve to an address other machines cannot reach".into(),
                self.avahi_fix(),
            ));
        }
        out
    }
}

/// An interface name or NetworkManager UUID, as printed into a suggested command.
fn safe_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'@'))
}

pub fn parse(stdout: &str) -> Report {
    let mut r = Report::default();
    for line in stdout.lines().map(str::trim) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key {
            "bin" => r.bin = Some(value == "yes"),
            "unit" => r.unit = Some(value == "yes"),
            "active" if !value.is_empty() => r.active = Some(value.to_owned()),
            "sshd" => r.sshd = Some(value == "active"),
            "avahi" => r.avahi_active = value == "active",
            "avahi_restricted" => r.avahi_restricted = value == "yes",
            "bridges" => r.bridges = value == "yes",
            "lan" if safe_token(value) => r.lan = Some(value.to_owned()),
            "wifi" => {
                let mut parts = value.split_whitespace();
                if let (Some(device), Some(uuid)) = (parts.next(), parts.next())
                    && safe_token(device)
                    && safe_token(uuid)
                {
                    r.wifi.push(Wifi {
                        device: device.to_owned(),
                        uuid: uuid.to_owned(),
                        powersave: parts.next().unwrap_or("unknown").to_owned(),
                    });
                }
            }
            _ => {}
        }
    }
    r
}

/// Run the probe on this machine (used by `install`).
pub fn run_local() -> Result<Report> {
    let out = Command::new("sh")
        .args(["-c", PROBE_SCRIPT])
        .output()
        .context("run the host probe with sh")?;
    if !out.status.success() {
        bail!(
            "host probe exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEDORA: &str = "bin=yes\nunit=yes\nactive=inactive\nsshd=active\navahi=active\n\
        bridges=yes\nlan=wlo1\n\
        wifi=wlo1 0b7c4a6e-1f2d-4c1e-9a7b-2f1e3d4c5b6a default\n";

    #[test]
    fn script_has_no_single_quotes_so_it_survives_remote_quoting() {
        assert!(!PROBE_SCRIPT.contains('\''));
    }

    #[test]
    fn parses_the_fedora_target_and_flags_both_link_problems() {
        let r = parse(FEDORA);
        assert_eq!(r.bin, Some(true));
        assert_eq!(r.active.as_deref(), Some("inactive"));
        assert_eq!(r.lan.as_deref(), Some("wlo1"));
        assert_eq!(r.wifi.len(), 1);
        assert!(!r.wifi[0].power_save_off(), "`default` is not off");
        assert!(r.avahi_leaks_bridges());
        let w = r.warnings();
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].1.contains("802-11-wireless.powersave 2") && w[0].1.contains("iw dev wlo1"));
        assert!(w[1].1.contains("allow-interfaces=wlo1"), "{}", w[1].1);
    }

    #[test]
    fn a_fixed_host_has_no_warnings() {
        let fixed = format!("{FEDORA}avahi_restricted=yes\n").replace(" default\n", " disable\n");
        assert!(parse(&fixed).warnings().is_empty());
        // No bridges: avahi publishing everything is harmless.
        let plain = FEDORA
            .replace("bridges=yes\n", "")
            .replace(" default\n", " disable\n");
        assert!(parse(&plain).warnings().is_empty());
    }

    #[test]
    fn sshd_down_is_reported_first() {
        let r = parse(&FEDORA.replace("sshd=active", "sshd=inactive"));
        assert!(r.warnings()[0].0.contains("sshd"));
    }

    #[test]
    fn values_printed_into_commands_must_be_plain_tokens() {
        let r = parse("lan=wlo1;rm -rf ~\nwifi=wlo1 $(evil) default\nwifi=wl0\n");
        assert_eq!(r.lan, None);
        assert!(r.wifi.is_empty());
    }

    #[test]
    fn local_probe_runs_and_reports_sshd_state() {
        // Whatever this machine is, the script must exit 0 and report the sshd line.
        assert!(run_local().unwrap().sshd.is_some());
    }
}
