mod support;

use support::reference;

use freecal_core::StaleChoice;
use freecal_core::{
    Calendar, CalendarId, Core, CoreError, EventEntryId, ExistingEvents, ImportFile, ImportOutcome,
    ImportPreview, OccurrenceDetails, Signal, link_allowed,
};
use support::{Harness, calendar, date, details, event, ics, import, recurrence_id, timed};

fn preview(core: &Core, calendar_id: CalendarId, contents: Vec<u8>) -> ImportPreview {
    core.preview_import(&ImportFile::new("events.ics", contents), calendar_id)
        .unwrap()
}

/// Imports `body`, a file's events, into `home`, updating the Events it
/// has.
fn update(core: &Core, home: &Calendar, body: &str) -> ImportOutcome {
    import(core, home.id, ics(body), ExistingEvents::Update)
}

/// Every Event of the shown Calendars, with everything its details show.
fn contents(core: &Core) -> Vec<OccurrenceDetails> {
    core.occurrences(date("2000-01-01"), date("2100-01-01"))
        .unwrap()
        .into_iter()
        .map(|occurrence| details(core, occurrence.reference.identity.event))
        .collect()
}

fn titled(core: &Core, title: &str) -> Vec<OccurrenceDetails> {
    contents(core)
        .into_iter()
        .filter(|event| event.title == title)
        .collect()
}

/// `details` named as at the Snapshot `read` was read at: what a read
/// shows apart from the Snapshot, which a read after a write names anew.
fn at_snapshot_of(mut details: OccurrenceDetails, read: &OccurrenceDetails) -> OccurrenceDetails {
    details.reference.snapshot = read.reference.snapshot;
    details
}

fn the_one(core: &Core, title: &str) -> OccurrenceDetails {
    let mut found = titled(core, title);
    assert_eq!(found.len(), 1, "one Event titled {title:?}");
    found.remove(0)
}

const MONDAY: (&str, &str) = ("DTSTART:20261005T070000Z", "DTEND:20261005T080000Z");
const TUESDAY: (&str, &str) = ("DTSTART:20261006T070000Z", "DTEND:20261006T080000Z");

/// A Calendar holding the imported Event `kept`, with no Signals recorded.
/// How many Snapshots the Local Store holds.
fn snapshots(harness: &Harness) -> i64 {
    harness.read_local_store::<i64>("SELECT count(*) FROM snapshot")[0]
}

fn calendar_with_kept(harness: &Harness, core: &Core) -> Calendar {
    let home = calendar(core, "Home");
    import(
        core,
        home.id,
        ics(&event("kept", MONDAY.0, MONDAY.1)),
        ExistingEvents::Skip,
    );
    harness.signals.clear();
    home
}

/// `kept` moved to Tuesday, and a new Event `new`.
fn kept_moved_and_new() -> Vec<u8> {
    ics(&[
        event("kept", TUESDAY.0, TUESDAY.1),
        event("new", MONDAY.0, MONDAY.1),
    ]
    .concat())
}

#[test]
fn new_events_are_stored_with_their_fields_and_uids() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let contents = ics(
        "BEGIN:VEVENT\nUID:dentist\nSUMMARY:Dentist\nLOCATION:Main Street 1\n\
         DESCRIPTION:Bring the card\\, please\nDTSTART;TZID=Europe/Berlin:20261005T090000\n\
         DTEND;TZID=Europe/Berlin:20261005T103000\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:holiday\nSUMMARY:Holiday\nDTSTART;VALUE=DATE:20261005\n\
         DTEND;VALUE=DATE:20261007\nEND:VEVENT\n",
    );
    harness.signals.clear();

    let outcome = import(&core, home.id, contents.clone(), ExistingEvents::Skip);

    assert_eq!(
        (outcome.imported, outcome.updated, outcome.skipped),
        (2, 0, 0)
    );
    let dentist = the_one(&core, "Dentist");
    assert_eq!(dentist.calendar_id, home.id);
    assert_eq!(
        dentist.shown_times,
        timed("2026-10-05T09:00:00", "2026-10-05T10:30:00")
    );
    assert_eq!(dentist.location.text, "Main Street 1");
    assert_eq!(dentist.description.text, "Bring the card, please");
    assert_eq!(dentist.pinned_zone, None);
    assert_eq!(
        the_one(&core, "Holiday").shown_times,
        support::all_day("2026-10-05", "2026-10-07")
    );
    // Their UIDs are the file's: importing it again finds them.
    let again = preview(&core, home.id, contents);
    assert_eq!((again.new_events, again.existing_events), (0, 2));
    assert_eq!(
        harness.signals.received(),
        [Signal::OccurrencesChanged {
            calendar_ids: vec![home.id]
        }]
    );
}

#[test]
fn update_changes_events_the_calendar_has_and_adds_the_others() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let kept = the_one(&core, "kept");

    let outcome = import(&core, home.id, kept_moved_and_new(), ExistingEvents::Update);

    assert_eq!(
        (outcome.imported, outcome.updated, outcome.skipped),
        (1, 1, 0)
    );
    let updated = the_one(&core, "kept");
    assert_eq!(
        updated.reference.identity.event,
        kept.reference.identity.event
    );
    assert_eq!(
        updated.shown_times,
        timed("2026-10-06T09:00:00", "2026-10-06T10:00:00")
    );
    assert_eq!(titled(&core, "new").len(), 1);
}

#[test]
fn skip_leaves_events_the_calendar_has_as_they_are() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let kept = the_one(&core, "kept");

    let outcome = import(&core, home.id, kept_moved_and_new(), ExistingEvents::Skip);

    assert_eq!(
        (outcome.imported, outcome.updated, outcome.skipped),
        (1, 0, 1)
    );
    assert_eq!(at_snapshot_of(the_one(&core, "kept"), &kept), kept);
    assert_eq!(titled(&core, "new").len(), 1);
}

#[test]
fn copy_adds_events_the_calendar_has_as_new_events_beside_them() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let kept = the_one(&core, "kept");

    let outcome = import(&core, home.id, kept_moved_and_new(), ExistingEvents::Copy);

    assert_eq!(
        (outcome.imported, outcome.updated, outcome.skipped),
        (2, 0, 0)
    );
    let both = titled(&core, "kept");
    assert_eq!(both.len(), 2);
    assert!(
        both.iter()
            .cloned()
            .any(|one| at_snapshot_of(one, &kept) == kept)
    );
    assert!(both.iter().any(
        |copy| copy.reference.identity.event != kept.reference.identity.event
            && copy.shown_times == timed("2026-10-06T09:00:00", "2026-10-06T10:00:00")
    ));
}

#[test]
fn an_import_into_a_read_only_calendar_is_refused_and_stores_nothing() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let preview = preview(&core, home.id, kept_moved_and_new());
    harness.arrange_local_store(&format!(
        "UPDATE calendar SET read_only = 1 WHERE id = {}",
        home.id.0
    ));
    harness.signals.clear();

    let refused = core.run_import(&preview, ExistingEvents::Update);

    assert!(matches!(refused, Err(CoreError::CalendarReadOnly(id)) if id == home.id));
    assert_eq!(contents(&core), []);
    assert_eq!(harness.signals.received(), []);
}

#[test]
fn an_import_into_a_read_only_calendar_is_refused_even_when_it_would_skip_every_event() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let preview = preview(&core, home.id, ics(&event("kept", TUESDAY.0, TUESDAY.1)));
    harness.arrange_local_store(&format!(
        "UPDATE calendar SET read_only = 1 WHERE id = {}",
        home.id.0
    ));

    let refused = core.run_import(&preview, ExistingEvents::Skip);

    assert!(matches!(refused, Err(CoreError::CalendarReadOnly(id)) if id == home.id));
    assert_eq!(harness.signals.received(), []);
}

#[test]
fn an_import_that_changes_nothing_is_no_snapshot_and_sends_no_signal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let snapshots = snapshots(&harness);

    let outcome = import(
        &core,
        home.id,
        ics(&event("kept", TUESDAY.0, TUESDAY.1)),
        ExistingEvents::Skip,
    );

    assert_eq!(outcome.skipped, 1);
    assert_eq!(self::snapshots(&harness), snapshots);
    assert_eq!(harness.signals.received(), []);
}

#[test]
fn an_update_that_leaves_every_event_as_it_was_is_no_snapshot_and_sends_no_signal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar_with_kept(&harness, &core);
    let kept = the_one(&core, "kept");
    let snapshots = snapshots(&harness);

    let outcome = import(
        &core,
        home.id,
        ics(&event("kept", MONDAY.0, MONDAY.1)),
        ExistingEvents::Update,
    );

    assert_eq!(
        (outcome.imported, outcome.updated, outcome.skipped),
        (0, 1, 0)
    );
    assert_eq!(self::snapshots(&harness), snapshots);
    assert_eq!(the_one(&core, "kept"), kept);
    assert_eq!(harness.signals.received(), []);
}

mod pinned_zones {
    use super::*;

    const FLOATING: (&str, &str) = ("DTSTART:20261005T090000", "DTEND:20261005T100000");

    fn pinned_event(core: &Core) -> (Calendar, EventEntryId) {
        let home = calendar(core, "Home");
        import(
            core,
            home.id,
            ics(&event("floating", FLOATING.0, FLOATING.1)),
            ExistingEvents::Skip,
        );
        (home, the_one(core, "floating").reference.identity.event)
    }

    #[test]
    fn an_event_with_a_pinned_zone_says_which() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();

        let (_, id) = pinned_event(&core);

        let event = details(&core, id);
        assert_eq!(event.pinned_zone.as_deref(), Some("Europe/Berlin"));
        assert_eq!(
            event.shown_times,
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00")
        );
    }

    #[test]
    fn the_mark_goes_when_the_user_changes_the_time_and_stays_otherwise() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, renamed) = pinned_event(&core);
        let other = import(
            &core,
            home.id,
            ics(&event("rescheduled", FLOATING.0, FLOATING.1)),
            ExistingEvents::Skip,
        );
        assert_eq!(other.imported, 1);
        let rescheduled = the_one(&core, "rescheduled").reference.identity.event;
        let shown_times = details(&core, renamed).shown_times;

        core.edit_event(
            &reference(&core, renamed),
            None,
            StaleChoice::Refuse,
            support::draft(home.id, "Renamed", shown_times),
        )
        .unwrap();
        core.reschedule_event(
            &reference(&core, rescheduled),
            None,
            StaleChoice::Refuse,
            timed("2026-10-05T11:00:00", "2026-10-05T12:00:00"),
        )
        .unwrap();

        assert_eq!(
            details(&core, renamed).pinned_zone.as_deref(),
            Some("Europe/Berlin")
        );
        assert_eq!(details(&core, rescheduled).pinned_zone, None);
    }

    #[test]
    fn an_update_still_floating_keeps_the_zone_pinned_before() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, id) = pinned_event(&core);
        harness.clock.set_time_zone("America/New_York");

        import(
            &core,
            home.id,
            ics(&event(
                "floating",
                "DTSTART:20261005T110000",
                "DTEND:20261005T120000",
            )),
            ExistingEvents::Update,
        );

        let event = details(&core, id);
        assert_eq!(event.pinned_zone.as_deref(), Some("Europe/Berlin"));
        // 11:00 in Berlin is 5:00 in New York.
        assert_eq!(
            event.shown_times,
            timed("2026-10-05T05:00:00", "2026-10-05T06:00:00")
        );
    }

    #[test]
    fn an_update_floating_at_one_end_takes_the_zone_of_the_other() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, id) = pinned_event(&core);
        harness.clock.set_time_zone("America/New_York");

        import(
            &core,
            home.id,
            ics(&event(
                "floating",
                "DTSTART:20261005T110000",
                "DTEND;TZID=America/New_York:20261005T120000",
            )),
            ExistingEvents::Update,
        );

        let event = details(&core, id);
        assert_eq!(event.pinned_zone.as_deref(), Some("America/New_York"));
        assert_eq!(
            event.shown_times,
            timed("2026-10-05T11:00:00", "2026-10-05T12:00:00")
        );
    }

    #[test]
    fn an_update_with_a_zone_loses_the_mark() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, id) = pinned_event(&core);

        import(
            &core,
            home.id,
            ics(&event(
                "floating",
                "DTSTART;TZID=America/New_York:20261005T090000",
                "DTEND;TZID=America/New_York:20261005T100000",
            )),
            ExistingEvents::Update,
        );

        let event = details(&core, id);
        assert_eq!(event.pinned_zone, None);
        assert_eq!(
            event.shown_times,
            timed("2026-10-05T15:00:00", "2026-10-05T16:00:00")
        );
    }
}

/// Ticket 255: an imported Event that isn't an Exception replaces every
/// Event with its UID; of the stored Exceptions only those the file has
/// too stay, as the file's.
mod a_recurring_event_replaces_its_uid {
    use super::*;

    use freecal_core::LeftOutReason;
    use support::{asks, draft, newest_snapshot, october_starts as starts};

    /// Daily at 07:00 UTC, 09:00 in Berlin, from 5 to 7 October.
    const DAILY: &str = "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T080000Z\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n";

    /// An Exception of `DAILY` titled `title`, for the Occurrence of 6
    /// October as `recurrence_id` names it, moved to 12:00 in Berlin.
    fn moved(title: &str, recurrence_id: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:daily\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
             DTSTART:20261006T100000Z\nDTEND:20261006T110000Z\nEND:VEVENT\n"
        )
    }

    const SIXTH: &str = ":20261006T070000Z";

    /// A Calendar holding `Moved`, an Exception of `DAILY` stored alone.
    fn with_moved_alone(core: &Core) -> Calendar {
        let home = calendar(core, "Home");
        update(core, &home, &moved("Moved", SIXTH));
        assert_eq!(starts(core, "Moved"), ["2026-10-06 12:00:00"]);
        home
    }

    fn outcome(updated: usize, skipped: usize, removed: usize) -> ImportOutcome {
        ImportOutcome {
            imported: 0,
            updated,
            skipped,
            removed,
            left_out: 0,
        }
    }

    /// Two Exceptions alone in one file for one Occurrence, spelled in two
    /// zones: the higher SEQUENCE is kept, wherever it stands in the file.
    #[test]
    fn of_two_exceptions_alone_for_one_occurrence_the_higher_sequence_is_kept() {
        let newer = moved("Newer", SIXTH).replace("END:VEVENT", "SEQUENCE:2\nEND:VEVENT");
        let older = moved("Older", ";TZID=Europe/Berlin:20261006T090000")
            .replace("END:VEVENT", "SEQUENCE:1\nEND:VEVENT");

        for body in [format!("{newer}{older}"), format!("{older}{newer}")] {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home");
            update(&core, &home, &body);

            assert_eq!(starts(&core, "Newer"), ["2026-10-06 12:00:00"]);
            assert!(starts(&core, "Older").is_empty());
        }
    }

    #[test]
    fn an_exception_stored_alone_that_the_file_lacks_is_removed_and_counted() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);

        assert_eq!(update(&core, &home, DAILY), outcome(1, 0, 1));

        assert!(starts(&core, "Moved").is_empty());
        assert_eq!(
            starts(&core, "Daily"),
            [
                "2026-10-05 09:00:00",
                "2026-10-06 09:00:00",
                "2026-10-07 09:00:00"
            ]
        );
    }

    #[test]
    fn the_files_own_exception_for_the_occurrence_shows_and_none_counts_as_removed() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);

        let file = format!("{DAILY}{}", moved("Moved again", SIXTH));
        assert_eq!(update(&core, &home, &file), outcome(1, 0, 0));

        assert!(starts(&core, "Moved").is_empty());
        assert_eq!(starts(&core, "Moved again"), ["2026-10-06 12:00:00"]);
        assert_eq!(starts(&core, "Daily").len(), 2);
    }

    /// The titles of the Occurrences on 6 October.
    fn titles_on_the_sixth(core: &Core) -> Vec<String> {
        (core
            .occurrences(date("2026-10-06"), date("2026-10-07"))
            .unwrap())
        .into_iter()
        .map(|occurrence| occurrence.title)
        .collect()
    }

    /// An Exception stored alone, then one naming its instant in another
    /// zone: both are in UTC (ADR 0022), so the second replaces the first.
    #[test]
    fn an_exception_naming_the_same_instant_in_another_zone_replaces_the_stored_one() {
        for recurrence_id in [
            ";TZID=Europe/Berlin:20261006T090000",
            ";TZID=America/New_York:20261006T030000",
            SIXTH,
        ] {
            let harness = Harness::new();
            let core = harness.open();
            let home = with_moved_alone(&core);

            let outcome_of = update(&core, &home, &moved("Moved again", recurrence_id));

            assert_eq!(outcome_of, outcome(1, 0, 0), "{recurrence_id}");
            assert_eq!(
                titles_on_the_sixth(&core),
                ["Moved again"],
                "{recurrence_id}"
            );
            assert_eq!(
                update(&core, &home, DAILY),
                outcome(1, 0, 1),
                "{recurrence_id}"
            );
            assert_eq!(titles_on_the_sixth(&core), ["Daily"], "{recurrence_id}");
        }
    }

    #[test]
    fn an_event_that_does_not_repeat_removes_the_stored_exception_and_counts_it() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);
        let once = "BEGIN:VEVENT\nUID:daily\nSUMMARY:Once\nDTSTART:20261005T070000Z\n\
             DTEND:20261005T080000Z\nEND:VEVENT\n";

        assert_eq!(update(&core, &home, once), outcome(1, 0, 1));

        assert!(starts(&core, "Moved").is_empty());
        assert_eq!(starts(&core, "Once"), ["2026-10-05 09:00:00"]);
    }

    #[test]
    fn skip_leaves_the_stored_exception_as_it_is() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);

        let skipped = import(&core, home.id, ics(DAILY), ExistingEvents::Skip);

        assert_eq!(skipped, outcome(0, 1, 0));
        assert_eq!(starts(&core, "Moved"), ["2026-10-06 12:00:00"]);
        assert!(starts(&core, "Daily").is_empty());
    }

    #[test]
    fn copy_leaves_the_stored_exception_as_it_is() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);

        let copied = import(&core, home.id, ics(DAILY), ExistingEvents::Copy);

        assert_eq!(
            copied,
            ImportOutcome {
                imported: 1,
                ..outcome(0, 0, 0)
            }
        );
        assert_eq!(starts(&core, "Moved"), ["2026-10-06 12:00:00"]);
        assert_eq!(starts(&core, "Daily").len(), 3);
    }

    #[test]
    fn an_undo_of_the_import_brings_the_removed_exception_back() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);
        update(&core, &home, DAILY);

        core.ctrl_z().unwrap();

        assert_eq!(starts(&core, "Moved"), ["2026-10-06 12:00:00"]);
        assert!(starts(&core, "Daily").is_empty());
    }

    /// `DAILY` with its times in Berlin.
    fn daily_in_berlin() -> String {
        DAILY.replace(
            "DTSTART:20261005T070000Z\nDTEND:20261005T080000Z",
            "DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000",
        )
    }

    /// The Undo of a rename of an Exception stored alone, after its
    /// Recurring Event arrived with its own Exception for that Occurrence,
    /// in another form: the later import is found as a later change.
    #[test]
    fn an_undo_of_a_change_to_the_exception_stored_alone_asks_after_its_recurring_event_arrived() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);
        let alone = core
            .occurrences(date("2026-10-06"), date("2026-10-07"))
            .unwrap()
            .remove(0);
        core.edit_event(
            &reference(&core, alone.reference.identity.event),
            None,
            StaleChoice::Refuse,
            draft(home.id, "Moved, renamed", alone.shown_times),
        )
        .unwrap();
        let renamed = newest_snapshot(&harness);
        let file = format!("{}{}", daily_in_berlin(), moved("Moved again", SIXTH));
        update(&core, &home, &file);
        let arrived = newest_snapshot(&harness);

        let asked = asks(core.undo_snapshot(renamed, None, None).unwrap());

        let [left_out] = asked.left_out.as_slice() else {
            panic!("one Occurrence left out: {asked:?}");
        };
        let LeftOutReason::Conflict { later_changes } = &left_out.reason else {
            panic!("a Conflict: {asked:?}");
        };
        let snapshots: Vec<_> = later_changes.iter().map(|later| later.snapshot).collect();
        // The Recurring Event and the Occurrence: the one stored alone and
        // the Recurring Event's own Exception name it alike (ADR 0022).
        assert_eq!(snapshots, [arrived; 2]);
        assert_eq!(titles_on_the_sixth(&core), ["Moved again"]);
    }

    /// The Exception stored alone holds its recurrence ID in UTC, the
    /// file's own one in Berlin, its Recurring Event's zone (ADR 0022): the
    /// Undo takes back the one and brings back the other.
    #[test]
    fn an_undo_brings_back_the_exception_the_files_own_one_spelled_differently_replaced() {
        let harness = Harness::new();
        let core = harness.open();
        let home = with_moved_alone(&core);
        let file = format!("{}{}", daily_in_berlin(), moved("Moved again", SIXTH));
        assert_eq!(update(&core, &home, &file), outcome(1, 0, 0));
        assert_eq!(titles_on_the_sixth(&core), ["Moved again"]);

        core.ctrl_z().unwrap();

        assert_eq!(titles_on_the_sixth(&core), ["Moved"]);
        assert!(starts(&core, "Daily").is_empty());
    }
}

/// An Event that doesn't repeat has no Exceptions (RFC 5545, ADR 0022): an
/// import makes each a single Event of its own.
mod exceptions_of_an_event_that_does_not_repeat {
    use super::*;

    use support::october_starts as starts;

    const ONCE: &str = "BEGIN:VEVENT\nUID:once\nSUMMARY:Once\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T080000Z\nEND:VEVENT\n";

    /// An "Exception" of `ONCE` titled `title`, naming the Occurrence
    /// `recurrence_id`, at 12:00 in Berlin on 6 October.
    fn exception(title: &str, recurrence_id: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:once\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
             DTSTART:20261006T100000Z\nDTEND:20261006T110000Z\nEND:VEVENT\n"
        )
    }

    /// The UIDs and recurrence IDs of the current Entry Versions.
    fn stored(harness: &Harness) -> Vec<String> {
        harness.read_local_store::<String>(
            "SELECT uid || ' ' || coalesce(recurrence_id, '-') FROM current_entry_version ORDER BY uid",
        )
    }

    /// The UIDs of the single Events split from `ONCE`, in the order they
    /// are stored, each checked to be a name-based UUID (v5) and to have no
    /// recurrence ID.
    fn split_uids(harness: &Harness) -> Vec<String> {
        stored(harness)
            .into_iter()
            .filter(|row| row != "once -")
            .map(|row| {
                let uid = row.strip_suffix(" -").expect("a single Event").to_owned();
                let uuid = uuid::Uuid::parse_str(&uid).expect("a UUID");
                assert_eq!(uuid.get_version(), Some(uuid::Version::Sha1));
                uid
            })
            .collect()
    }

    #[test]
    fn a_file_with_one_and_two_exceptions_gives_three_single_events_found_again_on_update() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let file = [
            ONCE,
            &exception("First", ":20261006T070000Z"),
            &exception("Second", ";TZID=Europe/Berlin:20261007T090000"),
        ]
        .concat();

        let first = update(&core, &home, &file);

        assert_eq!((first.imported, first.updated), (3, 0));
        assert!(stored(&harness).contains(&"once -".to_owned()));
        let split = split_uids(&harness);
        assert_eq!(split.len(), 2);
        assert_ne!(split[0], split[1]);
        assert_eq!(starts(&core, "Once"), ["2026-10-05 09:00:00"]);
        assert_eq!(starts(&core, "First"), ["2026-10-06 12:00:00"]);
        assert_eq!(starts(&core, "Second"), ["2026-10-06 12:00:00"]);

        let again = update(&core, &home, &file);

        assert_eq!((again.imported, again.updated, again.removed), (0, 3, 0));
        assert_eq!(split_uids(&harness), split);
    }

    /// The same names the same Occurrence however the file spells it, so
    /// the UID it is split under is the same too.
    #[test]
    fn an_exception_spelled_in_another_zone_finds_its_single_event_again() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        update(
            &core,
            &home,
            &[ONCE, &exception("First", ":20261006T070000Z")].concat(),
        );

        let file = [
            ONCE,
            &exception("Renamed", ";TZID=America/New_York:20261006T030000"),
        ]
        .concat();
        update(&core, &home, &file);

        assert!(starts(&core, "First").is_empty());
        assert_eq!(starts(&core, "Renamed"), ["2026-10-06 12:00:00"]);
    }

    /// An Exception in a file of its own, beside the stored Event that
    /// doesn't repeat, is a single Event too, under the UID it gets beside
    /// that Event in one file.
    #[test]
    fn an_exception_imported_alone_beside_the_stored_event_is_a_single_event() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        update(&core, &home, ONCE);

        update(
            &core,
            &home,
            &exception("First", ";TZID=Europe/Berlin:20261006T090000"),
        );

        let in_one_file = Harness::new();
        let other = in_one_file.open();
        let other_home = calendar(&other, "Home");
        update(
            &other,
            &other_home,
            &[ONCE, &exception("First", ":20261006T070000Z")].concat(),
        );
        assert_eq!(stored(&harness).len(), 2);
        assert_eq!(split_uids(&harness), split_uids(&in_one_file));
        assert_eq!(starts(&core, "Once"), ["2026-10-05 09:00:00"]);
        assert_eq!(starts(&core, "First"), ["2026-10-06 12:00:00"]);
    }
}

/// A floating version is read in the zone its UID was pinned to (ADR 0007,
/// rule 2), so its rule and recurrence IDs come out in that zone too.
mod read_in_the_pinned_zone {
    use super::*;

    use support::{floating_daily as daily, october_starts as starts};

    /// Imports `body` into a new Calendar with the Display Time Zone in New
    /// York, west of Berlin, the zone the harness then returns to.
    fn pinned_in_new_york(harness: &Harness, core: &Core, body: &str) -> Calendar {
        harness.clock.set_time_zone("America/New_York");
        let home = calendar(core, "Home");
        import(core, home.id, ics(body), ExistingEvents::Skip);
        harness.clock.set_time_zone("Europe/Berlin");
        home
    }

    #[test]
    fn an_until_on_the_last_occurrence_keeps_it() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;UNTIL=20261007T090000";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        update(&core, &home, &daily("Daily renamed", rule, ""));

        // 09:00 in New York, shown in Berlin.
        assert_eq!(
            starts(&core, "Daily renamed"),
            [
                "2026-10-05 15:00:00",
                "2026-10-06 15:00:00",
                "2026-10-07 15:00:00"
            ]
        );
        assert_eq!(
            harness.read_local_store::<String>("SELECT rrule FROM current_entry_version"),
            ["FREQ=DAILY;UNTIL=20261007T130000Z"]
        );
    }

    #[test]
    fn an_until_on_the_first_start_leaves_one_occurrence() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;UNTIL=20261005T090000";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        update(&core, &home, &daily("Daily renamed", rule, ""));

        assert_eq!(starts(&core, "Daily renamed"), ["2026-10-05 15:00:00"]);
    }

    #[test]
    fn a_new_exception_gets_the_zone_of_its_recurring_event() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;COUNT=3";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        update(
            &core,
            &home,
            &(daily("Daily", rule, "") + support::FLOATING_DAILY_MOVED),
        );

        assert_eq!(
            starts(&core, "Daily"),
            ["2026-10-05 15:00:00", "2026-10-07 15:00:00"]
        );
        assert_eq!(starts(&core, "Moved"), ["2026-10-06 17:00:00"]);
        let moved = the_one(&core, "Moved");
        assert_eq!(moved.pinned_zone.as_deref(), Some("America/New_York"));
    }

    /// ADR 0022: an Exception imported without its Recurring Event, which
    /// the Calendar holds, takes the recurrence ID's form of its start, as
    /// the reader gives one beside its Recurring Event; the Store Check's
    /// read-back finds any other.
    #[test]
    fn an_exception_imported_alone_takes_the_form_of_its_recurring_events_start() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;COUNT=3";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        update(&core, &home, &late("RECURRENCE-ID:20261007T090000"));

        assert_eq!(
            starts(&core, "Daily"),
            ["2026-10-05 15:00:00", "2026-10-06 15:00:00"]
        );
        assert_eq!(starts(&core, "Late"), ["2026-10-07 17:00:00"]);
    }

    /// An Exception in another file of the import than its Recurring Event
    /// joins it as one in the same file would.
    #[test]
    fn an_exception_in_another_file_takes_the_form_of_its_recurring_events_start() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        harness.clock.set_time_zone("America/New_York");

        let files = support::zip(&[
            (
                "Calendar/a.ics",
                &ics(&daily("Daily", "FREQ=DAILY;COUNT=3", "")),
            ),
            (
                "Calendar/b.ics",
                &ics(&late("RECURRENCE-ID:20261007T090000")),
            ),
        ]);
        core.run_import(
            &core
                .preview_import(&ImportFile::new("takeout.zip", files), home.id)
                .unwrap(),
            ExistingEvents::Skip,
        )
        .unwrap();

        harness.clock.set_time_zone("Europe/Berlin");
        assert_eq!(starts(&core, "Late"), ["2026-10-07 17:00:00"]);
    }

    /// ADR 0007, rule 5: the preview counts the zone the Events keep.
    #[test]
    fn the_preview_counts_the_zone_a_new_version_keeps() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;COUNT=3";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        let previewed = preview(&core, home.id, ics(&daily("Daily renamed", rule, "")));

        assert_eq!(
            previewed.summary().pinned,
            [freecal_core::PinnedZone {
                zone: "America/New_York".to_owned(),
                events: 1
            }]
        );
    }

    /// The decision of 2026-11-30: the preview reads the file before the
    /// user picks what happens to Events the Calendar has, so a copy is read
    /// in the Pinned Zone of the UID it copies.
    #[test]
    fn a_copy_keeps_the_zone_of_the_uid_it_copies() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;COUNT=3";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, ""));

        import(
            &core,
            home.id,
            ics(&daily("Copy", rule, "")),
            ExistingEvents::Copy,
        );

        assert_eq!(
            starts(&core, "Copy"),
            [
                "2026-10-05 15:00:00",
                "2026-10-06 15:00:00",
                "2026-10-07 15:00:00"
            ]
        );
        assert!(
            titled(&core, "Copy")
                .iter()
                .all(|copy| copy.pinned_zone.as_deref() == Some("America/New_York"))
        );
    }

    #[test]
    fn an_excluded_date_in_utc_stays_cancelled() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rule = "FREQ=DAILY;COUNT=3";
        // 09:00 in New York on 6 October.
        let excluded = "EXDATE:20261006T130000Z\n";
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", rule, excluded));

        update(&core, &home, &daily("Daily renamed", rule, excluded));

        assert_eq!(
            starts(&core, "Daily renamed"),
            ["2026-10-05 15:00:00", "2026-10-07 15:00:00"]
        );
    }

    #[test]
    fn a_uid_never_pinned_is_pinned_to_the_display_time_zone() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = pinned_in_new_york(&harness, &core, &daily("Daily", "FREQ=DAILY;COUNT=1", ""));

        import(
            &core,
            home.id,
            ics(&event(
                "standup",
                "DTSTART:20261006T090000",
                "DTEND:20261006T093000",
            )),
            ExistingEvents::Skip,
        );

        let standup = the_one(&core, "standup");
        assert_eq!(standup.pinned_zone.as_deref(), Some("Europe/Berlin"));
        assert_eq!(starts(&core, "standup"), ["2026-10-06 09:00:00"]);
    }

    /// An Exception of `daily` for 6 October, titled `title`, from 11:00 to
    /// 11:30, starting in `start`, a whole line.
    fn exception(title: &str, recurrence_id: &str, start: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:daily\nSUMMARY:{title}\n{recurrence_id}\n{start}\n\
             DTEND:20261006T113000\nEND:VEVENT\n"
        )
    }

    /// A floating Exception of `daily` for 7 October, titled "Late", from
    /// 11:00 to 11:30, with the recurrence ID `recurrence_id`, a whole line.
    fn late(recurrence_id: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:daily\nSUMMARY:Late\n{recurrence_id}\n\
             DTSTART:20261007T110000\nDTEND:20261007T113000\nEND:VEVENT\n"
        )
    }

    /// An Exception with a zone at one end only is pinned to the zone of the
    /// other (rule 3), which RFC 5545 allows within a floating Recurring
    /// Event: the UID then has Events pinned to different zones, and its
    /// Recurring Event's decides (decision for review in ticket 235).
    #[test]
    fn a_uid_pinned_to_several_zones_reads_in_its_recurring_events() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rid = "RECURRENCE-ID:20261006T090000";
        let tokyo = "DTSTART;TZID=Asia/Tokyo:20261006T110000";
        let body = daily("Daily", "FREQ=DAILY;COUNT=3", "") + &exception("Moved", rid, tokyo);
        let home = pinned_in_new_york(&harness, &core, &body);
        assert_eq!(
            the_one(&core, "Moved").pinned_zone.as_deref(),
            Some("Asia/Tokyo")
        );

        update(
            &core,
            &home,
            &(body + &late("RECURRENCE-ID:20261007T090000")),
        );

        let late = the_one(&core, "Late");
        assert_eq!(late.pinned_zone.as_deref(), Some("America/New_York"));
        // 11:00 in New York, shown in Berlin.
        assert_eq!(starts(&core, "Late"), ["2026-10-07 17:00:00"]);
    }

    /// A Recurring Event with zones of its own isn't pinned, so the first
    /// pinned Exception decides, though its zone came from its own other
    /// end (decision for review in ticket 235).
    #[test]
    fn a_uid_whose_recurring_event_isnt_pinned_reads_in_its_first_pinned_exceptions() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let recurring = "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\n\
                         DTSTART;TZID=America/New_York:20261005T090000\n\
                         DTEND;TZID=America/New_York:20261005T093000\n\
                         RRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n"
            .to_owned();
        let body = recurring
            + &exception(
                "Moved",
                "RECURRENCE-ID;TZID=America/New_York:20261006T090000",
                "DTSTART;TZID=Asia/Tokyo:20261006T110000",
            );
        import(&core, home.id, ics(&body), ExistingEvents::Skip);

        let late_rid = "RECURRENCE-ID;TZID=America/New_York:20261007T090000";
        update(&core, &home, &(body + &late(late_rid)));

        let late = the_one(&core, "Late");
        assert_eq!(late.pinned_zone.as_deref(), Some("Asia/Tokyo"));
        // 11:00 in Tokyo is 04:00 in Berlin.
        assert_eq!(starts(&core, "Late"), ["2026-10-07 04:00:00"]);
    }

    /// Exceptions without their Recurring Event are Events of their own
    /// (ticket 88); the first pinned one keeps the UID's floating times in
    /// its zone (rule 2).
    #[test]
    fn exceptions_without_their_recurring_event_keep_their_pinned_zone() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let rid = "RECURRENCE-ID:20261006T090000";
        let floating = "DTSTART:20261006T110000";
        let home = pinned_in_new_york(&harness, &core, &exception("Moved", rid, floating));

        update(&core, &home, &exception("Moved again", rid, floating));

        let moved = the_one(&core, "Moved again");
        assert_eq!(moved.pinned_zone.as_deref(), Some("America/New_York"));
        assert_eq!(starts(&core, "Moved again"), ["2026-10-06 17:00:00"]);
    }
}

mod hostile {
    use super::*;
    use icalendar::{Component, EventLike};

    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../../fixtures/hostile-event.json")).unwrap()
    }

    fn field(name: &str) -> String {
        fixture()[name].as_str().unwrap().to_owned()
    }

    #[test]
    fn it_is_stored_and_read_back_as_text_and_allowed_links() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let file = icalendar::Calendar::new()
            .push(
                icalendar::Event::new()
                    .uid("hostile")
                    .summary(&field("title"))
                    .location(&field("location"))
                    .description(&field("description"))
                    .starts(support::time("2026-10-05T09:00:00"))
                    .ends(support::time("2026-10-05T10:00:00"))
                    .done(),
            )
            .done()
            .to_string()
            .into_bytes();

        let outcome = import(&core, home.id, file, ExistingEvents::Skip);

        assert_eq!(outcome.imported, 1);
        // The reader makes each line break a line feed (ticket 238).
        let event = the_one(&core, &field("title").replace("\r\n", "\n"));
        assert_eq!(event.location.text, field("location"));
        assert_eq!(
            serde_json::to_value(&event.description).unwrap(),
            fixture()["expected"]["html"]
        );
        assert_eq!(
            serde_json::to_value(&event.location).unwrap(),
            fixture()["expected"]["location"]
        );
        for piece in event
            .description
            .paragraphs
            .iter()
            .chain(&event.location.paragraphs)
            .flatten()
        {
            if let freecal_core::Piece::Link { url, .. } = piece {
                assert!(link_allowed(url), "{url:?} must not be a link");
            }
        }
    }
}

/// Ticket 268: a Recurring Event with thousands of Exceptions, as a file
/// may hold (untrusted content), is imported without its rule walked once
/// for each. Each names, in UTC, the instant at which the wall time the
/// clocks skip starts, the one kind of recurrence ID the rule is asked
/// about (ticket 252): the six such of an hourly rule, many times over.
#[test]
fn an_hourly_event_with_10_000_exceptions_imports_within_seconds() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let mut body = String::from(
        "BEGIN:VEVENT\nUID:hourly\nSUMMARY:Hourly\n\
         DTSTART;TZID=Europe/Berlin:20260101T000000\nDTEND;TZID=Europe/Berlin:20260101T003000\n\
         RRULE:FREQ=HOURLY\nEND:VEVENT\n",
    );
    let skipped = [
        "20260329", "20270328", "20280326", "20290325", "20300331", "20310330",
    ];
    for index in 0..10_000 {
        let day = skipped[index % skipped.len()];
        body.push_str(&format!(
            "BEGIN:VEVENT\nUID:hourly\nSUMMARY:Changed\nRECURRENCE-ID:{day}T010000Z\n\
             DTSTART:{day}T010000Z\nDTEND:{day}T013000Z\nEND:VEVENT\n"
        ));
    }
    let began = std::time::Instant::now();

    update(&core, &home, &body);

    let took = began.elapsed();
    // The rule gives 03:00 too: the instant names that Occurrence.
    let changed: Vec<_> = (core
        .occurrences(date("2026-03-29"), date("2026-03-30"))
        .unwrap())
    .into_iter()
    .filter(|occurrence| occurrence.title == "Changed")
    .map(|occurrence| harness.stored_recurrence_id(occurrence.reference.identity.event))
    .collect();
    assert_eq!(
        changed,
        [Some(recurrence_id("2026-03-29T03:00:00[Europe/Berlin]"))]
    );
    assert!(took.as_secs() < 30, "the import took {took:?}");
}

/// Ticket 284: Exceptions that one form gives one Occurrence, from the file
/// or stored: one is kept, and each other counts left out or removed, so
/// that none is lost without a number (ADR 0021).
mod exceptions_for_one_occurrence {
    use super::*;

    /// "Yoga", weekly from 11 October 2026, with `start` after its
    /// `DTSTART` and `rule` after its `DURATION`.
    fn series(start: &str, duration: &str, rule: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART{start}\nDURATION:{duration}\n\
             {rule}END:VEVENT\n"
        )
    }

    const WEEKLY: &str = "RRULE:FREQ=WEEKLY;COUNT=4\n";

    /// In Berlin at 02:30, the hour its clock change repeats on 25 October.
    fn in_berlin() -> String {
        series(";TZID=Europe/Berlin:20261011T023000", "PT1H", WEEKLY)
    }

    fn all_day() -> String {
        series(";VALUE=DATE:20261011", "P1D", WEEKLY)
    }

    /// An Exception of "Yoga" titled `title`, for the Occurrence
    /// `recurrence_id` names, with `SEQUENCE` `sequence`.
    fn exception(title: &str, recurrence_id: &str, sequence: u32) -> String {
        format!(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
             SEQUENCE:{sequence}\nDTSTART:20261026T100000Z\nDTEND:20261026T110000Z\n\
             END:VEVENT\n"
        )
    }

    /// 00:30 and 01:30 UTC on 25 October: 02:30 in Berlin both, and one
    /// date.
    const FIRST: &str = ":20261025T003000Z";
    const SECOND: &str = ":20261025T013000Z";

    /// The titles of the Events stored, in order.
    fn stored(harness: &Harness) -> Vec<String> {
        harness.read_local_store("SELECT title FROM current_entry_version ORDER BY title")
    }

    fn outcome(imported: usize, updated: usize, removed: usize, left_out: usize) -> ImportOutcome {
        ImportOutcome {
            imported,
            updated,
            skipped: 0,
            removed,
            left_out,
        }
    }

    /// Box 2: of two Exceptions without their series, which the stored
    /// series gives one recurrence ID, the one with the higher `SEQUENCE`
    /// is kept, the first of equals, wherever it stands in the file.
    #[test]
    fn alone_in_the_file_the_latest_is_kept_and_the_other_left_out() {
        for (sequences, kept) in [((1, 2), "Second"), ((2, 1), "First"), ((0, 0), "First")] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = calendar(&core, "Home");
            update(&core, &home, &in_berlin());

            let first = exception("First", FIRST, sequences.0);
            let second = exception("Second", SECOND, sequences.1);
            let outcome_of = update(&core, &home, &format!("{first}{second}"));

            assert_eq!(outcome_of, outcome(0, 1, 0, 1), "{sequences:?}");
            assert_eq!(stored(&harness), [kept, "Yoga"], "{sequences:?}");
        }
    }

    /// The Calendar holding the two Exceptions alone, as two Events.
    fn with_both_alone(harness: &Harness, core: &Core) -> Calendar {
        let home = calendar(core, "Home");
        let both = format!(
            "{}{}",
            exception("First", FIRST, 0),
            exception("Second", SECOND, 0)
        );
        assert_eq!(update(core, &home, &both), outcome(2, 0, 0, 0));
        assert_eq!(stored(harness), ["First", "Second"]);
        home
    }

    /// Box 3: an all-day series alone gives both one Occurrence and has no
    /// Exception for it, so both count removed.
    #[test]
    fn stored_alone_and_given_one_occurrence_by_a_series_alone_count_removed() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = with_both_alone(&harness, &core);

        assert_eq!(update(&core, &home, &all_day()), outcome(0, 1, 2, 0));
        assert_eq!(stored(&harness), ["Yoga"]);
    }

    /// Box 3: with the file's Exceptions for the date, one replaces a
    /// stored one, and the other stored one counts left out, as each of the
    /// file's not written.
    #[test]
    fn stored_alone_and_given_one_occurrence_beside_the_files_count_left_out() {
        for (exceptions, left_out) in [
            (vec![exception("Outside", ";VALUE=DATE:20261025", 0)], 1),
            (
                vec![
                    exception("Outside", FIRST, 0),
                    exception("Inside", SECOND, 0),
                ],
                2,
            ),
        ] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = with_both_alone(&harness, &core);

            let file = format!("{}{}", all_day(), exceptions.concat());
            assert_eq!(update(&core, &home, &file), outcome(0, 1, 0, left_out));
            assert_eq!(stored(&harness), ["Outside", "Yoga"]);
        }
    }

    /// Box 4: an Event that doesn't repeat has no Exceptions, so both count
    /// removed.
    #[test]
    fn stored_alone_beside_an_event_that_doesnt_repeat_count_removed() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = with_both_alone(&harness, &core);

        let once = series(";TZID=Europe/Berlin:20261011T023000", "PT1H", "");
        assert_eq!(update(&core, &home, &once), outcome(0, 1, 2, 0));
        assert_eq!(stored(&harness), ["Yoga"]);
    }

    /// Box 4: beside an Event that doesn't repeat, stored or in the file,
    /// each becomes a single Event of its own under the UID its recurrence
    /// ID gives it, in the form for one without a Recurring Event: two
    /// recurrence IDs are two single Events, though both are 02:30 in
    /// Berlin. Of two with one recurrence ID, the latest is kept and the
    /// other counts left out.
    #[test]
    fn beside_an_event_that_doesnt_repeat_each_recurrence_id_is_kept() {
        let once = series(";TZID=Europe/Berlin:20261011T023000", "PT1H", "");
        let both = format!(
            "{}{}",
            exception("First", FIRST, 1),
            exception("Second", SECOND, 2)
        );
        let twice = format!(
            "{}{}",
            exception("First", FIRST, 1),
            exception("Second", FIRST, 2)
        );
        for (stored_first, file, expected, titles) in [
            (
                Some(&once),
                both.clone(),
                outcome(0, 2, 0, 0),
                &["First", "Second", "Yoga"][..],
            ),
            (
                None,
                format!("{once}{both}"),
                outcome(3, 0, 0, 0),
                &["First", "Second", "Yoga"],
            ),
            (
                Some(&once),
                twice.clone(),
                outcome(0, 1, 0, 1),
                &["Second", "Yoga"],
            ),
            (
                None,
                format!("{once}{twice}"),
                outcome(2, 0, 0, 1),
                &["Second", "Yoga"],
            ),
        ] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = calendar(&core, "Home");
            if let Some(stored_first) = stored_first {
                update(&core, &home, stored_first);
            }

            assert_eq!(update(&core, &home, &file), expected, "{file}");
            assert_eq!(stored(&harness), titles, "{file}");
        }
    }
}
