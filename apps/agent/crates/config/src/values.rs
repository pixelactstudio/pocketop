use std::str::FromStr;
use std::time::Duration;
use std::{env, fmt, fs};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use toml::de::DeTable;

use crate::Error;

/// A length of time, written as `30s`, `5m`, `1h`, `14d` or `1y`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Period(pub Duration);

impl Period {
    pub const fn seconds(seconds: u64) -> Self {
        Self(Duration::from_secs(seconds))
    }

    pub const fn days(days: u64) -> Self {
        Self::seconds(days * 86_400)
    }

    pub fn millis(self) -> i64 {
        self.0.as_millis() as i64
    }
}

/// A number of bytes, written as `500MB` or `2GB`. Units are powers of 1024.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Size(pub u64);

/// Splits `500MB` into the number and the unit, and multiplies.
fn number(text: &str, units: &[(&str, f64)]) -> Option<f64> {
    let text = text.trim();
    let split = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (number, unit) = text.split_at(split);
    let (_, factor) = units.iter().find(|(name, _)| *name == unit.trim())?;
    Some(number.parse::<f64>().ok()? * factor)
}

const TIMES: [(&str, f64); 6] = [
    ("ms", 1.0),
    ("s", 1e3),
    ("m", 60e3),
    ("h", 3_600e3),
    ("d", 86_400e3),
    ("y", 365.0 * 86_400e3),
];

impl FromStr for Period {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        number(text, &TIMES)
            // More would overflow the milliseconds that everything counts in.
            .filter(|millis| *millis <= 10_000.0 * 365.0 * 86_400e3)
            .map(|millis| Self(Duration::from_millis(millis as u64)))
            .ok_or_else(|| format!("`{text}` is no time such as `30s` or `5m`"))
    }
}

/// In the largest unit that gives a whole number, so it can be read back.
impl fmt::Display for Period {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let millis = self.0.as_millis();
        let units = TIMES.iter().rev();
        let fits = |(_, factor): &&(&str, f64)| {
            let factor = *factor as u128;
            millis >= factor && millis.is_multiple_of(factor)
        };
        let (unit, factor) = units
            .copied()
            .find(|unit| fits(&unit))
            .unwrap_or(("s", 1e3));
        write!(f, "{}{unit}", millis / factor as u128)
    }
}

impl<'de> Deserialize<'de> for Period {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map_err(D::Error::custom)
    }
}

const SIZES: [(&str, f64); 5] = [
    ("B", 1.0),
    ("KB", 1024.0),
    ("MB", 1_048_576.0),
    ("GB", 1_073_741_824.0),
    ("TB", 1_099_511_627_776.0),
];

impl FromStr for Size {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        number(text, &SIZES)
            .map(|bytes| Self(bytes as u64))
            .ok_or_else(|| format!("`{text}` is no size such as `500MB`"))
    }
}

/// In the largest unit that gives a whole number, so it can be read back.
impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fits = |(_, factor): &&(&str, f64)| {
            let factor = *factor as u64;
            self.0 >= factor && self.0.is_multiple_of(factor)
        };
        let (unit, factor) = SIZES.iter().rev().find(fits).unwrap_or(&SIZES[0]);
        write!(f, "{}{unit}", self.0 / *factor as u64)
    }
}

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        text.parse().map_err(D::Error::custom)
    }
}

/// A password or token: the text itself, `{ env = "NAME" }` or `{ file = "/path" }`.
///
/// `Debug` never shows it, so it cannot end up in a log by accident.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Secret {
    Text(String),
    Env { env: String },
    File { file: std::path::PathBuf },
}

impl Secret {
    /// Reads it. The error names the place, never the content.
    pub fn read(&self) -> Result<String, String> {
        match self {
            Self::Text(text) => Ok(text.clone()),
            Self::Env { env } => {
                env::var(env).map_err(|_| format!("environment variable {env} is not set"))
            }
            Self::File { file } => fs::read_to_string(file)
                .map(|text| text.trim_end().to_owned())
                .map_err(|error| format!("cannot read {}: {error}", file.display())),
        }
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => f.write_str("[secret]"),
            Self::Env { env } => write!(f, "[secret from {env}]"),
            Self::File { file } => write!(f, "[secret from {}]", file.display()),
        }
    }
}

/// Sets one value in the text of a config file, and leaves the rest as it is. It only knows sections
/// with a header of their own, so whoever calls it has to look whether the result is right.
pub fn set(text: &str, section: &str, key: &str, value: &str) -> Result<String, Error> {
    let file = DeTable::parse(text).map_err(|error| Error::Invalid(error.to_string()))?;
    let old = file.get_ref().get(section).and_then(|section| {
        let value = section.get_ref().as_table()?.get(key)?;
        Some(value.span())
    });

    let mut text = text.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let mut end = 0;
    let header = format!("[{section}]");
    let below_header = text.split_inclusive('\n').find_map(|line| {
        end += line.len();
        // Some editors of Windows begin a file with this mark.
        let code = line.trim_start_matches('\u{feff}').split('#').next()?;
        (code.trim() == header).then_some(end)
    });
    if let Some(old) = old {
        text.replace_range(old, value);
    } else if let Some(place) = below_header {
        text.insert_str(place, &format!("{key} = {value}\n"));
    } else {
        let gap = if text.is_empty() { "" } else { "\n" };
        text.push_str(&format!("{gap}{header}\n{key} = {value}\n"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct File {
        period: Option<Period>,
        size: Option<Size>,
        secret: Option<Secret>,
    }

    fn parse(text: &str) -> Result<File, toml::de::Error> {
        toml::from_str(text)
    }

    #[test]
    fn periods_and_sizes() {
        let period = |text: &str| {
            parse(&format!("period = \"{text}\""))
                .ok()
                .and_then(|file| file.period)
        };
        assert_eq!(period("90s"), Some(Period::seconds(90)));
        assert_eq!(period("1.5m"), Some(Period::seconds(90)));
        assert_eq!(period("14d"), Some(Period::days(14)));
        for wrong in ["", "5", "m", "5 minutes", "-5m", "1.2.3s", "999999999y"] {
            assert_eq!(period(wrong), None, "{wrong}");
        }
        for text in ["0s", "250ms", "90s", "10m", "2h", "14d", "1y"] {
            assert_eq!(period(text).unwrap().to_string(), text);
        }
        let file = parse("size = \"500MB\"").unwrap();
        assert_eq!(file.size, Some(Size(500 * 1024 * 1024)));
        for text in ["0B", "5B", "1500KB", "500MB", "2GB", "3TB"] {
            assert_eq!(text.parse::<Size>().unwrap().to_string(), text);
        }
        assert_eq!("1.5GB".parse::<Size>().unwrap().to_string(), "1536MB");
    }

    #[test]
    fn secrets_stay_out_of_debug_output() {
        let secret = |text: &str| parse(text).unwrap().secret.unwrap();
        let text = secret("secret = \"hunter2\"");
        assert_eq!(text.read().unwrap(), "hunter2");
        assert!(!format!("{text:?}").contains("hunter2"));
        let missing = secret("secret = { env = \"POCKETOP_NOT_SET\" }");
        assert!(missing.read().unwrap_err().contains("POCKETOP_NOT_SET"));
        assert!(parse("secret = { env = \"A\", file = \"b\" }").is_err());
    }
}
