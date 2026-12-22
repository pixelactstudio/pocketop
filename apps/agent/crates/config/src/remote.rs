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
        if self.interface.trim().is_empty() {
            problems.push("remote.interface must name an interface".into());
        }
    }
}
