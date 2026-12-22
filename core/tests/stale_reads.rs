//! A change made on a stale read is refused: an edit or a move hands back
//! the Occurrence Reference it read, and the core refuses one whose
//! Occurrence Version is no longer current, writing nothing (ticket 294);
//! so does a delete, and the Scope Prompt's counts (ticket 295).

mod support;

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, EventKind, ExistingEvents, Occurrence,
    OccurrenceIdentity, OccurrenceReference, RepeatEnd, Scope, ShownTimes,
};
use support::{
    Harness, calendar, choice, ctrl_z, details, draft, ics, identity_at, import, named_as_read,
    newest_snapshot, on, timed, yoga,
};

/// The changes and counts that hand back an Occurrence Reference.
#[derive(Debug, Clone, Copy)]
enum Change {
    EditEvent,
    RescheduleEvent,
    DeleteEvent,
    EditOccurrence,
    RescheduleOccurrence,
    DeleteOccurrence,
    ExceptionCounts,
    RescheduleExceptionCounts,
}

const OF_AN_EVENT: [Change; 3] = [
    Change::EditEvent,
    Change::RescheduleEvent,
    Change::DeleteEvent,
];
const OF_AN_OCCURRENCE: [Change; 5] = [
    Change::EditOccurrence,
    Change::RescheduleOccurrence,
    Change::DeleteOccurrence,
    Change::ExceptionCounts,
    Change::RescheduleExceptionCounts,
];

impl Change {
    /// Makes the change to what `reference` was read of, in the Calendar
    /// `calendar_id`: a new title or a move to 7:00 that day, `times` being
    /// what was read; a delete, or the counts of such a change.
    fn make(
        self,
        core: &Core,
        calendar_id: CalendarId,
        reference: &OccurrenceReference,
        times: &ShownTimes,
    ) -> Result<(), CoreError> {
        let renamed = renamed(core, calendar_id, &reference.identity, "Renamed", times);
        let moved = moved_to_seven(times);
        let this = choice(Scope::This, false);
        match self {
            Change::EditEvent => core.edit_event(reference, renamed).map(drop),
            Change::RescheduleEvent => core.reschedule_event(reference, moved).map(drop),
            Change::DeleteEvent => core.delete_event(reference),
            Change::EditOccurrence => core.edit_occurrence(reference, this, renamed).map(drop),
            Change::RescheduleOccurrence => {
                core.reschedule_occurrence(reference, this, moved).map(drop)
            }
            Change::DeleteOccurrence => core.delete_occurrence(reference),
            Change::ExceptionCounts => core.exception_counts(reference, renamed).map(drop),
            Change::RescheduleExceptionCounts => {
                core.reschedule_exception_counts(reference, moved).map(drop)
            }
        }
    }
}

/// A draft of the Occurrence `identity` in the Calendar `calendar_id` at
/// `times` with the title `title`, and the repeat rule its details have,
/// if they read, so that the draft keeps it.
fn renamed(
    core: &Core,
    calendar_id: CalendarId,
    identity: &OccurrenceIdentity,
    title: &str,
    times: &ShownTimes,
) -> EventDraft {
    let repeat = core
        .occurrence_details(identity)
        .ok()
        .and_then(|details| details.repeat);
    EventDraft {
        repeat,
        ..draft(calendar_id, title, *times)
    }
}

/// `times`, a timed Occurrence's, moved to 7:00 to 8:00 on its day.
fn moved_to_seven(times: &ShownTimes) -> ShownTimes {
    let ShownTimes::Timed { start, .. } = times else {
        panic!("a timed Occurrence")
    };
    let day = start.date();
    timed(&format!("{day}T07:00:00"), &format!("{day}T08:00:00"))
}

/// Each Occurrence in October 2026 as its title and times.
fn shown(core: &Core) -> Vec<(String, ShownTimes)> {
    (core.occurrences("2026-10-01".parse().unwrap(), "2026-11-01".parse().unwrap()))
        .unwrap()
        .into_iter()
        .map(|occurrence| (occurrence.title, occurrence.shown_times))
        .collect()
}

/// Asserts that `change` with the stale `read` is refused with
/// `ChangedSinceRead` and writes nothing.
fn assert_refused(harness: &Harness, core: &Core, change: Change, read: &Occurrence) {
    let before = (newest_snapshot(harness), shown(core));
    let made = change.make(core, read.calendar_id, &read.reference, &read.shown_times);
    assert!(
        matches!(made, Err(CoreError::ChangedSinceRead)),
        "{change:?} refused, got {made:?}"
    );
    assert_eq!(
        (newest_snapshot(harness), shown(core)),
        before,
        "{change:?} wrote nothing"
    );
}

/// A single Event, Dentist on 7 October 2026, as the grid reads it.
fn dentist(core: &Core, calendar_id: CalendarId) -> Occurrence {
    let times = timed("2026-10-07T10:00:00", "2026-10-07T11:00:00");
    core.create_event(draft(calendar_id, "Dentist", times))
        .unwrap();
    on(core, "2026-10-07")
}

/// Weekly Yoga, three times from Monday 5 October 2026, as the grid reads
/// its second Occurrence, 12 October.
fn second_yoga(core: &Core, calendar_id: CalendarId) -> Occurrence {
    yoga(core, calendar_id, RepeatEnd::Count { count: 3 });
    on(core, "2026-10-12")
}

/// The Occurrence read on `date` again, now.
fn again(core: &Core, date: &str) -> Occurrence {
    on(core, date)
}

/// A change of the title of the Occurrence `read` alone, read again first.
fn rename_alone(core: &Core, date: &str, title: &str) {
    let now = again(core, date);
    let renamed = renamed(
        core,
        now.calendar_id,
        &now.reference.identity,
        title,
        &now.shown_times,
    );
    core.edit_occurrence(&now.reference, choice(Scope::This, false), renamed)
        .unwrap();
}

#[test]
fn a_change_to_the_event_it_names_refuses_each_change() {
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        let now = again(&core, "2026-10-07");
        let renamed = draft(home, "Dentist, Dr. Weiss", now.shown_times);
        core.edit_event(&now.reference, renamed).unwrap();

        assert_refused(&harness, &core, change, &read);
    }
    for change in OF_AN_OCCURRENCE {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let read = again(&core, "2026-10-12");
        rename_alone(&core, "2026-10-12", "Yoga, room 4");

        assert_refused(&harness, &core, change, &read);
    }
}

#[test]
fn a_change_to_the_recurring_event_of_an_occurrence_refuses_each_change() {
    for change in OF_AN_OCCURRENCE {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        let first = again(&core, "2026-10-05");
        let renamed = renamed(
            &core,
            home,
            &first.reference.identity,
            "Pilates",
            &first.shown_times,
        );
        core.edit_occurrence(&first.reference, choice(Scope::All, false), renamed)
            .unwrap();

        assert_refused(&harness, &core, change, &read);
    }
    // An Exception read whole is refused too when its Recurring Event changed.
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let read = again(&core, "2026-10-12");
        let first = again(&core, "2026-10-05");
        let recurring = details(&core, first.reference.identity.event);
        let identity = &recurring.reference.identity;
        let renamed = renamed(&core, home, identity, "Pilates", &recurring.shown_times);
        core.edit_event(&recurring.reference, renamed).unwrap();

        assert_refused(&harness, &core, change, &read);
    }
}

#[test]
fn an_exception_made_at_the_occurrence_refuses_each_change() {
    // Not the edit and the move of an Event as a whole: they refuse an
    // Occurrence of the rule as not found, and a Recurring Event opened
    // whole isn't made stale by its Exceptions (ticket 294's decisions). The
    // delete of a whole Event from an Occurrence read is refused in
    // `deleting_the_whole_event_from_an_occurrence_read_is_refused_as_its_changes_are`.
    for change in OF_AN_OCCURRENCE {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");

        assert_refused(&harness, &core, change, &read);
    }
}

#[test]
fn an_exception_removed_since_names_nothing_current() {
    for change in OF_AN_EVENT.into_iter().chain(OF_AN_OCCURRENCE) {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let read = again(&core, "2026-10-12");
        ctrl_z(&core);

        let made = change.make(&core, home, &read.reference, &read.shown_times);
        assert!(
            matches!(made, Err(CoreError::EventNotFound)),
            "{change:?}: {made:?}"
        );
    }
}

/// `body`, a VEVENT's lines between its UID and its end, as one `.ics`.
fn standup(body: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\n{body}END:VEVENT\n"
    ))
}

#[test]
#[ignore = "until ticket 186: Entry Versions hold no Unimplemented Fields before it, so an import changes none"]
fn a_change_to_unimplemented_fields_only_refuses_each_change() {
    let single = "DTSTART:20261007T080000Z\nDTEND:20261007T083000Z\nSUMMARY:Standup\n";
    let recurring = "DTSTART:20261005T080000Z\nDTEND:20261005T083000Z\n\
                     RRULE:FREQ=WEEKLY;COUNT=3\nSUMMARY:Standup\n";
    for (body, changes, date) in [
        (single, OF_AN_EVENT.as_slice(), "2026-10-07"),
        (recurring, OF_AN_OCCURRENCE.as_slice(), "2026-10-12"),
    ] {
        for &change in changes {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home").id;
            import(&core, home, standup(body), ExistingEvents::Update);
            let read = on(&core, date);
            let with_more = format!("{body}X-NOTHING:1\n");
            import(&core, home, standup(&with_more), ExistingEvents::Update);
            assert_eq!(on(&core, date).title, "Standup", "no Managed Field changed");

            assert_refused(&harness, &core, change, &read);
        }
    }
}

#[test]
fn a_reference_is_current_again_after_an_undo_brings_back_what_it_read() {
    for change in OF_AN_OCCURRENCE {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        let first = again(&core, "2026-10-05");
        let renamed = renamed(
            &core,
            home,
            &first.reference.identity,
            "Pilates",
            &first.shown_times,
        );
        core.edit_occurrence(&first.reference, choice(Scope::All, false), renamed)
            .unwrap();
        ctrl_z(&core);

        change
            .make(&core, home, &read.reference, &read.shown_times)
            .unwrap();
    }
}

#[test]
fn an_event_deleted_since_is_not_found_rather_than_changed() {
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        core.delete_event(&read.reference).unwrap();

        let made = change.make(&core, home, &read.reference, &read.shown_times);
        assert!(
            matches!(made, Err(CoreError::EventNotFound)),
            "{change:?}: {made:?}"
        );
    }
}

#[test]
fn the_details_hand_back_the_reference_the_grid_reads() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let single = dentist(&core, home);
    let opened = core.occurrence_details(&single.reference.identity).unwrap();
    assert_eq!(opened.reference, single.reference);
    let read = second_yoga(&core, home);
    let opened = core.occurrence_details(&read.reference.identity).unwrap();
    assert_eq!(opened.reference, read.reference);
    rename_alone(&core, "2026-10-12", "Yoga, room 3");
    let exception = again(&core, "2026-10-12");
    let opened = core
        .occurrence_details(&exception.reference.identity)
        .unwrap();
    assert_eq!(opened.reference, exception.reference);
}

#[test]
fn the_event_kind_handed_back_is_ignored() {
    type Read = fn(&Core, CalendarId) -> Occurrence;
    let of_an_event = OF_AN_EVENT.map(|change| (change, dentist as Read));
    let of_an_occurrence = OF_AN_OCCURRENCE.map(|change| (change, second_yoga as Read));
    for (change, read_of) in of_an_event.into_iter().chain(of_an_occurrence) {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = read_of(&core, home);
        let wrong_kind = match read.reference.kind {
            EventKind::Single => EventKind::RecurringEvent,
            _ => EventKind::Single,
        };
        let reference = OccurrenceReference {
            kind: wrong_kind,
            ..read.reference.clone()
        };

        let made = change.make(&core, home, &reference, &read.shown_times);
        assert!(made.is_ok(), "{change:?}: {made:?}");
    }
}

#[test]
fn deleting_the_whole_event_from_an_occurrence_read_is_refused_as_its_changes_are() {
    // The window deletes a whole Recurring Event from the details of any
    // of its Occurrences, by the reference it read of that Occurrence.
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = second_yoga(&core, home);
    rename_alone(&core, "2026-10-12", "Yoga, room 3");

    assert_refused(&harness, &core, Change::DeleteEvent, &read);
}

#[test]
fn deleting_a_whole_recurring_event_takes_an_exception_made_after_the_read_along() {
    // Decided with the user (ticket 295, 2026-12-21): no reference covers
    // an Exception made at another Occurrence since the read, the user
    // asked to delete the whole series, and one Undo takes it back.
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    second_yoga(&core, home);
    let read = again(&core, "2026-10-05");
    rename_alone(&core, "2026-10-12", "Yoga, room 3");
    let before = shown(&core);

    core.delete_event(&read.reference).unwrap();

    assert_eq!(shown(&core), []);
    ctrl_z(&core);
    assert_eq!(shown(&core), before);
}

#[test]
fn deleting_the_whole_event_by_an_identity_that_names_no_occurrence_is_refused() {
    // As the edits refuse one (ticket 295's decision): a recurrence ID the
    // rule doesn't give, also the same instant in another form, one with a
    // single Event's ID, and one with an Exception's ID.
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let single = dentist(&core, home).reference.identity.event;
    let series = second_yoga(&core, home).reference.identity.event;
    rename_alone(&core, "2026-10-12", "Yoga, room 3");
    let exception = again(&core, "2026-10-12").reference.identity.event;
    let before = (newest_snapshot(&harness), shown(&core));

    for identity in [
        identity_at(series, "2026-10-13T18:00:00[Europe/Berlin]"),
        identity_at(series, "2026-10-19T16:00:00[UTC]"),
        identity_at(single, "2026-10-07T10:00:00[Europe/Berlin]"),
        identity_at(exception, "2026-10-12T18:00:00[Europe/Berlin]"),
    ] {
        let deleted = core.delete_event(&named_as_read(&core, &identity));
        assert!(
            matches!(deleted, Err(CoreError::OccurrenceNotFound)),
            "{identity:?}: {deleted:?}"
        );
    }
    assert_eq!((newest_snapshot(&harness), shown(&core)), before);
}
