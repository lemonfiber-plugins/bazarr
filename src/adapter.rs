//! What this adapter says it is, and the kit that serves its contract.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::subtitles;
use lemonfiber_contract::Spoken;

use crate::bazarr::Bazarr;

/// Where Bazarr answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://bazarr:6767";

/// The part of `upstream.json` holding the key Bazarr answers its API to.
pub const API_KEY: &str = "api_key";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "Bazarr";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// The minor of `subtitles.fetch` this adapter knows every operation and field up to.
const SUBTITLES_FETCH_MINOR: u32 = lemonfiber_ports::service::SUBTITLE_TEXT_IDS;

/// Each contract this adapter speaks, offering every operation of it.
const SPEAKS: &[Spoken] = &[subtitles::fetch::speaking(SUBTITLES_FETCH_MINOR)];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contract, served from `bazarr` under `key`, ready while Bazarr answers.
#[must_use]
pub fn kit(key: String, bazarr: Arc<Bazarr>) -> Kit {
    let asked = Arc::clone(&bazarr);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(subtitles::fetch::served(bazarr))
}

#[cfg(test)]
mod tests;
