use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    CuratorId, EpisodeNumbers, Finding, MissingSubtitles, SubtitlePlacement, SubtitledItem,
    SubtitlesFetched, UnfoundSubtitle,
};

use super::episode_numbers;
use testing::{asked, client, detail, film, series, FILM_HISTORY, PATH};

mod taken_away;
pub(super) mod testing;

const FILM_MISSING: &str = r#"{"data": [{"radarrId": 12, "subtitles": [{"code2": "en", "path": null, "forced": false, "hi": false}], "missing_subtitles": [{"code2": "nl", "forced": false, "hi": false}, {"code2": "fr", "forced": null, "hi": true}, {"code2": "pb", "forced": false, "hi": false}]}]}"#;

const FILM_FETCHED: &str = r#"{"data": [{"radarrId": 12, "subtitles": [{"code2": "nl", "path": "/data/movies/Film (2020)/Film (2020).nl.srt", "forced": false, "hi": false}], "missing_subtitles": [{"code2": "fr", "forced": false, "hi": true}]}]}"#;

#[tokio::test]
async fn a_fetch_asks_each_wanted_language_and_answers_what_was_placed_and_what_was_not() {
    let (bazarr, http) = client(vec![
        (200, FILM_MISSING),
        (204, ""),
        (204, ""),
        (200, FILM_FETCHED),
        (200, FILM_HISTORY),
    ]);
    assert_eq!(
        bazarr.fetch(film(12)).await.ok(),
        Some(SubtitlesFetched {
            placed: vec![SubtitlePlacement {
                language: "nl".to_owned(),
                provider: "opensubtitlescom".to_owned(),
                file: PATH.to_owned(),
            }],
            unfound: vec![UnfoundSubtitle {
                language: "fr".to_owned(),
                why: "Bazarr found no subtitle in it".to_owned(),
            }],
        })
    );
    let asked = asked(&http);
    assert_eq!(
        asked.first().map(|one| one.1.as_str()),
        Some("/api/movies?radarrid%5B%5D=12")
    );
    assert_eq!(
        asked.get(1).cloned(),
        Some((
            Method::Patch,
            "/api/movies/subtitles".to_owned(),
            Some("radarrid=12&language=nl&forced=False&hi=False".to_owned())
        ))
    );
    assert_eq!(
        asked.get(2).and_then(|one| one.2.clone()),
        Some("radarrid=12&language=fr&forced=False&hi=True".to_owned())
    );
    assert_eq!(
        asked.get(4).map(|one| one.1.as_str()),
        Some("/api/movies/history?radarrid=12")
    );
}

const EPISODES: &str = r#"{"data": [
    {"sonarrSeriesId": 7, "sonarrEpisodeId": 70, "season": 1, "episode": 1, "subtitles": [], "missing_subtitles": []},
    {"sonarrSeriesId": 7, "sonarrEpisodeId": 71, "season": 1, "episode": 2, "subtitles": [{"code2": "en", "path": "/data/tv/Show/S01E02.en.srt", "forced": false, "hi": false}], "missing_subtitles": [{"code2": "nl", "forced": false, "hi": false}]},
    {"sonarrSeriesId": 8, "sonarrEpisodeId": 80, "season": 1, "episode": 2, "subtitles": [], "missing_subtitles": [{"code2": "nl"}]}
]}"#;

const EPISODE_FETCHED: &str = r#"{"data": [
    {"sonarrSeriesId": 7, "sonarrEpisodeId": 71, "season": 1, "episode": 2, "subtitles": [{"code2": "nl", "path": "/data/tv/Show/S01E02.nl.srt", "forced": false, "hi": false}], "missing_subtitles": []}
]}"#;

const EPISODE_UNFOUND: &str = r#"{"data": [
    {"sonarrSeriesId": 7, "sonarrEpisodeId": 71, "season": 1, "episode": 2, "subtitles": [], "missing_subtitles": [{"code2": "nl"}]}
]}"#;

const EPISODE_HISTORY: &str = r#"{"data": [{"action": 1, "provider": "gestdown", "subs_id": "3", "subtitles_path": "/data/tv/Show/S01E02.nl.srt", "parsed_timestamp": "RECORDED", "language": {"code2": "nl"}}]}"#;

#[tokio::test]
async fn a_fetch_for_one_episode_acts_on_that_episode_alone() {
    let (bazarr, http) = client(vec![
        (200, EPISODES),
        (204, ""),
        (200, EPISODE_FETCHED),
        (200, EPISODE_HISTORY),
    ]);
    assert_eq!(
        bazarr.fetch(series(7, Some((1, 2)))).await.ok(),
        Some(SubtitlesFetched {
            placed: vec![SubtitlePlacement {
                language: "nl".to_owned(),
                provider: "gestdown".to_owned(),
                file: "/data/tv/Show/S01E02.nl.srt".to_owned(),
            }],
            unfound: Vec::new(),
        })
    );
    let asked = asked(&http);
    assert_eq!(
        asked.get(1).cloned(),
        Some((
            Method::Patch,
            "/api/episodes/subtitles".to_owned(),
            Some("seriesid=7&episodeid=71&language=nl&forced=False&hi=False".to_owned())
        ))
    );
    assert_eq!(
        asked.get(3).map(|one| one.1.as_str()),
        Some("/api/episodes/history?episodeid=71")
    );
}

#[tokio::test]
async fn a_fetch_for_a_series_names_the_episode_a_language_was_not_found_for() {
    let (bazarr, _) = client(vec![
        (200, EPISODES),
        (204, ""),
        (200, EPISODE_UNFOUND),
        (200, r#"{"data": []}"#),
    ]);
    assert_eq!(
        bazarr.fetch(series(7, None)).await.ok(),
        Some(SubtitlesFetched {
            placed: Vec::new(),
            unfound: vec![UnfoundSubtitle {
                language: "nl".to_owned(),
                why: "Bazarr found no subtitle in it for season 1 episode 2".to_owned(),
            }],
        })
    );
}

#[tokio::test]
async fn a_title_the_finder_does_not_hold_is_refused() {
    let (bazarr, _) = client(vec![(200, r#"{"data": [], "total": 0}"#)]);
    assert_eq!(
        detail(bazarr.fetch(film(0)).await),
        Some("the subtitle finder holds no such title".to_owned())
    );
    let (bazarr, _) = client(vec![(200, EPISODES), (204, ""), (200, r#"{"data": []}"#)]);
    assert_eq!(
        detail(bazarr.fetch(series(7, Some((1, 2)))).await),
        Some("the subtitle finder holds no such title".to_owned())
    );
}

#[tokio::test]
async fn an_id_that_is_no_radarr_or_sonarr_integer_names_nothing_it_holds_and_asks_nothing() {
    let (bazarr, http) = client(Vec::new());
    let album = SubtitledItem {
        id: CuratorId::from("5f0c3b8e-7a51-4d1e-9a52-0c3f1b2d6e7a"),
        ..film(0)
    };
    assert_eq!(
        detail(bazarr.fetch(album.clone()).await),
        Some("the subtitle finder holds no such title".to_owned())
    );
    assert_eq!(
        detail(bazarr.placed(album).await),
        Some("the subtitle finder holds no such title".to_owned())
    );
    assert!(asked(&http).is_empty());
}

#[tokio::test]
async fn what_is_missing_is_each_film_and_episode_lacking_a_wanted_language() {
    let (bazarr, http) = client(vec![
        (
            200,
            r#"{"data": [{"radarrId": 12, "missing_subtitles": [{"code2": "nl"}, {"code2": "nl", "forced": true}]}, {"radarrId": 13, "missing_subtitles": [{"code2": "pb"}]}], "total": 2}"#,
        ),
        (
            200,
            r#"{"data": [{"sonarrSeriesId": 7, "sonarrEpisodeId": 71, "episode_number": "1x2", "missing_subtitles": [{"code2": "en"}]}], "total": 1}"#,
        ),
    ]);
    assert_eq!(
        bazarr.missing().await.ok(),
        Some(vec![
            MissingSubtitles {
                item: film(12),
                languages: vec!["nl".to_owned()],
            },
            MissingSubtitles {
                item: series(7, Some((1, 2))),
                languages: vec!["en".to_owned()],
            },
        ])
    );
    let asked = asked(&http);
    assert_eq!(
        asked.iter().map(|one| one.1.as_str()).collect::<Vec<_>>(),
        [
            "/api/movies/wanted?start=0&length=-1",
            "/api/episodes/wanted?start=0&length=-1"
        ]
    );
}

#[tokio::test]
async fn an_episode_named_without_a_season_and_number_is_refused() {
    let (bazarr, _) = client(vec![
        (200, r#"{"data": []}"#),
        (
            200,
            r#"{"data": [{"sonarrSeriesId": 7, "episode_number": "special", "missing_subtitles": []}]}"#,
        ),
    ]);
    assert_eq!(
        detail(bazarr.missing().await),
        Some(
            "the subtitle finder names an episode special that is not a season and a number"
                .to_owned()
        )
    );
}

#[test]
fn an_episode_is_a_season_and_a_number() {
    assert_eq!(
        episode_numbers("2x15"),
        Some(EpisodeNumbers {
            season: 2,
            number: 15
        })
    );
    assert_eq!(episode_numbers("2x"), None);
    assert_eq!(episode_numbers("x2"), None);
}
