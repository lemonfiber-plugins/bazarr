//! What every test of the finder builds on: a Bazarr answering in turn, the library it names
//! files in, and what it was asked.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

use jiff::Timestamp;
use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{CuratorId, EpisodeNumbers, Failure, SubtitledItem};
use lemonfiber_ports::Instant;

use crate::bazarr::Bazarr;

pub(in crate::bazarr::finding) const BASE: &str = "http://127.0.0.1:6767";

pub(in crate::bazarr::finding) const PATH: &str = "/data/movies/Film (2020)/Film (2020).nl.srt";

pub(in crate::bazarr::finding) const NEW_PATH: &str =
    "/data/movies/Film (2020)/Film (2020).nl.1.srt";

pub(in crate::bazarr::finding) fn client(replies: Vec<(u16, &str)>) -> (Bazarr, Arc<Fake>) {
    let http = Fake::in_turn(
        replies
            .into_iter()
            .map(|(status, body)| Answer::reply(status, body.to_owned()))
            .collect(),
    );
    (
        Bazarr::new(
            http.clone(),
            BASE,
            Arc::new(('a'..='p').collect::<String>()),
        ),
        http,
    )
}

/// Where a reply names when Bazarr fetched a subtitle: a minute after the test's files are made.
pub(in crate::bazarr::finding) const RECORDED: &str = "RECORDED";

/// Where a reply names a moment half a minute before the test's files are made.
pub(in crate::bazarr::finding) const EARLIER: &str = "EARLIER";

/// Where a reply names a moment an hour after Bazarr fetched a subtitle.
pub(in crate::bazarr::finding) const SINCE: &str = "SINCE";

pub(in crate::bazarr::finding) const UTC: &str = r#"{"data": {"timezone": "UTC"}}"#;

/// `at` as Bazarr's history writes it on a clock in UTC.
pub(in crate::bazarr::finding) fn stamped(at: Instant) -> String {
    let at = Timestamp::try_from(at.time()).unwrap_or_default();
    at.strftime("%m/%d/%y %H:%M:%S").to_string()
}

/// The same, seeing each of `files` in the library, made now and last written so many seconds
/// from now, the moments the replies name written as Bazarr does.
pub(in crate::bazarr::finding) fn seeing(
    replies: Vec<(u16, &str)>,
    files: &[(&str, i64)],
) -> (Bazarr, Arc<Fake>, Scratch) {
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    let library = Scratch::new(&format!(
        "bazarr-finding-{}",
        TAKEN.fetch_add(1, Ordering::Relaxed)
    ));
    let made = Instant::of(SystemTime::now());
    for (path, apart) in files {
        let at = library.path().join(path.trim_start_matches('/'));
        let seconds = apart.unsigned_abs();
        let when = if *apart < 0 {
            made.earlier(seconds)
        } else {
            made.later(seconds)
        };
        let written = at
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::File::create(&at))
            .and_then(|file| file.set_modified(when.time()));
        assert!(written.is_ok(), "{written:?}");
    }
    let replies: Vec<(u16, String)> = replies
        .into_iter()
        .map(|(status, body)| {
            let body = body
                .replace(RECORDED, &stamped(made.later(60)))
                .replace(EARLIER, &stamped(made.earlier(30)))
                .replace(SINCE, &stamped(made.later(3660)));
            (status, body)
        })
        .collect();
    let replies = replies
        .iter()
        .map(|(status, body)| (*status, body.as_str()))
        .collect();
    let (bazarr, http) = client(replies);
    (bazarr.seeing(library.path()), http, library)
}

pub(in crate::bazarr::finding) fn film(id: i64) -> SubtitledItem {
    SubtitledItem {
        which: Kind::Movies,
        id: CuratorId::from(id),
        episode: None,
    }
}

pub(in crate::bazarr::finding) fn series(id: i64, episode: Option<(u32, u32)>) -> SubtitledItem {
    SubtitledItem {
        which: Kind::Tv,
        id: CuratorId::from(id),
        episode: episode.map(|(season, number)| EpisodeNumbers { season, number }),
    }
}

pub(in crate::bazarr::finding) fn asked(http: &Fake) -> Vec<(Method, String, Option<String>)> {
    http.requests()
        .into_iter()
        .map(|one| {
            (
                one.method,
                one.url.trim_start_matches(BASE).to_owned(),
                one.body,
            )
        })
        .collect()
}

pub(in crate::bazarr::finding) fn detail<T>(result: Result<T, Failure>) -> Option<String> {
    match result {
        Err(Failure::Refused { service, detail }) if service == "bazarr" => Some(detail),
        _ => None,
    }
}

pub(in crate::bazarr::finding) const FILM_HISTORY: &str = r#"{"data": [{"action": 1, "provider": "opensubtitlescom", "subs_id": "9", "subtitles_path": "/data/movies/Film (2020)/Film (2020).nl.srt", "parsed_timestamp": "RECORDED", "language": {"code2": "nl"}}], "total": 1}"#;
