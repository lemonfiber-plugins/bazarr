use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{ChosenProviders, Finding, SubtitleProviderState};
use lemonfiber_ports::Instant;

use super::super::tests::testing::{asked, client, detail};
use super::now;

#[tokio::test]
async fn each_provider_offered_says_where_it_stands_and_what_it_needs() {
    let (bazarr, _) = client(vec![
        (
            200,
            r#"{"general": {"enabled_providers": ["embeddedsubtitles", "opensubtitlescom", "gestdown"]}}"#,
        ),
        (
            200,
            r#"{"data": [{"name": "embeddedsubtitles", "status": "Good", "retry": "-"}, {"name": "opensubtitlescom", "status": "TooManyRequests", "retry": "in an hour"}]}"#,
        ),
    ]);
    let providers = bazarr.providers().await.unwrap_or_default();
    assert_eq!(providers.len(), super::OFFERED.len());
    let of = |name: &str| providers.iter().find(|one| one.name == name).cloned();
    assert_eq!(
        of("embeddedsubtitles").map(|one| (one.state, one.account, one.paid)),
        Some((SubtitleProviderState::Working, false, false))
    );
    let limited = of("opensubtitlescom").map(|one| (one.state, one.account));
    assert!(matches!(
        limited,
        Some((SubtitleProviderState::RateLimited { until }, true)) if until > now()
    ));
    assert_eq!(
        of("gestdown").map(|one| one.state),
        Some(SubtitleProviderState::Unavailable {
            why: "Bazarr does not run it".to_owned()
        })
    );
    assert_eq!(
        of("titulky").map(|one| (one.state, one.paid)),
        Some((SubtitleProviderState::Off, true))
    );
}

#[tokio::test]
async fn the_providers_chosen_are_written_and_read_back() {
    let (bazarr, http) = client(vec![
        (204, ""),
        (
            200,
            r#"{"general": {"enabled_providers": ["gestdown", "embeddedsubtitles"]}}"#,
        ),
    ]);
    assert_eq!(
        bazarr
            .use_providers(&ChosenProviders {
                names: vec!["embeddedsubtitles".to_owned(), "gestdown".to_owned()],
            })
            .await
            .ok(),
        Some(())
    );
    assert_eq!(
        asked(&http).first().cloned(),
        Some((
            Method::Post,
            "/api/system/settings".to_owned(),
            Some(
                "settings-general-enabled_providers=embeddedsubtitles&settings-general-enabled_providers=gestdown"
                    .to_owned()
            )
        ))
    );
}

#[tokio::test]
async fn choosing_none_switches_every_provider_off() {
    let (bazarr, http) = client(vec![(204, ""), (200, r#"{"general": {}}"#)]);
    assert_eq!(
        bazarr.use_providers(&ChosenProviders::default()).await.ok(),
        Some(())
    );
    assert_eq!(
        asked(&http).first().and_then(|one| one.2.clone()),
        Some("settings-general-enabled_providers=".to_owned())
    );
}

#[tokio::test]
async fn providers_not_held_after_the_write_are_refused() {
    let (bazarr, _) = client(vec![(204, ""), (200, r#"{"general": {}}"#)]);
    assert_eq!(
        detail(
            bazarr
                .use_providers(&ChosenProviders {
                    names: vec!["gestdown".to_owned()],
                })
                .await
        ),
        Some("the subtitle finder does not hold the providers written".to_owned())
    );
}

#[tokio::test]
async fn a_provider_the_finder_does_not_offer_is_refused_and_nothing_is_written() {
    let (bazarr, http) = client(vec![]);
    assert_eq!(
        detail(
            bazarr
                .use_providers(&ChosenProviders {
                    names: vec!["bsplayer".to_owned()],
                })
                .await
        ),
        Some("the subtitle finder offers no provider bsplayer".to_owned())
    );
    assert!(asked(&http).is_empty());
}

#[test]
fn the_time_a_provider_is_held_back_from_is_the_clocks() {
    assert!(now() > Instant::from_seconds(1_700_000_000));
}
