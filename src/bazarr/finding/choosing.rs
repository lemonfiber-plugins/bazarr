//! The providers Bazarr is asked about and told to use, each as its settings and its own list of
//! them say it stands.

use std::time::SystemTime;

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    ChosenProviders, Failure, SubtitleProvider, SubtitleProviderState,
};
use lemonfiber_ports::Instant;
use serde::Deserialize;

use super::Listed;
use crate::bazarr::providers::{self, OFFERED};
use crate::bazarr::{Bazarr, SETTINGS};

const PROVIDERS: &str = "/api/providers";

#[derive(Deserialize)]
struct Throttle {
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    retry: String,
}

pub(super) fn now() -> Instant {
    Instant::of(SystemTime::now())
}

impl Bazarr {
    /// Each provider it offers, and where it stands.
    pub(super) async fn standing_of_providers(&self) -> Result<Vec<SubtitleProvider>, Failure> {
        let general = self.defaults().await?;
        let throttles: Listed<Throttle> = self
            .read(
                PROVIDERS,
                "the subtitle finder's providers could not be read",
            )
            .await?;
        let now = now();
        Ok(OFFERED
            .iter()
            .map(|one| {
                let state = if general
                    .enabled_providers
                    .iter()
                    .any(|name| name == one.name)
                {
                    throttles
                        .data
                        .iter()
                        .find(|throttle| throttle.name == one.name)
                        .map_or_else(
                            || SubtitleProviderState::Unavailable {
                                why: "Bazarr does not run it".to_owned(),
                            },
                            |throttle| providers::state(&throttle.status, &throttle.retry, now),
                        )
                } else {
                    SubtitleProviderState::Off
                };
                SubtitleProvider {
                    name: one.name.to_owned(),
                    paid: one.paid,
                    account: one.account,
                    state,
                }
            })
            .collect())
    }

    /// Use the providers `chosen` names and no other.
    pub(super) async fn choose(&self, chosen: &ChosenProviders) -> Result<(), Failure> {
        if let Some(unknown) = chosen
            .names
            .iter()
            .find(|name| providers::offered(name).is_none())
        {
            return Err(self
                .endpoint
                .refused(&format!("the subtitle finder offers no provider {unknown}")));
        }
        let field = "settings-general-enabled_providers";
        let fields: Vec<(&str, String)> = if chosen.names.is_empty() {
            vec![(field, String::new())]
        } else {
            chosen
                .names
                .iter()
                .map(|name| (field, name.clone()))
                .collect()
        };
        self.write(Method::Post, SETTINGS, &fields).await?;
        let mut held = self.defaults().await?.enabled_providers;
        let mut asked = chosen.names.clone();
        held.sort();
        held.dedup();
        asked.sort();
        asked.dedup();
        if held == asked {
            Ok(())
        } else {
            Err(self
                .endpoint
                .refused_itself("the subtitle finder does not hold the providers written"))
        }
    }
}

#[cfg(test)]
mod tests;
