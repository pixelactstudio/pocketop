use std::path::Path;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

use crate::{Error, Period, section};

/// The page in the browser, `pocketop web`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Web {
    /// The port of the page on this computer. Without it, 7678.
    pub port: Option<u16>,
    /// The HTTPS port in the tailnet. Without it, the one after that of the page.
    pub tailscale_port: Option<u16>,
    /// Open the page in the browser.
    pub open: bool,
    /// How long a sign-in with a link works. `None`, written `never`, gives it no end.
    #[serde(deserialize_with = "or_never")]
    pub sign_in_lasts: Option<Period>,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            port: None,
            tailscale_port: None,
            open: true,
            sign_in_lasts: None,
        }
    }
}

fn or_never<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Period>, D::Error> {
    let text = String::deserialize(from)?;
    if text == "never" {
        return Ok(None);
    }
    let wrong = |_| {
        D::Error::custom(format!(
            "`{text}` is no time such as `30d`, and not `never`"
        ))
    };
    text.parse().map(Some).map_err(wrong)
}

#[derive(Deserialize)]
struct OnlyWeb {
    web: Option<Web>,
}

impl Web {
    /// The settings of the current user, or those of the system when the user has none.
    pub fn load() -> Result<Self, Error> {
        section::load(Self::parse)
    }

    /// The settings in the file of the system.
    pub fn load_from(path: &Path) -> Result<Self, Error> {
        section::load_from(path, Self::parse)
    }

    /// Reads only the `[web]` section.
    fn parse(text: &str) -> Result<Option<Self>, Error> {
        section::parse(text, |file: OnlyWeb| file.web, Self::check)
    }

    pub(crate) fn check(&self, problems: &mut Vec<String>) {
        if self.port == Some(0) {
            problems.push("web.port must not be 0".into());
        }
        if self.tailscale_port == Some(0) {
            problems.push("web.tailscale_port must not be 0".into());
        }
        if self.port.is_some() && self.port == self.tailscale_port {
            problems.push("web.tailscale_port must not be the same as web.port".into());
        }
        if self
            .sign_in_lasts
            .is_some_and(|time| time.millis() < 60_000)
        {
            problems.push("web.sign_in_lasts must be `never` or at least 1m".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs, process};

    use super::*;
    use crate::{Config, TEMPLATE};

    #[test]
    fn mistakes_are_named() {
        for (text, expected) in [
            ("port = 0", "web.port must not be 0"),
            ("tailscale_port = 0", "web.tailscale_port must not be 0"),
            ("port = 9000\ntailscale_port = 9000", "not be the same"),
            ("port = 70000", "70000"),
            ("open = \"no\"", "open"),
            ("sign_in_lasts = \"59s\"", "`never` or at least 1m"),
            (
                "sign_in_lasts = \"soon\"",
                "`soon` is no time such as `30d`",
            ),
            ("sign_in_lasts = \"Never\"", "not `never`"),
            ("prot = 9000", "prot"),
        ] {
            let text = format!("[web]\n{text}");
            for error in [
                Config::parse(&text).unwrap_err(),
                Web::parse(&text).unwrap_err(),
            ] {
                let error = error.to_string();
                assert!(error.contains(expected), "{text}: {error}");
            }
        }
    }

    #[test]
    fn reads_what_is_written() {
        let web = |text: &str| Web::parse(&format!("[web]\n{text}")).unwrap().unwrap();
        assert_eq!(web(""), Web::default());
        assert_eq!(web("sign_in_lasts = \"never\""), Web::default());
        let written =
            web("port = 9000\ntailscale_port = 443\nopen = false\nsign_in_lasts = \"1m\"");
        assert_eq!(
            written,
            Web {
                port: Some(9000),
                tailscale_port: Some(443),
                open: false,
                sign_in_lasts: Some(Period::seconds(60)),
            }
        );
        assert_eq!(
            web("sign_in_lasts = \"30d\"").sign_in_lasts,
            Some(Period::days(30))
        );
        // The ports that the template only shows.
        let template = TEMPLATE
            .replace("# port = 7678", "port = 7678")
            .replace("# tailscale_port", "tailscale_port");
        let config = Config::parse(&template).unwrap();
        assert_eq!(
            (config.web.port, config.web.tailscale_port),
            (Some(7678), Some(7679))
        );
    }

    #[test]
    fn the_file_of_the_user_goes_first() {
        let folder = env::temp_dir().join(format!("pocketop-config-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (own, system) = (folder.join("own.toml"), folder.join("system.toml"));
        let load = |own: &PathBuf| section::first(Some(own), &system, Web::parse);
        let port = |own: &PathBuf| load(own).unwrap().port;

        assert_eq!(load(&own).unwrap(), Web::default(), "there is no file");
        fs::write(&system, "[web]\nport = 1000\nopen = false").unwrap();
        assert_eq!(port(&own), Some(1000));
        // Without the section, the file of the user says nothing about it.
        fs::write(&own, "[ui]\ntheme = \"light\"").unwrap();
        assert_eq!(port(&own), Some(1000));
        // With it, it replaces that of the system as a whole.
        fs::write(&own, "[web]\nport = 2000").unwrap();
        assert_eq!(
            load(&own).unwrap(),
            Web {
                port: Some(2000),
                ..Web::default()
            }
        );
        for wrong in ["[web]\nport = 0", "[web"] {
            fs::write(&own, wrong).unwrap();
            let error = load(&own).unwrap_err().to_string();
            assert!(error.contains(own.to_str().unwrap()), "{error}");
        }
        // A file that is there and cannot be read: a folder in its place.
        fs::remove_file(&own).unwrap();
        fs::create_dir(&own).unwrap();
        let error = load(&own).unwrap_err().to_string();
        assert!(error.starts_with("cannot read "), "{error}");
        assert_eq!(Web::load_from(&system).unwrap().port, Some(1000));
        fs::remove_dir_all(&folder).unwrap();
    }
}
