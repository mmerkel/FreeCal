//! A Stale Edit, a change handed an Occurrence Reference whose Snapshot is
//! no longer current for its Event, is always refused and writes nothing
//! (ADR 0027), and the core tells the window beforehand by the same check
//! whether a read is still current (`Core::is_read_current`).

mod support;

use support::{details, edit_all};

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, EventEntryId, ExistingEvents, Meanwhile, Occurrence,
    OccurrenceDetails, OccurrenceKind, RepeatEnd,
};
use support::{Harness, calendar, ctrl_z, draft, ics, import, newest_snapshot, on, timed, yoga};

/// A single Event, Dentist on 7 October 2026 at 10:00, as the grid reads it.
fn dentist(core: &Core, calendar_id: CalendarId) -> Occurrence {
    let times = timed("2026-10-07T10:00:00", "2026-10-07T11:00:00");
    core.create_event(draft(calendar_id, "Dentist", times))
        .unwrap();
    on(core, "2026-10-07")
}

/// The details of the Occurrence `read` was of, read now.
fn now(core: &Core, read: &Occurrence) -> OccurrenceDetails {
    core.occurrence_details(&read.reference.identity).unwrap()
}

/// The draft of the details `details` with what `change` changes.
fn changed(details: &OccurrenceDetails, change: impl FnOnce(&mut EventDraft)) -> EventDraft {
    let mut draft = EventDraft {
        calendar_id: details.calendar_id,
        title: details.title.clone(),
        shown_times: details.shown_times,
        location: details.location.text.clone(),
        description: details.description.text.clone(),
        repeat: details.repeat,
    };
    change(&mut draft);
    draft
}

/// The later change: the Occurrence `read` was of, read again and changed
/// as `change` says.
fn change_meanwhile(core: &Core, read: &Occurrence, change: impl FnOnce(&mut EventDraft)) {
    let details = now(core, read);
    core.edit_event(&details.reference, changed(&details, change))
        .unwrap();
}

/// The Stale Edit: the Occurrence as `read` had it, changed as `change`
/// says, handed `read`'s reference.
fn stale_edit(
    core: &Core,
    read: &Occurrence,
    change: impl FnOnce(&mut EventDraft),
) -> Result<EventEntryId, CoreError> {
    let draft = EventDraft {
        calendar_id: read.calendar_id,
        title: read.title.clone(),
        shown_times: read.shown_times,
        // Each Event read here was made without a location.
        location: String::new(),
        description: String::new(),
        repeat: None,
    };
    let mut draft = draft;
    change(&mut draft);
    core.edit_event(&read.reference, draft)
}

/// Asserts that `made` was refused as `meanwhile` says and that nothing was
/// written since `before`, the newest Snapshot then.
fn assert_refused<T: std::fmt::Debug>(
    harness: &Harness,
    before: freecal_core::SnapshotId,
    made: Result<T, CoreError>,
    meanwhile: Meanwhile,
) {
    match made {
        Err(CoreError::ChangedSinceRead(refused)) => assert_eq!(refused, meanwhile),
        made => panic!("refused, got {made:?}"),
    }
    assert_eq!(newest_snapshot(harness), before, "nothing written");
}

fn renamed(title: &str) -> impl FnOnce(&mut EventDraft) {
    move |draft| draft.title = title.to_owned()
}

fn located(location: &str) -> impl FnOnce(&mut EventDraft) {
    move |draft| draft.location = location.to_owned()
}

#[test]
fn a_stale_edit_or_move_is_refused_whatever_field_group_changed_meanwhile() {
    let meanwhile: [fn(&mut EventDraft); 3] = [
        |draft| draft.title = "Dentist, Dr. Weiss".to_owned(),
        |draft| draft.location = "Main Street 1".to_owned(),
        |draft| draft.shown_times = timed("2026-10-07T07:00:00", "2026-10-07T08:00:00"),
    ];
    for change in meanwhile {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        assert!(core.is_read_current(&read.reference).unwrap());
        change_meanwhile(&core, &read, change);
        let before = newest_snapshot(&harness);
        let stored = now(&core, &read);

        let edited = stale_edit(&core, &read, renamed("Dr. Roth"));
        assert_refused(&harness, before, edited, Meanwhile::Changed);
        let later = timed("2026-10-07T12:00:00", "2026-10-07T13:00:00");
        let moved = core.reschedule_event(&read.reference, later);
        assert_refused(&harness, before, moved, Meanwhile::Changed);

        assert_eq!(now(&core, &read), stored);
        assert!(!core.is_read_current(&read.reference).unwrap());
    }
}

#[test]
fn a_stale_edit_or_move_of_an_event_deleted_meanwhile_is_refused_as_deleted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    core.delete_event(&read.reference).unwrap();
    let before = newest_snapshot(&harness);

    let edited = stale_edit(&core, &read, renamed("Dr. Weiss"));
    assert_refused(&harness, before, edited, Meanwhile::Deleted);
    let moved = core.reschedule_event(&read.reference, read.shown_times);
    assert_refused(&harness, before, moved, Meanwhile::Deleted);

    assert!(!core.is_read_current(&read.reference).unwrap());
}

#[test]
fn a_stale_delete_is_refused_and_one_of_a_deleted_event_as_deleted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, located("Main Street 1"));
    let before = newest_snapshot(&harness);
    let made = core.delete_event(&read.reference);
    assert_refused(&harness, before, made, Meanwhile::Changed);

    core.delete_event(&on(&core, "2026-10-07").reference)
        .unwrap();
    let before = newest_snapshot(&harness);
    let made = core.delete_event(&read.reference);
    assert_refused(&harness, before, made, Meanwhile::Deleted);
}

#[test]
fn a_stale_count_is_refused() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let series = yoga(&core, home, RepeatEnd::Count { count: 3 });
    let read = on(&core, "2026-10-12");
    let whole = details(&core, series);
    edit_all(&core, series, changed(&whole, located("Gym"))).unwrap();
    let before = newest_snapshot(&harness);

    let draft = changed(&now(&core, &read), renamed("Pilates"));
    let made = core.exception_counts(&read.reference, draft);

    assert_refused(&harness, before, made, Meanwhile::Changed);
    assert!(!core.is_read_current(&read.reference).unwrap());
}

/// A single-kind Exception, one that names no Occurrence of its rule, is
/// changed alone as a single Event is, so its Stale Edit is refused as one.
#[test]
fn a_stale_edit_of_an_exception_alone_is_refused_too() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    import(
        &core,
        home,
        ics("BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
             DTSTART;TZID=Europe/Berlin:20261005T180000\n\
             DTEND;TZID=Europe/Berlin:20261005T190000\n\
             RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga on Tuesday\n\
             RECURRENCE-ID;TZID=Europe/Berlin:20261013T180000\n\
             DTSTART;TZID=Europe/Berlin:20261013T180000\n\
             DTEND;TZID=Europe/Berlin:20261013T190000\nEND:VEVENT\n"),
        ExistingEvents::Update,
    );
    let tuesday = on(&core, "2026-10-13");
    assert_eq!(tuesday.reference.kind, OccurrenceKind::Single);
    let opened = now(&core, &tuesday);
    change_meanwhile(&core, &tuesday, located("Room 3"));
    let before = newest_snapshot(&harness);

    let made = core.edit_event(&opened.reference, changed(&opened, renamed("Yoga, room 4")));

    assert_refused(&harness, before, made, Meanwhile::Changed);
}

#[test]
fn an_undo_that_brings_back_what_was_read_makes_the_read_current_again() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, located("Main Street 1"));
    assert!(!core.is_read_current(&read.reference).unwrap());
    ctrl_z(&core);

    assert!(core.is_read_current(&read.reference).unwrap());
    stale_edit(&core, &read, renamed("Dr. Weiss")).unwrap();
    assert_eq!(now(&core, &read).title, "Dr. Weiss");
}

#[test]
fn a_read_stays_current_through_a_change_to_another_event() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    yoga(&core, home, RepeatEnd::Count { count: 3 });

    assert!(core.is_read_current(&read.reference).unwrap());
}

#[test]
fn a_read_of_an_event_whose_calendar_was_deleted_is_not_current() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    core.delete_calendar(home).unwrap();

    assert!(!core.is_read_current(&read.reference).unwrap());
    let made = stale_edit(&core, &read, renamed("Dr. Weiss"));
    assert!(
        matches!(made, Err(CoreError::EventNotFound)),
        "refused, got {made:?}"
    );
}
