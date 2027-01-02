//! What Bazarr holds in its settings: the providers it uses and the profile each title gets.

use lemonfiber_ports::service::Failure;
use serde::Deserialize;
use serde_json::Value;

use crate::bazarr::{Bazarr, SETTINGS};

#[derive(Deserialize, Default)]
struct Defaults {
    #[serde(default)]
    general: General,
}

#[derive(Deserialize, Default)]
/// The general part of them.
pub(super) struct General {
    #[serde(default)]
    pub(super) enabled_providers: Vec<String>,
    #[serde(flatten)]
    rest: serde_json::Map<String, Value>,
}

impl General {
    /// The default profile Bazarr gives what it files under `kind`, where it gives one.
    pub(super) fn default_of(&self, kind: &str) -> Option<i64> {
        let enabled = self
            .rest
            .get(&format!("{kind}_default_enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let profile = self.rest.get(&format!("{kind}_default_profile"))?;
        if enabled {
            profile_id(profile)
        } else {
            None
        }
    }
}

fn profile_id(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

impl Bazarr {
    pub(super) async fn defaults(&self) -> Result<General, Failure> {
        let held: Defaults = self
            .read(SETTINGS, "the subtitle finder's settings could not be read")
            .await?;
        Ok(held.general)
    }
}

#[cfg(test)]
mod tests;
