use serde::Deserialize;

/// Usage data and crash reports. When missing, whoever uses the machine decides, or the country.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Telemetry {
    pub usage: Option<bool>,
    pub crashes: Option<bool>,
}
