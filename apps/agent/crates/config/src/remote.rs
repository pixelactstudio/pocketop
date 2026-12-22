use std::net::IpAddr;

use serde::Deserialize;

/// Access from paired devices. Off until enabled.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Remote {
    pub enabled: bool,
    /// `tailscale`, `lan`, or the name of an interface. The agent never listens on all of them.
    pub interface: String,
    pub port: u16,
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            enabled: false,
            interface: "tailscale".into(),
            port: 7677,
        }
    }
}

impl Remote {
    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        if self.port == 0 {
            problems.push("remote.port must not be 0".into());
        }
        // Someone who writes `0.0.0.0` wants to listen everywhere, which does not exist here.
        if self.interface.trim().is_empty() || self.interface.parse::<IpAddr>().is_ok() {
            problems.push(
                "remote.interface must be `tailscale`, `lan` or the name of an interface, not an \
                 address"
                    .into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_an_interface_and_no_address() {
        let problems = |interface: &str| {
            let mut problems = Vec::new();
            let remote = Remote {
                interface: interface.into(),
                ..Remote::default()
            };
            remote.check(&mut problems);
            problems.len()
        };
        for good in ["tailscale", "lan", "eth0", "Ethernet 2"] {
            assert_eq!(problems(good), 0, "{good}");
        }
        for wrong in ["", " ", "0.0.0.0", "::", "192.168.1.5"] {
            assert_eq!(problems(wrong), 1, "{wrong}");
        }
    }
}
