//! The history Bazarr keeps of each subtitle, on the clock of its own zone: what it fetched, and
//! which of it is still as it left it. Bazarr drops a title's history with the title.

use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{
    CuratorId, Failure, StandingSubtitle, SubtitlePlacement, SubtitledItem,
};
use serde::Deserialize;

use super::{episode_numbers, iso, query, Filed, Language, Listed, WHOLE};
use crate::bazarr::library::{left, recorded};
use crate::bazarr::Bazarr;

const MOVIE_HISTORY: &str = "/api/movies/history";
const EPISODE_HISTORY: &str = "/api/episodes/history";
const STATUS: &str = "/api/system/status";

/// What Bazarr's history records of a subtitle a provider served it: one it downloaded, one
/// picked by hand among what the providers offered, and an upgrade.
const FETCHED: [i64; 3] = [1, 2, 3];

/// What Bazarr's history records of a subtitle it timed anew where it stands.
const SYNCED: i64 = 5;

#[derive(Deserialize)]
/// One entry of the history of one film or episode.
pub(super) struct Recorded {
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
pub(super) fn fetched_at<'a>(path: &str, history: &'a [Recorded]) -> Option<(&'a str, &'a str)> {
    let last = history
        .iter()
        .filter(|one| one.subtitles_path.as_deref() == Some(path))
        .find(|one| one.action != Some(SYNCED))?;
    last.action.filter(|action| FETCHED.contains(action))?;
    Some((last.provider.as_deref()?, last.subs_id.as_deref()?))
}

impl Bazarr {
    /// What the history holds of `file`, the newest entry first.
    pub(super) async fn history(&self, file: &Filed) -> Result<Vec<Recorded>, Failure> {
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
    pub(super) async fn zone(&self) -> Result<Option<TimeZone>, Failure> {
        let status: Answered<Status> = self
            .read(STATUS, "the subtitle finder's time zone could not be read")
            .await?;
        Ok(TimeZone::get(&status.data.timezone).ok())
    }

    /// Whether the file at `path` is seen to be as Bazarr fetched it: the newest entry of it in
    /// `history`, kept on the clock of `zone`, is a fetch, and the file was last changed as that
    /// entry was made. Bazarr times a file anew on request whoever wrote it last, so one timed
    /// since is not.
    pub(super) async fn as_left(
        &self,
        path: &str,
        history: &[Recorded],
        zone: Option<&TimeZone>,
    ) -> bool {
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

    /// Each subtitle of either whole history that is still as Bazarr fetched it.
    pub(super) async fn standing(&self) -> Result<Vec<StandingSubtitle>, Failure> {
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
}

#[cfg(test)]
mod tests;
