use serde::Deserialize;

/// The terminal interface.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    pub theme: String,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
        }
    }
}

impl Ui {
    pub(crate) fn check(&self, _problems: &mut Vec<String>) {}
}
