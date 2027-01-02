//! What Bazarr placed, and what of it a flag or a forgotten title takes away.

use lemonfiber_fixtures::http::Fake;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    Finding, StandingSubtitle, SubtitleFlag, SubtitleFlagged, SubtitlePlacement, SubtitledItem,
};

use super::{
    asked, client, detail, film, seeing, series, EARLIER, EPISODES, EPISODE_FETCHED,
    EPISODE_HISTORY, EPISODE_UNFOUND, FILM_FETCHED, FILM_HISTORY, FILM_MISSING, NEW_PATH, PATH,
    RECORDED, UTC,
};
use crate::bazarr::finding::CHANGED;

#[tokio::test]
async fn what_was_placed_is_each_subtitle_file_in_an_iso_language() {
    let (bazarr, http) = client(vec![
        (
            200,
            r#"{"data": [{"radarrId": 12, "subtitles": [{"code2": "nl", "path": "/data/movies/Film (2020)/Film (2020).nl.srt"}, {"code2": "en", "path": null}, {"code2": "pb", "path": "/data/movies/x.pb.srt"}, {"code2": null, "path": "/data/movies/x.srt"}, {"code2": "fr", "path": "/data/movies/x.fr.srt"}]}]}"#,
        ),
        (200, FILM_HISTORY),
    ]);
    assert_eq!(
        bazarr.placed(film(12)).await.ok(),
        Some(vec![SubtitlePlacement {
            language: "nl".to_owned(),
            provider: "opensubtitlescom".to_owned(),
            file: PATH.to_owned(),
        },])
    );
    assert_eq!(asked(&http).len(), 2);
    let (bazarr, http) = client(vec![(200, EPISODES)]);
    assert_eq!(
        bazarr.placed(series(7, Some((1, 1)))).await.ok(),
        Some(Vec::new())
    );
    assert_eq!(asked(&http).len(), 1);
}

#[tokio::test]
async fn a_subtitle_is_placed_only_where_bazarr_fetched_it_and_has_not_removed_it_since() {
    let (bazarr, _) = client(vec![
        (
            200,
            r#"{"data": [{"radarrId": 12, "subtitles": [{"code2": "nl", "path": "/data/movies/a.nl.srt"}, {"code2": "fr", "path": "/data/movies/a.fr.srt"}, {"code2": "de", "path": "/data/movies/a.de.srt"}, {"code2": "es", "path": "/data/movies/a.es.srt"}]}]}"#,
        ),
        (
            200,
            r#"{"data": [
                {"action": 5, "provider": null, "subs_id": null, "subtitles_path": "/data/movies/a.nl.srt"},
                {"action": 0, "provider": null, "subs_id": null, "subtitles_path": "/data/movies/a.fr.srt"},
                {"action": 3, "provider": "gestdown", "subs_id": "2", "subtitles_path": "/data/movies/a.nl.srt"},
                {"action": 1, "provider": "podnapisi", "subs_id": "1", "subtitles_path": "/data/movies/a.fr.srt"},
                {"action": 1, "provider": "podnapisi", "subs_id": "0", "subtitles_path": "/data/movies/a.nl.srt"},
                {"action": 1, "provider": "podnapisi", "subs_id": "5", "subtitles_path": "/data/movies/a.es.srt"}
            ]}"#,
        ),
    ]);
    assert_eq!(
        bazarr.placed(film(12)).await.ok(),
        Some(vec![
            SubtitlePlacement {
                language: "nl".to_owned(),
                provider: "gestdown".to_owned(),
                file: "/data/movies/a.nl.srt".to_owned(),
            },
            SubtitlePlacement {
                language: "es".to_owned(),
                provider: "podnapisi".to_owned(),
                file: "/data/movies/a.es.srt".to_owned(),
            },
        ])
    );
}

#[tokio::test]
async fn a_subtitle_bazarr_timed_anew_on_request_is_not_removed() {
    let synced = r#"{"data": [{"action": 5, "provider": null, "subs_id": null, "subtitles_path": "/data/movies/Film (2020)/Film (2020).nl.srt", "parsed_timestamp": "SINCE"}, {"action": 1, "provider": "opensubtitlescom", "subs_id": "9", "subtitles_path": "/data/movies/Film (2020)/Film (2020).nl.srt", "parsed_timestamp": "RECORDED"}]}"#;
    let (bazarr, http, _library) = seeing(
        vec![(200, FILM_FETCHED), (200, synced), (200, UTC)],
        &[(PATH, 3660)],
    );
    assert_eq!(
        detail(bazarr.flag(&flagged(film(12), PATH)).await),
        Some(CHANGED.to_owned())
    );
    assert!(asked(&http).iter().all(|one| one.0 == Method::Get));
    let (bazarr, http, _library) = seeing(
        vec![(200, FILM_FETCHED), (200, UTC), (200, synced)],
        &[(PATH, 3660)],
    );
    assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
    assert_eq!(removed(&http), Vec::<Option<String>>::new());
}

#[tokio::test]
async fn a_file_moved_over_the_one_bazarr_fetched_is_not_removed_whenever_it_was_written() {
    let history = FILM_HISTORY.replace(RECORDED, EARLIER);
    let (bazarr, http, _library) = seeing(
        vec![(200, FILM_FETCHED), (200, UTC), (200, &history)],
        &[(PATH, -60)],
    );
    assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
    assert_eq!(asked(&http).len(), 3);
    assert_eq!(removed(&http), Vec::<Option<String>>::new());
}

fn flagged(item: SubtitledItem, file: &str) -> SubtitleFlag {
    SubtitleFlag {
        item,
        placement: SubtitlePlacement {
            language: "nl".to_owned(),
            provider: "opensubtitlescom".to_owned(),
            file: file.to_owned(),
        },
    }
}

#[tokio::test]
async fn a_flagged_subtitle_is_blacklisted_and_what_replaced_it_answered() {
    let replaced = r#"{"data": [{"radarrId": 12, "subtitles": [{"code2": "nl", "path": "/data/movies/Film (2020)/Film (2020).nl.1.srt"}], "missing_subtitles": []}]}"#;
    let (bazarr, http, _library) = seeing(
        vec![
            (200, FILM_FETCHED),
            (200, FILM_HISTORY),
            (200, UTC),
            (200, ""),
            (200, replaced),
            (
                200,
                r#"{"data": [{"action": 1, "provider": "gestdown", "subs_id": "4", "subtitles_path": "/data/movies/Film (2020)/Film (2020).nl.1.srt"}]}"#,
            ),
        ],
        &[(PATH, 0)],
    );
    assert_eq!(
        bazarr.flag(&flagged(film(12), PATH)).await.ok(),
        Some(SubtitleFlagged::Replaced {
            placement: SubtitlePlacement {
                language: "nl".to_owned(),
                provider: "gestdown".to_owned(),
                file: NEW_PATH.to_owned(),
            }
        })
    );
    assert_eq!(
        asked(&http).get(3).cloned(),
        Some((
            Method::Post,
            "/api/movies/blacklist".to_owned(),
            Some(
                "radarrid=12&provider=opensubtitlescom&subs_id=9&language=nl&subtitles_path=%2Fdata%2Fmovies%2FFilm+%282020%29%2FFilm+%282020%29.nl.srt"
                    .to_owned()
            )
        ))
    );
}

#[tokio::test]
async fn a_flagged_episode_subtitle_left_with_nothing_in_its_place_says_so() {
    let (bazarr, http, _library) = seeing(
        vec![
            (200, EPISODE_FETCHED),
            (
                200,
                r#"{"data": [{"action": 1, "provider": "gestdown", "subs_id": "3", "subtitles_path": "/data/tv/Show/S01E02.nl.srt", "parsed_timestamp": "RECORDED"}]}"#,
            ),
            (200, UTC),
            (200, ""),
            (200, EPISODE_UNFOUND),
        ],
        &[("/data/tv/Show/S01E02.nl.srt", 0)],
    );
    assert_eq!(
        bazarr
            .flag(&flagged(
                series(7, Some((1, 2))),
                "/data/tv/Show/S01E02.nl.srt"
            ))
            .await
            .ok(),
        Some(SubtitleFlagged::Unreplaced {
            why: "Bazarr found no other subtitle in it".to_owned()
        })
    );
    assert_eq!(
        asked(&http).get(3).map(|one| one.1.as_str()),
        Some("/api/episodes/blacklist")
    );
}

#[tokio::test]
async fn a_flag_of_a_subtitle_not_held_or_not_recorded_is_refused() {
    let (bazarr, _) = client(vec![(200, FILM_FETCHED)]);
    assert_eq!(
        detail(bazarr.flag(&flagged(film(12), "/elsewhere.srt")).await),
        Some("the subtitle finder holds no such subtitle for that title".to_owned())
    );
    let (bazarr, _) = client(vec![(200, FILM_FETCHED), (200, r#"{"data": []}"#)]);
    assert_eq!(
        detail(bazarr.flag(&flagged(film(12), PATH)).await),
        Some("the subtitle finder keeps no record of where that subtitle came from".to_owned())
    );
}

const PLACED_AND_OTHERS: &str = r#"{"data": [{"radarrId": 12, "subtitles": [
    {"code2": "nl", "path": "/data/movies/a.nl.srt", "forced": true, "hi": false},
    {"code2": "en", "path": "/data/movies/a.en.srt", "forced": false, "hi": false},
    {"code2": "fr", "path": "/data/movies/a.fr.srt", "forced": false, "hi": false},
    {"code2": "es", "path": "/data/movies/a.es.srt", "forced": false, "hi": false},
    {"code2": "de", "path": null}
], "missing_subtitles": []}]}"#;

const PLACED_UPLOADED_AND_CHANGED: &str = r#"{"data": [
    {"action": 4, "provider": "manual", "subs_id": null, "subtitles_path": "/data/movies/a.fr.srt", "parsed_timestamp": "RECORDED"},
    {"action": 1, "provider": "gestdown", "subs_id": "3", "subtitles_path": "/data/movies/a.es.srt", "parsed_timestamp": "RECORDED"},
    {"action": 1, "provider": "gestdown", "subs_id": "2", "subtitles_path": "/data/movies/a.nl.srt", "parsed_timestamp": "RECORDED"},
    {"action": 1, "provider": "gestdown", "subs_id": "1", "subtitles_path": "/data/movies/a.fr.srt", "parsed_timestamp": "EARLIER"}
]}"#;

/// The film's files: `es` corrected by a person an hour after Bazarr fetched it.
const FILES: [(&str, i64); 4] = [
    ("/data/movies/a.nl.srt", 0),
    ("/data/movies/a.en.srt", 0),
    ("/data/movies/a.fr.srt", 0),
    ("/data/movies/a.es.srt", 3660),
];

fn removed(http: &Fake) -> Vec<Option<String>> {
    asked(http)
        .into_iter()
        .filter(|one| one.0 == Method::Delete)
        .map(|one| one.2)
        .collect()
}

#[tokio::test]
async fn forgetting_a_title_removes_what_bazarr_placed_and_leaves_every_other_file() {
    let (bazarr, http, _library) = seeing(
        vec![
            (200, PLACED_AND_OTHERS),
            (200, UTC),
            (200, PLACED_UPLOADED_AND_CHANGED),
            (204, ""),
        ],
        &FILES,
    );
    assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
    assert_eq!(
        removed(&http),
        [Some(
            "radarrid=12&language=nl&forced=True&hi=False&path=%2Fdata%2Fmovies%2Fa.nl.srt"
                .to_owned()
        )]
    );
}

#[tokio::test]
async fn a_file_that_cannot_be_told_to_be_as_bazarr_left_it_is_not_removed() {
    let elsewhere = r#"{"data": {"timezone": "Undefined"}}"#;
    let abroad = r#"{"data": {"timezone": "Europe/Amsterdam"}}"#;
    for (zone, files) in [
        (UTC, &[][..]),
        (elsewhere, &FILES[..]),
        (abroad, &FILES[..]),
    ] {
        let (bazarr, http, _library) = seeing(
            vec![
                (200, PLACED_AND_OTHERS),
                (200, zone),
                (200, PLACED_UPLOADED_AND_CHANGED),
            ],
            files,
        );
        assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
        assert_eq!(removed(&http), Vec::<Option<String>>::new());
    }
}

#[tokio::test]
async fn forgetting_a_title_bazarr_has_no_record_of_removes_nothing() {
    let (bazarr, http, _library) = seeing(
        vec![
            (200, PLACED_AND_OTHERS),
            (200, UTC),
            (200, r#"{"data": []}"#),
        ],
        &FILES,
    );
    assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
    assert_eq!(removed(&http), Vec::<Option<String>>::new());
    for unread in [
        vec![(200, PLACED_AND_OTHERS), (500, "")],
        vec![(200, PLACED_AND_OTHERS), (200, UTC), (500, "")],
    ] {
        let (bazarr, http, _library) = seeing(unread, &FILES);
        assert!(bazarr.forget(film(12)).await.is_err());
        assert_eq!(removed(&http), Vec::<Option<String>>::new());
    }
}

#[tokio::test]
async fn forgetting_a_series_removes_what_was_placed_for_each_episode() {
    let (bazarr, http, _library) = seeing(
        vec![
            (200, EPISODE_FETCHED),
            (200, UTC),
            (200, EPISODE_HISTORY),
            (204, ""),
        ],
        &[("/data/tv/Show/S01E02.nl.srt", 0)],
    );
    assert_eq!(bazarr.forget(series(7, None)).await.ok(), Some(()));
    assert_eq!(
        asked(&http).get(3).cloned(),
        Some((
            Method::Delete,
            "/api/episodes/subtitles".to_owned(),
            Some(
                "seriesid=7&episodeid=71&language=nl&forced=False&hi=False&path=%2Fdata%2Ftv%2FShow%2FS01E02.nl.srt"
                    .to_owned()
            )
        ))
    );
}

#[tokio::test]
async fn a_title_with_no_subtitle_file_or_not_held_is_forgotten_asking_nothing_more() {
    for held in [FILM_MISSING, r#"{"data": []}"#] {
        let (bazarr, http) = client(vec![(200, held)]);
        assert_eq!(bazarr.forget(film(12)).await.ok(), Some(()));
        assert_eq!(asked(&http).len(), 1);
    }
}

#[tokio::test]
async fn a_subtitle_a_person_put_there_is_neither_placed_nor_flagged_away() {
    let (bazarr, _) = client(vec![
        (200, PLACED_AND_OTHERS),
        (200, PLACED_UPLOADED_AND_CHANGED),
    ]);
    assert_eq!(
        bazarr
            .placed(film(12))
            .await
            .ok()
            .map(|placed| placed.into_iter().map(|one| one.file).collect::<Vec<_>>()),
        Some(vec![
            "/data/movies/a.nl.srt".to_owned(),
            "/data/movies/a.es.srt".to_owned()
        ])
    );
    let unrecorded = "the subtitle finder keeps no record of where that subtitle came from";
    for (language, why) in [("en", unrecorded), ("fr", unrecorded), ("es", CHANGED)] {
        let (bazarr, http, _library) = seeing(
            vec![
                (200, PLACED_AND_OTHERS),
                (200, PLACED_UPLOADED_AND_CHANGED),
                (200, UTC),
            ],
            &FILES,
        );
        let mut flag = flagged(film(12), &format!("/data/movies/a.{language}.srt"));
        flag.placement.language = language.to_owned();
        assert_eq!(detail(bazarr.flag(&flag).await), Some(why.to_owned()));
        assert!(asked(&http).iter().all(|one| one.0 == Method::Get));
    }
}

#[tokio::test]
async fn a_subtitle_a_person_put_there_is_no_answer_to_a_fetch_or_a_flag() {
    let (bazarr, _) = client(vec![
        (200, FILM_MISSING),
        (204, ""),
        (204, ""),
        (200, FILM_FETCHED),
        (200, r#"{"data": []}"#),
    ]);
    assert_eq!(
        bazarr
            .fetch(film(12))
            .await
            .ok()
            .map(|fetched| (fetched.placed.len(), fetched.unfound.len())),
        Some((0, 2))
    );
    let (bazarr, _, _library) = seeing(
        vec![
            (200, FILM_FETCHED),
            (200, FILM_HISTORY),
            (200, UTC),
            (200, ""),
            (200, FILM_FETCHED),
            (200, r#"{"data": []}"#),
        ],
        &[(PATH, 0)],
    );
    assert_eq!(
        bazarr.flag(&flagged(film(12), PATH)).await.ok(),
        Some(SubtitleFlagged::Unreplaced {
            why: "Bazarr found no other subtitle in it".to_owned()
        })
    );
}

#[tokio::test]
async fn everything_still_as_bazarr_fetched_it_is_answered_over_both_whole_histories() {
    let films = r#"{"data": [
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/a.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/edited.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 4, "provider": "manual", "subtitles_path": "/data/movies/own.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/own.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/b.pb.srt", "language": {"code2": "pb"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/gone.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/unstamped.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "yesterday"},
        {"radarrId": 12, "action": 5, "provider": null, "subtitles_path": "/data/movies/timed.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/timed.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"radarrId": 12, "action": 1, "provider": "podnapisi", "subtitles_path": "/config/outside.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"},
        {"action": 1, "provider": "podnapisi", "subtitles_path": "/data/movies/untitled.nl.srt", "language": {"code2": "nl"}, "parsed_timestamp": "RECORDED"}
    ]}"#;
    let episodes = r#"{"data": [
        {"sonarrSeriesId": 7, "episode_number": "1x2", "action": 3, "provider": "gestdown", "subtitles_path": "/data/tv/c.en.srt", "language": {"code2": "en"}, "parsed_timestamp": "RECORDED"}
    ]}"#;
    let (bazarr, http, _library) = seeing(
        vec![(200, UTC), (200, films), (200, episodes)],
        &[
            ("/data/movies/a.nl.srt", 0),
            ("/data/movies/edited.nl.srt", 3600),
            ("/data/movies/own.nl.srt", 0),
            ("/data/movies/b.pb.srt", 0),
            ("/data/movies/unstamped.nl.srt", 0),
            ("/data/movies/timed.nl.srt", 0),
            ("/config/outside.nl.srt", 0),
            ("/data/movies/untitled.nl.srt", 0),
            ("/data/tv/c.en.srt", 0),
        ],
    );

    let standing: Vec<StandingSubtitle> = bazarr.placements().await.unwrap_or_default();

    assert_eq!(
        standing
            .into_iter()
            .map(|one| (one.item, one.placement.provider, one.placement.file))
            .collect::<Vec<_>>(),
        [
            (
                film(12),
                "podnapisi".to_owned(),
                "/data/movies/a.nl.srt".to_owned()
            ),
            (
                series(7, Some((1, 2))),
                "gestdown".to_owned(),
                "/data/tv/c.en.srt".to_owned()
            ),
        ]
    );
    assert_eq!(asked(&http).len(), 3);
}

#[tokio::test]
async fn nothing_is_answered_as_standing_where_bazarrs_clock_cannot_be_told() {
    let (bazarr, http) = client(vec![(200, r#"{"data": {"timezone": "Nowhere"}}"#)]);

    assert_eq!(bazarr.placements().await.ok(), Some(Vec::new()));
    assert_eq!(asked(&http).len(), 1);
}

#[tokio::test]
async fn a_title_bazarr_dropped_is_answered_no_more_though_its_subtitle_is_still_there() {
    let none = r#"{"data": []}"#;
    let (bazarr, _, library) = seeing(
        vec![
            (200, UTC),
            (
                200,
                &FILM_HISTORY.replace("{\"action\"", "{\"radarrId\": 12, \"action\""),
            ),
            (200, none),
            (200, UTC),
            (200, none),
            (200, none),
        ],
        &[(PATH, 0)],
    );

    let held = bazarr.placements().await.unwrap_or_default();
    assert_eq!(
        held.iter()
            .map(|one| &one.placement.file)
            .collect::<Vec<_>>(),
        [PATH]
    );
    assert_eq!(bazarr.placements().await.ok(), Some(Vec::new()));
    assert!(library.path().join(PATH.trim_start_matches('/')).exists());
}

#[tokio::test]
async fn a_history_that_cannot_be_read_is_a_failure_and_not_an_empty_answer() {
    let (bazarr, _) = client(vec![(200, UTC), (200, r#"{"data": []}"#), (500, "")]);

    assert!(bazarr.placements().await.is_err());
}
