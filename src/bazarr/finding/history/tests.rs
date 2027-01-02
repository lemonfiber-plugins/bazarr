use lemonfiber_ports::service::{Finding, StandingSubtitle};

use super::super::tests::testing::{asked, client, film, seeing, series, FILM_HISTORY, PATH, UTC};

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
