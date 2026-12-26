//! A Stale Edit, a change handed an Occurrence Reference whose Snapshot is
//! no longer current for its Event, compared by Field Group with what was read
//! (ADR 0019, "A Stale Edit is no Conflict"): combined, refused with the
//! clashing Field Groups, or refused "deleted meanwhile"; and saved anyway.

mod support;

use support::{details, edit_all};

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, ExistingEvents, FieldGroup, Meanwhile, Occurrence,
    OccurrenceDetails, OccurrenceIdentity, OccurrenceKind, RepeatEnd, SavedEdit, StaleChoice,
};
use support::{Harness, calendar, draft, ics, import, newest_snapshot, on, timed, yoga};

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
    core.edit_event(
        &details.reference,
        StaleChoice::Refuse,
        changed(&details, change),
    )
    .unwrap();
}

/// The Stale Edit: the Occurrence as `read` had it, changed as `change`
/// says, handed `read`'s reference.
fn stale_edit(
    core: &Core,
    read: &Occurrence,
    choice: StaleChoice,
    change: impl FnOnce(&mut EventDraft),
) -> Result<SavedEdit, CoreError> {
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
    core.edit_event(&read.reference, choice, draft)
}

/// The title and location of the Event `saved` names.
fn title_and_location(core: &Core, saved: &SavedEdit) -> (String, String) {
    let details = core
        .occurrence_details(&OccurrenceIdentity::of_event(saved.event))
        .unwrap();
    (details.title, details.location.text)
}

fn renamed(title: &str) -> impl FnOnce(&mut EventDraft) {
    move |draft| draft.title = title.to_owned()
}

fn located(location: &str) -> impl FnOnce(&mut EventDraft) {
    move |draft| draft.location = location.to_owned()
}

#[test]
fn a_stale_edit_of_other_groups_is_saved_combined_naming_the_later_groups() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, located("Main Street 1"));
    let before = newest_snapshot(&harness);

    let saved = stale_edit(&core, &read, StaleChoice::Refuse, renamed("Dr. Weiss")).unwrap();

    assert_eq!(saved.combined_with, vec![FieldGroup::Location]);
    let written = newest_snapshot(&harness);
    assert!(written > before, "the combination is written");
    assert_eq!(
        harness.read_local_store::<String>(&format!(
            "SELECT origin FROM snapshot WHERE id = {}",
            written.0
        )),
        vec!["user".to_owned()],
        "as a Snapshot of the user's own"
    );
    assert_eq!(
        title_and_location(&core, &saved),
        ("Dr. Weiss".to_owned(), "Main Street 1".to_owned())
    );
}

#[test]
fn an_edit_that_is_not_stale_combines_with_nothing() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);

    let saved = stale_edit(&core, &read, StaleChoice::Refuse, renamed("Dr. Weiss")).unwrap();

    assert_eq!(saved.combined_with, vec![]);
}

#[test]
fn a_stale_reschedule_clashes_with_a_shown_group_and_saving_mine_keeps_it() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, located("Main Street 1"));
    let later = timed("2026-10-07T07:00:00", "2026-10-07T08:00:00");

    let refused = core.reschedule_event(&read.reference, StaleChoice::Refuse, later);
    match refused {
        Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
            assert_eq!(groups, vec![FieldGroup::Times, FieldGroup::Location]);
        }
        refused => panic!("refused with the groups, got {refused:?}"),
    }

    let saved = core
        .reschedule_event(&read.reference, StaleChoice::SaveMine, later)
        .unwrap();

    assert_eq!(saved.combined_with, vec![FieldGroup::Location]);
    let details = now(&core, &on(&core, "2026-10-07"));
    assert_eq!(
        (details.shown_times, details.location.text),
        (later, "Main Street 1".to_owned())
    );
}

#[test]
fn a_stale_edit_of_a_group_changed_meanwhile_is_refused_with_the_clashing_groups() {
    // The same group; the times against a shown group.
    type Case = (fn(&mut EventDraft), Vec<FieldGroup>);
    let cases: [Case; 2] = [
        (
            |draft| draft.title = "Dentist, Dr. Weiss".to_owned(),
            vec![FieldGroup::Title],
        ),
        (
            |draft| draft.shown_times = timed("2026-10-07T07:00:00", "2026-10-07T08:00:00"),
            vec![FieldGroup::Times, FieldGroup::Title],
        ),
    ];
    for (meanwhile, clashing) in cases {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let read = dentist(&core, home);
        change_meanwhile(&core, &read, meanwhile);
        let before = (newest_snapshot(&harness), now(&core, &read).title);

        let made = stale_edit(&core, &read, StaleChoice::Refuse, renamed("Dr. Weiss"));

        match made {
            Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
                assert_eq!(groups, clashing);
            }
            made => panic!("refused with the groups, got {made:?}"),
        }
        let after = (newest_snapshot(&harness), now(&core, &read).title);
        assert_eq!(after, before, "nothing written");
    }
}

#[test]
fn saving_mine_wins_my_groups_and_keeps_the_later_changes_other_groups() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, |draft| {
        draft.title = "Dentist, Dr. Weiss".to_owned();
        draft.location = "Main Street 1".to_owned();
    });

    let saved = stale_edit(&core, &read, StaleChoice::SaveMine, renamed("Dr. Roth")).unwrap();

    assert_eq!(
        title_and_location(&core, &saved),
        ("Dr. Roth".to_owned(), "Main Street 1".to_owned())
    );
    assert_eq!(
        saved.combined_with,
        vec![FieldGroup::Title, FieldGroup::Location]
    );
}

#[test]
fn a_stale_edit_of_an_event_deleted_meanwhile_is_refused_and_saving_mine_creates_it_again() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    core.delete_event(&read.reference).unwrap();
    let before = newest_snapshot(&harness);

    let refused = stale_edit(&core, &read, StaleChoice::Refuse, renamed("Dr. Weiss"));
    assert!(
        matches!(
            refused,
            Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))
        ),
        "refused, got {refused:?}"
    );
    assert_eq!(newest_snapshot(&harness), before, "nothing written");

    let saved = stale_edit(&core, &read, StaleChoice::SaveMine, renamed("Dr. Weiss")).unwrap();

    assert_ne!(
        saved.event, read.reference.identity.event,
        "a new Event Entry"
    );
    let again = on(&core, "2026-10-07");
    assert_eq!(
        (again.title, again.calendar_id, again.shown_times),
        ("Dr. Weiss".to_owned(), home, read.shown_times)
    );
}

#[test]
fn a_stale_delete_is_refused_with_what_changed_and_one_of_a_deleted_event_as_deleted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let read = dentist(&core, home);
    change_meanwhile(&core, &read, located("Main Street 1"));

    let made = core.delete_event(&read.reference);
    match made {
        Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
            assert_eq!(groups, vec![FieldGroup::Location]);
        }
        made => panic!("refused with what changed, got {made:?}"),
    }

    core.delete_event(&on(&core, "2026-10-07").reference)
        .unwrap();
    let made = core.delete_event(&read.reference);
    assert!(
        matches!(made, Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))),
        "refused as deleted, got {made:?}"
    );
}

#[test]
fn a_stale_count_is_refused_with_what_changed() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    let series = yoga(&core, home, RepeatEnd::Count { count: 3 });
    let read = on(&core, "2026-10-12");
    let whole = details(&core, series);
    edit_all(&core, series, changed(&whole, located("Gym"))).unwrap();

    let draft = changed(&now(&core, &read), renamed("Pilates"));
    let made = core.exception_counts(&read.reference, draft);

    match made {
        Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups })) => {
            assert_eq!(groups, vec![FieldGroup::Location]);
        }
        made => panic!("refused with what changed, got {made:?}"),
    }
}

/// A single-kind Exception, one that names no Occurrence of its rule, is
/// changed alone as a single Event is, so its Stale Edit is compared too.
#[test]
fn a_stale_edit_of_an_exception_alone_is_compared_too() {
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
    let meanwhile = now(&core, &tuesday);
    core.edit_event(
        &meanwhile.reference,
        StaleChoice::Refuse,
        changed(&meanwhile, located("Room 3")),
    )
    .unwrap();

    let saved = core
        .edit_event(
            &opened.reference,
            StaleChoice::Refuse,
            changed(&opened, renamed("Yoga, room 4")),
        )
        .unwrap();

    assert_eq!(saved.combined_with, vec![FieldGroup::Location]);
    assert_eq!(
        title_and_location(&core, &saved),
        ("Yoga, room 4".to_owned(), "Room 3".to_owned())
    );
}
