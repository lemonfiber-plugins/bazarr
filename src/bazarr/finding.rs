//! Bazarr as a subtitle finder: held to the household's languages and the providers it may
//! use, and asked what it fetches, misses and placed, what was placed wrongly, and to forget
//! what it placed for a title.

use std::collections::BTreeSet;
use std::time::SystemTime;

use async_trait::async_trait;
use jiff::tz::TimeZone;
use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{
    ChosenProviders, CuratorId, EpisodeNumbers, Failure, Finding, MissingSubtitles,
    StandingSubtitle, SubtitleFlag, SubtitleFlagged, SubtitleLanguages, SubtitlePlacement,
    SubtitleProvider, SubtitleProviderState, SubtitledItem, SubtitlesFetched, UnfoundSubtitle,
    ISO_639_1,
};
use lemonfiber_ports::Instant;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use super::library::{left, recorded};
use super::providers::{self, OFFERED};
use super::Bazarr;

/// What Bazarr's settings for series are named with, in its own spelling.
const SERIES_SETTING: &str = concat!("seri", "e");

/// What Bazarr's settings for films are named with.
const FILMS_SETTING: &str = "movie";

/// The name of the language profile the household's languages are written into.
pub const HOUSEHOLD: &str = "lemonfiber household";

const PROFILES: &str = "/api/system/languages/profiles";
const LANGUAGES: &str = "/api/system/languages";
const PROVIDERS: &str = "/api/providers";
const SERIES: &str = "/api/series";
const MOVIES: &str = "/api/movies";
const EPISODES: &str = "/api/episodes";
const MOVIE_SUBTITLES: &str = "/api/movies/subtitles";
const EPISODE_SUBTITLES: &str = "/api/episodes/subtitles";
const MOVIE_HISTORY: &str = "/api/movies/history";
const EPISODE_HISTORY: &str = "/api/episodes/history";
const MOVIE_BLACKLIST: &str = "/api/movies/blacklist";
const EPISODE_BLACKLIST: &str = "/api/episodes/blacklist";
const MOVIES_WANTED: &str = "/api/movies/wanted";
const EPISODES_WANTED: &str = "/api/episodes/wanted";
const STATUS: &str = "/api/system/status";

/// Every row of a list Bazarr pages, asked in one page.
const WHOLE: [(&str, &str); 2] = [("start", "0"), ("length", "-1")];

/// How Bazarr writes a flag in a form.
const TRUE: &str = "True";
const FALSE: &str = "False";

/// Why a wanted language a fetch asked for is still missing after it.
const NONE_FOUND: &str = "Bazarr found no subtitle in it";

/// Why a title asked about is refused where Bazarr holds none of it.
const NOT_HELD: &str = "the subtitle finder holds no such title";

/// Why a flagged subtitle was left with nothing in its place.
const NONE_OTHER: &str = "Bazarr found no other subtitle in it";

/// Why a flag is refused where the file is not seen to be as Bazarr left it.
const CHANGED: &str =
    "the subtitle was changed since the finder placed it, or it cannot be told that it was not";

/// What Bazarr's history records of a subtitle a provider served it: one it downloaded, one
/// picked by hand among what the providers offered, and an upgrade.
const FETCHED: [i64; 3] = [1, 2, 3];

/// What Bazarr's history records of a subtitle it timed anew where it stands.
const SYNCED: i64 = 5;

#[derive(Deserialize)]
struct Listed<T> {
    data: Vec<T>,
}

#[derive(Deserialize, Default)]
struct Defaults {
    #[serde(default)]
    general: General,
}

#[derive(Deserialize, Default)]
struct General {
    #[serde(default)]
    enabled_providers: Vec<String>,
    #[serde(flatten)]
    rest: serde_json::Map<String, Value>,
}

impl General {
    /// The default profile Bazarr gives what it files under `kind`, where it gives one.
    fn default_of(&self, kind: &str) -> Option<i64> {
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

#[derive(Deserialize)]
struct Throttle {
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    retry: String,
}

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

#[derive(Deserialize, Clone, PartialEq, Eq)]
struct Language {
    #[serde(default)]
    code2: Option<String>,
    #[serde(default)]
    forced: Option<bool>,
    #[serde(default)]
    hi: Option<bool>,
}

#[derive(Deserialize, Clone)]
struct Subtitle {
    #[serde(default)]
    code2: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    forced: Option<bool>,
    #[serde(default)]
    hi: Option<bool>,
}

#[derive(Deserialize)]
struct Movie {
    #[serde(rename = "radarrId")]
    id: i64,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
    #[serde(default)]
    missing_subtitles: Vec<Language>,
}

#[derive(Deserialize)]
struct Episode {
    #[serde(rename = "sonarrSeriesId")]
    series: i64,
    #[serde(rename = "sonarrEpisodeId")]
    id: i64,
    season: u32,
    #[serde(rename = "episode")]
    number: u32,
    #[serde(default)]
    subtitles: Vec<Subtitle>,
    #[serde(default)]
    missing_subtitles: Vec<Language>,
}

#[derive(Deserialize)]
struct Series {
    #[serde(rename = "sonarrSeriesId")]
    id: i64,
}

#[derive(Deserialize)]
struct MovieWanted {
    #[serde(rename = "radarrId")]
    id: i64,
    #[serde(default)]
    missing_subtitles: Vec<Language>,
}

#[derive(Deserialize)]
struct EpisodeWanted {
    #[serde(rename = "sonarrSeriesId")]
    series: i64,
    episode_number: String,
    #[serde(default)]
    missing_subtitles: Vec<Language>,
}

#[derive(Deserialize)]
struct Recorded {
    #[serde(default)]
    action: Option<i64>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    subs_id: Option<String>,
    #[serde(default)]
    subtitles_path: Option<String>,
    #[serde(default, rename = "parsed_timestamp")]
    stamp: Option<String>,
}

/// One entry of Bazarr's whole history of films or of episodes, with what it is of.
#[derive(Deserialize)]
struct Entry {
    #[serde(default, rename = "radarrId")]
    film: Option<i64>,
    #[serde(default, rename = "sonarrSeriesId")]
    series: Option<i64>,
    #[serde(default)]
    episode_number: Option<String>,
    #[serde(default)]
    language: Option<Language>,
    #[serde(flatten)]
    recorded: Recorded,
}

impl Entry {
    /// The film, or the episode of a series, it is of; nothing where it does not say.
    fn item(&self) -> Option<SubtitledItem> {
        if let Some(film) = self.film {
            return Some(SubtitledItem {
                which: Kind::Movies,
                id: CuratorId::from(film),
                episode: None,
            });
        }
        Some(SubtitledItem {
            which: Kind::Tv,
            id: CuratorId::from(self.series?),
            episode: Some(episode_numbers(self.episode_number.as_deref()?)?),
        })
    }

    /// The subtitle it records Bazarr fetching, in an ISO 639-1 language, with when it did on
    /// the clock of `zone`; nothing where it records anything else or does not say.
    fn fetched(&self, zone: &TimeZone) -> Option<StandingSubtitle> {
        let recorded_here = &self.recorded;
        recorded_here
            .action
            .filter(|action| FETCHED.contains(action))?;
        let language = self.language.as_ref()?.code2.clone()?;
        Some(StandingSubtitle {
            item: self.item()?,
            placement: SubtitlePlacement {
                language: Some(language).filter(|code| iso(code))?,
                provider: recorded_here.provider.clone()?,
                file: recorded_here.subtitles_path.clone()?,
            },
            at: recorded(recorded_here.stamp.as_deref()?, zone)?,
        })
    }
}

#[derive(Deserialize)]
struct Answered<T> {
    data: T,
}

#[derive(Deserialize)]
struct Status {
    #[serde(default)]
    timezone: String,
}

/// The provider and its id of the subtitle at `path`, where Bazarr's history, newest first,
/// says Bazarr fetched the file that is there: none where what it last did there, beside
/// timing it anew, is no fetch, as where a person uploaded their own, or where it records
/// nothing of that file.
fn fetched_at<'a>(path: &str, history: &'a [Recorded]) -> Option<(&'a str, &'a str)> {
    let last = history
        .iter()
        .filter(|one| one.subtitles_path.as_deref() == Some(path))
        .find(|one| one.action != Some(SYNCED))?;
    last.action.filter(|action| FETCHED.contains(action))?;
    Some((last.provider.as_deref()?, last.subs_id.as_deref()?))
}

/// One file Bazarr subtitles: a film, or one episode of a series.
struct Filed {
    which: Kind,
    id: i64,
    episode: Option<(i64, EpisodeNumbers)>,
    subtitles: Vec<Subtitle>,
    missing: Vec<Language>,
}

impl Filed {
    fn named(&self) -> Vec<(&'static str, String)> {
        match self.episode {
            None => vec![("radarrid", self.id.to_string())],
            Some((episode, _)) => vec![
                ("seriesid", self.id.to_string()),
                ("episodeid", episode.to_string()),
            ],
        }
    }

    /// Each subtitle file beside it in an ISO 639-1 language, by its language and path.
    fn beside(&self) -> impl Iterator<Item = (&str, &str)> {
        self.subtitles
            .iter()
            .filter_map(|one| Some((one.code2.as_deref()?, one.path.as_deref()?)))
            .filter(|(code, _)| iso(code))
    }

    /// Each subtitle Bazarr placed beside it, as its `history` records it.
    fn placed(&self, history: &[Recorded]) -> Vec<SubtitlePlacement> {
        self.beside()
            .filter_map(|(code, path)| {
                fetched_at(path, history).map(|(provider, _)| SubtitlePlacement {
                    language: code.to_owned(),
                    provider: provider.to_owned(),
                    file: path.to_owned(),
                })
            })
            .collect()
    }

    fn missing_codes(&self) -> Vec<String> {
        codes(self.missing.iter().filter_map(|one| one.code2.clone()))
    }
}

fn flag(value: Option<bool>) -> &'static str {
    if value.unwrap_or(false) {
        TRUE
    } else {
        FALSE
    }
}

fn iso(code: &str) -> bool {
    ISO_639_1.contains(&code)
}

/// The ISO 639-1 codes among `codes`, each once, in their order.
fn codes(codes: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for code in codes {
        if iso(&code) && !kept.contains(&code) {
            kept.push(code);
        }
    }
    kept
}

fn query(path: &str, fields: &[(&str, &str)]) -> String {
    format!("{path}?{}", form_encoded(fields))
}

fn form(fields: &[(&str, String)]) -> String {
    let borrowed: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    form_encoded(&borrowed)
}

fn profile_id(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn episode_numbers(written: &str) -> Option<EpisodeNumbers> {
    let (season, number) = written.split_once('x')?;
    Some(EpisodeNumbers {
        season: season.parse().ok()?,
        number: number.parse().ok()?,
    })
}

fn now() -> Instant {
    Instant::of(SystemTime::now())
}

impl Bazarr {
    async fn read<T: DeserializeOwned>(&self, path: &str, what: &str) -> Result<T, Failure> {
        let response = self
            .endpoint
            .send(&self.request(Method::Get, path, None)?)
            .await?;
        self.endpoint.decode(&response, what)
    }

    async fn write(
        &self,
        method: Method,
        path: &str,
        fields: &[(&str, String)],
    ) -> Result<(), Failure> {
        let response = self
            .endpoint
            .send(&self.request(method, path, Some(form(fields)))?)
            .await?;
        self.endpoint.expect_success(&response)
    }

    async fn defaults(&self) -> Result<General, Failure> {
        let held: Defaults = self
            .read(
                super::SETTINGS,
                "the subtitle finder's settings could not be read",
            )
            .await?;
        Ok(held.general)
    }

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

    /// The film, or each episode of the series or the one episode, `item` names.
    async fn filed(&self, item: SubtitledItem) -> Result<Vec<Filed>, Failure> {
        let Ok(number) = item.id.as_str().parse::<i64>() else {
            return Ok(Vec::new());
        };
        let id = number.to_string();
        let filed: Vec<Filed> = match item.which {
            Kind::Movies => {
                let held: Listed<Movie> = self
                    .read(
                        &query(MOVIES, &[("radarrid[]", &id)]),
                        "the subtitle finder's film could not be read",
                    )
                    .await?;
                held.data
                    .into_iter()
                    .filter(|movie| movie.id == number)
                    .map(|movie| Filed {
                        which: Kind::Movies,
                        id: movie.id,
                        episode: None,
                        subtitles: movie.subtitles,
                        missing: movie.missing_subtitles,
                    })
                    .collect()
            }
            Kind::Tv => {
                let held: Listed<Episode> = self
                    .read(
                        &query(EPISODES, &[("seriesid[]", &id)]),
                        "the subtitle finder's episodes could not be read",
                    )
                    .await?;
                held.data
                    .into_iter()
                    .filter(|episode| {
                        episode.series == number
                            && item.episode.is_none_or(|numbers| {
                                numbers.season == episode.season && numbers.number == episode.number
                            })
                    })
                    .map(|episode| Filed {
                        which: Kind::Tv,
                        id: episode.series,
                        episode: Some((
                            episode.id,
                            EpisodeNumbers {
                                season: episode.season,
                                number: episode.number,
                            },
                        )),
                        subtitles: episode.subtitles,
                        missing: episode.missing_subtitles,
                    })
                    .collect()
            }
        };
        Ok(filed)
    }

    async fn titled(&self, item: SubtitledItem) -> Result<Vec<Filed>, Failure> {
        let filed = self.filed(item).await?;
        if filed.is_empty() {
            return Err(self.endpoint.refused_itself(NOT_HELD));
        }
        Ok(filed)
    }

    async fn again(&self, file: &Filed) -> Result<Filed, Failure> {
        let item = SubtitledItem {
            which: file.which,
            id: CuratorId::from(file.id),
            episode: file.episode.map(|(_, numbers)| numbers),
        };
        let refused = self.endpoint.refused_itself(NOT_HELD);
        self.titled(item).await?.into_iter().next().ok_or(refused)
    }

    async fn history(&self, file: &Filed) -> Result<Vec<Recorded>, Failure> {
        let path = match file.episode {
            None => query(MOVIE_HISTORY, &[("radarrid", &file.id.to_string())]),
            Some((episode, _)) => query(EPISODE_HISTORY, &[("episodeid", &episode.to_string())]),
        };
        let recorded: Listed<Recorded> = self
            .read(&path, "the subtitle finder's history could not be read")
            .await?;
        Ok(recorded.data)
    }

    /// The zone on whose clock Bazarr keeps its history; nothing where it names none known.
    async fn zone(&self) -> Result<Option<TimeZone>, Failure> {
        let status: Answered<Status> = self
            .read(STATUS, "the subtitle finder's time zone could not be read")
            .await?;
        Ok(TimeZone::get(&status.data.timezone).ok())
    }

    /// Whether the file at `path` is seen to be as Bazarr fetched it: the newest entry of it in
    /// `history`, kept on the clock of `zone`, is a fetch, and the file was last changed as that
    /// entry was made. Bazarr times a file anew on request whoever wrote it last, so one timed
    /// since is not.
    async fn as_left(&self, path: &str, history: &[Recorded], zone: Option<&TimeZone>) -> bool {
        let stamp = history
            .iter()
            .find(|one| one.subtitles_path.as_deref() == Some(path))
            .filter(|one| one.action.is_some_and(|action| FETCHED.contains(&action)))
            .and_then(|one| one.stamp.as_deref());
        let made = stamp
            .zip(zone)
            .and_then(|(stamp, zone)| recorded(stamp, zone));
        let changed = self.library.changed(path).await;
        changed
            .zip(made)
            .is_some_and(|(changed, made)| left(changed, made))
    }

    async fn placed_beside(&self, file: &Filed) -> Result<Vec<SubtitlePlacement>, Failure> {
        if file.beside().next().is_none() {
            return Ok(Vec::new());
        }
        Ok(file.placed(&self.history(file).await?))
    }

    fn subtitles_path(file: &Filed) -> &'static str {
        if file.episode.is_some() {
            EPISODE_SUBTITLES
        } else {
            MOVIE_SUBTITLES
        }
    }

    async fn fetched(&self, file: &Filed, into: &mut SubtitlesFetched) -> Result<(), Failure> {
        let wanted: Vec<&Language> = file
            .missing
            .iter()
            .filter(|one| one.code2.as_deref().is_some_and(iso))
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }
        for language in &wanted {
            let mut fields = file.named();
            fields.extend([
                ("language", language.code2.clone().unwrap_or_default()),
                ("forced", flag(language.forced).to_owned()),
                ("hi", flag(language.hi).to_owned()),
            ]);
            self.write(Method::Patch, Self::subtitles_path(file), &fields)
                .await?;
        }
        let after = self.again(file).await?;
        let placed = after.placed(&self.history(&after).await?);
        for code in codes(wanted.iter().filter_map(|one| one.code2.clone())) {
            let came = placed
                .iter()
                .find(|one| one.language == code && !after.missing_codes().contains(&code));
            if let Some(came) = came {
                into.placed.push(came.clone());
            } else {
                into.unfound.push(UnfoundSubtitle {
                    language: code,
                    why: file.episode.map_or_else(
                        || NONE_FOUND.to_owned(),
                        |(_, numbers)| {
                            format!(
                                "{NONE_FOUND} for season {} episode {}",
                                numbers.season, numbers.number
                            )
                        },
                    ),
                });
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Finding for Bazarr {
    async fn languages(&self, languages: &SubtitleLanguages) -> Result<SubtitleLanguages, Failure> {
        let before = self.held_languages().await?;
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
        let household = json!({
            "profileId": id,
            "name": HOUSEHOLD,
            "cutoff": null,
            "items": languages.codes.iter().zip(1..).map(|(code, at): (&String, i64)| json!({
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
        });
        profiles.retain(|profile| profile.get("profileId").and_then(Value::as_i64) != Some(id));
        profiles.push(household);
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
        self.write(Method::Post, super::SETTINGS, &fields).await?;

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

    async fn held_languages(&self) -> Result<SubtitleLanguages, Failure> {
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

    async fn providers(&self) -> Result<Vec<SubtitleProvider>, Failure> {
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

    async fn use_providers(&self, chosen: &ChosenProviders) -> Result<(), Failure> {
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
        self.write(Method::Post, super::SETTINGS, &fields).await?;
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

    async fn fetch(&self, item: SubtitledItem) -> Result<SubtitlesFetched, Failure> {
        let mut fetched = SubtitlesFetched::default();
        for file in self.titled(item).await? {
            self.fetched(&file, &mut fetched).await?;
        }
        Ok(fetched)
    }

    async fn missing(&self) -> Result<Vec<MissingSubtitles>, Failure> {
        let movies: Listed<MovieWanted> = self
            .read(
                &query(MOVIES_WANTED, &WHOLE),
                "the films missing subtitles could not be read",
            )
            .await?;
        let episodes: Listed<EpisodeWanted> = self
            .read(
                &query(EPISODES_WANTED, &WHOLE),
                "the episodes missing subtitles could not be read",
            )
            .await?;
        let mut missing: Vec<MissingSubtitles> = Vec::new();
        for movie in movies.data {
            missing.push(MissingSubtitles {
                item: SubtitledItem {
                    which: Kind::Movies,
                    id: CuratorId::from(movie.id),
                    episode: None,
                },
                languages: codes(
                    movie
                        .missing_subtitles
                        .into_iter()
                        .filter_map(|one| one.code2),
                ),
            });
        }
        for episode in episodes.data {
            let numbers = episode_numbers(&episode.episode_number).ok_or_else(|| {
                self.endpoint.refused(&format!(
                    "the subtitle finder names an episode {} that is not a season and a number",
                    episode.episode_number
                ))
            })?;
            missing.push(MissingSubtitles {
                item: SubtitledItem {
                    which: Kind::Tv,
                    id: CuratorId::from(episode.series),
                    episode: Some(numbers),
                },
                languages: codes(
                    episode
                        .missing_subtitles
                        .into_iter()
                        .filter_map(|one| one.code2),
                ),
            });
        }
        missing.retain(|one| !one.languages.is_empty());
        Ok(missing)
    }

    async fn placed(&self, item: SubtitledItem) -> Result<Vec<SubtitlePlacement>, Failure> {
        let mut placed = Vec::new();
        for file in self.titled(item).await? {
            placed.extend(self.placed_beside(&file).await?);
        }
        Ok(placed)
    }

    async fn placements(&self) -> Result<Vec<StandingSubtitle>, Failure> {
        let Some(zone) = self.zone().await? else {
            return Ok(Vec::new());
        };
        let mut standing = Vec::new();
        for history in [MOVIE_HISTORY, EPISODE_HISTORY] {
            let entries: Listed<Entry> = self
                .read(
                    &query(history, &WHOLE),
                    "the subtitle finder's history could not be read",
                )
                .await?;
            let mut met: BTreeSet<&str> = BTreeSet::new();
            for entry in &entries.data {
                let newest = entry
                    .recorded
                    .subtitles_path
                    .as_deref()
                    .is_some_and(|path| met.insert(path));
                let Some(one) = entry.fetched(&zone).filter(|_| newest) else {
                    continue;
                };
                let changed = self.library.changed(&one.placement.file).await;
                if changed.is_some_and(|changed| left(changed, one.at)) {
                    standing.push(one);
                }
            }
        }
        Ok(standing)
    }

    async fn flag(&self, flag: &SubtitleFlag) -> Result<SubtitleFlagged, Failure> {
        let wrong = &flag.placement;
        let file = self
            .titled(flag.item.clone())
            .await?
            .into_iter()
            .find(|file| {
                file.subtitles.iter().any(|one| {
                    one.path.as_deref() == Some(wrong.file.as_str())
                        && one.code2.as_deref() == Some(wrong.language.as_str())
                })
            })
            .ok_or_else(|| {
                self.endpoint
                    .refused_itself("the subtitle finder holds no such subtitle for that title")
            })?;
        let history = self.history(&file).await?;
        let (provider, subs_id) = fetched_at(&wrong.file, &history)
            .map(|(provider, subs_id)| (provider.to_owned(), subs_id.to_owned()))
            .ok_or_else(|| {
                self.endpoint.refused_itself(
                    "the subtitle finder keeps no record of where that subtitle came from",
                )
            })?;
        let zone = self.zone().await?;
        if !self.as_left(&wrong.file, &history, zone.as_ref()).await {
            return Err(self.endpoint.refused_itself(CHANGED));
        }
        let mut fields = file.named();
        fields.extend([
            ("provider", provider),
            ("subs_id", subs_id),
            ("language", wrong.language.clone()),
            ("subtitles_path", wrong.file.clone()),
        ]);
        let blacklist = if file.episode.is_some() {
            EPISODE_BLACKLIST
        } else {
            MOVIE_BLACKLIST
        };
        self.write(Method::Post, blacklist, &fields).await?;
        let after = self.again(&file).await?;
        let replaced = self
            .placed_beside(&after)
            .await?
            .into_iter()
            .find(|one| one.language == wrong.language);
        Ok(replaced.map_or_else(
            || SubtitleFlagged::Unreplaced {
                why: NONE_OTHER.to_owned(),
            },
            |placement| SubtitleFlagged::Replaced { placement },
        ))
    }

    async fn forget(&self, item: SubtitledItem) -> Result<(), Failure> {
        let mut held = self.filed(item).await?;
        held.retain(|file| file.subtitles.iter().any(|one| one.path.is_some()));
        if held.is_empty() {
            return Ok(());
        }
        let zone = self.zone().await?;
        for file in held {
            let history = self.history(&file).await?;
            for subtitle in &file.subtitles {
                let (Some(code), Some(path)) = (&subtitle.code2, &subtitle.path) else {
                    continue;
                };
                if fetched_at(path, &history).is_none()
                    || !self.as_left(path, &history, zone.as_ref()).await
                {
                    continue;
                }
                let mut fields = file.named();
                fields.extend([
                    ("language", code.clone()),
                    ("forced", flag(subtitle.forced).to_owned()),
                    ("hi", flag(subtitle.hi).to_owned()),
                    ("path", path.clone()),
                ]);
                self.write(Method::Delete, Self::subtitles_path(&file), &fields)
                    .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
