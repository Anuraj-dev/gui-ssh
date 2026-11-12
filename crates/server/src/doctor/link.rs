//! The link-layer verdict: given what each dialable address answered, is the Target reachable,
//! and if not, what is the likeliest fix. Pure, so every branch is tested without a network.

use super::net::{Reach, SshTarget};

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// At least one address answers. `some_dead`: a `.local` name also resolved to addresses that
    /// do not, so ssh may pick a dead one first.
    Reachable {
        some_dead: bool,
    },
    Unreachable {
        fix: String,
    },
}

/// `probed` holds only the addresses ssh would actually dial (after `AddressFamily` and the
/// unscoped link-local filter).
pub fn verdict(probed: &[Reach], target: &SshTarget) -> Verdict {
    if probed.is_empty() {
        return Verdict::Unreachable {
            fix: "no resolved address is one ssh would dial: check AddressFamily for this Host"
                .into(),
        };
    }
    let open = probed.iter().filter(|r| **r == Reach::Open).count();
    if open > 0 {
        return Verdict::Reachable {
            some_dead: open < probed.len() && target.hostname.ends_with(".local"),
        };
    }
    if probed.iter().all(|r| *r == Reach::Refused) {
        return Verdict::Unreachable {
            fix: format!(
                "The Target is up but nothing listens on port {}. On the Target: sudo systemctl enable --now sshd\n\
                 (or check the Port in ~/.ssh/config matches sshd's).",
                target.port
            ),
        };
    }
    let mut fix = String::new();
    if probed.contains(&Reach::NoRoute) {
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
        fix.push_str(
            "Wake the Target (any input), and check it is on the same network or on Tailscale.",
        );
    }
    Verdict::Unreachable { fix }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(hostname: &str) -> SshTarget {
        SshTarget {
            hostname: hostname.into(),
            port: 22,
            key_alias: None,
            address_family: "inet".into(),
            proxy: None,
        }
    }

    fn fix(v: Verdict) -> String {
        match v {
            Verdict::Unreachable { fix } => fix,
            other => panic!("expected unreachable, got {other:?}"),
        }
    }

    #[test]
    fn one_open_address_is_enough_and_dead_siblings_warn_only_for_mdns() {
        let mixed = [Reach::Timeout, Reach::Open];
        assert_eq!(
            verdict(&mixed, &target("fedora.local")),
            Verdict::Reachable { some_dead: true }
        );
        assert_eq!(
            verdict(&mixed, &target("fedora.example")),
            Verdict::Reachable { some_dead: false }
        );
        // Only probed addresses count: a filtered IPv6 address is not "dead".
        assert_eq!(
            verdict(&[Reach::Open], &target("fedora.local")),
            Verdict::Reachable { some_dead: false }
        );
    }

    #[test]
    fn all_refused_points_at_sshd_not_the_network() {
        let f = fix(verdict(
            &[Reach::Refused, Reach::Refused],
            &target("192.168.0.107"),
        ));
        assert!(f.contains("systemctl enable --now sshd"), "{f}");
        assert!(!f.contains("power_save"), "{f}");
    }

    #[test]
    fn no_route_points_at_power_save_and_dhcp_for_a_fixed_ip() {
        let f = fix(verdict(&[Reach::NoRoute], &target("192.168.0.107")));
        assert!(f.contains("power_save off") && f.contains("DHCP"), "{f}");
        let named = fix(verdict(&[Reach::Timeout], &target("fedora.local")));
        assert!(
            !named.contains("power_save") && named.contains("Wake the Target"),
            "{named}"
        );
    }

    #[test]
    fn nothing_dialable_is_a_config_problem() {
        assert!(fix(verdict(&[], &target("fedora.local"))).contains("AddressFamily"));
    }
}
