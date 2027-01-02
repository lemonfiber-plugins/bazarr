use std::sync::Arc;

use axum::http::StatusCode;
use lemonfiber_adapter_kit::testing::{answers_under_its_key_alone, asked, unborne, KEY};
use lemonfiber_adapter_kit::Kit;
use lemonfiber_contract::adapter::ready_path;
use lemonfiber_fixtures::http::{Answer, Fake};

use super::{about, kit, ADDRESS, DIGEST, RELEASE, UPSTREAM};
use crate::bazarr::Bazarr;

fn in_front_of(fake: &Arc<Fake>) -> Kit {
    let held = Arc::new(('a'..='p').collect::<String>());
    kit(
        KEY.to_owned(),
        Arc::new(Bazarr::new(fake.clone(), ADDRESS, held)),
    )
}

async fn answered_by(
    fake: &Arc<Fake>,
    method: &str,
    path: &str,
    body: &str,
) -> (StatusCode, Vec<u8>) {
    asked(in_front_of(fake).router(), method, path, Some(KEY), body).await
}

#[test]
fn it_speaks_the_subtitles_contract_and_names_the_release_its_recordings_were_taken_from() {
    let said = about();
    assert_eq!(said.speaks, ["subtitles.fetch@1.4"]);
    assert_eq!(said.upstream, UPSTREAM);
    assert_eq!(
        said.releases
            .iter()
            .map(|release| (release.version.as_str(), release.digest.as_str()))
            .collect::<Vec<_>>(),
        [(RELEASE, DIGEST)]
    );
}

#[tokio::test]
async fn it_answers_every_operation_it_says_it_offers_and_no_other() {
    assert_eq!(
        unborne(&in_front_of(&Fake::silent()), &[]).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn it_answers_under_the_plugin_s_key_alone() {
    answers_under_its_key_alone(|| in_front_of(&Fake::silent()).router(), &about()).await;
}

#[tokio::test]
async fn an_unreachable_bazarr_is_answered_as_the_refusal_the_contract_declares() {
    let (status, body) = answered_by(
        &Fake::silent(),
        "POST",
        "/lemonfiber/subtitles.fetch/v1/watching",
        r#"{"which":"tv"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let refusal: Option<serde_json::Value> = serde_json::from_slice(&body).ok();
    assert_eq!(
        refusal.and_then(|refusal| refusal.get("type").cloned()),
        Some(serde_json::json!("unavailable"))
    );
}

#[tokio::test]
async fn an_operation_is_answered_from_what_bazarr_says() {
    let fake = Fake::always(Answer::reply(200, r#"{"general":{"use_sonarr":true}}"#));
    let (status, body) = answered_by(
        &fake,
        "POST",
        "/lemonfiber/subtitles.fetch/v1/watching",
        r#"{"which":"tv"}"#,
    )
    .await;
    assert_eq!(
        (status, body.as_slice()),
        (
            StatusCode::OK,
            br#"{"enabled":true,"host":"","port":0,"keyed":false}"#.as_slice()
        )
    );
}

#[tokio::test]
async fn it_is_ready_while_bazarr_answers_its_front_page() {
    let up = Fake::always(Answer::reply(200, "<html/>"));
    let (status, body) = answered_by(&up, "GET", &ready_path(), "").await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, b"true".as_slice())
    );
    assert!(up
        .requests()
        .iter()
        .all(|asked| asked.url == "http://bazarr:6767/"));
    for down in [Fake::silent(), Fake::always(Answer::reply(503, ""))] {
        let (status, body) = answered_by(&down, "GET", &ready_path(), "").await;
        assert_eq!(
            (status, body.as_slice()),
            (StatusCode::OK, b"false".as_slice())
        );
    }
}
