use jiff::tz::TimeZone;
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_ports::Instant;

use super::{left, recorded, Library, RECORDED_WITHIN};

fn at(stamp: &str) -> Option<Instant> {
    Instant::from_service_text(stamp)
}

fn on(zone: &str, stamp: &str) -> Option<Instant> {
    recorded(stamp, &TimeZone::get(zone).ok()?)
}

#[test]
fn a_stamp_is_read_on_the_clock_of_bazarr_s_own_zone() {
    for (zone, stamp, instant) in [
        ("UTC", "03/01/26 10:00:01", "2026-03-01T10:00:01Z"),
        (
            "Europe/Amsterdam",
            "03/01/26 10:00:01",
            "2026-03-01T09:00:01Z",
        ),
        (
            "Europe/Amsterdam",
            "07/01/26 10:00:01",
            "2026-07-01T08:00:01Z",
        ),
    ] {
        assert!(at(instant).is_some());
        assert_eq!(on(zone, stamp), at(instant));
    }
    for untold in ["10/25/26 02:30:00", "03/29/26 02:30:00", "yesterday", ""] {
        assert_eq!(on("Europe/Amsterdam", untold), None, "{untold}");
    }
    assert_eq!(on("UTC", "12/31/69 23:00:00"), None);
}

#[test]
fn a_file_is_as_bazarr_left_it_only_where_it_was_changed_shortly_before_it_was_recorded() {
    let record = Instant::from_seconds(1_772_359_201);
    for (changed, as_left) in [
        (record, true),
        (record.earlier(RECORDED_WITHIN), true),
        (record.earlier(RECORDED_WITHIN + 1), false),
        (record.later(1), false),
    ] {
        assert_eq!(left(changed, record), as_left);
    }
}

#[tokio::test]
async fn a_file_that_cannot_be_looked_at_has_no_time() {
    let scratch = Scratch::new("bazarr-library-times");
    let made = std::fs::create_dir_all(scratch.path().join("movies/folder"))
        .and_then(|()| std::fs::write(scratch.path().join("movies/a.nl.srt"), "1"))
        .and_then(|()| {
            std::os::unix::fs::symlink(
                scratch.path().join("movies/a.nl.srt"),
                scratch.path().join("movies/link.srt"),
            )
        });
    assert!(made.is_ok(), "{made:?}");
    let library = Library::beneath(scratch.path());
    assert!(library.changed("/movies/a.nl.srt").await.is_some());
    for unseen in [
        "/movies/link.srt",
        "/movies/folder",
        "/movies/gone.srt",
        "movies/a.nl.srt",
    ] {
        assert!(library.changed(unseen).await.is_none(), "{unseen}");
    }
    let unmounted = Library::beneath(scratch.path().join("nothing"));
    assert!(unmounted.changed("/movies/a.nl.srt").await.is_none());
}

#[tokio::test]
async fn a_file_put_there_since_it_was_written_was_changed_when_it_was_put_there() {
    let scratch = Scratch::new("bazarr-library-moved");
    let before = Instant::of(std::time::SystemTime::now());
    let old = scratch.path().join("old.srt");
    let moved = std::fs::File::create(&old)
        .and_then(|file| file.set_modified(before.earlier(7200).time()))
        .and_then(|()| std::fs::rename(&old, scratch.path().join("a.nl.srt")));
    assert!(moved.is_ok(), "{moved:?}");
    let library = Library::beneath(scratch.path());
    let changed = library.changed("/a.nl.srt").await;
    assert!(changed.is_some_and(|at| at >= before));
}
