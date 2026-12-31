//! The library as the adapter sees it, which it only ever looks at: whether a subtitle file is
//! still as Bazarr left it. Bazarr's history holds when it wrote one and nothing of the file,
//! so the file's own time is set beside it.

use std::path::{Path, PathBuf};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use lemonfiber_ports::Instant;

/// How Bazarr's history writes when something happened, on the clock of its own zone.
const STAMPED: &str = "%m/%d/%y %H:%M:%S";

/// The most seconds between Bazarr writing a subtitle and recording it: it indexes the video's
/// files in between.
pub const RECORDED_WITHIN: u64 = 300;

/// Where the library Bazarr names files in is found.
pub struct Library {
    root: PathBuf,
}

impl Library {
    /// The library whose every path Bazarr names lies beneath `root`.
    #[must_use]
    pub fn beneath(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// When the file at `path` was last written; nothing where no file is seen there, as where
    /// the library is not mounted or a link stands in its place.
    pub async fn written(&self, path: &str) -> Option<Instant> {
        let within = Path::new(path).strip_prefix("/").ok()?;
        let seen = tokio::fs::symlink_metadata(self.root.join(within))
            .await
            .ok()
            .filter(std::fs::Metadata::is_file)?;
        seen.modified().ok().map(Instant::of)
    }
}

/// The instant `stamp`, as Bazarr's history writes one on the clock of `zone`, names; nothing
/// where it cannot be read, or where that clock shows it twice or never.
#[must_use]
pub fn recorded(stamp: &str, zone: &TimeZone) -> Option<Instant> {
    let shown = DateTime::strptime(STAMPED, stamp).ok()?;
    let at = zone.to_ambiguous_timestamp(shown).unambiguous().ok()?;
    u64::try_from(at.as_second())
        .ok()
        .map(Instant::from_seconds)
}

/// Whether a file last written at `written` is as Bazarr left it when it recorded it at
/// `recorded`: written no later, and not long before.
#[must_use]
pub fn left(written: Instant, recorded: Instant) -> bool {
    written <= recorded && recorded.since(written) <= RECORDED_WITHIN
}

#[cfg(test)]
mod tests;
