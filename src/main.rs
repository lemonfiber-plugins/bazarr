//! The adapter's process: read the plugin's key, then answer the core until stopped.

use std::process::ExitCode;
use std::sync::Arc;

use bazarr_adapter::adapter::{kit, ADDRESS, API_KEY};
use bazarr_adapter::bazarr::Bazarr;
use lemonfiber_adapter_kit::credential::Upstream;
use lemonfiber_adapter_kit::web::Web;

#[tokio::main]
async fn main() -> ExitCode {
    lemonfiber_adapter_kit::run(
        ADDRESS,
        std::env::args().skip(1),
        |said| eprintln!("bazarr-adapter: {said}"),
        |settings, key| async move {
            let web = Web::new().map_err(|why| format!("no HTTP client could be made: {why}"))?;
            let held = Upstream::in_directory(&settings.configuration, API_KEY);
            let bazarr = Bazarr::new(Arc::new(web), settings.upstream, Arc::new(held));
            Ok(kit(key, Arc::new(bazarr)))
        },
    )
    .await
}
