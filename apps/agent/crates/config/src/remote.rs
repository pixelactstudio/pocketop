use std::net::IpAddr;

use serde::Deserialize;

use crate::values::set;
use crate::{Config, Error};

/// Access from paired devices. With `auto`, no port is open until one is paired.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Remote {
    pub enabled: bool,
    /// `auto` for the networks that were chosen when pairing, `tailscale`, `lan`, or the name of an
    /// interface. The agent never listens on all of them.
    pub interface: String,
    pub port: u16,
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            enabled: true,
            interface: Self::AUTO.into(),
            port: 7677,
        }
    }
}

impl Remote {
    pub const AUTO: &str = "auto";

    /// The text of a config file, with access turned on. The rest stays as it is, except for the
    /// interface that older versions wrote into every file, which nobody chose.
    pub fn turned_on(text: &str) -> Result<String, Error> {
        let before = Config::parse(text)?;
        let mut expected = before.clone();
        expected.remote.enabled = true;
        let mut text = set(text, "remote", "enabled", "true")?;
        if before.remote.interface == "tailscale" {
            expected.remote.interface = Self::AUTO.into();
            text = set(&text, "remote", "interface", "\"auto\"")?;
        }
        // TOML has more ways to write a section than `set` knows.
        match Config::parse(&text) {
            Ok(config) if config == expected => Ok(text),
            _ => Err(Error::Invalid(
                "the section remote is written in a way that only you can change. Put this into \
                 it: enabled = true"
                    .into(),
            )),
        }
    }

    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        if self.port == 0 {
            problems.push("remote.port must not be 0".into());
        }
        // Someone who writes `0.0.0.0` wants to listen everywhere, which does not exist here.
        if self.interface.trim().is_empty() || self.interface.parse::<IpAddr>().is_ok() {
            problems.push(
                "remote.interface must be `auto`, `tailscale`, `lan` or the name of an interface, \
                 not an address"
                    .into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_on_and_keeps_the_rest() {
        for (before, after) in [
            ("", "[remote]\nenabled = true\n"),
            (
                // What older versions wrote.
                "[remote]\n# Access.\nenabled = false\ninterface = \"tailscale\" # or lan\nport = 7677\n",
                "[remote]\n# Access.\nenabled = true\ninterface = \"auto\" # or lan\nport = 7677\n",
            ),
            (
                "[remote]\nenabled=false\ninterface = \"wg0\"\n",
                "[remote]\nenabled=true\ninterface = \"wg0\"\n",
            ),
            (
                "[remote]\nport = 7000\n",
                "[remote]\nenabled = true\nport = 7000\n",
            ),
        ] {
            assert_eq!(Remote::turned_on(before).unwrap(), after, "{before}");
        }
        for text in ["remote = { port = 7000 }", "[remote", "[sampling]\nx = 1"] {
            assert!(Remote::turned_on(text).is_err(), "{text}");
        }
    }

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
        for good in ["auto", "tailscale", "lan", "eth0", "Ethernet 2"] {
            assert_eq!(problems(good), 0, "{good}");
        }
        for wrong in ["", " ", "0.0.0.0", "::", "192.168.1.5"] {
            assert_eq!(problems(wrong), 1, "{wrong}");
        }
    }
}
