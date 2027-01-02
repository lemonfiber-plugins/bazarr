//! Bazarr as a subtitle finder: held to the household's languages and the providers it may
//! use, and asked what it fetches, misses and placed, what was placed wrongly, and to forget
//! what it placed for a title.

use async_trait::async_trait;
use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{
    ChosenProviders, CuratorId, EpisodeNumbers, Failure, Finding, MissingSubtitles,
    StandingSubtitle, SubtitleFlag, SubtitleFlagged, SubtitleLanguages, SubtitlePlacement,
    SubtitleProvider, SubtitledItem, SubtitlesFetched, UnfoundSubtitle, ISO_639_1,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::Bazarr;
use history::{fetched_at, Recorded};

mod choosing;
mod history;
mod languages;
mod settings;

const MOVIES: &str = "/api/movies";
const EPISODES: &str = "/api/episodes";
const MOVIE_SUBTITLES: &str = "/api/movies/subtitles";
const EPISODE_SUBTITLES: &str = "/api/episodes/subtitles";
const MOVIE_BLACKLIST: &str = "/api/movies/blacklist";
const EPISODE_BLACKLIST: &str = "/api/episodes/blacklist";
const MOVIES_WANTED: &str = "/api/movies/wanted";
const EPISODES_WANTED: &str = "/api/episodes/wanted";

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

#[derive(Deserialize)]
struct Listed<T> {
    data: Vec<T>,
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

fn episode_numbers(written: &str) -> Option<EpisodeNumbers> {
    let (season, number) = written.split_once('x')?;
    Some(EpisodeNumbers {
        season: season.parse().ok()?,
        number: number.parse().ok()?,
    })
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
        self.seek(languages).await
    }

    async fn held_languages(&self) -> Result<SubtitleLanguages, Failure> {
        self.sought().await
    }

    async fn providers(&self) -> Result<Vec<SubtitleProvider>, Failure> {
        self.standing_of_providers().await
    }

    async fn use_providers(&self, chosen: &ChosenProviders) -> Result<(), Failure> {
        self.choose(chosen).await
    }

    async fn placements(&self) -> Result<Vec<StandingSubtitle>, Failure> {
        self.standing().await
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
