//! The languages Bazarr seeks: one profile holding the household's, the default of every title
//! and assigned to each it holds.

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Failure, SubtitleLanguages};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{codes, iso, query, Listed, Movie, FALSE, MOVIES, WHOLE};
use crate::bazarr::{Bazarr, SETTINGS};

/// What Bazarr's settings for series are named with, in its own spelling.
const SERIES_SETTING: &str = concat!("seri", "e");

/// What Bazarr's settings for films are named with.
const FILMS_SETTING: &str = "movie";

/// The name of the language profile the household's languages are written into.
pub const HOUSEHOLD: &str = "lemonfiber household";

const PROFILES: &str = "/api/system/languages/profiles";
const LANGUAGES: &str = "/api/system/languages";
const SERIES: &str = "/api/series";

#[derive(Deserialize)]
struct Offered {
    code2: String,
    #[serde(default)]
    enabled: bool,
}

#[derive(Deserialize)]
struct Profile {
    #[serde(rename = "profileId")]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    items: Vec<Wanted>,
}

#[derive(Deserialize)]
struct Wanted {
    language: String,
}

#[derive(Deserialize)]
struct Series {
    #[serde(rename = "sonarrSeriesId")]
    id: i64,
}

/// The profile of the household's languages `codes`, in their order, as Bazarr holds one.
fn household(id: i64, codes: &[String]) -> Value {
    json!({
        "profileId": id,
        "name": HOUSEHOLD,
        "cutoff": null,
        "items": codes.iter().zip(1..).map(|(code, at): (&String, i64)| json!({
            "id": at,
            "language": code,
            "audio_exclude": FALSE,
            "audio_only_include": FALSE,
            "hi": FALSE,
            "forced": FALSE,
        })).collect::<Vec<Value>>(),
        "mustContain": [],
        "mustNotContain": [],
        "originalFormat": null,
        "tag": null,
    })
}

impl Bazarr {
    async fn profiles(&self) -> Result<Vec<Value>, Failure> {
        self.read(
            PROFILES,
            "the subtitle finder's language profiles could not be read",
        )
        .await
    }

    fn typed(&self, profiles: &[Value]) -> Result<Vec<Profile>, Failure> {
        serde_json::from_value(Value::Array(profiles.to_vec())).map_err(|_| {
            self.endpoint.refused_itself(
                "the subtitle finder's language profiles are not in the shape expected",
            )
        })
    }

    /// Seek exactly `languages`, in their order; the languages sought before.
    pub(super) async fn seek(
        &self,
        languages: &SubtitleLanguages,
    ) -> Result<SubtitleLanguages, Failure> {
        let before = self.sought().await?;
        let offered: Vec<Offered> = self
            .read(
                LANGUAGES,
                "the subtitle finder's languages could not be read",
            )
            .await?;
        if let Some(unknown) = languages
            .codes
            .iter()
            .find(|code| !iso(code) || !offered.iter().any(|one| &one.code2 == *code))
        {
            return Err(self
                .endpoint
                .refused(&format!("the subtitle finder offers no language {unknown}")));
        }
        let mut profiles = self.profiles().await?;
        let typed = self.typed(&profiles)?;
        let id = typed
            .iter()
            .find(|profile| profile.name == HOUSEHOLD)
            .map_or_else(
                || typed.iter().map(|profile| profile.id).max().unwrap_or(0) + 1,
                |profile| profile.id,
            );
        profiles.retain(|profile| profile.get("profileId").and_then(Value::as_i64) != Some(id));
        profiles.push(household(id, &languages.codes));
        let mut enabled: Vec<String> = offered
            .into_iter()
            .filter(|one| one.enabled)
            .map(|one| one.code2)
            .collect();
        for code in &languages.codes {
            if !enabled.contains(code) {
                enabled.push(code.clone());
            }
        }
        let id = id.to_string();
        let series_enabled = format!("settings-general-{SERIES_SETTING}_default_enabled");
        let series_profile = format!("settings-general-{SERIES_SETTING}_default_profile");
        let films_enabled = format!("settings-general-{FILMS_SETTING}_default_enabled");
        let films_profile = format!("settings-general-{FILMS_SETTING}_default_profile");
        let mut fields: Vec<(&str, String)> = enabled
            .into_iter()
            .map(|code| ("languages-enabled", code))
            .collect();
        fields.extend([
            ("languages-profiles", Value::Array(profiles).to_string()),
            (series_enabled.as_str(), "true".to_owned()),
            (series_profile.as_str(), id.clone()),
            (films_enabled.as_str(), "true".to_owned()),
            (films_profile.as_str(), id.clone()),
        ]);
        self.write(Method::Post, SETTINGS, &fields).await?;

        let series: Listed<Series> = self
            .read(
                &query(SERIES, &WHOLE),
                "the subtitle finder's series could not be read",
            )
            .await?;
        if !series.data.is_empty() {
            let assigned: Vec<(&str, String)> = series
                .data
                .iter()
                .flat_map(|one| [("seriesid", one.id.to_string()), ("profileid", id.clone())])
                .collect();
            self.write(Method::Post, SERIES, &assigned).await?;
        }
        let movies: Listed<Movie> = self
            .read(
                &query(MOVIES, &WHOLE),
                "the subtitle finder's films could not be read",
            )
            .await?;
        if !movies.data.is_empty() {
            let assigned: Vec<(&str, String)> = movies
                .data
                .iter()
                .flat_map(|one| [("radarrid", one.id.to_string()), ("profileid", id.clone())])
                .collect();
            self.write(Method::Post, MOVIES, &assigned).await?;
        }
        Ok(before)
    }

    /// The languages sought now, in their order.
    pub(super) async fn sought(&self) -> Result<SubtitleLanguages, Failure> {
        let general = self.defaults().await?;
        let chosen = general
            .default_of(SERIES_SETTING)
            .or_else(|| general.default_of(FILMS_SETTING));
        let Some(chosen) = chosen else {
            return Ok(SubtitleLanguages::default());
        };
        let profiles = self.profiles().await?;
        let typed = self.typed(&profiles)?;
        Ok(SubtitleLanguages {
            codes: typed
                .into_iter()
                .find(|profile| profile.id == chosen)
                .map(|profile| codes(profile.items.into_iter().map(|item| item.language)))
                .unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests;
