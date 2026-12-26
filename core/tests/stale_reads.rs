//! A change made on a stale read is refused: an edit or a move hands back
//! the Occurrence Reference it read, and the core refuses one whose
//! Snapshot is no longer current for the Occurrence, writing nothing
//! (tickets 294 and 303), or one at a Snapshot it can't tell the
//! Occurrence at (ticket 303);
//! so does a delete, and the Scope Prompt's counts (ticket 295). A change
//! in a wider scope, which writes Event Entries the reference doesn't
//! cover, hands back the Snapshot of the Scope Prompt's counts too, and is
//! refused when any of the Event's Event Entries changed since, naming the
//! Field Groups the later change touched (tickets 296 and 304).

mod support;

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, ExistingEvents, FieldGroup, Occurrence,
    OccurrenceIdentity, OccurrenceKind, OccurrenceReference, RepeatEnd, Scope, ScopeChoice,
    ShownTimes, WiderChoice,
};
use freecal_core::{Meanwhile, SnapshotId, StaleChoice};
use support::{
    Harness, assert_no_read_gave, calendar, choice, ctrl_z, details, draft, drop_snapshot, ics,
    identity_at, import, named_as_read, newest_snapshot, on, timed, yoga,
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
    /// The `Core` method the change or count calls.
    fn call(self) -> &'static str {
        match self {
            Change::EditEvent => "edit_event",
            Change::RescheduleEvent => "reschedule_event",
            Change::DeleteEvent => "delete_event",
            Change::EditOccurrence => "edit_occurrence",
            Change::RescheduleOccurrence => "reschedule_occurrence",
            Change::DeleteOccurrence => "delete_occurrence",
            Change::ExceptionCounts => "exception_counts",
            Change::RescheduleExceptionCounts => "reschedule_exception_counts",
        }
    }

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
        let this = ScopeChoice::This;
        match self {
            Change::EditEvent => core
                .edit_event(reference, StaleChoice::Refuse, renamed)
                .map(drop),
            Change::RescheduleEvent => core
                .reschedule_event(reference, StaleChoice::Refuse, moved)
                .map(drop),
            Change::DeleteEvent => core.delete_event(reference),
            Change::EditOccurrence => core.edit_occurrence(reference, this, renamed).map(drop),
            Change::RescheduleOccurrence => core
                .reschedule_occurrence(reference, ScopeChoice::This, moved)
                .map(drop),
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
        matches!(made, Err(CoreError::ChangedSinceRead(_))),
        "{change:?} refused, got {made:?}"
    );
    assert_eq!(
        (newest_snapshot(harness), shown(core)),
        before,
        "{change:?} wrote nothing"
    );
}

/// A read of an Occurrence by the grid, in the Calendar it is handed.
type Read = fn(&Core, CalendarId) -> Occurrence;

/// Each change with the read it is made on: one of Dentist for a change to
/// an Event, one of the second Yoga for a change to an Occurrence.
fn each_change_with_its_read() -> impl Iterator<Item = (Change, Read)> {
    let of_an_event = OF_AN_EVENT.map(|change| (change, dentist as Read));
    let of_an_occurrence = OF_AN_OCCURRENCE.map(|change| (change, second_yoga as Read));
    of_an_event.into_iter().chain(of_an_occurrence)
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
    core.edit_occurrence(&now.reference, ScopeChoice::This, renamed)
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
        core.edit_event(&now.reference, StaleChoice::Refuse, renamed)
            .unwrap();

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
        core.edit_occurrence(
            &first.reference,
            choice(&core, &first.reference.identity, Scope::All, false),
            renamed,
        )
        .unwrap();

        assert_refused(&harness, &core, change, &read);
    }
    // The delete of the whole Event from an Exception's read is refused too
    // when its Recurring Event changed; the edit and the move of an Event
    // alone take no Exception in a series.
    {
        let change = Change::DeleteEvent;
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let read = again(&core, "2026-10-12");
        let first = again(&core, "2026-10-05");
        let identity = &first.reference.identity;
        let renamed = renamed(&core, home, identity, "Pilates", &first.shown_times);
        let all = choice(&core, identity, Scope::All, false);
        core.edit_occurrence(&first.reference, all, renamed)
            .unwrap();

        assert_refused(&harness, &core, change, &read);
    }
}

#[test]
fn an_exception_made_at_the_occurrence_refuses_each_change() {
    // Not the edit and the move of an Event alone: they take the kind
    // single, so an Occurrence of the rule handed to them is a bug, stopping
    // FreeCal (`an_occurrence_of_a_rule_handed_as_an_event_is_a_bug`,
    // `a_recurring_event_by_its_id_alone_is_a_bug_as_read_now_changed_or_deleted`).
    // The delete of a whole Event from an Occurrence read is refused in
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
fn an_exception_removed_since_is_refused_as_deleted() {
    for change in [Change::DeleteEvent].into_iter().chain(OF_AN_OCCURRENCE) {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let read = again(&core, "2026-10-12");
        ctrl_z(&core);

        let made = change.make(&core, home, &read.reference, &read.shown_times);
        assert!(
            matches!(made, Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))),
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
        core.edit_occurrence(
            &first.reference,
            choice(&core, &first.reference.identity, Scope::All, false),
            renamed,
        )
        .unwrap();
        ctrl_z(&core);

        change
            .make(&core, home, &read.reference, &read.shown_times)
            .unwrap();
    }
}

#[test]
fn an_event_deleted_since_is_refused_as_deleted() {
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        core.delete_event(&read.reference).unwrap();

        let made = change.make(&core, home, &read.reference, &read.shown_times);
        assert!(
            matches!(made, Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))),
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

/// A reference no read gave, its kind not the one its identity has at its
/// Snapshot, is a bug that stops FreeCal for each change and count, even
/// one whose kind the change would take (ticket 321).
#[test]
fn a_kind_other_than_the_read_gave_is_a_bug() {
    for (change, read_of) in each_change_with_its_read() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = read_of(&core, home);
        let wrong_kind = match read.reference.kind {
            OccurrenceKind::Single => OccurrenceKind::OfTheRule,
            _ => OccurrenceKind::Single,
        };
        let reference = OccurrenceReference {
            kind: wrong_kind,
            ..read.reference.clone()
        };
        let before = shown(&core);

        let core = assert_no_read_gave(&harness, core, change.call(), |core| {
            change.make(core, home, &reference, &read.shown_times)
        });

        assert_eq!(shown(&core), before, "{change:?}");
    }
}

/// A reference of the kind single, as the grid reads it, handed to a
/// change or a count in a series, which takes an Occurrence of the rule or
/// an Exception, is a bug that stops FreeCal: the kind is the read's, but
/// not one the call takes (ticket 321).
#[test]
fn a_single_event_handed_to_a_change_in_a_series_is_a_bug() {
    for change in OF_AN_OCCURRENCE {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        assert_eq!(read.reference.kind, OccurrenceKind::Single);
        let before = shown(&core);

        let core = assert_no_read_gave(&harness, core, change.call(), |core| {
            change.make(core, home, &read.reference, &read.shown_times)
        });

        assert_eq!(shown(&core), before, "{change:?}");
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
fn deleting_the_whole_event_by_an_identity_that_names_no_occurrence_is_a_bug() {
    // As the edits take one (ticket 321): no read gives a recurrence ID the
    // rule doesn't give, also the same instant in another form, one with a
    // single Event's ID, or one with an Exception's ID.
    let harness = Harness::new();
    let mut core = harness.open();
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
        let handed = named_as_read(&core, &identity);
        core = assert_no_read_gave(&harness, core, "delete_event", |core| {
            core.delete_event(&handed)
        });
    }
    assert_eq!((newest_snapshot(&harness), shown(&core)), before);
}

/// A change of the title, or a move to 7:00 where `moving`, of the
/// Occurrence `read` as `scope` chooses.
fn change_in_scope(
    core: &Core,
    read: &Occurrence,
    moving: bool,
    scope: ScopeChoice,
) -> Result<(), CoreError> {
    let reference = &read.reference;
    if moving {
        let moved = moved_to_seven(&read.shown_times);
        core.reschedule_occurrence(reference, scope, moved)
            .map(drop)
    } else {
        let renamed = renamed_in_scope(core, read);
        core.edit_occurrence(reference, scope, renamed).map(drop)
    }
}

/// A change of the title of the Occurrence `read`.
fn renamed_in_scope(core: &Core, read: &Occurrence) -> EventDraft {
    let identity = &read.reference.identity;
    renamed(
        core,
        read.calendar_id,
        identity,
        "Pilates",
        &read.shown_times,
    )
}

/// The Snapshot the Scope Prompt's counts carry for the change of
/// [`change_in_scope`] to the Occurrence `read`.
fn counted_snapshot(core: &Core, read: &Occurrence, moving: bool) -> SnapshotId {
    let counts = if moving {
        let moved = moved_to_seven(&read.shown_times);
        core.reschedule_exception_counts(&read.reference, moved)
    } else {
        core.exception_counts(&read.reference, renamed_in_scope(core, read))
    };
    counts.unwrap().expect("the Scope Prompt asks").snapshot
}

/// The choice of the wider scope `scope` with the counts' Snapshot
/// `snapshot`.
fn wider(scope: Scope, snapshot: SnapshotId) -> ScopeChoice {
    let chosen = WiderChoice {
        snapshot,
        exceptions_too: false,
        remove_dropped: true,
    };
    match scope {
        Scope::ThisAndFollowing => ScopeChoice::ThisAndFollowing(chosen),
        Scope::All => ScopeChoice::All(chosen),
        Scope::This => panic!("a wider scope"),
    }
}

#[test]
fn the_counts_carry_the_snapshot_of_their_read() {
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        // A write to another Event since the read moves the Snapshot a read
        // is made at, and leaves the Occurrence as read.
        dentist(&core, home);

        let counted = counted_snapshot(&core, &read, moving);

        assert_eq!(counted, newest_snapshot(&harness), "moving {moving}");
        assert!(counted > read.reference.snapshot, "moving {moving}");
    }
}

#[test]
fn a_wider_scope_change_is_refused_when_an_exception_changed_since_the_counts() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        for moving in [false, true] {
            // An Exception made since the counts, which counts as a change
            // of the times, and one renamed since.
            for (made_before, touched) in [(false, FieldGroup::Times), (true, FieldGroup::Title)] {
                let harness = Harness::new();
                let core = harness.open();
                let home = calendar(&core, "Home").id;
                let read = second_yoga(&core, home);
                if made_before {
                    rename_alone(&core, "2026-10-19", "Yoga, room 3");
                }
                let counted = counted_snapshot(&core, &read, moving);
                rename_alone(&core, "2026-10-19", "Yoga, room 4");
                let before = (newest_snapshot(&harness), shown(&core));

                let made = change_in_scope(&core, &read, moving, wider(scope, counted));

                let case = (scope, moving, made_before);
                match made {
                    Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
                        assert_eq!(groups, vec![touched], "{case:?}");
                    }
                    made => panic!("{case:?} refused, got {made:?}"),
                }
                let after = (newest_snapshot(&harness), shown(&core));
                assert_eq!(after, before, "{case:?} wrote nothing");
            }
        }
    }
}

#[test]
fn a_wider_scope_change_is_refused_when_the_recurring_event_changed_since_the_counts() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        for moving in [false, true] {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home").id;
            let read = second_yoga(&core, home);
            let counted = counted_snapshot(&core, &read, moving);
            let first = again(&core, "2026-10-05");
            let identity = &first.reference.identity;
            let renamed = renamed(&core, home, identity, "Yoga, room 3", &first.shown_times);
            let all = choice(&core, identity, Scope::All, false);
            core.edit_occurrence(&first.reference, all, renamed)
                .unwrap();
            let before = (newest_snapshot(&harness), shown(&core));

            let made = change_in_scope(&core, &read, moving, wider(scope, counted));

            let case = (scope, moving);
            match made {
                Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
                    assert_eq!(groups, vec![FieldGroup::Title], "{case:?}");
                }
                made => panic!("{case:?} refused, got {made:?}"),
            }
            let after = (newest_snapshot(&harness), shown(&core));
            assert_eq!(after, before, "{case:?} wrote nothing");
        }
    }
}

#[test]
fn a_wider_scope_change_is_refused_when_an_exception_was_deleted_since_the_counts() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        rename_alone(&core, "2026-10-19", "Yoga, room 3");
        let counted = counted_snapshot(&core, &read, false);
        ctrl_z(&core);

        let made = change_in_scope(&core, &read, false, wider(scope, counted));

        match made {
            Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
                assert_eq!(groups, vec![FieldGroup::Times], "{scope:?}");
            }
            made => panic!("{scope:?} refused, got {made:?}"),
        }
    }
}

#[test]
fn a_wider_scope_change_goes_ahead_with_the_counts_of_what_is_current() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        for moving in [false, true] {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home").id;
            let read = second_yoga(&core, home);
            rename_alone(&core, "2026-10-19", "Yoga, room 3");
            let counted = counted_snapshot(&core, &read, moving);
            // An Undo that brings back what the counts read makes it as
            // read again.
            rename_alone(&core, "2026-10-19", "Yoga, room 4");
            ctrl_z(&core);

            let made = change_in_scope(&core, &read, moving, wider(scope, counted));

            assert!(
                made.is_ok(),
                "{:?} went ahead, got {made:?}",
                (scope, moving)
            );
        }
    }
}

#[test]
fn a_wider_scope_change_goes_ahead_after_a_change_to_another_event() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        let counted = counted_snapshot(&core, &read, false);
        dentist(&core, home);

        let made = change_in_scope(&core, &read, false, wider(scope, counted));

        assert!(made.is_ok(), "{scope:?} went ahead, got {made:?}");
    }
}

#[test]
fn a_wider_scope_change_with_counts_at_a_snapshot_it_cant_tell_is_refused_as_unknown() {
    for scope in [Scope::ThisAndFollowing, Scope::All] {
        // Newer than the newest made, and older than the History Horizon.
        for drop_first in [false, true] {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home").id;
            let read = second_yoga(&core, home);
            let counted = if drop_first {
                let oldest = SnapshotId(1);
                drop_snapshot(&harness, oldest);
                SnapshotId(0)
            } else {
                SnapshotId(newest_snapshot(&harness).0 + 1)
            };
            let before = (newest_snapshot(&harness), shown(&core));

            let made = change_in_scope(&core, &read, false, wider(scope, counted));

            let case = (scope, drop_first);
            assert!(
                matches!(made, Err(CoreError::ChangedSinceRead(Meanwhile::Unknown))),
                "{case:?}: {made:?}"
            );
            assert_eq!(
                (newest_snapshot(&harness), shown(&core)),
                before,
                "{case:?}"
            );
        }
    }
}

#[test]
fn a_change_to_this_occurrence_alone_goes_ahead_when_another_exception_changed() {
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = second_yoga(&core, home);
        rename_alone(&core, "2026-10-19", "Yoga, room 3");

        let made = change_in_scope(&core, &read, moving, ScopeChoice::This);

        assert!(made.is_ok(), "moving {moving}: went ahead, got {made:?}");
    }
}

/// The `Core` method [`change_whole`] calls.
fn whole_call(moving: bool) -> &'static str {
    if moving {
        "reschedule_event"
    } else {
        "edit_event"
    }
}

/// A change of the title, or a move to 7:00, of the Event `opened` as a
/// whole, `choice` answering a Stale Edit.
fn change_whole(
    core: &Core,
    opened: &freecal_core::OccurrenceDetails,
    moving: bool,
    choice: StaleChoice,
) -> Result<(), CoreError> {
    let reference = &opened.reference;
    if moving {
        let moved = moved_to_seven(&opened.shown_times);
        core.reschedule_event(reference, choice, moved).map(drop)
    } else {
        let identity = &reference.identity;
        let renamed = renamed(
            core,
            opened.calendar_id,
            identity,
            "Pilates",
            &opened.shown_times,
        );
        core.edit_event(reference, choice, renamed).map(drop)
    }
}

#[test]
fn a_recurring_event_by_its_id_alone_is_a_bug_as_read_now_changed_or_deleted() {
    // A change alone takes an Event of the kind single; a Recurring Event is
    // changed in a scope from one of its Occurrences, and no read gives its
    // ID alone (ticket 321).
    for moving in [false, true] {
        for meanwhile in ["nothing", "the series renamed", "deleted"] {
            let harness = Harness::new();
            let core = harness.open();
            let home = calendar(&core, "Home").id;
            let series = second_yoga(&core, home).reference.identity.event;
            let read = details(&core, series);
            let opened = freecal_core::OccurrenceDetails {
                reference: named_as_read(&core, &OccurrenceIdentity::of_event(series)),
                ..read.clone()
            };
            match meanwhile {
                "nothing" => {}
                "the series renamed" => {
                    let now = again(&core, "2026-10-12");
                    let identity = &now.reference.identity;
                    let all = choice(&core, identity, Scope::All, false);
                    let renamed = renamed(&core, home, identity, "Pilates", &now.shown_times);
                    core.edit_occurrence(&now.reference, all, renamed).unwrap();
                }
                "deleted" => core.delete_event(&read.reference).unwrap(),
                _ => unreachable!("{meanwhile} is one of the cases"),
            }
            let before = shown(&core);

            let core = assert_no_read_gave(&harness, core, whole_call(moving), |core| {
                change_whole(core, &opened, moving, StaleChoice::SaveMine)
            });

            assert_eq!(shown(&core), before, "{:?}", (moving, meanwhile));
        }
    }
}

#[test]
fn an_exception_in_a_series_handed_to_a_change_alone_is_a_bug() {
    // The window changes an Exception of the kind Exception in a scope, as
    // the Occurrence it changed (ticket 321).
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let opened = details(&core, again(&core, "2026-10-12").reference.identity.event);
        assert_eq!(opened.reference.kind, OccurrenceKind::Exception);

        assert_no_read_gave(&harness, core, whole_call(moving), |core| {
            change_whole(core, &opened, moving, StaleChoice::SaveMine)
        });
    }
}

#[test]
fn a_single_event_that_repeats_since_its_read_is_refused_as_changed() {
    // It doesn't change alone now, so it is no Stale Edit to save over,
    // even with "Save mine anyway".
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        let opened = details(&core, read.reference.identity.event);
        let repeating = EventDraft {
            repeat: Some(support::weekly(RepeatEnd::Never)),
            ..draft(home, "Dentist", read.shown_times)
        };
        core.edit_event(&opened.reference, StaleChoice::Refuse, repeating)
            .unwrap();
        let before = (newest_snapshot(&harness), shown(&core));

        let made = change_whole(&core, &opened, moving, StaleChoice::SaveMine);

        assert!(
            matches!(
                made,
                Err(CoreError::ChangedSinceRead(Meanwhile::Changed { .. }))
            ),
            "moving {moving}: refused as changed, got {made:?}"
        );
        let after = (newest_snapshot(&harness), shown(&core));
        assert_eq!(after, before, "moving {moving}: wrote nothing");
    }
}

#[test]
fn an_occurrence_of_a_rule_handed_as_an_event_is_a_bug() {
    // The window changes an Occurrence of a rule in a scope, never as an
    // Event. A bug stops FreeCal, so each change has a Core of its own.
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        let occurrence = again(&core, "2026-10-12");
        let reference = &occurrence.reference;
        assert!(reference.identity.recurrence_id.is_some());
        let before = shown(&core);

        let core = assert_no_read_gave(&harness, core, whole_call(moving), |core| {
            if moving {
                let later = timed("2026-10-12T19:00:00", "2026-10-12T20:00:00");
                core.reschedule_event(reference, StaleChoice::SaveMine, later)
                    .map(drop)
            } else {
                let identity = &reference.identity;
                let draft = renamed(core, home, identity, "Pilates", &occurrence.shown_times);
                core.edit_event(reference, StaleChoice::SaveMine, draft)
                    .map(drop)
            }
        });

        assert_eq!(shown(&core), before, "moving {moving}");
    }
}

#[test]
fn an_exception_changed_alone_goes_ahead_when_another_exception_changed() {
    // "This event" changes it alone, so another Exception's change doesn't
    // refuse it.
    for moving in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        second_yoga(&core, home);
        rename_alone(&core, "2026-10-12", "Yoga, room 3");
        let opened = details(&core, again(&core, "2026-10-12").reference.identity.event);
        rename_alone(&core, "2026-10-19", "Yoga, room 4");

        let made = if moving {
            let moved = moved_to_seven(&opened.shown_times);
            core.reschedule_occurrence(&opened.reference, ScopeChoice::This, moved)
                .map(drop)
        } else {
            let identity = &opened.reference.identity;
            let renamed = renamed(&core, home, identity, "Pilates", &opened.shown_times);
            core.edit_occurrence(&opened.reference, ScopeChoice::This, renamed)
                .map(drop)
        };

        assert!(made.is_ok(), "moving {moving}: went ahead, got {made:?}");
    }
}

#[test]
fn every_reference_a_read_answers_carries_its_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let first = dentist(&core, home);
    let first_details = details(&core, first.reference.identity.event);
    assert_eq!(
        first.reference.snapshot,
        newest_snapshot(&harness),
        "the grid's"
    );
    assert_eq!(
        first_details.reference.snapshot,
        newest_snapshot(&harness),
        "the details'"
    );

    second_yoga(&core, home);
    let second = again(&core, "2026-10-07");

    assert_eq!(second.reference.snapshot, newest_snapshot(&harness));
    assert_ne!(second.reference.snapshot, first.reference.snapshot);
}

/// Asserts that `change` on `read`, its reference at the Snapshot `at`
/// instead, is refused as `Unknown` and writes nothing.
fn assert_unknown(harness: &Harness, core: &Core, change: Change, read: &Occurrence, at: i64) {
    let reference = OccurrenceReference {
        snapshot: SnapshotId(at),
        ..read.reference.clone()
    };
    let before = (newest_snapshot(harness), shown(core));
    let made = change.make(core, read.calendar_id, &reference, &read.shown_times);
    assert!(
        matches!(made, Err(CoreError::ChangedSinceRead(Meanwhile::Unknown))),
        "{change:?} at {at}: {made:?}"
    );
    assert_eq!(
        (newest_snapshot(harness), shown(core)),
        before,
        "{change:?} at {at} wrote nothing"
    );
}

#[test]
fn a_snapshot_newer_than_the_newest_is_refused_as_unknown() {
    for (change, read_of) in each_change_with_its_read() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = read_of(&core, home);

        assert_unknown(
            &harness,
            &core,
            change,
            &read,
            newest_snapshot(&harness).0 + 1,
        );
    }
}

#[test]
fn a_snapshot_before_the_first_is_refused_as_unknown() {
    // No History Horizon yet: 0 is the place before the first Snapshot,
    // and a reference from the window is untrusted.
    for (change, read_of) in each_change_with_its_read() {
        let harness = Harness::new();
        let core = harness.open();
        let read = read_of(&core, calendar(&core, "Home").id);

        assert_unknown(&harness, &core, change, &read, -1);
    }
}

/// Reads `read_of`'s Occurrence, then creates another Event in the same
/// Calendar, a Snapshot after the read.
fn read_then_written(harness: &Harness, read_of: Read) -> (Core, Occurrence) {
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = read_of(&core, home);
    let times = timed("2026-10-20T10:00:00", "2026-10-20T11:00:00");
    core.create_event(draft(home, "Other", times)).unwrap();
    (core, read)
}

/// Asserts that `change` with `read` goes through.
fn assert_made(core: &Core, change: Change, read: &Occurrence) {
    let made = change.make(core, read.calendar_id, &read.reference, &read.shown_times);
    assert!(
        made.is_ok(),
        "{change:?} at {:?}: {made:?}",
        read.reference.snapshot
    );
}

#[test]
fn a_snapshot_older_than_the_history_horizon_is_refused_as_unknown() {
    // The Snapshot after the read is dropped: the versions the read saw
    // that it ended are gone.
    for (change, read_of) in each_change_with_its_read() {
        let harness = Harness::new();
        let (core, read) = read_then_written(&harness, read_of);
        drop(core);
        drop_every_snapshot(&harness);
        let core = harness.open();

        assert_unknown(&harness, &core, change, &read, read.reference.snapshot.0);
    }
}

#[test]
fn a_read_at_the_history_horizon_goes_through() {
    // What the drop of the read's own Snapshot took had ended by then.
    for (change, read_of) in each_change_with_its_read() {
        let harness = Harness::new();
        let (core, read) = read_then_written(&harness, read_of);
        drop(core);
        drop_snapshot(&harness, read.reference.snapshot);
        let core = harness.open();

        assert_made(&core, change, &read);
    }
}

/// Drops every Snapshot, as the 90-day drop does after 90 days with no
/// write (ADR 0023, "Keeping and dropping"): every Version Span left is
/// current, begun before every Snapshot kept, and the History Horizon is
/// the newest Snapshot made.
fn drop_every_snapshot(harness: &Harness) {
    harness.arrange_local_store(
        "UPDATE entry_version_span SET \"begin\" = NULL;
         DELETE FROM snapshot;
         INSERT INTO history_horizon (id, snapshot)
             SELECT 1, seq FROM sqlite_sequence WHERE name = 'snapshot'
             ON CONFLICT (id) DO UPDATE SET snapshot = excluded.snapshot;",
    );
}

#[test]
fn a_read_made_before_every_snapshot_was_dropped_goes_through() {
    // A window left open over 90 days with no write.
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let read = dentist(&core, calendar(&core, "Home").id);
        drop(core);
        drop_every_snapshot(&harness);
        let core = harness.open();

        assert_made(&core, change, &read);
    }
}

#[test]
fn a_read_made_after_every_snapshot_was_dropped_names_the_newest_made() {
    // And goes through after a later write.
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        let first = dentist(&core, calendar(&core, "Home").id);
        drop(core);
        drop_every_snapshot(&harness);
        let core = harness.open();
        let read = on(&core, "2026-10-07");
        assert_eq!(read.reference.snapshot, first.reference.snapshot);
        let times = timed("2026-10-20T10:00:00", "2026-10-20T11:00:00");
        core.create_event(draft(read.calendar_id, "Other", times))
            .unwrap();

        assert_made(&core, change, &read);
    }
}

#[test]
fn a_read_at_a_snapshot_gone_with_a_removed_calendar_goes_through() {
    // Deleting Work drops its Snapshot, the newest, and the drop's History
    // Horizon stays.
    for change in OF_AN_EVENT {
        let harness = Harness::new();
        let core = harness.open();
        dentist(&core, calendar(&core, "Home").id);
        let work = calendar(&core, "Work").id;
        let times = timed("2026-10-20T10:00:00", "2026-10-20T11:00:00");
        core.create_event(draft(work, "Meeting", times)).unwrap();
        let read = on(&core, "2026-10-07");
        let works = newest_snapshot(&harness);
        core.delete_calendar(work).unwrap();
        let kept = format!("SELECT count(*) FROM snapshot WHERE id = {}", works.0);
        assert_eq!(
            harness.read_local_store::<i64>(&kept),
            [0],
            "Work's Snapshot is gone"
        );

        assert_made(&core, change, &read);
    }
}
