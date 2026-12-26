//! The IDs an Event keeps or gets across its changes: the core's edits
//! answer the ID of the Event the changed Occurrence belongs to afterwards,
//! and IDs and Occurrence Identities that name nothing any more are not found.

mod support;

use support::{fingerprint, reference, unread};

use freecal_core::{
    Calendar, Core, CoreError, EventDraft, OccurrenceIdentity, RepeatEnd, Scope, ScopeChoice,
};
use freecal_core::{Meanwhile, StaleChoice};
use support::{Harness, calendar, choice, details, draft, on, timed, yoga, yoga_draft};

/// Yoga three times, as [`yoga`] creates it, retitled from 12 October 2026:
/// the draft that changes one of its Occurrences.
fn yoga_outside(home: &Calendar) -> EventDraft {
    EventDraft {
        title: "Yoga outside".to_owned(),
        shown_times: timed("2026-10-12T18:00:00", "2026-10-12T19:00:00"),
        ..yoga_draft(home.id, three())
    }
}

fn three() -> RepeatEnd {
    RepeatEnd::Count { count: 3 }
}

/// The choice of "all events" for a change to Yoga, read now.
fn all(core: &Core) -> ScopeChoice {
    let yoga = on(core, "2026-10-12").reference.identity;
    choice(core, &yoga, Scope::All, false)
}

/// Box 2: a move to another Calendar goes on in another Event Entry
/// (ADR 0023, "Consequences"), which the edit answers; its Undo brings
/// back the Event in its old one. An edit that stays answers the Event's
/// own.
#[test]
fn a_move_answers_the_new_events_id_and_its_undo_the_old_ones() {
    let harness = Harness::new();
    let core = harness.open();
    let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
    let times = timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
    let old = core.create_event(draft(home.id, "Dentist", times)).unwrap();

    let edited = core.edit_event(
        &reference(&core, old),
        None,
        StaleChoice::Refuse,
        draft(home.id, "Doctor", times),
    );
    assert_eq!(edited.unwrap().event, old);
    let moved = core.edit_event(
        &reference(&core, old),
        None,
        StaleChoice::Refuse,
        draft(work.id, "Doctor", times),
    );

    let moved = moved.unwrap().event;
    assert_ne!(moved, old);
    assert_eq!(on(&core, "2026-10-05").reference.identity.event, moved);
    assert!(matches!(
        core.occurrence_details(&OccurrenceIdentity::of_event(old)),
        Err(CoreError::EventNotFound)
    ));
    core.ctrl_z().unwrap().expect("the move taken back");
    assert_eq!(on(&core, "2026-10-05").reference.identity.event, old);
    assert_eq!(details(&core, old).title, "Doctor");
}

/// Box 3: "this event only" answers the Exception the Occurrence became.
#[test]
fn this_event_only_answers_the_new_exceptions_id() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let series = yoga(&core, home.id, three());
    let second = on(&core, "2026-10-12").reference.identity;

    let answered = core.edit_occurrence(
        &reference(&core, &second),
        ScopeChoice::This,
        yoga_outside(&home),
    );

    let exception = on(&core, "2026-10-12").reference.identity.event;
    assert_ne!(exception, series);
    assert_eq!(answered.unwrap(), exception);
}

/// Box 3: "all events" answers the Recurring Event, whose Occurrence
/// it stays.
#[test]
fn all_events_answers_the_recurring_events_id() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let series = yoga(&core, home.id, three());
    let second = on(&core, "2026-10-12").reference.identity;

    let answered =
        core.edit_occurrence(&reference(&core, &second), all(&core), yoga_outside(&home));

    assert_eq!(on(&core, "2026-10-12").reference.identity.event, series);
    assert_eq!(answered.unwrap(), series);
}

/// Changes the Occurrence on 12 October 2026 to `change`, in `scope`,
/// and asserts that the edit answered the Event Entry of the Event that
/// Occurrence belongs to afterwards.
fn answers_the_occurrences_event(core: &Core, scope: ScopeChoice, change: EventDraft) {
    let occurrence = on(core, "2026-10-12");
    let answered = core
        .edit_occurrence(
            &reference(core, &occurrence.reference.identity),
            scope,
            change,
        )
        .unwrap();
    assert_eq!(answered, on(core, "2026-10-12").reference.identity.event);
}

/// From the review: "this event only" on an Exception answers the
/// Exception, which stays in its Event Entry.
#[test]
fn this_event_only_on_an_exception_answers_the_exception() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, three());
    answers_the_occurrences_event(&core, ScopeChoice::This, yoga_outside(&home));
    let exception = on(&core, "2026-10-12").reference.identity.event;

    let again = EventDraft {
        title: "Yoga in the park".to_owned(),
        ..yoga_outside(&home)
    };
    answers_the_occurrences_event(&core, ScopeChoice::This, again);

    assert_eq!(on(&core, "2026-10-12").reference.identity.event, exception);
}

/// From the review: "this event only" into another Calendar answers the
/// Event the Occurrence became there.
#[test]
fn this_event_only_into_another_calendar_answers_the_new_event() {
    let harness = Harness::new();
    let core = harness.open();
    let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
    yoga(&core, home.id, three());

    let moved = EventDraft {
        calendar_id: work.id,
        ..yoga_outside(&home)
    };
    answers_the_occurrences_event(&core, ScopeChoice::This, moved);

    assert_eq!(on(&core, "2026-10-12").calendar_id, work.id);
}

/// From the review: "all events" from an Exception answers the Event its
/// Occurrence belongs to afterwards, and "all events" into another
/// Calendar the Recurring Event there.
#[test]
fn all_events_answers_the_occurrences_event_afterwards() {
    let harness = Harness::new();
    let core = harness.open();
    let [home, work] = ["Home", "Work"].map(|name| calendar(&core, name));
    yoga(&core, home.id, three());
    answers_the_occurrences_event(&core, ScopeChoice::This, yoga_outside(&home));

    let renamed = EventDraft {
        title: "Yoga in the park".to_owned(),
        ..yoga_outside(&home)
    };
    answers_the_occurrences_event(&core, all(&core), renamed);
    let moved = EventDraft {
        calendar_id: work.id,
        ..yoga_outside(&home)
    };
    answers_the_occurrences_event(&core, all(&core), moved);

    assert_eq!(on(&core, "2026-10-12").calendar_id, work.id);
}

/// Box 4: the ID of a deleted Event names no current Event, so every
/// read gives the not-found error, and every change is refused as deleted
/// meanwhile (ticket 302); its History is still read by it.
/// (A single Event made again with its UID is the same Event Entry, so
/// its ID names it again: `core/tests/events.rs`.)
#[test]
fn the_id_of_a_deleted_event_reads_as_not_found_and_changes_as_deleted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let times = timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
    let gone = core.create_event(draft(home.id, "Dentist", times)).unwrap();
    core.delete_event(&reference(&core, gone)).unwrap();
    core.create_event(draft(home.id, "Doctor", times)).unwrap();

    let not_found = |result: Result<(), CoreError>| matches!(result, Err(CoreError::EventNotFound));
    assert!(not_found(
        core.occurrence_details(&OccurrenceIdentity::of_event(gone))
            .map(drop)
    ));
    assert!(not_found(core.original_server_data(gone).map(drop)));
    let deleted = |result: Result<(), CoreError>| {
        matches!(result, Err(CoreError::ChangedSinceRead(Meanwhile::Deleted)))
    };
    assert!(deleted(
        core.edit_event(
            &unread(&harness, gone),
            None,
            StaleChoice::Refuse,
            draft(home.id, "Dentist", times)
        )
        .map(drop)
    ));
    assert!(deleted(
        core.reschedule_event(&unread(&harness, gone), None, StaleChoice::Refuse, times)
            .map(drop)
    ));
    assert!(deleted(core.delete_event(&unread(&harness, gone))));
    assert!(!core.event_history(gone).unwrap().is_empty());
    assert_eq!(on(&core, "2026-10-05").title, "Doctor");
}

/// From the review, box 4: an Exception the user makes again for an
/// Occurrence whose Exception was removed is a new Event Entry (ADR
/// 0023), of the same Calendar, UID and recurrence ID; the removed
/// Exception's ID never names it.
#[test]
fn the_id_of_a_removed_exception_never_names_the_one_made_again() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, three());
    let second = on(&core, "2026-10-12").reference.identity;
    let removed = (core.edit_occurrence(
        &reference(&core, &second),
        ScopeChoice::This,
        yoga_outside(&home),
    ))
    .unwrap();
    let first = on(&core, "2026-10-05").reference.identity;
    let later = timed("2026-10-05T19:00:00", "2026-10-05T20:00:00");
    core.reschedule_occurrence(&reference(&core, &first), all(&core), later)
        .unwrap();
    assert_eq!(
        on(&core, "2026-10-12").title,
        "Yoga",
        "the Exception was removed"
    );
    let back = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
    let first = on(&core, "2026-10-05").reference.identity;
    core.reschedule_occurrence(&reference(&core, &first), all(&core), back)
        .unwrap();
    let second = on(&core, "2026-10-12").reference.identity;
    let made_again = (core.edit_occurrence(
        &reference(&core, &second),
        ScopeChoice::This,
        yoga_outside(&home),
    ))
    .unwrap();

    assert_ne!(made_again, removed);
    assert_eq!(details(&core, made_again).title, "Yoga outside");
    assert!(matches!(
        core.occurrence_details(&OccurrenceIdentity::of_event(removed)),
        Err(CoreError::EventNotFound)
    ));
}

/// Box 8: an Occurrence Identity whose recurrence ID the Recurring Event's
/// rule no longer gives, as after its start changed, names an
/// Occurrence that is gone, and its details are none (ticket 293); a
/// change or count by the reference read before is refused as changed
/// since the read, the read's Snapshot checked first (tickets 295, 303).
#[test]
fn an_identity_whose_occurrence_the_rule_no_longer_gives_is_gone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let series = yoga(&core, home.id, three());
    let read = on(&core, "2026-10-12").reference;
    let second = read.identity.clone();
    let later = timed("2026-10-05T19:00:00", "2026-10-05T20:00:00");
    core.reschedule_event(
        &reference(&core, series),
        Some(&fingerprint(&core, series)),
        StaleChoice::Refuse,
        later,
    )
    .unwrap();

    let changed =
        |result: &Result<(), CoreError>| matches!(result, Err(CoreError::ChangedSinceRead(_)));
    let counts = core.exception_counts(&read, yoga_outside(&home)).map(drop);
    assert!(changed(&counts), "{counts:?}");
    let edited = core.edit_occurrence(&read, ScopeChoice::This, yoga_outside(&home));
    assert!(changed(&edited.map(drop)));
    let deleted = core.delete_occurrence(&read);
    assert!(changed(&deleted), "{deleted:?}");
    assert!(matches!(
        core.occurrence_details(&second),
        Err(CoreError::OccurrenceNotFound)
    ));
    assert_ne!(on(&core, "2026-10-12").reference.identity, second);
}
