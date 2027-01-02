use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Finding, SubtitleLanguages};

use super::super::tests::testing::{asked, client, detail};
use super::HOUSEHOLD;

const SERIES: &str = concat!("seri", "e");

fn defaults(series: (bool, &str), films: (bool, &str)) -> String {
    format!(
        r#"{{"general": {{"{SERIES}_default_enabled": {}, "{SERIES}_default_profile": {}, "movie_default_enabled": {}, "movie_default_profile": {}}}}}"#,
        series.0, series.1, films.0, films.1
    )
}

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn nothing_default() -> &'static str {
    leaked(defaults((false, r#""""#), (false, r#""""#)))
}

fn series_default() -> &'static str {
    leaked(defaults((true, "2"), (false, r#""""#)))
}

const PROFILES: &str = r#"[
    {"profileId": 1, "name": "Mine", "cutoff": null, "items": [{"id": 1, "language": "fr"}], "mustContain": [], "mustNotContain": [], "originalFormat": null, "tag": null},
    {"profileId": 2, "name": "lemonfiber household", "cutoff": null, "items": [{"id": 1, "language": "nl"}, {"id": 2, "language": "pb"}, {"id": 3, "language": "en"}, {"id": 4, "language": "nl"}], "mustContain": [], "mustNotContain": [], "originalFormat": null, "tag": null}
]"#;

const LANGUAGES: &str = r#"[
    {"name": "Dutch", "code2": "nl", "code3": "dut", "enabled": true},
    {"name": "English", "code2": "en", "code3": "eng", "enabled": false},
    {"name": "French", "code2": "fr", "code3": "fra", "enabled": true},
    {"name": "German", "code2": "de", "code3": "ger", "enabled": false}
]"#;

#[tokio::test]
async fn no_default_profile_holds_no_languages() {
    let (bazarr, http) = client(vec![(200, nothing_default())]);
    assert_eq!(
        bazarr.held_languages().await.ok(),
        Some(SubtitleLanguages::default())
    );
    assert_eq!(asked(&http).len(), 1);
}

#[tokio::test]
async fn the_default_profile_answers_its_iso_languages_once_each_in_order() {
    let (bazarr, _) = client(vec![(200, series_default()), (200, PROFILES)]);
    assert_eq!(
        bazarr.held_languages().await.ok(),
        Some(SubtitleLanguages {
            codes: vec!["nl".to_owned(), "en".to_owned()]
        })
    );
}

#[tokio::test]
async fn the_films_default_answers_where_series_have_none_and_a_lost_profile_holds_none() {
    let (bazarr, _) = client(vec![
        (200, leaked(defaults((false, "1"), (true, r#""7""#)))),
        (200, PROFILES),
    ]);
    assert_eq!(
        bazarr.held_languages().await.ok(),
        Some(SubtitleLanguages::default())
    );
}

#[tokio::test]
async fn profiles_not_in_their_shape_are_refused() {
    let (bazarr, _) = client(vec![(200, series_default()), (200, r#"[{"name": "x"}]"#)]);
    assert_eq!(
        detail(bazarr.held_languages().await),
        Some("the subtitle finder's language profiles are not in the shape expected".to_owned())
    );
}

#[tokio::test]
async fn languages_rewrite_the_household_profile_make_it_the_default_and_assign_it_everywhere() {
    let (bazarr, http) = client(vec![
        (200, series_default()),
        (200, PROFILES),
        (200, LANGUAGES),
        (200, PROFILES),
        (204, ""),
        (
            200,
            r#"{"data": [{"sonarrSeriesId": 3}, {"sonarrSeriesId": 5}], "total": 2}"#,
        ),
        (204, ""),
        (200, r#"{"data": [{"radarrId": 4}], "total": 1}"#),
        (204, ""),
    ]);
    let before = bazarr
        .languages(&SubtitleLanguages {
            codes: vec!["de".to_owned(), "nl".to_owned()],
        })
        .await;
    assert_eq!(
        before.ok(),
        Some(SubtitleLanguages {
            codes: vec!["nl".to_owned(), "en".to_owned()]
        })
    );
    let asked = asked(&http);
    let (method, path, body) = asked.get(4).cloned().unwrap_or_default_parts();
    assert_eq!(
        (method, path.as_str()),
        (Method::Post, "/api/system/settings")
    );
    let fields: Vec<(String, String)> = form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect();
    let enabled: Vec<&str> = fields
        .iter()
        .filter(|(name, _)| name == "languages-enabled")
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(enabled, ["nl", "fr", "de"]);
    for (name, value) in [
        (format!("settings-general-{SERIES}_default_enabled"), "true"),
        (format!("settings-general-{SERIES}_default_profile"), "2"),
        ("settings-general-movie_default_enabled".to_owned(), "true"),
        ("settings-general-movie_default_profile".to_owned(), "2"),
    ] {
        assert!(fields.contains(&(name.clone(), value.to_owned())), "{name}");
    }
    let profiles: serde_json::Value = fields
        .iter()
        .find(|(name, _)| name == "languages-profiles")
        .map(|(_, value)| serde_json::from_str(value))
        .and_then(Result::ok)
        .unwrap_or_default();
    assert_eq!(
        profiles,
        serde_json::json!([
            {"profileId": 1, "name": "Mine", "cutoff": null, "items": [{"id": 1, "language": "fr"}], "mustContain": [], "mustNotContain": [], "originalFormat": null, "tag": null},
            {"profileId": 2, "name": HOUSEHOLD, "cutoff": null, "items": [
                {"id": 1, "language": "de", "audio_exclude": "False", "audio_only_include": "False", "hi": "False", "forced": "False"},
                {"id": 2, "language": "nl", "audio_exclude": "False", "audio_only_include": "False", "hi": "False", "forced": "False"}
            ], "mustContain": [], "mustNotContain": [], "originalFormat": null, "tag": null}
        ])
    );
    assert_eq!(
        asked.get(5).map(|one| one.1.as_str()),
        Some("/api/series?start=0&length=-1")
    );
    assert_eq!(
        asked.get(6).cloned(),
        Some((
            Method::Post,
            "/api/series".to_owned(),
            Some("seriesid=3&profileid=2&seriesid=5&profileid=2".to_owned())
        ))
    );
    assert_eq!(
        asked.get(8).cloned(),
        Some((
            Method::Post,
            "/api/movies".to_owned(),
            Some("radarrid=4&profileid=2".to_owned())
        ))
    );
}

trait Parts {
    fn unwrap_or_default_parts(self) -> (Method, String, String);
}

impl Parts for Option<(Method, String, Option<String>)> {
    fn unwrap_or_default_parts(self) -> (Method, String, String) {
        self.map_or(
            (Method::Get, String::new(), String::new()),
            |(method, path, body)| (method, path, body.unwrap_or_default()),
        )
    }
}

#[tokio::test]
async fn a_new_household_profile_takes_the_next_id_and_nothing_held_is_assigned_nothing() {
    let (bazarr, http) = client(vec![
        (200, nothing_default()),
        (200, LANGUAGES),
        (200, r#"[{"profileId": 4, "name": "Mine", "items": []}]"#),
        (204, ""),
        (200, r#"{"data": [], "total": 0}"#),
        (200, r#"{"data": [], "total": 0}"#),
    ]);
    assert_eq!(
        bazarr.languages(&SubtitleLanguages::default()).await.ok(),
        Some(SubtitleLanguages::default())
    );
    let asked = asked(&http);
    assert_eq!(asked.len(), 6);
    let body = asked.get(3).cloned().unwrap_or_default_parts().2;
    assert!(body.contains(&format!("settings-general-{SERIES}_default_profile=5")));
    assert!(body.contains("%22profileId%22%3A5"));
}

#[tokio::test]
async fn a_language_the_finder_does_not_offer_is_refused_and_nothing_is_written() {
    for code in ["xx", "zu"] {
        let (bazarr, http) = client(vec![(200, nothing_default()), (200, LANGUAGES)]);
        assert_eq!(
            detail(
                bazarr
                    .languages(&SubtitleLanguages {
                        codes: vec![code.to_owned()]
                    })
                    .await
            ),
            Some(format!("the subtitle finder offers no language {code}"))
        );
        assert_eq!(asked(&http).len(), 2);
    }
}
