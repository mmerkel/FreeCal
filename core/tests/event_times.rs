//! How the Local Store keeps Event times: wall time plus Event Time Zone,
//! with UTC instants derived for range queries (ADR 0007).

mod support;

use chrono::DateTime;
use freecal_core::{CalendarId, Core, OccurrenceIdentity, ShownTimes};
use support::{Harness, all_day, date, draft, timed};

/// The title and time of each Occurrence on the dates `from` up to `to`
/// (exclusive).
fn shown(core: &Core, from: &str, to: &str) -> Vec<(String, ShownTimes)> {
    core.occurrences(date(from), date(to))
        .unwrap()
        .into_iter()
        .map(|occurrence| (occurrence.title, occurrence.shown_times))
        .collect()
}

fn home(core: &Core) -> CalendarId {
    support::calendar(core, "Home").id
}

/// Unix seconds of an RFC 3339 time.
fn seconds(rfc3339: &str) -> i64 {
    DateTime::parse_from_rfc3339(rfc3339).unwrap().timestamp()
}

/// The Log lines about recomputed instants this thread wrote.
mod captured_log {
    use std::cell::RefCell;
    use std::sync::Once;

    thread_local! {
        static LINES: RefCell<Vec<(log::Level, String)>> = const { RefCell::new(Vec::new()) };
    }

    struct Capture;

    impl log::Log for Capture {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            let line = record.args().to_string();
            if line.starts_with("Recomputed the instants") {
                LINES.with(|lines| lines.borrow_mut().push((record.level(), line)));
            }
        }

        fn flush(&self) {}
    }

    /// Starts capturing this thread's Log lines, forgetting earlier ones.
    pub(crate) fn start() {
        static INSTALL: Once = Once::new();
        INSTALL.call_once(|| {
            log::set_logger(&Capture).unwrap();
            log::set_max_level(log::LevelFilter::Info);
        });
        LINES.with(|lines| lines.borrow_mut().clear());
    }

    /// The Log lines about recomputed instants this thread wrote since
    /// [`start`], with their Log Levels.
    pub(crate) fn lines() -> Vec<(log::Level, String)> {
        LINES.with(|lines| lines.borrow().clone())
    }
}

/// The open recomputes the instants of the current Entry Versions and says
/// so in one info Log line, not a failure (ticket 239).
#[test]
fn utc_instants_from_other_time_zone_rules_are_recomputed_on_opening() {
    captured_log::start();
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    let call = core
        .create_event(draft(
            home,
            "Call",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        ))
        .unwrap();
    drop(core);
    harness.arrange_local_store(&format!(
        "UPDATE app_state SET time_zone_rules = '2020a';
         UPDATE derived_utc_instants SET start_utc = 0, end_utc = 60 WHERE {};",
        harness.derived_utc_instants(call.identity.event)
    ));

    let core = harness.open();

    assert_eq!(
        shown(&core, "2026-10-05", "2026-10-06"),
        [("Call".to_owned(), call.shown_times)]
    );
    assert!(shown(&core, "1970-01-01", "1970-01-02").is_empty());
    assert_eq!(
        captured_log::lines(),
        [(
            log::Level::Info,
            format!(
                "Recomputed the instants of the current Entry Versions, as the time zone \
                 rules changed from \"2020a\" to {}: 1 changed",
                chrono_tz::IANA_TZDB_VERSION
            )
        )]
    );
}

#[test]
fn a_time_the_clocks_skip_happens_shifted_by_the_gap() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);

    // On 29 March 2026, Berlin's clocks jump from 02:00 to 03:00.
    let gap = core
        .create_event(draft(
            home,
            "Gap",
            timed("2026-03-29T02:30:00", "2026-03-29T04:00:00"),
        ))
        .unwrap();
    harness.clock.set_time_zone("UTC");

    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(gap.identity.event))
            .unwrap()
            .shown_times,
        timed("2026-03-29T01:30:00", "2026-03-29T02:00:00")
    );
}

#[test]
fn a_time_the_clocks_repeat_is_the_first_one_and_round_trips() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    // On 25 October 2026, Berlin's clocks go back from 03:00 to 02:00.
    let shown_times = timed("2026-10-25T02:30:00", "2026-10-25T03:30:00");

    let repeated = core
        .create_event(draft(home, "Twice", shown_times))
        .unwrap();
    core.edit_event(
        repeated.identity.event,
        draft(home, "Twice, renamed", shown_times),
    )
    .unwrap();

    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(repeated.identity.event))
            .unwrap()
            .shown_times,
        shown_times
    );
    harness.clock.set_time_zone("UTC");
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(repeated.identity.event))
            .unwrap()
            .shown_times,
        timed("2026-10-25T00:30:00", "2026-10-25T02:30:00")
    );
}

#[test]
fn ranges_across_a_change_of_the_clocks_find_the_right_events() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    for (title, shown_times) in [
        (
            "Saturday",
            timed("2026-10-24T23:30:00", "2026-10-25T00:00:00"),
        ),
        (
            "Before",
            timed("2026-10-25T01:00:00", "2026-10-25T01:30:00"),
        ),
        ("After", timed("2026-10-25T23:30:00", "2026-10-26T00:00:00")),
        (
            "Monday",
            timed("2026-10-26T00:00:00", "2026-10-26T00:30:00"),
        ),
    ] {
        core.create_event(draft(home, title, shown_times)).unwrap();
    }

    let titles: Vec<String> = shown(&core, "2026-10-25", "2026-10-26")
        .into_iter()
        .map(|(title, _)| title)
        .collect();
    assert_eq!(titles, ["Before", "After"]);
}

#[test]
fn start_and_end_in_different_time_zones_are_shown_in_the_display_time_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    // Nothing creates such an Event before tickets 06 and 10: 23:00 in
    // Berlin until 00:30 in London, which is 01:30 in Berlin.
    harness.arrange_local_store(&format!(
        "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES ({}, 'x', 0);
         INSERT INTO entry_version (event_entry, title, all_day, start_at, end_at, start_zone,
             end_zone, location, description)
         VALUES (last_insert_rowid(), 'Flight', 0, '2026-10-05T23:00:00', '2026-10-06T00:30:00',
             'Europe/Berlin', 'Europe/London', '', '');
         INSERT INTO entry_version_span (entry_version, event_entry, \"begin\")
         SELECT id, event_entry, (SELECT max(id) FROM snapshot) FROM entry_version
         WHERE id = last_insert_rowid();
         INSERT INTO derived_utc_instants (event_entry, entry_version, all_day, start_utc,
             end_utc)
         SELECT event_entry, id, all_day, {}, {} FROM entry_version
         WHERE id = (SELECT max(id) FROM entry_version);",
        home.0,
        seconds("2026-10-05T21:00:00Z"),
        seconds("2026-10-05T23:30:00Z"),
    ));
    let flight = timed("2026-10-05T23:00:00", "2026-10-06T01:30:00");

    assert_eq!(
        shown(&core, "2026-10-05", "2026-10-06"),
        [("Flight".to_owned(), flight)]
    );
    assert_eq!(
        shown(&core, "2026-10-06", "2026-10-07"),
        [("Flight".to_owned(), flight)]
    );
    assert!(shown(&core, "2026-10-07", "2026-10-08").is_empty());

    let id = core
        .occurrences(date("2026-10-05"), date("2026-10-06"))
        .unwrap()[0]
        .identity
        .event;
    let later = timed("2026-10-05T23:00:00", "2026-10-06T02:30:00");
    core.edit_event(id, draft(home, "Flight", later)).unwrap();
    harness.clock.set_time_zone("Europe/London");

    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap()
            .shown_times,
        timed("2026-10-05T22:00:00", "2026-10-06T01:30:00")
    );
}

#[test]
fn occurrences_in_the_repeated_hour_are_ordered_by_when_they_happen() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    // On 25 October 2026, Berlin's clocks go back from 03:00 to 02:00. 02:45
    // entered in Berlin is the first 02:45 (00:45 UTC); 01:15 UTC is the
    // second 02:15.
    core.create_event(draft(
        home,
        "First",
        timed("2026-10-25T02:45:00", "2026-10-25T02:50:00"),
    ))
    .unwrap();
    harness.clock.set_time_zone("UTC");
    core.create_event(draft(
        home,
        "Second",
        timed("2026-10-25T01:15:00", "2026-10-25T01:20:00"),
    ))
    .unwrap();
    harness.clock.set_time_zone("Europe/Berlin");

    assert_eq!(
        shown(&core, "2026-10-25", "2026-10-26"),
        [
            (
                "First".to_owned(),
                timed("2026-10-25T02:45:00", "2026-10-25T02:50:00")
            ),
            (
                "Second".to_owned(),
                timed("2026-10-25T02:15:00", "2026-10-25T02:20:00")
            ),
        ]
    );
}

#[test]
fn all_day_occurrences_come_before_timed_ones_just_after_midnight() {
    let harness = Harness::new();
    let core = harness.open();
    let home = home(&core);
    // 00:30 in Berlin is 22:30 UTC the day before.
    core.create_event(draft(
        home,
        "Early",
        timed("2026-10-05T00:30:00", "2026-10-05T01:00:00"),
    ))
    .unwrap();
    core.create_event(draft(home, "Holiday", all_day("2026-10-05", "2026-10-06")))
        .unwrap();

    let titles: Vec<String> = shown(&core, "2026-10-05", "2026-10-06")
        .into_iter()
        .map(|(title, _)| title)
        .collect();
    assert_eq!(titles, ["Holiday", "Early"]);
}
