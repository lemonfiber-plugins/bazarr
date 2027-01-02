//! The library as the adapter sees it, which it only ever looks at: whether a subtitle file is
//! still as Bazarr left it. Bazarr's history holds when it wrote one and nothing of the file,
//! so the file's own times are set beside it.

use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use lemonfiber_ports::Instant;

/// How Bazarr's history writes when something happened, on the clock of its own zone.
const STAMPED: &str = "%m/%d/%y %H:%M:%S";

/// The most seconds between Bazarr writing a subtitle and recording it: it indexes the video's
/// files in between.
pub const RECORDED_WITHIN: u64 = 300;

/// Where the library is mounted for Bazarr and for this adapter alike.
const MOUNTED: &str = "/data";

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

    /// When the file at `path` was last changed: the later of when it was last written and when
    /// it was last put there, renamed or given another owner or mode. A file moved or copied in
    /// may keep the time it was written at, and never the other. Nothing where no file is seen
    /// there, as where the library is not mounted or a link stands in its place, and where the path
    /// does not lie in the library, which is then not looked at.
    pub async fn changed(&self, path: &str) -> Option<Instant> {
        let plain = |part| matches!(part, Component::Normal(_));
        let inside = Path::new(path).strip_prefix(MOUNTED).ok()?;
        let within = Path::new(path).strip_prefix("/").ok()?;
        if !inside.components().all(plain) {
            return None;
        }
        let seen = tokio::fs::symlink_metadata(self.root.join(within))
            .await
            .ok()
            .filter(std::fs::Metadata::is_file)?;
        u64::try_from(seen.mtime().max(seen.ctime()))
            .ok()
            .map(Instant::from_seconds)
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

/// Whether a file last changed at `changed` is as Bazarr left it when it recorded it at
/// `recorded`: changed no later, and not long before.
#[must_use]
pub fn left(changed: Instant, recorded: Instant) -> bool {
    changed <= recorded && recorded.since(changed) <= RECORDED_WITHIN
}

#[cfg(test)]
mod tests;
