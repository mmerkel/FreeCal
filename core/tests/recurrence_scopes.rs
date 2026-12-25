//! Changing an Occurrence of a Recurring Event with a recurrence scope: this
//! event, this and following events, or all events.

mod support;

use support::{fingerprint, named_as_read, reference, removing_dropped};

use support::{assert_malfunction, at_snapshot_of, details, panic_message};

use freecal_core::StaleChoice;
use freecal_core::{
    Apart, CalendarId, Core, CoreError, EventDraft, EventEntryId, EventFingerprint, EventKind,
    ExceptionCounts, ExistingEvents, Frequency, LeftOutReason, Occurrence, OccurrenceIdentity,
    RecurrenceId, Repeat, RepeatEnd, Scope, ScopeChoice, ScopeExceptions, ShownTimes, TakenFields,
    UndoAnswer,
};
use support::{
    Harness, all_day, asks, calendar, choice, ctrl_z, date, draft, ics, identity_at,
    newest_snapshot, on, recurrence_id, rid, timed, titles, undone, weekly, yoga,
};

fn occurrences(core: &Core, from: &str, to: &str) -> Vec<Occurrence> {
    core.occurrences(from.parse().unwrap(), to.parse().unwrap())
        .unwrap()
}

/// Each Occurrence in October and November as its title and time.
fn shown(core: &Core) -> Vec<(String, ShownTimes)> {
    occurrences(core, "2026-10-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| (occurrence.title, occurrence.shown_times))
        .collect()
}

#[test]
fn moving_this_event_changes_only_that_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");

    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        timed("2026-10-13T08:00:00", "2026-10-13T09:00:00"),
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-13T08:00:00", "2026-10-13T09:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-19T18:00:00", "2026-10-19T19:00:00")
            ),
        ]
    );
    let exception = on(&core, "2026-10-13");
    assert_ne!(exception.reference.identity.event, id);
    assert_eq!(
        (
            harness.stored_recurrence_id(exception.reference.identity.event),
            exception.reference.kind
        ),
        (Some(rid(&second).clone()), EventKind::Exception)
    );

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(at_snapshot_of(on(&core, "2026-10-12"), &second), second);
}

/// The draft the editor starts from for an Occurrence: its Event's fields
/// with the Occurrence's time.
fn draft_of(core: &Core, occurrence: &Occurrence) -> EventDraft {
    let event = details(core, occurrence.reference.identity.event);
    EventDraft {
        calendar_id: event.calendar_id,
        title: event.title,
        shown_times: occurrence.shown_times,
        location: event.location.text,
        description: event.description.text,
        repeat: event.repeat,
    }
}

/// An edit in any scope leaves control characters out of the managed text
/// it brings, as one of the whole Event does (`events.rs`); the Store Check
/// on drop finds any stored.
#[test]
fn an_edit_in_a_scope_stores_its_text_without_control_characters() {
    for scope in [Scope::This, Scope::ThisAndFollowing, Scope::All] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga(&core, home.id, RepeatEnd::Count { count: 3 });
        let second = on(&core, "2026-10-12");

        core.edit_occurrence(
            &reference(&core, &second.reference.identity),
            crate::support::choice(&core, &second.reference.identity, scope, false),
            EventDraft {
                title: "Yoga\u{7}\u{1b}[31m".into(),
                location: "Caf\u{0}é".into(),
                description: "Mats:\r\n\tone\u{8}\ntwo".into(),
                ..draft_of(&core, &second)
            },
        )
        .unwrap();

        let event = details(&core, on(&core, "2026-10-12").reference.identity.event);
        assert_eq!(event.title, "Yoga[31m", "{scope:?}");
        assert_eq!(event.location.text, "Café", "{scope:?}");
        assert_eq!(event.description.text, "Mats:\n\tone\ntwo", "{scope:?}");
    }
}

#[test]
fn editing_this_event_again_changes_its_exception_and_keeps_the_rest() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            title: "Yoga outside".into(),
            location: "Park".into(),
            ..draft_of(&core, &second)
        },
    )
    .unwrap();
    let renamed = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &renamed.reference.identity),
        ScopeChoice::This,
        EventDraft {
            shown_times: timed("2026-10-12T17:00:00", "2026-10-12T18:00:00"),
            ..draft_of(&core, &renamed)
        },
    )
    .unwrap();

    let moved = on(&core, "2026-10-12");
    assert_eq!(
        moved.reference.identity.event,
        renamed.reference.identity.event
    );
    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-12T17:00:00", "2026-10-12T18:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-19T18:00:00", "2026-10-19T19:00:00")
            ),
        ]
    );
    let exception = details(&core, moved.reference.identity.event);
    assert_eq!(exception.location.text, "Park");
    // An Exception shows the repeat rule of its Recurring Event.
    assert_eq!(
        exception.repeat,
        Some(weekly(RepeatEnd::Count { count: 3 }))
    );
}

#[test]
fn this_event_in_another_calendar_leaves_the_recurring_event() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            calendar_id: work.id,
            ..draft_of(&core, &second)
        },
    )
    .unwrap();

    let moved = on(&core, "2026-10-12");
    assert_eq!(
        (
            moved.calendar_id,
            harness.stored_recurrence_id(moved.reference.identity.event)
        ),
        (work.id, None)
    );
    let single = details(&core, moved.reference.identity.event);
    assert_eq!(
        (single.repeat, single.reference.kind),
        (None, EventKind::Single)
    );
    assert_eq!(shown(&core).len(), 3);
}

#[test]
fn this_event_cant_change_the_repeat_rule() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");

    let refused = core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            repeat: None,
            ..draft_of(&core, &second)
        },
    );

    assert!(matches!(refused, Err(CoreError::InvalidRepeat)));
    assert_eq!(shown(&core).len(), 3);
}

/// The window's recurrence ID is compared as it is (ticket 221): one in
/// another form than the Occurrence's, another zone for the same instant or
/// a time without a zone, names no Occurrence, as one the Recurring Event
/// doesn't have doesn't. One that doesn't read is refused before, when it is
/// deserialized (`store/mod.rs`'s tests).
#[test]
fn a_recurrence_id_the_recurring_event_doesnt_have_as_it_is_is_refused() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let shown_times = timed("2026-10-13T18:00:00", "2026-10-13T19:00:00");
    assert_eq!(
        rid(&on(&core, "2026-10-12")),
        &recurrence_id("2026-10-12T18:00:00[Europe/Berlin]")
    );
    let same_instant = identity_at(id, "2026-10-12T16:00:00[UTC]");

    for scope in [Scope::This, Scope::ThisAndFollowing, Scope::All] {
        for text in [
            "2026-10-12T16:00:00[UTC]",
            "2026-10-12T18:00:00",
            "2026-10-13T18:00:00[Europe/Berlin]",
            "2026-10-26T18:00:00[Europe/Berlin]",
        ] {
            assert!(
                matches!(
                    core.reschedule_occurrence(
                        &named_as_read(&core, &identity_at(id, text)),
                        crate::support::choice(
                            &core,
                            &OccurrenceIdentity::of_event(id),
                            scope,
                            false
                        ),
                        shown_times
                    ),
                    Err(CoreError::OccurrenceNotFound)
                ),
                "{text}"
            );
        }
    }
    assert!(matches!(
        core.reschedule_exception_counts(&named_as_read(&core, &same_instant), shown_times),
        Err(CoreError::OccurrenceNotFound)
    ));
    assert!(matches!(
        core.delete_occurrence(&named_as_read(&core, &same_instant)),
        Err(CoreError::OccurrenceNotFound)
    ));
    assert_eq!(shown(&core).len(), 3);
}

/// An Exception's Occurrence Identity is its ID alone (ticket 271): its ID with
/// a recurrence ID, another Occurrence's or its own in another zone for the
/// same instant, names no Occurrence, for every Occurrence function and the
/// details (ticket 293); nor does its Recurring Event's ID alone, which names
/// the whole Event (ticket 292).
#[test]
fn an_identity_whose_recurrence_id_does_not_fit_its_event_is_refused() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");
    let second = on(&core, "2026-10-12");
    assert_ne!(
        second.reference.identity.event,
        first.reference.identity.event
    );
    let before = shown(&core);
    let exception = second.reference.identity.event;

    for identity in [
        OccurrenceIdentity {
            event: exception,
            recurrence_id: Some(rid(&first).clone()),
        },
        identity_at(exception, "2026-10-12T16:00:00[UTC]"),
        OccurrenceIdentity::of_event(first.reference.identity.event),
    ] {
        assert!(
            matches!(
                core.exception_counts(&named_as_read(&core, &identity), draft_of(&core, &second)),
                Err(CoreError::OccurrenceNotFound)
            ),
            "{identity:?}"
        );
        assert!(
            matches!(
                core.edit_occurrence(
                    &named_as_read(&core, &identity),
                    ScopeChoice::This,
                    draft_of(&core, &second)
                ),
                Err(CoreError::OccurrenceNotFound)
            ),
            "{identity:?}"
        );
        assert!(
            matches!(
                core.reschedule_occurrence(
                    &named_as_read(&core, &identity),
                    ScopeChoice::This,
                    timed("2026-10-12T20:00:00", "2026-10-12T21:00:00")
                ),
                Err(CoreError::OccurrenceNotFound)
            ),
            "{identity:?}"
        );
        assert!(
            matches!(
                core.delete_occurrence(&named_as_read(&core, &identity)),
                Err(CoreError::OccurrenceNotFound)
            ),
            "{identity:?}"
        );
    }
    // Its details are none: an Exception's ID with a recurrence ID names no
    // current Occurrence, but the Recurring Event's ID alone names it whole.
    for identity in [
        OccurrenceIdentity {
            event: exception,
            recurrence_id: Some(rid(&first).clone()),
        },
        identity_at(exception, "2026-10-12T16:00:00[UTC]"),
    ] {
        assert!(
            matches!(
                core.occurrence_details(&identity),
                Err(CoreError::OccurrenceNotFound)
            ),
            "{identity:?}"
        );
    }
    let whole = OccurrenceIdentity::of_event(first.reference.identity.event);
    assert_eq!(
        core.occurrence_details(&whole).unwrap().reference.identity,
        whole
    );
    assert_eq!(shown(&core), before);
}

/// Yoga as [`yoga`] with four Occurrences, the second renamed, the third
/// moved to 20:00 and the fourth cancelled.
fn yoga_with_exceptions(core: &Core, calendar_id: CalendarId) -> EventEntryId {
    let id = yoga(core, calendar_id, RepeatEnd::Count { count: 4 });
    let second = on(core, "2026-10-12");
    core.edit_occurrence(
        &reference(core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            title: "Yoga outside".into(),
            ..draft_of(core, &second)
        },
    )
    .unwrap();
    let third = on(core, "2026-10-19");
    core.reschedule_occurrence(
        &reference(core, &third.reference.identity),
        ScopeChoice::This,
        timed("2026-10-19T20:00:00", "2026-10-19T21:00:00"),
    )
    .unwrap();
    let fourth = on(core, "2026-10-26");
    core.delete_occurrence(&fourth.reference).unwrap();
    id
}

/// A move of the time leaves no Exception its Occurrence, and brings each
/// cancelled one back (ticket 259); an Undo brings them all back.
#[test]
fn moving_all_events_to_another_time_ends_every_exception_and_brings_cancelled_ones_back() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");
    let before = described(&harness, &core);
    let later = timed("2026-10-06T17:00:00", "2026-10-06T18:00:00");

    // The renamed and the moved one are counted; the cancelled one comes
    // back.
    let counted = core
        .reschedule_exception_counts(&first.reference, later)
        .unwrap()
        .unwrap();
    let all = ScopeExceptions {
        stay: 0,
        dropped: 2,
        cancelled_back: 1,
    };
    assert_eq!(counted.all, Some(all));
    // A day later and an hour earlier.
    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        later,
    )
    .unwrap();

    let tuesdays = ["06", "13", "20", "27"].map(|day| {
        (
            "Yoga".to_owned(),
            timed(
                &format!("2026-10-{day}T17:00:00"),
                &format!("2026-10-{day}T18:00:00"),
            ),
        )
    });
    assert_eq!(shown(&core), tuesdays);

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(described(&harness, &core), before);
}

/// Monday 18:00 moved by 15 minutes: every Exception with values of its own
/// is counted and every cancelled Occurrence comes back; from the third,
/// only those from it on.
#[test]
fn moving_a_weekly_event_by_15_minutes_counts_every_exception_and_cancelled_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");
    let second = on(&core, "2026-10-12");
    let fifteen = |day: &str| {
        timed(
            &format!("2026-10-{day}T18:15:00"),
            &format!("2026-10-{day}T19:15:00"),
        )
    };
    let scope = |dropped, cancelled_back| ScopeExceptions {
        stay: 0,
        dropped,
        cancelled_back,
    };

    let from_first = core
        .reschedule_exception_counts(&first.reference, fifteen("05"))
        .unwrap()
        .unwrap();
    assert_eq!(from_first.all, Some(scope(2, 1)));
    // From the renamed one, which isn't counted, as it is the one changed.
    let from_second = core
        .reschedule_exception_counts(&second.reference, fifteen("12"))
        .unwrap()
        .unwrap();
    assert_eq!(from_second.this_and_following, scope(1, 1));
    assert_eq!(from_second.all, Some(scope(1, 1)));

    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        choice(
            &core,
            &second.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        fifteen("12"),
    )
    .unwrap();
    let expected = [
        ("Yoga", timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")),
        // The one changed is removed as its Occurrence goes; its title
        // reaches the Recurring Event (ticket 262).
        ("Yoga outside", fifteen("12")),
        ("Yoga outside", fifteen("19")),
        ("Yoga outside", fifteen("26")),
    ]
    .map(|(title, times)| (title.to_owned(), times));
    assert_eq!(shown(&core), expected);
}

/// A daily Event moved a day later keeps its Exceptions and cancelled
/// Occurrences on the days it still has; the one on its old first day goes.
#[test]
fn a_daily_event_moved_by_a_day_keeps_the_exceptions_on_days_it_still_has() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:walk\nSUMMARY:Walk\n\
         DTSTART;TZID=Europe/Berlin:20261005T080000\nDTEND;TZID=Europe/Berlin:20261005T090000\n\
         RRULE:FREQ=DAILY;UNTIL=20261009T080000Z\nEXDATE;TZID=Europe/Berlin:20261007T080000\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:walk\nSUMMARY:Walk in the park\nRECURRENCE-ID;TZID=Europe/Berlin:20261008T080000\n\
         DTSTART;TZID=Europe/Berlin:20261008T080000\nDTEND;TZID=Europe/Berlin:20261008T090000\nEND:VEVENT\n",
    );
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-10-06T08:00:00", "2026-10-06T09:00:00"),
    )
    .unwrap();

    // The 7th stays cancelled, the 8th stays renamed, the rule now ends on
    // the 10th.
    let days: Vec<_> = occurrences(&core, "2026-10-01", "2026-10-31")
        .into_iter()
        .map(|occurrence| match occurrence.shown_times {
            ShownTimes::Timed { start, .. } => (occurrence.title, start.date().to_string()),
            ShownTimes::AllDay { start, .. } => (occurrence.title, start.to_string()),
        })
        .collect();
    let expected = [
        ("Walk", "2026-10-06"),
        ("Walk in the park", "2026-10-08"),
        ("Walk", "2026-10-09"),
        ("Walk", "2026-10-10"),
    ]
    .map(|(title, day)| (title.to_owned(), day.to_owned()));
    assert_eq!(days, expected);
}

/// A change of date for all events is offered and made only from the first
/// Occurrence, an Exception's too; a change of the time of day from any.
#[test]
fn all_events_move_to_another_day_only_from_the_first_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let outside = on(&core, "2026-10-12");
    let next_day = timed("2026-10-13T18:00:00", "2026-10-13T19:00:00");
    let earlier = timed("2026-10-12T17:00:00", "2026-10-12T18:00:00");

    let counted = core
        .reschedule_exception_counts(&outside.reference, next_day)
        .unwrap()
        .unwrap();
    assert_eq!(counted.all, None);
    let refused = core.reschedule_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(&core, &outside.reference.identity, Scope::All, false),
        next_day,
    );
    assert!(matches!(refused, Err(CoreError::DayOnlyFromFirst)));
    let in_the_editor = EventDraft {
        shown_times: next_day,
        ..draft_of(&core, &outside)
    };
    let refused = core.edit_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(&core, &outside.reference.identity, Scope::All, false),
        in_the_editor,
    );
    assert!(matches!(refused, Err(CoreError::DayOnlyFromFirst)));
    let counted = core
        .reschedule_exception_counts(&outside.reference, earlier)
        .unwrap()
        .unwrap();
    assert!(counted.all.is_some());
    let first = on(&core, "2026-10-05");
    let from_first = timed("2026-10-06T18:00:00", "2026-10-06T19:00:00");
    let counted = core
        .reschedule_exception_counts(&first.reference, from_first)
        .unwrap()
        .unwrap();
    assert!(counted.all.is_some());

    // The time of day from the renamed Exception: it is removed, whether
    // the others are kept or not, and shows once, as the Recurring Event's
    // own, its title the Recurring Event's too (ticket 262).
    let kept = removing_dropped(
        choice(&core, &outside.reference.identity, Scope::All, false),
        false,
    );
    core.reschedule_occurrence(
        &reference(&core, &outside.reference.identity),
        kept,
        earlier,
    )
    .unwrap();
    let titles = shown(&core);
    let expected = [
        (
            "Yoga outside",
            timed("2026-10-05T17:00:00", "2026-10-05T18:00:00"),
        ),
        (
            "Yoga outside",
            timed("2026-10-12T17:00:00", "2026-10-12T18:00:00"),
        ),
        (
            "Yoga outside",
            timed("2026-10-19T17:00:00", "2026-10-19T18:00:00"),
        ),
        // The moved one, kept as a single Event.
        ("Yoga", timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")),
        (
            "Yoga outside",
            timed("2026-10-26T17:00:00", "2026-10-26T18:00:00"),
        ),
    ]
    .map(|(title, times)| (title.to_owned(), times));
    assert_eq!(titles, expected);
}

/// Ticket 262: "all events" from an Exception gives the Recurring Event
/// every value of it as the user leaves it, its own title too, and moves
/// the Recurring Event by the change of its time.
#[test]
fn editing_all_events_from_an_exception_gives_them_its_values() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga_with_exceptions(&core, home.id);
    let outside = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(&core, &outside.reference.identity, Scope::All, false),
        EventDraft {
            location: "Gym".into(),
            // 30 minutes longer.
            shown_times: timed("2026-10-12T18:00:00", "2026-10-12T19:30:00"),
            ..draft_of(&core, &outside)
        },
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga outside".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:30:00")
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-12T18:00:00", "2026-10-12T19:30:00")
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
            ),
        ]
    );
    for occurrence in occurrences(&core, "2026-10-01", "2026-12-01") {
        assert_eq!(
            details(&core, occurrence.reference.identity.event)
                .location
                .text,
            "Gym"
        );
    }
    assert_eq!(details(&core, id).title, "Yoga outside");
}

/// Yoga as [`yoga`] with four Occurrences, the second in "Room 3".
fn yoga_with_room_3(core: &Core, calendar_id: CalendarId) -> Occurrence {
    yoga(core, calendar_id, RepeatEnd::Count { count: 4 });
    let second = on(core, "2026-10-12");
    core.edit_occurrence(
        &reference(core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            location: "Room 3".into(),
            ..draft_of(core, &second)
        },
    )
    .unwrap();
    on(core, "2026-10-12")
}

/// Each Occurrence in October and November as its title, time, location
/// and whether it is an Exception.
fn located(core: &Core) -> Vec<(String, ShownTimes, String, bool)> {
    occurrences(core, "2026-10-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| {
            let event = details(core, occurrence.reference.identity.event);
            (
                occurrence.title,
                occurrence.shown_times,
                event.location.text,
                event.reference.kind == EventKind::Exception,
            )
        })
        .collect()
}

/// Ticket 262: a change of the title for all events from an Exception with
/// a location of its own gives every Occurrence that location too, which
/// the question names beside the title; an Undo brings both back.
#[test]
fn all_events_from_an_exception_take_its_own_location_with_the_new_title() {
    for scope in [Scope::All, Scope::ThisAndFollowing] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let room_3 = yoga_with_room_3(&core, home.id);
        let before = located(&core);
        let pilates = EventDraft {
            title: "Pilates".into(),
            ..draft_of(&core, &room_3)
        };
        let title_and_location = TakenFields {
            location: true,
            ..TITLE
        };

        let counted = core
            .exception_counts(&room_3.reference, pilates.clone())
            .unwrap()
            .unwrap();
        assert_eq!(
            (counted.taken, counted.own_values),
            (
                title_and_location,
                TakenFields {
                    location: true,
                    ..NONE_TAKEN
                }
            )
        );
        core.edit_occurrence(
            &reference(&core, &room_3.reference.identity),
            choice(&core, &room_3.reference.identity, scope, false),
            pilates,
        )
        .unwrap();

        let changed = located(&core)
            .into_iter()
            .map(|(title, _, location, _)| (title, location));
        let first = usize::from(scope == Scope::ThisAndFollowing);
        let expected = (0..4).map(|n| {
            if n < first {
                ("Yoga".to_owned(), String::new())
            } else {
                ("Pilates".to_owned(), "Room 3".to_owned())
            }
        });
        assert!(changed.eq(expected), "{scope:?}: {:?}", located(&core));
        ctrl_z(&core);
        assert_eq!(located(&core), before, "{scope:?}");
    }
}

/// Ticket 262: the same Exception dragged to 20:00 for all events moves
/// the Recurring Event there with its location, and is an Exception no more
/// (259); an Undo brings both back.
#[test]
fn all_events_from_an_exception_dragged_take_its_own_location_at_the_new_time() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let room_3 = yoga_with_room_3(&core, home.id);
    let later = timed("2026-10-12T20:00:00", "2026-10-12T21:00:00");
    let before = located(&core);

    let counted = core
        .reschedule_exception_counts(&room_3.reference, later)
        .unwrap()
        .unwrap();
    let location = TakenFields {
        location: true,
        ..NONE_TAKEN
    };
    assert_eq!((counted.taken, counted.own_values), (location, location));
    core.reschedule_occurrence(
        &reference(&core, &room_3.reference.identity),
        choice(&core, &room_3.reference.identity, Scope::All, false),
        later,
    )
    .unwrap();

    let expected = ["05", "12", "19", "26"].map(|day| {
        (
            "Yoga".to_owned(),
            timed(
                &format!("2026-10-{day}T20:00:00"),
                &format!("2026-10-{day}T21:00:00"),
            ),
            "Room 3".to_owned(),
            false,
        )
    });
    assert_eq!(located(&core), expected);
    ctrl_z(&core);
    assert_eq!(located(&core), before);
}

/// Ticket 262: the question names no values taken beyond the edit for an
/// Occurrence that isn't an Exception, nor for an Exception with no values
/// of its own in the fields the Recurring Event takes, nor for one whose
/// own value the edit changes.
#[test]
fn only_an_exceptions_own_values_left_as_they_were_are_named_as_taken_beyond_the_edit() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let room_3 = yoga_with_room_3(&core, home.id);
    let own = |occurrence: &Occurrence, draft| {
        core.exception_counts(&occurrence.reference, draft)
            .unwrap()
            .unwrap()
            .own_values
    };
    let renamed = |occurrence: &Occurrence| EventDraft {
        title: "Pilates".into(),
        ..draft_of(&core, occurrence)
    };

    let plain = on(&core, "2026-10-19");
    assert_eq!(own(&plain, renamed(&plain)), NONE_TAKEN);
    let elsewhere = EventDraft {
        location: "Room 4".into(),
        ..renamed(&room_3)
    };
    assert_eq!(own(&room_3, elsewhere), NONE_TAKEN);
    // Moved on its own: a time of its own, and no other value.
    core.reschedule_occurrence(
        &reference(&core, &plain.reference.identity),
        ScopeChoice::This,
        timed("2026-10-19T20:00:00", "2026-10-19T21:00:00"),
    )
    .unwrap();
    let moved = on(&core, "2026-10-19");
    assert_eq!(own(&moved, renamed(&moved)), NONE_TAKEN);
}

/// Ticket 222: "All events" writes the Recurring Event and each Exception
/// in one Snapshot, naming each by its Combined Event Key, and gives back
/// the edited Occurrence, an Exception, as it is now.
#[test]
fn all_events_from_an_exception_writes_every_event_in_one_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let snapshots = || harness.read_local_store::<i64>("SELECT count(*) FROM snapshot")[0];
    let before = snapshots();
    let outside = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(&core, &outside.reference.identity, Scope::All, false),
        EventDraft {
            title: "Yoga outside, longer".into(),
            shown_times: timed("2026-10-12T18:00:00", "2026-10-12T19:30:00"),
            location: "Gym".into(),
            ..draft_of(&core, &outside)
        },
    )
    .unwrap();

    assert_eq!(snapshots(), before + 1);
    let ended: Vec<i64> = harness.read_local_store(
        "SELECT count(*) FROM entry_version_span WHERE \"end\" = (SELECT max(id) FROM snapshot)",
    );
    assert_eq!(ended, [3]);
    let edited = on(&core, "2026-10-12");
    assert_eq!(edited.title, "Yoga outside, longer");
    assert_eq!(
        details(&core, edited.reference.identity.event)
            .location
            .text,
        "Gym"
    );
}

#[test]
fn all_events_into_another_calendar_takes_the_exceptions_along() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    yoga_with_exceptions(&core, home.id);
    let before = shown(&core);
    let third = on(&core, "2026-10-19");

    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        choice(&core, &third.reference.identity, Scope::All, false),
        EventDraft {
            calendar_id: work.id,
            ..draft_of(&core, &third)
        },
    )
    .unwrap();

    let edited = on(&core, "2026-10-19");
    assert_eq!(edited.calendar_id, work.id);
    assert_eq!(shown(&core), before);
    for occurrence in occurrences(&core, "2026-10-01", "2026-12-01") {
        assert_eq!(occurrence.calendar_id, work.id);
    }
}

#[test]
fn a_new_repeat_rule_for_all_events_keeps_the_exceptions_on_dates_it_still_has() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");

    // Every two weeks: 5 and 19 October, 2 and 16 November.
    core.edit_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        EventDraft {
            repeat: Some(Repeat {
                interval: 2,
                ..weekly(RepeatEnd::Count { count: 4 })
            }),
            ..draft_of(&core, &first)
        },
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-11-02T18:00:00", "2026-11-02T19:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-11-16T18:00:00", "2026-11-16T19:00:00")
            ),
        ]
    );
}

#[test]
fn all_events_without_a_repeat_rule_is_the_first_event_alone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga_with_exceptions(&core, home.id);
    let third = on(&core, "2026-10-19");

    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        choice(&core, &third.reference.identity, Scope::All, false),
        EventDraft {
            repeat: None,
            ..draft_of(&core, &third)
        },
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [(
            "Yoga".into(),
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
        )]
    );
    let single = on(&core, "2026-10-05");
    assert_eq!(single.reference.identity, OccurrenceIdentity::of_event(id));
}

#[test]
fn moving_this_and_following_events_splits_the_recurring_event() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga_with_exceptions(&core, home.id);
    let second = on(&core, "2026-10-12");

    // From the second on, a day later and an hour earlier.
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        choice(
            &core,
            &second.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        timed("2026-10-13T17:00:00", "2026-10-13T18:00:00"),
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
            ),
            // From the renamed one, they take its title (ticket 262).
            (
                "Yoga outside".into(),
                timed("2026-10-13T17:00:00", "2026-10-13T18:00:00")
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-20T17:00:00", "2026-10-20T18:00:00")
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-27T17:00:00", "2026-10-27T18:00:00")
            )
        ]
    );
    let first = details(&core, id);
    assert_eq!(
        first.repeat.unwrap().end,
        RepeatEnd::Until {
            date: "2026-10-05".parse().unwrap()
        }
    );
    let following = occurrences(&core, "2026-10-10", "2026-12-01");
    let new = following[0].reference.identity.event;
    assert_ne!(new, id);
    assert_eq!(
        details(&core, new).repeat.map(|repeat| repeat.end),
        Some(RepeatEnd::Count { count: 3 })
    );

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(at_snapshot_of(on(&core, "2026-10-12"), &second), second);
    assert_eq!(shown(&core).len(), 3);
}

#[test]
fn editing_this_and_following_events_changes_only_those() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    yoga(&core, home.id, RepeatEnd::Never);
    let third = on(&core, "2026-10-19");

    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        choice(
            &core,
            &third.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        EventDraft {
            title: "Pilates".into(),
            calendar_id: work.id,
            ..draft_of(&core, &third)
        },
    )
    .unwrap();

    let titles: Vec<_> = occurrences(&core, "2026-10-01", "2026-11-10")
        .into_iter()
        .map(|occurrence| (occurrence.title, occurrence.calendar_id))
        .collect();
    assert_eq!(
        titles,
        [
            ("Yoga".into(), home.id),
            ("Yoga".into(), home.id),
            ("Pilates".into(), work.id),
            ("Pilates".into(), work.id),
            ("Pilates".into(), work.id),
            ("Pilates".into(), work.id),
        ]
    );
}

#[test]
fn this_and_following_from_the_first_occurrence_changes_all_events() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(
            &core,
            &first.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        timed("2026-10-05T17:00:00", "2026-10-05T18:00:00"),
    )
    .unwrap();

    assert_eq!(on(&core, "2026-10-05").reference.identity.event, id);
    assert_eq!(
        occurrences(&core, "2026-10-01", "2026-12-01")
            .into_iter()
            .map(|occurrence| (occurrence.reference.identity.event, occurrence.shown_times))
            .collect::<Vec<_>>(),
        [
            (id, timed("2026-10-05T17:00:00", "2026-10-05T18:00:00")),
            (id, timed("2026-10-12T17:00:00", "2026-10-12T18:00:00")),
            (id, timed("2026-10-19T17:00:00", "2026-10-19T18:00:00")),
        ]
    );
}

#[test]
fn editing_the_whole_recurring_event_takes_its_exceptions_along_or_removes_them() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let id = yoga_with_exceptions(&core, home.id);
    let event = details(&core, id);
    let whole = EventDraft {
        calendar_id: event.calendar_id,
        title: event.title,
        shown_times: event.shown_times,
        location: event.location.text,
        description: event.description.text,
        repeat: event.repeat,
    };

    core.edit_event(
        &reference(&core, id),
        Some(&fingerprint(&core, id)),
        StaleChoice::Refuse,
        EventDraft {
            calendar_id: work.id,
            ..whole.clone()
        },
    )
    .unwrap();
    assert!(
        occurrences(&core, "2026-10-01", "2026-12-01")
            .iter()
            .all(|occurrence| occurrence.calendar_id == work.id)
    );

    core.edit_event(
        &reference(&core, on(&core, "2026-10-05").reference.identity.event),
        Some(&fingerprint(
            &core,
            on(&core, "2026-10-05").reference.identity.event,
        )),
        StaleChoice::Refuse,
        EventDraft {
            calendar_id: work.id,
            repeat: None,
            ..whole
        },
    )
    .unwrap();
    assert_eq!(
        shown(&core),
        [(
            "Yoga".into(),
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
        )]
    );
}

#[test]
fn an_all_day_recurring_event_split_two_days_later_brings_its_cancelled_day_back() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = core
        .create_event(EventDraft {
            repeat: Some(Repeat {
                frequency: Frequency::Daily,
                interval: 1,
                end: RepeatEnd::Count { count: 5 },
            }),
            ..draft(home.id, "Course", all_day("2026-10-05", "2026-10-06"))
        })
        .unwrap();
    core.delete_occurrence(&reference(&core, &identity_at(id, "2026-10-08")))
        .unwrap();
    let third = on(&core, "2026-10-07");

    // From the third day on, two days later.
    core.reschedule_occurrence(
        &reference(&core, &third.reference.identity),
        choice(
            &core,
            &third.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        all_day("2026-10-09", "2026-10-10"),
    )
    .unwrap();

    let days: Vec<_> = shown(&core)
        .into_iter()
        .map(|(_, shown_times)| shown_times)
        .collect();
    assert_eq!(
        days,
        [
            all_day("2026-10-05", "2026-10-06"),
            all_day("2026-10-06", "2026-10-07"),
            all_day("2026-10-09", "2026-10-10"),
            all_day("2026-10-10", "2026-10-11"),
            all_day("2026-10-11", "2026-10-12"),
        ]
    );
}

/// Ticket 257: the recurrence ID the window gives an Occurrence names it
/// for changing, moving and deleting it, of a timed and of an all-day
/// Recurring Event alike (ADR 0022).
#[test]
fn an_occurrence_named_by_its_recurrence_id_from_the_window_changes_moves_and_deletes() {
    for (title, first, moved_to) in [
        (
            "Timed",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            timed("2026-10-06T08:00:00", "2026-10-06T09:00:00"),
        ),
        (
            "All day",
            all_day("2026-10-05", "2026-10-06"),
            all_day("2026-10-06", "2026-10-07"),
        ),
    ] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        core.create_event(EventDraft {
            repeat: Some(weekly(RepeatEnd::Count { count: 3 })),
            ..draft(home.id, title, first)
        })
        .unwrap();

        let first = on(&core, "2026-10-05");
        let renamed = EventDraft {
            title: "Renamed".into(),
            ..draft_of(&core, &first)
        };
        core.edit_occurrence(
            &reference(&core, &first.reference.identity),
            ScopeChoice::This,
            renamed,
        )
        .unwrap();
        let second = on(&core, "2026-10-12");
        core.reschedule_occurrence(
            &reference(&core, &second.reference.identity),
            ScopeChoice::This,
            moved_to,
        )
        .unwrap();
        let third = on(&core, "2026-10-19");
        core.delete_occurrence(&third.reference).unwrap();

        let found: Vec<(String, ShownTimes)> = shown(&core);
        assert_eq!(found.len(), 2, "{title}");
        assert_eq!(found[0].0, "Renamed", "{title}");
        assert_eq!(found[1], (title.to_owned(), moved_to), "{title}");
    }
}

/// A Recurring Event whose start came without a zone and one whose start
/// came in a zone both keep the Occurrences cancelled before a split and
/// after it cancelled.
#[test]
fn a_split_keeps_the_cancelled_occurrences_of_both_sides_cancelled() {
    for zone in ["", ";TZID=America/New_York"] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(
            &core,
            home.id,
            &format!(
                "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
                 DTSTART{zone}:20261005T100000\nDTEND{zone}:20261005T110000\n\
                 RRULE:FREQ=DAILY;COUNT=6\nEND:VEVENT\n"
            ),
        );
        for day in ["2026-10-06", "2026-10-09"] {
            let cancelled = on(&core, day);
            core.delete_occurrence(&cancelled.reference).unwrap();
        }
        let fourth = on(&core, "2026-10-08");

        core.edit_occurrence(
            &reference(&core, &fourth.reference.identity),
            choice(
                &core,
                &fourth.reference.identity,
                Scope::ThisAndFollowing,
                false,
            ),
            EventDraft {
                title: "Yoga outside".into(),
                ..draft_of(&core, &fourth)
            },
        )
        .unwrap();

        let days: Vec<_> = shown(&core)
            .into_iter()
            .map(|(title, shown_times)| match shown_times {
                ShownTimes::Timed { start, .. } => (title, start.date().to_string()),
                ShownTimes::AllDay { start, .. } => (title, start.to_string()),
            })
            .collect();
        let expected = [
            ("Yoga", "2026-10-05"),
            ("Yoga", "2026-10-07"),
            ("Yoga outside", "2026-10-08"),
            ("Yoga outside", "2026-10-10"),
        ]
        .map(|(title, day)| (title.to_owned(), day.to_owned()));
        assert_eq!(days, expected, "{zone:?}");
    }
}

fn import(core: &Core, calendar_id: CalendarId, body: &str) {
    support::import(core, calendar_id, ics(body), ExistingEvents::Update);
}

#[test]
fn moving_all_events_to_another_weekday_moves_the_weekdays_of_the_rule() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // Mondays and Wednesdays at 18:00 from 5 October, six times.
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=6\nEND:VEVENT\n",
    );
    let wednesday = on(&core, "2026-10-14");
    core.edit_occurrence(
        &reference(&core, &wednesday.reference.identity),
        ScopeChoice::This,
        EventDraft {
            title: "Yoga outside".into(),
            ..draft_of(&core, &wednesday)
        },
    )
    .unwrap();
    let cancelled = on(&core, "2026-10-19");
    core.delete_occurrence(&cancelled.reference).unwrap();
    let first = on(&core, "2026-10-05");

    // A day later: Tuesdays and Thursdays.
    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-10-06T18:00:00", "2026-10-06T19:00:00"),
    )
    .unwrap();

    let days: Vec<_> = shown(&core)
        .into_iter()
        .map(|(title, shown_times)| match shown_times {
            ShownTimes::Timed { start, .. } => (title, start.date().to_string()),
            ShownTimes::AllDay { start, .. } => (title, start.to_string()),
        })
        .collect();
    assert_eq!(
        days,
        ["06", "08", "13", "15", "20", "22"]
            .map(|day| ("Yoga".to_owned(), format!("2026-10-{day}")))
    );
}

/// The start of each Occurrence from September to November.
fn starts_from_september(core: &Core) -> Vec<String> {
    occurrences(core, "2026-09-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| support::start_text(&occurrence.shown_times))
        .collect()
}

fn until(date: &str) -> RepeatEnd {
    RepeatEnd::Until {
        date: date.parse().unwrap(),
    }
}

#[test]
fn moving_all_events_a_day_later_moves_the_end_date_of_their_rule_too() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, until("2026-10-19"));
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-10-06T18:00:00", "2026-10-06T19:00:00"),
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-10-06 18:00:00",
            "2026-10-13 18:00:00",
            "2026-10-20 18:00:00"
        ]
    );
    assert_eq!(details(&core, id).repeat.unwrap().end, until("2026-10-20"));
}

#[test]
fn moving_all_events_a_week_earlier_adds_no_occurrence_before_their_end() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, until("2026-10-19"));
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-09-28T18:00:00", "2026-09-28T19:00:00"),
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-09-28 18:00:00",
            "2026-10-05 18:00:00",
            "2026-10-12 18:00:00"
        ]
    );
}

/// An end given as the instant of the last Occurrence, as Google writes it,
/// moves by as much time as the start: a later time on the same day keeps
/// the last Occurrence.
#[test]
fn moving_all_events_later_in_the_day_keeps_the_last_occurrence_of_an_end_at_its_start() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;UNTIL=20261019T160000Z\nEND:VEVENT\n",
    );
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-10-05T20:00:00", "2026-10-05T21:00:00"),
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-10-05 20:00:00",
            "2026-10-12 20:00:00",
            "2026-10-19 20:00:00"
        ]
    );
}

#[test]
fn moving_all_day_events_moves_the_end_date_of_their_rule_by_as_many_days() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = core
        .create_event(EventDraft {
            repeat: Some(Repeat {
                frequency: Frequency::Daily,
                interval: 1,
                end: until("2026-10-07"),
            }),
            ..draft(home.id, "Course", all_day("2026-10-05", "2026-10-06"))
        })
        .unwrap();
    let first = on(&core, "2026-10-05");

    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        all_day("2026-10-07", "2026-10-08"),
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        ["2026-10-07", "2026-10-08", "2026-10-09"]
    );
    assert_eq!(details(&core, id).repeat.unwrap().end, until("2026-10-09"));
}

#[test]
fn moving_this_and_following_events_a_day_later_keeps_their_last_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, until("2026-10-26"));
    let second = on(&core, "2026-10-12");

    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        choice(
            &core,
            &second.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        timed("2026-10-13T18:00:00", "2026-10-13T19:00:00"),
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-10-05 18:00:00",
            "2026-10-13 18:00:00",
            "2026-10-20 18:00:00",
            "2026-10-27 18:00:00"
        ]
    );
}

/// The editor shows the end date, and the user changes it there: an edit
/// keeps it, unlike a move in the grid.
#[test]
fn an_edit_that_moves_all_events_keeps_the_end_date_the_editor_shows() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, until("2026-10-19"));
    let first = on(&core, "2026-10-05");

    core.edit_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        EventDraft {
            shown_times: timed("2026-10-06T18:00:00", "2026-10-06T19:00:00"),
            ..draft_of(&core, &first)
        },
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        ["2026-10-06 18:00:00", "2026-10-13 18:00:00"]
    );
    assert_eq!(details(&core, id).repeat.unwrap().end, until("2026-10-19"));
}

/// An end given as the instant of the last Occurrence becomes the end of
/// the day the editor shows.
#[test]
fn an_edit_later_in_the_day_keeps_the_last_occurrence_of_an_end_at_its_start() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;UNTIL=20261019T160000Z\nEND:VEVENT\n",
    );
    let first = on(&core, "2026-10-05");

    core.edit_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        EventDraft {
            shown_times: timed("2026-10-05T20:00:00", "2026-10-05T21:00:00"),
            ..draft_of(&core, &first)
        },
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-10-05 20:00:00",
            "2026-10-12 20:00:00",
            "2026-10-19 20:00:00"
        ]
    );
    assert_eq!(
        details(&core, first.reference.identity.event)
            .repeat
            .unwrap()
            .end,
        until("2026-10-19")
    );
}

#[test]
fn this_event_moved_in_the_editor_leaves_the_end_date_of_the_rule() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, until("2026-10-19"));
    let second = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            shown_times: timed("2026-10-13T18:00:00", "2026-10-13T19:00:00"),
            ..draft_of(&core, &second)
        },
    )
    .unwrap();

    assert_eq!(
        starts_from_september(&core),
        [
            "2026-10-05 18:00:00",
            "2026-10-13 18:00:00",
            "2026-10-19 18:00:00"
        ]
    );
    assert_eq!(details(&core, id).repeat.unwrap().end, until("2026-10-19"));
}

#[test]
fn an_edit_of_an_event_whose_stored_rule_doesnt_read_stops_freecal_and_changes_nothing() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        timed("2026-10-12T20:00:00", "2026-10-12T21:00:00"),
    )
    .unwrap();
    let event = details(&core, id);
    drop(core);
    // The reader stores only rules FreeCal expands; this one is broken by
    // hand.
    harness.break_local_store(
        "entry_version_reads",
        "UPDATE entry_version SET rrule = 'FREQ=WEEKLY;BYDAY=<img src=x>' WHERE rrule IS NOT NULL",
    );
    let core = harness.open();
    let before: Vec<String> = harness.read_local_store(ENTRY_VERSIONS);

    let stopped = panic_message(|| {
        core.edit_event(
            &reference(&core, id),
            None,
            StaleChoice::Refuse,
            EventDraft {
                calendar_id: event.calendar_id,
                title: "Pilates".into(),
                shown_times: event.shown_times,
                location: event.location.text,
                description: event.description.text,
                repeat: event.repeat,
            },
        )
    });

    assert_malfunction(&stopped, "rrule");
    assert_eq!(harness.read_local_store::<String>(ENTRY_VERSIONS), before);
}

/// Each Entry Version's title, times and rule, to show that a failed write
/// changed nothing.
const ENTRY_VERSIONS: &str = "SELECT title || '|' || start_at || '|' || end_at || '|' || coalesce(rrule, '') FROM entry_version ORDER BY id";

#[test]
fn all_events_at_a_time_set_from_a_moved_exception_are_at_that_time() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    // Moved on its own from 18:00 to 20:00.
    let moved = on(&core, "2026-10-19");

    core.reschedule_occurrence(
        &reference(&core, &moved.reference.identity),
        choice(&core, &moved.reference.identity, Scope::All, false),
        timed("2026-10-19T19:00:00", "2026-10-19T20:00:00"),
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T19:00:00", "2026-10-05T20:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-12T19:00:00", "2026-10-12T20:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-19T19:00:00", "2026-10-19T20:00:00")
            ),
            (
                "Yoga".into(),
                timed("2026-10-26T19:00:00", "2026-10-26T20:00:00")
            )
        ]
    );
}

/// None of the fields an Exception takes with "Also change …".
const NONE_TAKEN: TakenFields = TakenFields {
    title: false,
    location: false,
    description: false,
};

/// The title alone.
const TITLE: TakenFields = TakenFields {
    title: true,
    ..NONE_TAKEN
};

/// The counts of a change that touches `taken`: `stay` and `dropped` for
/// "this and following events", then for "all events", with no cancelled
/// Occurrence coming back, read with the Event Fingerprint `fingerprint`.
fn counts(
    fingerprint: &EventFingerprint,
    taken: TakenFields,
    following: (u32, u32),
    all: (u32, u32),
) -> Option<ExceptionCounts> {
    let scope = |(stay, dropped)| ScopeExceptions {
        stay,
        dropped,
        cancelled_back: 0,
    };
    Some(ExceptionCounts {
        this_and_following: scope(following),
        all: Some(scope(all)),
        taken,
        own_values: NONE_TAKEN,
        fingerprint: fingerprint.clone(),
    })
}

/// Monthly from 1 May 2026 at 10:00, four times, 1 June cancelled.
fn monthly_with_june_cancelled(core: &Core, calendar_id: CalendarId) {
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:rent\nSUMMARY:Rent\n\
         DTSTART;TZID=Europe/Berlin:20260501T100000\nDTEND;TZID=Europe/Berlin:20260501T110000\n\
         RRULE:FREQ=MONTHLY;COUNT=4\nEXDATE;TZID=Europe/Berlin:20260601T100000\nEND:VEVENT\n",
    );
}

/// The start of each Occurrence from April to September 2026.
fn starts_from_april(core: &Core) -> Vec<String> {
    occurrences(core, "2026-04-01", "2026-09-01")
        .into_iter()
        .map(|occurrence| support::start_text(&occurrence.shown_times))
        .collect()
}

#[test]
fn a_cancelled_occurrence_the_changed_rule_doesnt_have_comes_back_and_is_counted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    monthly_with_june_cancelled(&core, home.id);
    let first = on(&core, "2026-05-01");
    let april = timed("2026-04-30T10:00:00", "2026-04-30T11:00:00");

    let counted = core
        .reschedule_exception_counts(&first.reference, april)
        .unwrap()
        .unwrap();
    let back = ScopeExceptions {
        stay: 0,
        dropped: 0,
        cancelled_back: 1,
    };
    assert_eq!(counted.all, Some(back));
    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        april,
    )
    .unwrap();

    // 1 June isn't moved to 30 or 31 May: no Occurrence is cancelled.
    assert_eq!(
        starts_from_april(&core),
        [
            "2026-04-30 10:00:00",
            "2026-05-30 10:00:00",
            "2026-06-30 10:00:00",
            "2026-07-30 10:00:00",
        ]
    );
}

#[test]
fn exception_counts_are_the_exceptions_with_values_of_their_own_in_each_scope() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");
    let printed = fingerprint(&core, &first.reference.identity);
    let outside = on(&core, "2026-10-12");
    let moved = on(&core, "2026-10-19");
    let renamed = |occurrence| EventDraft {
        title: "Pilates".into(),
        ..draft_of(&core, occurrence)
    };

    // The renamed one; the moved one takes the title ticked or not, and
    // the cancelled one has no values.
    assert_eq!(
        core.exception_counts(&first.reference, renamed(&first))
            .unwrap(),
        counts(&printed, TITLE, (1, 0), (1, 0))
    );
    // The Exception being changed takes the change anyway.
    assert_eq!(
        core.exception_counts(&outside.reference, renamed(&outside))
            .unwrap(),
        counts(&printed, TITLE, (0, 0), (0, 0))
    );
    assert_eq!(
        core.exception_counts(&moved.reference, renamed(&moved))
            .unwrap(),
        counts(&printed, TITLE, (0, 0), (1, 0))
    );
}

#[test]
fn an_exception_with_the_values_of_its_recurring_event_isnt_counted() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // The second Occurrence as it was, and the third with a description.
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nRECURRENCE-ID;TZID=Europe/Berlin:20261012T180000\n\
         DTSTART;TZID=Europe/Berlin:20261012T180000\nDTEND;TZID=Europe/Berlin:20261012T190000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDESCRIPTION:Bring a mat\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261019T180000\n\
         DTSTART;TZID=Europe/Berlin:20261019T180000\nDTEND;TZID=Europe/Berlin:20261019T190000\n\
         END:VEVENT\n",
    );
    let first = on(&core, "2026-10-05");
    let printed = fingerprint(&core, &first.reference.identity);
    let described = EventDraft {
        title: "Pilates".into(),
        description: "Warm up".into(),
        ..draft_of(&core, &first)
    };

    assert_eq!(
        core.exception_counts(&first.reference, described).unwrap(),
        counts(
            &printed,
            TakenFields {
                description: true,
                ..TITLE
            },
            (1, 0),
            (1, 0)
        )
    );
}

/// "Also change …" counts the Exceptions that stay only for a change of a
/// field they take with it: the title, the location or the description,
/// not the Calendar or the time, and only those with a value of their own
/// in it (ticket 260).
#[test]
fn a_change_of_no_field_an_exception_takes_counts_none_that_stay() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");
    let printed = fingerprint(&core, &first.reference.identity);
    let counted = |draft| core.exception_counts(&first.reference, draft).unwrap();

    let moved = EventDraft {
        calendar_id: work.id,
        ..draft_of(&core, &first)
    };
    assert_eq!(counted(moved), counts(&printed, NONE_TAKEN, (0, 0), (0, 0)));
    // Longer at the same start: both stay.
    let longer = timed("2026-10-05T18:00:00", "2026-10-05T19:30:00");
    assert_eq!(
        core.reschedule_exception_counts(&first.reference, longer)
            .unwrap(),
        counts(&printed, NONE_TAKEN, (0, 0), (0, 0))
    );
    let located = EventDraft {
        location: "Gym".into(),
        ..draft_of(&core, &first)
    };
    let location = TakenFields {
        location: true,
        ..NONE_TAKEN
    };
    assert_eq!(
        counted(located.clone()),
        counts(&printed, location, (0, 0), (0, 0))
    );
    // The renamed one has a title of its own; the moved one takes it either
    // way.
    let renamed = EventDraft {
        title: "Pilates".into(),
        ..located
    };
    assert_eq!(
        counted(renamed),
        counts(
            &printed,
            TakenFields {
                title: true,
                ..location
            },
            (1, 0),
            (1, 0)
        )
    );
}

/// Yoga on six Mondays from 5 October: on 12 October renamed, on 26
/// October at 20:00, on 2 November with a description, and on 9 November
/// an Exception with the values of the Recurring Event.
fn yoga_with_three_exceptions(core: &Core, calendar_id: CalendarId) {
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;COUNT=6\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261012T180000\n\
         DTSTART;TZID=Europe/Berlin:20261012T180000\nDTEND;TZID=Europe/Berlin:20261012T190000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nRECURRENCE-ID;TZID=Europe/Berlin:20261026T180000\n\
         DTSTART;TZID=Europe/Berlin:20261026T200000\nDTEND;TZID=Europe/Berlin:20261026T210000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDESCRIPTION:Bring a mat\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261102T180000\n\
         DTSTART;TZID=Europe/Berlin:20261102T180000\nDTEND;TZID=Europe/Berlin:20261102T190000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nRECURRENCE-ID;TZID=Europe/Berlin:20261109T180000\n\
         DTSTART;TZID=Europe/Berlin:20261109T180000\nDTEND;TZID=Europe/Berlin:20261109T190000\n\
         END:VEVENT\n",
    );
}

/// The draft of the Occurrence `occurrence` with the repeat rule `repeat`.
fn repeating(core: &Core, occurrence: &Occurrence, repeat: Option<Repeat>) -> EventDraft {
    EventDraft {
        repeat,
        ..draft_of(core, occurrence)
    }
}

#[test]
fn a_change_that_drops_exceptions_counts_those_whose_occurrence_goes_in_each_scope() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_three_exceptions(&core, home.id);
    let third = on(&core, "2026-10-19");
    let printed = fingerprint(&core, &third.reference.identity);
    let counted = |repeat| {
        core.exception_counts(&third.reference, repeating(&core, &third, repeat))
            .unwrap()
    };

    // Not repeating any more: all three go, from 19 October on two. A
    // change of the repeat rule alone gives those that stay nothing to take
    // (ticket 260).
    assert_eq!(counted(None), counts(&printed, NONE_TAKEN, (0, 2), (0, 3)));
    // Until 31 October: 2 November goes.
    let until_october = Some(weekly(until("2026-10-31")));
    assert_eq!(
        counted(until_october),
        counts(&printed, NONE_TAKEN, (0, 1), (0, 1))
    );
    // Every two weeks: from 5 October, 12 and 26 October go; from 19
    // October, 26 October.
    let fortnightly = Some(Repeat {
        interval: 2,
        ..weekly(RepeatEnd::Never)
    });
    assert_eq!(
        counted(fortnightly),
        counts(&printed, NONE_TAKEN, (0, 1), (0, 2))
    );
    // A change of the title drops none, and counts the one before the
    // third with a title of its own.
    let renamed = EventDraft {
        title: "Pilates".into(),
        ..draft_of(&core, &third)
    };
    assert_eq!(
        core.exception_counts(&third.reference, renamed).unwrap(),
        counts(&printed, TITLE, (0, 0), (1, 0))
    );
}

/// A scope in which the change gives no Occurrence counts none, so that the
/// question still opens for the other; saving in it fails as before.
#[test]
fn a_change_with_no_occurrence_in_one_scope_is_counted_for_the_other() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_three_exceptions(&core, home.id);
    let third = on(&core, "2026-10-19");
    let printed = fingerprint(&core, &third.reference.identity);
    let ended = |date| repeating(&core, &third, Some(weekly(until(date))));
    let counted = |draft| core.exception_counts(&third.reference, draft);

    // From 19 October none is before the 10th; from 5 October, that one.
    assert_eq!(
        counted(ended("2026-10-10")).unwrap(),
        counts(&printed, NONE_TAKEN, (0, 0), (0, 3))
    );
    // None in either scope is the error.
    assert!(matches!(
        counted(ended("2026-10-01")),
        Err(CoreError::InvalidRepeat)
    ));

    let refused = core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        choice(
            &core,
            &third.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        ended("2026-10-10"),
    );
    assert!(matches!(refused, Err(CoreError::InvalidRepeat)));
    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        choice(&core, &third.reference.identity, Scope::All, false),
        ended("2026-10-10"),
    )
    .unwrap();
    assert_eq!(starts_from_september(&core), ["2026-10-05 18:00:00"]);
}

#[test]
fn a_new_repeat_rule_removes_or_keeps_the_exceptions_it_drops() {
    for remove_dropped in [true, false] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_with_three_exceptions(&core, home.id);
        let third = on(&core, "2026-10-19");
        let fortnightly = Some(Repeat {
            interval: 2,
            ..weekly(RepeatEnd::Never)
        });

        core.edit_occurrence(
            &reference(&core, &third.reference.identity),
            removing_dropped(
                choice(&core, &third.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            repeating(&core, &third, fortnightly),
        )
        .unwrap();

        // 12 and 26 October go, or stay as single Events; 2 November stays
        // an Exception with its description.
        let titled: Vec<(String, bool, String)> = described(&harness, &core)
            .into_iter()
            .map(|(title, _, recurrence_id, description)| {
                (title, recurrence_id.is_some(), description)
            })
            .collect();
        let row = |title: &str, of_the_series, description: &str| {
            (title.to_owned(), of_the_series, description.to_owned())
        };
        let mut expected = vec![row("Yoga", true, "")];
        if !remove_dropped {
            expected.push(row("Yoga outside", false, ""));
        }
        expected.push(row("Yoga", true, ""));
        if !remove_dropped {
            expected.push(row("Yoga", false, ""));
        }
        expected.extend([
            row("Yoga", true, "Bring a mat"),
            row("Yoga", true, ""),
            row("Yoga", true, ""),
        ]);
        assert_eq!(titled, expected, "{remove_dropped}");
    }
}

/// The title, time, recurrence ID and description of each Event in October
/// and November.
fn described(
    harness: &Harness,
    core: &Core,
) -> Vec<(String, ShownTimes, Option<RecurrenceId>, String)> {
    occurrences(core, "2026-10-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| {
            let event = details(core, occurrence.reference.identity.event);
            let recurrence_id = harness.recurrence_id_of(&occurrence);
            (
                occurrence.title,
                occurrence.shown_times,
                recurrence_id,
                event.description.text,
            )
        })
        .collect()
}

#[test]
fn the_exceptions_a_change_drops_are_removed_or_kept_as_single_events() {
    for remove_dropped in [true, false] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_with_three_exceptions(&core, home.id);
        let before = described(&harness, &core);
        let third = on(&core, "2026-10-19");
        let draft = repeating(&core, &third, None);
        let counted = core
            .exception_counts(&third.reference, draft.clone())
            .unwrap()
            .unwrap();

        core.edit_occurrence(
            &reference(&core, &third.reference.identity),
            removing_dropped(
                choice(&core, &third.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            draft,
        )
        .unwrap();

        let first = (
            "Yoga".to_owned(),
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            None,
            String::new(),
        );
        let kept = [
            (
                "Yoga outside".to_owned(),
                timed("2026-10-12T18:00:00", "2026-10-12T19:00:00"),
                None,
                String::new(),
            ),
            (
                "Yoga".to_owned(),
                timed("2026-10-26T20:00:00", "2026-10-26T21:00:00"),
                None,
                String::new(),
            ),
            (
                "Yoga".to_owned(),
                timed("2026-11-02T18:00:00", "2026-11-02T19:00:00"),
                None,
                "Bring a mat".to_owned(),
            ),
        ];
        let mut expected = vec![first];
        if !remove_dropped {
            expected.extend(kept);
        }
        assert_eq!(described(&harness, &core), expected, "{remove_dropped}");
        // As many as counted, none with the Recurring Event's UID.
        let singles: Vec<String> =
            harness.read_local_store("SELECT uid FROM current_entry_version WHERE uid <> 'yoga'");
        let dropped = if remove_dropped {
            0
        } else {
            counted.all.unwrap().dropped
        };
        assert_eq!(singles.len(), dropped as usize);
        assert_eq!(
            harness.read_local_store::<i64>(
                "SELECT count(*) FROM current_entry_version WHERE uid = 'yoga'"
            ),
            [1]
        );

        ctrl_z(&core);
        assert_eq!(described(&harness, &core), before, "{remove_dropped}");
    }
}

/// Those kept were among the events the user moved, so they go too.
#[test]
fn the_exceptions_a_change_drops_are_kept_in_the_calendar_it_moves_the_series_to() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    yoga_with_three_exceptions(&core, home.id);
    let third = on(&core, "2026-10-19");

    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        removing_dropped(
            choice(&core, &third.reference.identity, Scope::All, false),
            false,
        ),
        EventDraft {
            calendar_id: work.id,
            ..repeating(&core, &third, None)
        },
    )
    .unwrap();

    assert_eq!(titles(&core, home.id), Vec::<String>::new());
    assert_eq!(titles(&core, work.id), ["Yoga", "Yoga outside", "Yoga"]);
}

#[test]
fn this_and_following_events_drop_only_the_exceptions_from_the_changed_occurrence_on() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_three_exceptions(&core, home.id);
    let third = on(&core, "2026-10-19");

    core.edit_occurrence(
        &reference(&core, &third.reference.identity),
        removing_dropped(
            choice(
                &core,
                &third.reference.identity,
                Scope::ThisAndFollowing,
                false,
            ),
            false,
        ),
        repeating(&core, &third, Some(weekly(until("2026-10-31")))),
    )
    .unwrap();

    let titled: Vec<(String, bool)> = occurrences(&core, "2026-10-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| {
            (
                occurrence.title,
                occurrence.reference.kind != EventKind::Single,
            )
        })
        .collect();
    assert_eq!(
        titled,
        [
            ("Yoga".into(), true),
            ("Yoga outside".into(), true),
            ("Yoga".into(), true),
            ("Yoga".into(), true),
            // 2 November, kept as a single Event; 9 November goes.
            ("Yoga".into(), false),
        ]
    );
}

/// Yoga on three Mondays from 5 October, with an Exception for Tuesday 13
/// October that names no Occurrence of its rule, as another client leaves
/// one after changing the rule.
fn yoga_with_a_tuesday(core: &Core, calendar_id: CalendarId) {
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga on Tuesday\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261013T180000\n\
         DTSTART;TZID=Europe/Berlin:20261013T180000\nDTEND;TZID=Europe/Berlin:20261013T190000\n\
         END:VEVENT\n",
    );
}

/// Ticket 288: each Event and Occurrence says its Event Kind, and an Event
/// whether the editor may change its repeat rule. An Exception that names
/// no Occurrence of its rule, or whose Recurring Event is gone, is single
/// and keeps no repeat rule of its own; an Exception with its Recurring
/// Event repeats with it, also where the editor can't show the rule.
/// Ticket 289: a single-kind Exception says why it stands apart, an Event
/// of its own or one that names no Occurrence; no other Event says so.
#[test]
fn each_event_says_its_kind_whether_its_repeat_rule_can_change_and_why_it_stands_apart() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    every_kind(&core, home.id);

    let kinds: Vec<_> = occurrences(&core, "2026-10-01", "2026-10-20")
        .into_iter()
        .map(|occurrence| {
            let event = details(&core, occurrence.reference.identity.event);
            (
                occurrence.title,
                occurrence.reference.kind,
                event.reference.kind,
                event.repeat_editable,
                event.apart,
            )
        })
        .collect();
    let of = |title: &str, occurrence, event, repeat_editable, apart| {
        (title.to_owned(), occurrence, event, repeat_editable, apart)
    };
    use Apart::{NamesNoOccurrence, OfItsOwn};
    use EventKind::{Exception, RecurringEvent, Single};
    assert_eq!(
        kinds,
        [
            of("Yoga", RecurringEvent, RecurringEvent, true, None),
            of("Yoga", Exception, Exception, true, None),
            of(
                "Yoga on Tuesday",
                Single,
                Single,
                false,
                Some(NamesNoOccurrence)
            ),
            of("Lunch", Single, Single, true, None),
            of("Orphan", Single, Single, false, Some(OfItsOwn)),
            of("Pulse", RecurringEvent, RecurringEvent, true, None),
            of("Pulse moved", Exception, Exception, true, None),
            of("Yoga", RecurringEvent, RecurringEvent, true, None),
        ]
    );
}

/// An Occurrence's identity has a recurrence ID exactly where no Exception
/// changed it, for every Event Kind (ticket 292): an Occurrence of the rule
/// has its Recurring Event's ID and a recurrence ID, an Exception's, a
/// single-kind one too, and a single Event's have their own ID alone, and
/// the ID is that of the Event its details open: an Exception's own, which
/// stores a recurrence ID, never its Recurring Event's.
#[test]
fn an_identity_has_a_recurrence_id_only_where_no_exception_changed_it() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    every_kind(&core, home.id);

    let found = occurrences(&core, "2026-10-01", "2026-10-20");
    for title in ["Lunch", "Orphan", "Yoga on Tuesday", "Pulse moved", "Yoga"] {
        assert!(
            found.iter().any(|occurrence| occurrence.title == title),
            "{title}"
        );
    }
    for occurrence in found {
        let opened = details(&core, occurrence.reference.identity.event);
        let of_rule = occurrence.reference.kind == EventKind::RecurringEvent;
        assert_eq!(
            occurrence.reference.identity.recurrence_id.is_some(),
            of_rule,
            "{}",
            occurrence.title
        );
        assert_eq!(
            opened.reference.kind, occurrence.reference.kind,
            "{}",
            occurrence.title
        );
        assert_eq!(opened.title, occurrence.title);
        // Lunch is the one single Event no Exception made.
        let an_exceptions = !of_rule && occurrence.title != "Lunch";
        assert_eq!(
            harness
                .stored_recurrence_id(occurrence.reference.identity.event)
                .is_some(),
            an_exceptions,
            "{}",
            occurrence.title
        );
    }
}

/// The details of each Occurrence, read by its Occurrence Identity, are its
/// own (ticket 293): an Occurrence of the rule's times and Event Kind, an
/// Exception's, a single-kind one's too, and a single Event's, each as the
/// grid shows it, with the identity it was read by.
#[test]
fn the_details_of_each_occurrence_are_its_own() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    every_kind(&core, home.id);

    let found = occurrences(&core, "2026-10-01", "2026-10-20");
    let kinds: Vec<_> = found
        .iter()
        .map(|occurrence| occurrence.reference.kind)
        .collect();
    for kind in [
        EventKind::Single,
        EventKind::RecurringEvent,
        EventKind::Exception,
    ] {
        assert!(kinds.contains(&kind), "{kind:?}");
    }
    // An Occurrence of the rule other than the first, whose times aren't its
    // Recurring Event's.
    let later = on(&core, "2026-10-19");
    assert_eq!(later.reference.kind, EventKind::RecurringEvent);
    assert!(found.contains(&later));
    for occurrence in found {
        let details = core
            .occurrence_details(&occurrence.reference.identity)
            .unwrap();
        assert_eq!(details.reference.identity, occurrence.reference.identity);
        assert_eq!(details.title, occurrence.title);
        assert_eq!(
            details.shown_times, occurrence.shown_times,
            "{}",
            occurrence.title
        );
        assert_eq!(
            details.reference.kind, occurrence.reference.kind,
            "{}",
            occurrence.title
        );
    }
}

/// A Recurring Event opened whole, by its ID alone, has its own times, its
/// first Occurrence's, and the Event Kind Recurring Event (ticket 293).
#[test]
fn a_recurring_event_opened_whole_has_its_own_times() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let series = yoga(&core, home.id, RepeatEnd::Count { count: 3 });

    let whole = details(&core, series);
    assert_eq!(
        whole.reference.identity,
        OccurrenceIdentity::of_event(series)
    );
    assert_eq!(
        whole.shown_times,
        timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
    );
    assert_eq!(whole.reference.kind, EventKind::RecurringEvent);
    let third = on(&core, "2026-10-19");
    assert_eq!(
        core.occurrence_details(&third.reference.identity)
            .unwrap()
            .shown_times,
        timed("2026-10-19T18:00:00", "2026-10-19T19:00:00")
    );
}

/// The details of an Occurrence of the rule, read again after an Exception
/// changed it, follow it to the Exception, as the grid does (ticket 293).
#[test]
fn the_details_of_an_occurrence_follow_the_exception_made_since() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    let moved = timed("2026-10-12T20:00:00", "2026-10-12T21:00:00");
    (core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        moved,
    ))
    .unwrap();

    let details = core.occurrence_details(&second.reference.identity).unwrap();
    assert_eq!(
        details.reference.identity,
        on(&core, "2026-10-12").reference.identity
    );
    assert_ne!(details.reference.identity, second.reference.identity);
    assert_eq!(details.shown_times, moved);
    assert_eq!(details.reference.kind, EventKind::Exception);
}

/// The details of an Occurrence of the rule, read again after the Exception
/// made at it is taken back, read the Occurrence of the rule again (ticket
/// 293's review).
#[test]
fn the_details_of_an_occurrence_read_the_rule_again_once_its_exception_is_gone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    let moved = timed("2026-10-12T20:00:00", "2026-10-12T21:00:00");
    (core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        moved,
    ))
    .unwrap();
    ctrl_z(&core);

    let details = core.occurrence_details(&second.reference.identity).unwrap();
    assert_eq!(details.reference.identity, second.reference.identity);
    assert_eq!(details.shown_times, second.shown_times);
    assert_eq!(details.reference.kind, EventKind::RecurringEvent);
}

/// A drop the window asks by an Event Kind that changed since the grid's
/// read: an Event read as single that is an Exception now moves alone, as
/// "this event" would move it (decision of ticket 271's review).
#[test]
fn a_drop_on_an_event_read_as_single_that_is_an_exception_now_moves_it_alone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);
    let apart = on(&core, "2026-10-13");
    assert_eq!(apart.reference.kind, EventKind::Single);
    let first = on(&core, "2026-10-05");
    let tuesdays = timed("2026-10-06T18:00:00", "2026-10-06T19:00:00");
    (core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        tuesdays,
    ))
    .unwrap();
    assert_eq!(
        details(&core, apart.reference.identity.event)
            .reference
            .kind,
        EventKind::Exception
    );

    let later = timed("2026-10-13T20:00:00", "2026-10-13T21:00:00");
    core.reschedule_event(
        &reference(&core, apart.reference.identity.event),
        None,
        StaleChoice::Refuse,
        later,
    )
    .unwrap();

    let shown: Vec<_> = occurrences(&core, "2026-10-01", "2026-11-01")
        .into_iter()
        .map(|occurrence| (occurrence.reference.kind, occurrence.shown_times))
        .collect();
    use EventKind::{Exception, RecurringEvent};
    assert_eq!(
        shown,
        [
            (RecurringEvent, tuesdays),
            (Exception, later),
            (
                RecurringEvent,
                timed("2026-10-20T18:00:00", "2026-10-20T19:00:00")
            ),
        ]
    );
}

/// An Exception read as one that names no Occurrence of its rule now gets
/// no Scope Prompt, as the core counts nothing, and moves alone (decision
/// of ticket 271's review).
#[test]
fn a_drop_on_an_exception_that_stands_apart_now_moves_it_alone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);
    let first = on(&core, "2026-10-05");
    let tuesdays = timed("2026-10-06T18:00:00", "2026-10-06T19:00:00");
    (core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        tuesdays,
    ))
    .unwrap();
    let exception = (occurrences(&core, "2026-10-13", "2026-10-14").into_iter())
        .find(|occurrence| occurrence.title == "Yoga on Tuesday")
        .unwrap();
    assert_eq!(exception.reference.kind, EventKind::Exception);
    ctrl_z(&core);
    assert_eq!(
        details(&core, exception.reference.identity.event)
            .reference
            .kind,
        EventKind::Single
    );

    let later = timed("2026-10-13T20:00:00", "2026-10-13T21:00:00");
    let counted =
        core.reschedule_exception_counts(&reference(&core, &exception.reference.identity), later);
    assert!(matches!(counted, Ok(None)));
    (core.reschedule_occurrence(
        &reference(&core, &exception.reference.identity),
        ScopeChoice::This,
        later,
    ))
    .unwrap();

    assert_eq!(
        titles(&core, home.id),
        ["Yoga", "Yoga", "Yoga on Tuesday", "Yoga"]
    );
    assert_eq!(
        details(&core, exception.reference.identity.event).shown_times,
        later
    );
}

/// An Occurrence read from a Recurring Event whose rule is gone now is
/// refused as changed since the read, for the counts and the move alike:
/// the window shows the failure (decision of ticket 271's review; changed
/// since the read rather than not found, as the version is checked first,
/// ticket 294).
#[test]
fn a_drop_on_an_occurrence_whose_rule_is_gone_now_is_refused() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    let single = EventDraft {
        repeat: None,
        ..draft_of(&core, &on(&core, "2026-10-05"))
    };
    core.edit_event(
        &reference(&core, id),
        Some(&fingerprint(&core, id)),
        StaleChoice::Refuse,
        single,
    )
    .unwrap();

    let later = timed("2026-10-12T19:00:00", "2026-10-12T20:00:00");
    let counted = core.reschedule_exception_counts(&second.reference, later);
    assert!(
        matches!(counted, Err(CoreError::ChangedSinceRead(_))),
        "{counted:?}"
    );
    let moved = core.reschedule_occurrence(&second.reference, ScopeChoice::This, later);
    assert!(
        matches!(moved, Err(CoreError::ChangedSinceRead(_))),
        "{moved:?}"
    );
    assert_eq!(titles(&core, home.id), ["Yoga"]);
}

/// The window asks the Scope Prompt by the Event Kind, and the edit in a
/// scope agrees, for every Event Kind: an Occurrence of a kind not single
/// is changed in a scope, with counts; a single-kind Exception alone, with
/// none; a single Event that isn't an Exception has no Occurrence to change
/// in a scope (`OccurrenceNotFound`), as the window changes it whole.
#[test]
fn an_edit_asks_the_scope_prompt_exactly_where_the_event_kind_does() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    every_kind(&core, home.id);

    let asked: Vec<_> = occurrences(&core, "2026-10-01", "2026-10-20")
        .into_iter()
        .map(|occurrence| {
            let counts = core.exception_counts(&occurrence.reference, draft_of(&core, &occurrence));
            let stands_apart = details(&core, occurrence.reference.identity.event)
                .apart
                .is_some();
            let edit = match counts {
                Ok(Some(_)) => "in a scope",
                Ok(None) => "alone",
                Err(CoreError::OccurrenceNotFound) => "whole",
                Err(error) => panic!("{}: {error}", occurrence.title),
            };
            (
                occurrence.title,
                occurrence.reference.kind,
                stands_apart,
                edit,
            )
        })
        .collect();
    for (title, kind, stands_apart, edit) in &asked {
        let expected = match kind {
            EventKind::Single if *stands_apart => "alone",
            EventKind::Single => "whole",
            EventKind::RecurringEvent | EventKind::Exception => "in a scope",
        };
        assert_eq!(*edit, expected, "{title}");
    }
    for edit in ["in a scope", "alone", "whole"] {
        assert!(asked.iter().any(|asked| asked.3 == edit), "{edit}");
    }
}

/// Every Event Kind in October 2026: Yoga, a Recurring Event with an
/// Exception that changed one of its Occurrences and one that names none;
/// Lunch, a single Event; Orphan, an Exception whose Recurring Event isn't
/// there; Pulse, a Recurring Event with an imported Exception.
fn every_kind(core: &Core, calendar_id: CalendarId) {
    yoga_with_a_tuesday(core, calendar_id);
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:lunch\nSUMMARY:Lunch\n\
         DTSTART;TZID=Europe/Berlin:20261014T120000\nDTEND;TZID=Europe/Berlin:20261014T130000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:orphan\nSUMMARY:Orphan\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261015T090000\n\
         DTSTART;TZID=Europe/Berlin:20261015T090000\nDTEND;TZID=Europe/Berlin:20261015T100000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:pulse\nSUMMARY:Pulse\n\
         DTSTART;TZID=Europe/Berlin:20261016T080000\nDTEND;TZID=Europe/Berlin:20261016T081000\n\
         RRULE:FREQ=HOURLY;COUNT=2\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:pulse\nSUMMARY:Pulse moved\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261016T090000\n\
         DTSTART;TZID=Europe/Berlin:20261016T093000\nDTEND;TZID=Europe/Berlin:20261016T094000\n\
         END:VEVENT\n",
    );
    let moved = on(core, "2026-10-12");
    core.reschedule_occurrence(
        &reference(core, &moved.reference.identity),
        ScopeChoice::This,
        timed("2026-10-12T19:00:00", "2026-10-12T20:00:00"),
    )
    .unwrap();
}

#[test]
fn an_exception_naming_no_occurrence_stays_until_a_change_of_timing() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);
    let first = on(&core, "2026-10-05");
    let printed = fingerprint(&core, &first.reference.identity);
    let tuesday = on(&core, "2026-10-13");
    assert_eq!(
        harness.stored_recurrence_id(tuesday.reference.identity.event),
        Some(recurrence_id("2026-10-13T18:00:00[Europe/Berlin]"))
    );
    let renamed = EventDraft {
        title: "Pilates".into(),
        ..draft_of(&core, &first)
    };
    assert_eq!(
        core.exception_counts(&first.reference, renamed.clone())
            .unwrap(),
        counts(&printed, TITLE, (1, 0), (1, 0))
    );

    // A new title keeps it, with its own title, or with "Also change …"
    // gives it the new one.
    let titles_on_tuesday = |exceptions_too| {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_with_a_tuesday(&core, home.id);
        let first = on(&core, "2026-10-05");
        core.edit_occurrence(
            &reference(&core, &first.reference.identity),
            choice(&core, &first.reference.identity, Scope::All, exceptions_too),
            EventDraft {
                calendar_id: home.id,
                ..renamed.clone()
            },
        )
        .unwrap();
        let tuesday = on(&core, "2026-10-13");
        assert!(
            harness
                .stored_recurrence_id(tuesday.reference.identity.event)
                .is_some()
        );
        tuesday.title
    };
    assert_eq!(titles_on_tuesday(false), "Yoga on Tuesday");
    assert_eq!(titles_on_tuesday(true), "Pilates");

    // A change of time counts it with those whose Occurrence goes.
    let later = timed("2026-10-05T19:00:00", "2026-10-05T20:00:00");
    assert_eq!(
        core.reschedule_exception_counts(&first.reference, later)
            .unwrap(),
        counts(&printed, NONE_TAKEN, (0, 1), (0, 1))
    );
    for remove_dropped in [true, false] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_with_a_tuesday(&core, home.id);
        let first = on(&core, "2026-10-05");
        core.reschedule_occurrence(
            &reference(&core, &first.reference.identity),
            removing_dropped(
                choice(&core, &first.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            later,
        )
        .unwrap();
        let tuesday = occurrences(&core, "2026-10-13", "2026-10-14");
        let kept: Vec<_> = (tuesday.iter())
            .map(|occurrence| {
                (
                    occurrence.title.as_str(),
                    harness.recurrence_id_of(occurrence).is_some(),
                )
            })
            .collect();
        let expected: &[(&str, bool)] = if remove_dropped {
            &[]
        } else {
            &[("Yoga on Tuesday", false)]
        };
        assert_eq!(kept, expected);

        ctrl_z(&core);
        let tuesday = occurrences(&core, "2026-10-13", "2026-10-14");
        assert_eq!(tuesday.len(), 1);
        assert_eq!(tuesday[0].title, "Yoga on Tuesday");
        assert_eq!(
            harness.stored_recurrence_id(tuesday[0].reference.identity.event),
            Some(recurrence_id("2026-10-13T18:00:00[Europe/Berlin]"))
        );
    }
}

#[test]
fn an_exception_naming_no_occurrence_is_deleted_and_changed_alone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);
    let tuesday = on(&core, "2026-10-13");
    let exdates = "SELECT exdates FROM current_entry_version WHERE recurrence_id IS NULL";

    // An edit started on it shows no Scope Prompt and changes only it.
    let renamed = EventDraft {
        title: "Pilates".into(),
        ..draft_of(&core, &tuesday)
    };
    assert_eq!(
        core.exception_counts(&tuesday.reference, renamed.clone())
            .unwrap(),
        None
    );
    core.edit_occurrence(
        &reference(&core, &tuesday.reference.identity),
        choice(&core, &tuesday.reference.identity, Scope::All, true),
        renamed,
    )
    .unwrap();
    assert_eq!(
        harness.stored_recurrence_id(on(&core, "2026-10-13").reference.identity.event),
        harness.stored_recurrence_id(tuesday.reference.identity.event)
    );
    assert_eq!(titles(&core, home.id), ["Yoga", "Yoga", "Pilates", "Yoga"]);

    let tuesday = on(&core, "2026-10-13");
    core.delete_occurrence(&tuesday.reference).unwrap();
    assert_eq!(titles(&core, home.id), ["Yoga", "Yoga", "Yoga"]);
    assert_eq!(harness.read_local_store::<String>(exdates), [""]);
    ctrl_z(&core);
    assert_eq!(titles(&core, home.id), ["Yoga", "Yoga", "Pilates", "Yoga"]);
}

/// Ticket 288: Delete follows the Event Kind. A single-kind Exception, one
/// naming no Occurrence of its rule, goes alone; its Recurring Event goes
/// with it, as it still belongs to it (ADR 0022).
#[test]
fn delete_follows_the_event_kind() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);

    core.delete_event(&on(&core, "2026-10-13").reference)
        .unwrap();
    assert_eq!(titles(&core, home.id), ["Yoga", "Yoga", "Yoga"]);
    ctrl_z(&core);

    core.delete_event(&on(&core, "2026-10-05").reference)
        .unwrap();
    assert_eq!(titles(&core, home.id), Vec::<String>::new());
}

#[test]
fn exceptions_too_for_all_events_take_the_title_and_keep_their_own_times() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let first = on(&core, "2026-10-05");

    // Renamed and 30 minutes longer, at the same start, which ends no
    // Exception (ticket 259). The one at its Occurrence's time moves with
    // it; the one moved keeps its own start and end (ticket 260).
    core.edit_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, true),
        EventDraft {
            title: "Pilates".into(),
            shown_times: timed("2026-10-05T18:00:00", "2026-10-05T19:30:00"),
            ..draft_of(&core, &first)
        },
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Pilates".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:30:00")
            ),
            (
                "Pilates".into(),
                timed("2026-10-12T18:00:00", "2026-10-12T19:30:00")
            ),
            (
                "Pilates".into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
            ),
        ]
    );

    core.ctrl_z().unwrap().unwrap();
    let titles: Vec<_> = shown(&core).into_iter().map(|(title, _)| title).collect();
    assert_eq!(titles, ["Yoga", "Yoga outside", "Yoga"]);
    assert_eq!(
        on(&core, "2026-10-19").shown_times,
        timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
    );
}

#[test]
fn exceptions_too_for_this_and_following_changes_only_those_from_it_on() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    // One before the change, with a location of its own.
    let first = on(&core, "2026-10-05");
    core.edit_occurrence(
        &reference(&core, &first.reference.identity),
        ScopeChoice::This,
        EventDraft {
            location: "Park".into(),
            ..draft_of(&core, &first)
        },
    )
    .unwrap();
    let outside = on(&core, "2026-10-12");

    // From the renamed one on: another location, 30 minutes longer.
    core.edit_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(
            &core,
            &outside.reference.identity,
            Scope::ThisAndFollowing,
            true,
        ),
        EventDraft {
            location: "Gym".into(),
            shown_times: timed("2026-10-12T18:00:00", "2026-10-12T19:30:00"),
            ..draft_of(&core, &outside)
        },
    )
    .unwrap();

    let shown: Vec<_> = occurrences(&core, "2026-10-01", "2026-12-01")
        .into_iter()
        .map(|occurrence| {
            let location = details(&core, occurrence.reference.identity.event)
                .location
                .text;
            (occurrence.title, occurrence.shown_times, location)
        })
        .collect();
    assert_eq!(
        shown,
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
                "Park".into()
            ),
            (
                "Yoga outside".into(),
                timed("2026-10-12T18:00:00", "2026-10-12T19:30:00"),
                "Gym".into()
            ),
            // Ticked, it takes the title the series takes from the
            // renamed one too (ticket 262).
            (
                "Yoga outside".into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00"),
                "Gym".into()
            ),
        ]
    );
}

#[test]
fn exceptions_too_unchecked_leaves_their_own_values() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_exceptions(&core, home.id);
    let outside = on(&core, "2026-10-12");

    core.edit_occurrence(
        &reference(&core, &outside.reference.identity),
        choice(
            &core,
            &outside.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        EventDraft {
            title: "Pilates".into(),
            shown_times: timed("2026-10-12T18:00:00", "2026-10-12T19:30:00"),
            ..draft_of(&core, &outside)
        },
    )
    .unwrap();

    assert_eq!(
        shown(&core),
        [
            (
                "Yoga".into(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")
            ),
            (
                "Pilates".into(),
                timed("2026-10-12T18:00:00", "2026-10-12T19:30:00")
            ),
            // The title it shared follows; the time it was moved to stays.
            (
                "Pilates".into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
            ),
        ]
    );
}

/// An Exception with a title and a time of its own, after a change of all
/// events' title and end: with "Also change …" ticked it takes the title,
/// else it keeps its own; either way it keeps its start and end.
#[test]
fn an_exception_with_its_own_title_and_time_takes_the_title_only_when_ticked() {
    for (exceptions_too, title) in [(true, "Pilates"), (false, "Yoga late")] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_with_exceptions(&core, home.id);
        let moved = on(&core, "2026-10-19");
        core.edit_occurrence(
            &reference(&core, &moved.reference.identity),
            ScopeChoice::This,
            EventDraft {
                title: "Yoga late".into(),
                ..draft_of(&core, &moved)
            },
        )
        .unwrap();
        let first = on(&core, "2026-10-05");

        core.edit_occurrence(
            &reference(&core, &first.reference.identity),
            choice(&core, &first.reference.identity, Scope::All, exceptions_too),
            EventDraft {
                title: "Pilates".into(),
                shown_times: timed("2026-10-05T18:00:00", "2026-10-05T19:30:00"),
                ..draft_of(&core, &first)
            },
        )
        .unwrap();

        assert_eq!(
            shown(&core)[2],
            (
                title.into(),
                timed("2026-10-19T20:00:00", "2026-10-19T21:00:00")
            ),
            "ticked: {exceptions_too}"
        );
    }
}

/// An Event's times on the day `day` of October 2026: 09:00 to 10:00, or
/// all-day.
fn times_on(day: u32, is_all_day: bool) -> ShownTimes {
    if is_all_day {
        all_day(
            &format!("2026-10-{day:02}"),
            &format!("2026-10-{:02}", day + 1),
        )
    } else {
        timed(
            &format!("2026-10-{day:02}T09:00:00"),
            &format!("2026-10-{day:02}T10:00:00"),
        )
    }
}

/// A weekly Event on five Mondays from 5 October ([`times_on`]), those of 12
/// and 26 October with a title of their own, those of 19 October and 2
/// November cancelled.
fn weekly_with_two_exceptions_and_two_cancelled(
    core: &Core,
    calendar_id: CalendarId,
    is_all_day: bool,
) {
    core.create_event(EventDraft {
        repeat: Some(weekly(RepeatEnd::Count { count: 5 })),
        ..draft(calendar_id, "Course", times_on(5, is_all_day))
    })
    .unwrap();
    for day in ["2026-10-12", "2026-10-26"] {
        let occurrence = on(core, day);
        core.edit_occurrence(
            &reference(core, &occurrence.reference.identity),
            ScopeChoice::This,
            EventDraft {
                title: format!("Course outside {day}"),
                ..draft_of(core, &occurrence)
            },
        )
        .unwrap();
    }
    for day in ["2026-10-19", "2026-11-02"] {
        let occurrence = on(core, day);
        core.delete_occurrence(&occurrence.reference).unwrap();
    }
}

/// ADR 0022, ticket 278: a Recurring Event made all-day, or made timed,
/// keeps no Exception and no Excluded Date, though the changed one has an
/// Occurrence on the date of each; an Undo brings them all back.
#[test]
fn a_change_to_or_from_all_day_ends_every_exception_and_brings_cancelled_ones_back() {
    for (was_all_day, remove_dropped) in
        [(false, true), (false, false), (true, true), (true, false)]
    {
        let case = format!("was all-day: {was_all_day}, removed: {remove_dropped}");
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        weekly_with_two_exceptions_and_two_cancelled(&core, home.id, was_all_day);
        let before = described(&harness, &core);
        let first = on(&core, "2026-10-05");
        let draft = EventDraft {
            shown_times: times_on(5, !was_all_day),
            ..draft_of(&core, &first)
        };

        let counted = core
            .exception_counts(&first.reference, draft.clone())
            .unwrap()
            .unwrap();
        let all = ScopeExceptions {
            stay: 0,
            dropped: 2,
            cancelled_back: 2,
        };
        assert_eq!(counted.all, Some(all), "{case}");
        core.edit_occurrence(
            &reference(&core, &first.reference.identity),
            removing_dropped(
                choice(&core, &first.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            draft,
        )
        .unwrap();

        let now = described(&harness, &core);
        let (series, singles): (Vec<_>, Vec<_>) =
            (now.into_iter()).partition(|(_, _, recurrence_id, _)| recurrence_id.is_some());
        let course: Vec<_> = (series.into_iter())
            .map(|(title, times, ..)| (title, times))
            .collect();
        let november = if was_all_day {
            timed("2026-11-02T09:00:00", "2026-11-02T10:00:00")
        } else {
            all_day("2026-11-02", "2026-11-03")
        };
        let expected: Vec<_> = ([5, 12, 19, 26].into_iter())
            .map(|day| times_on(day, !was_all_day))
            .chain([november])
            .map(|times| ("Course".to_owned(), times))
            .collect();
        assert_eq!(course, expected, "{case}");
        // As they were, at their own times.
        let kept: Vec<_> = (singles.into_iter())
            .map(|(title, times, ..)| (title, times))
            .collect();
        let outside = [12, 26].map(|day| {
            (
                format!("Course outside 2026-10-{day}"),
                times_on(day, was_all_day),
            )
        });
        let expected = if remove_dropped { &[][..] } else { &outside };
        assert_eq!(kept, expected, "{case}");

        ctrl_z(&core);
        assert_eq!(described(&harness, &core), before, "{case}");
    }
}

/// The Exception of 12 October itself made all-day for the series: the
/// series takes its values, so the Exception goes, uncounted, and the other
/// ends.
#[test]
fn an_exception_made_all_day_for_the_series_gives_it_its_values_and_ends_the_other() {
    for scope in [Scope::All, Scope::ThisAndFollowing] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        weekly_with_two_exceptions_and_two_cancelled(&core, home.id, false);
        let before = described(&harness, &core);
        let exception = on(&core, "2026-10-12");
        let draft = EventDraft {
            shown_times: times_on(12, true),
            ..draft_of(&core, &exception)
        };

        let counted = core
            .exception_counts(&exception.reference, draft.clone())
            .unwrap()
            .unwrap();
        let ended = ScopeExceptions {
            stay: 0,
            dropped: 1,
            cancelled_back: 2,
        };
        assert_eq!(counted.all, Some(ended));
        assert_eq!(counted.this_and_following, ended);
        core.edit_occurrence(
            &reference(&core, &exception.reference.identity),
            choice(&core, &exception.reference.identity, scope, false),
            draft,
        )
        .unwrap();

        let first = if scope == Scope::All {
            ("Course outside 2026-10-12", times_on(5, true))
        } else {
            ("Course", times_on(5, false))
        };
        let expected = [
            first,
            ("Course outside 2026-10-12", times_on(12, true)),
            ("Course outside 2026-10-12", times_on(19, true)),
            ("Course outside 2026-10-12", times_on(26, true)),
            (
                "Course outside 2026-10-12",
                all_day("2026-11-02", "2026-11-03"),
            ),
        ]
        .map(|(title, times)| (title.to_owned(), times));
        assert_eq!(shown(&core), expected, "{scope:?}");

        ctrl_z(&core);
        assert_eq!(described(&harness, &core), before, "{scope:?}");
    }
}

/// An Exception renamed, then the series made all-day by an edit, which
/// ends it: taking back the rename alone finds that as a later change, so
/// the Undo asks first; taken back over it, Occurrence by Occurrence (ADR
/// 0020, "Asking first"), the renamed Exception is back as it was, and the
/// series stays all-day, as the later change made it.
#[test]
fn an_undo_of_a_change_to_an_exception_asks_where_a_change_to_all_day_ended_it() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    weekly_with_two_exceptions_and_two_cancelled(&core, home.id, false);
    let before = described(&harness, &core);
    let exception = on(&core, "2026-10-12");
    core.edit_occurrence(
        &reference(&core, &exception.reference.identity),
        ScopeChoice::This,
        EventDraft {
            title: "Course renamed".into(),
            ..draft_of(&core, &exception)
        },
    )
    .unwrap();
    let renamed = newest_snapshot(&harness);
    let first = on(&core, "2026-10-05");
    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        times_on(5, true),
    )
    .unwrap();
    let made_all_day = newest_snapshot(&harness);
    let all_day_now = described(&harness, &core);

    let asked = asks(core.undo_snapshot(renamed, None, None).unwrap());
    let [left_out] = asked.left_out.as_slice() else {
        panic!("one left out: {asked:?}");
    };
    let LeftOutReason::Conflict { later_changes } = &left_out.reason else {
        panic!("a Conflict: {asked:?}");
    };
    assert!(
        (later_changes.iter()).any(|later| later.snapshot == made_all_day),
        "{asked:?}"
    );
    assert_eq!(described(&harness, &core), all_day_now);

    undone(
        core.undo_snapshot(renamed, None, Some(UndoAnswer::AllOverTheLaterChanges))
            .unwrap(),
    );
    // 5, 12, 19 and 26 October, 2 November; before, 5, 12 and 26 October.
    assert_eq!((all_day_now.len(), before.len()), (5, 3));
    let mut expected = all_day_now.clone();
    let (title, times, _, description) = before[1].clone();
    expected[1] = (title, times, all_day_now[1].2.clone(), description);
    assert_eq!(described(&harness, &core), expected);
}

/// Made all-day from 8 October on: the Exception and the cancelled
/// Occurrence before stay with the first series, those after end.
#[test]
fn this_and_following_events_made_all_day_end_only_the_exceptions_from_there_on() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:course\nSUMMARY:Course\n\
         DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000\n\
         RRULE:FREQ=DAILY;COUNT=7\n\
         EXDATE;TZID=Europe/Berlin:20261007T090000,20261010T090000\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:course\nSUMMARY:Course early\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261006T090000\n\
         DTSTART;TZID=Europe/Berlin:20261006T090000\nDTEND;TZID=Europe/Berlin:20261006T100000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:course\nSUMMARY:Course late\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261009T090000\n\
         DTSTART;TZID=Europe/Berlin:20261009T090000\nDTEND;TZID=Europe/Berlin:20261009T100000\n\
         END:VEVENT\n",
    );
    let before = described(&harness, &core);
    let fourth = on(&core, "2026-10-08");
    let draft = EventDraft {
        shown_times: all_day("2026-10-08", "2026-10-09"),
        ..draft_of(&core, &fourth)
    };

    let counted = core
        .exception_counts(&fourth.reference, draft.clone())
        .unwrap()
        .unwrap();
    let following = ScopeExceptions {
        stay: 0,
        dropped: 1,
        cancelled_back: 1,
    };
    assert_eq!(counted.this_and_following, following);
    core.edit_occurrence(
        &reference(&core, &fourth.reference.identity),
        choice(
            &core,
            &fourth.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        draft,
    )
    .unwrap();

    let expected = [
        ("Course", times_on(5, false)),
        ("Course early", times_on(6, false)),
        ("Course", times_on(8, true)),
        ("Course", times_on(9, true)),
        ("Course", times_on(10, true)),
        ("Course", times_on(11, true)),
    ]
    .map(|(title, times)| (title.to_owned(), times));
    assert_eq!(shown(&core), expected);

    ctrl_z(&core);
    assert_eq!(described(&harness, &core), before);
}

/// A series at 18:00 with an Exception of 12 October 08:00, which names no
/// Occurrence, and one of 18:00 that day: after a change to all-day, an
/// Undo brings each back with the recurrence ID it had.
#[test]
fn an_undo_of_a_change_to_all_day_gives_an_exception_naming_no_occurrence_its_time_back() {
    for with_a_second in [false, true] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let at = |title: &str, hour: u32| {
            format!(
                "BEGIN:VEVENT\nUID:yoga\nSUMMARY:{title}\n\
                 RECURRENCE-ID;TZID=Europe/Berlin:20261012T{hour:02}0000\n\
                 DTSTART;TZID=Europe/Berlin:20261012T{hour:02}0000\n\
                 DTEND;TZID=Europe/Berlin:20261012T{:02}0000\nEND:VEVENT\n",
                hour + 1
            )
        };
        let mut body = "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
             DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
             RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n"
            .to_owned();
        body += &at("Yoga early", 8);
        if with_a_second {
            body += &at("Yoga outside", 18);
        }
        import(&core, home.id, &body);
        let before = described(&harness, &core);
        assert!(before.iter().any(|(title, _, named, _)| {
            title == "Yoga early"
                && *named == Some(recurrence_id("2026-10-12T08:00:00[Europe/Berlin]"))
        }));
        let first = on(&core, "2026-10-05");

        core.reschedule_occurrence(
            &reference(&core, &first.reference.identity),
            choice(&core, &first.reference.identity, Scope::All, false),
            all_day("2026-10-05", "2026-10-06"),
        )
        .unwrap();
        ctrl_z(&core);

        assert_eq!(
            described(&harness, &core),
            before,
            "a second: {with_a_second}"
        );
    }
}

// Moving into a Calendar that already has the UID (ticket 104): the Event
// arrives under a new UID, as a Calendar has one Event per UID.

/// A weekly Yoga, four times from 5 October, whose 12 October is
/// "Yoga outside".
const YOGA_WITH_EXCEPTION: &str = "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
     DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
     RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n\
     BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\nRECURRENCE-ID;TZID=Europe/Berlin:20261012T180000\n\
     DTSTART;TZID=Europe/Berlin:20261012T180000\nDTEND;TZID=Europe/Berlin:20261012T190000\n\
     END:VEVENT\n";

/// The Calendars "Home" and "Work", each holding what was imported into it.
struct HomeAndWork {
    core: Core,
    _harness: Harness,
    home: CalendarId,
    work: CalendarId,
}

impl HomeAndWork {
    fn new(at_home: &str, at_work: &str) -> Self {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home").id;
        let work = calendar(&core, "Work").id;
        import(&core, home, at_home);
        import(&core, work, at_work);
        Self {
            core,
            _harness: harness,
            home,
            work,
        }
    }

    /// The first Occurrence in Home from `from` to `to`.
    fn first_at_home(&self, from: &str, to: &str) -> Occurrence {
        occurrences(&self.core, from, to)
            .into_iter()
            .find(|occurrence| occurrence.calendar_id == self.home)
            .unwrap()
    }

    /// The draft of `occurrence`, moved into Work.
    fn moved_to_work(&self, occurrence: &Occurrence) -> EventDraft {
        EventDraft {
            calendar_id: self.work,
            ..draft_of(&self.core, occurrence)
        }
    }
}

#[test]
fn an_event_moved_into_a_calendar_with_its_uid_gets_a_new_one() {
    let dentist = "BEGIN:VEVENT\nUID:dentist\nSUMMARY:Dentist\n\
         DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000\n\
         END:VEVENT\n";
    let both = HomeAndWork::new(dentist, &dentist.replace("Dentist", "Dentist at work"));
    let (core, home, work) = (&both.core, both.home, both.work);
    let at_home = both.first_at_home("2026-10-05", "2026-10-06");

    core.edit_event(
        &reference(core, at_home.reference.identity.event),
        None,
        StaleChoice::Refuse,
        both.moved_to_work(&at_home),
    )
    .unwrap();

    assert_eq!(titles(core, home), Vec::<String>::new());
    assert_eq!(titles(core, work), ["Dentist at work", "Dentist"]);

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(titles(core, home), ["Dentist"]);
    assert_eq!(titles(core, work), ["Dentist at work"]);
}

#[test]
fn a_recurring_event_moved_into_a_calendar_with_its_uid_takes_its_exceptions_to_a_new_one() {
    let both = HomeAndWork::new(
        YOGA_WITH_EXCEPTION,
        &YOGA_WITH_EXCEPTION.replace("Yoga", "Work yoga"),
    );
    let first = both.first_at_home("2026-10-05", "2026-10-06");

    both.core
        .edit_occurrence(
            &reference(&both.core, &first.reference.identity),
            choice(&both.core, &first.reference.identity, Scope::All, false),
            both.moved_to_work(&first),
        )
        .unwrap();

    let edited = occurrences(&both.core, "2026-10-05", "2026-10-06")
        .into_iter()
        .find(|occurrence| occurrence.title == "Yoga")
        .unwrap();
    assert_eq!(edited.calendar_id, both.work);
    assert_ne!(
        edited.reference.identity.event,
        first.reference.identity.event
    );
    assert_eq!(titles(&both.core, both.home), Vec::<String>::new());
    assert_eq!(
        titles(&both.core, both.work),
        [
            "Work yoga",
            "Yoga",
            "Work yoga outside",
            "Yoga outside",
            "Work yoga",
            "Yoga",
            "Work yoga",
            "Yoga"
        ]
    );
}

/// An Exception without its Recurring Event, moved into the Calendar that
/// has it, stays an Event of its own instead of joining it.
#[test]
fn a_lone_exception_moved_into_a_calendar_with_its_uid_stays_an_event_of_its_own() {
    let (recurring, exception) = YOGA_WITH_EXCEPTION.split_at(
        YOGA_WITH_EXCEPTION
            .find("BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside")
            .unwrap(),
    );
    let both = HomeAndWork::new(exception, recurring);
    let lone = both.first_at_home("2026-10-12", "2026-10-13");

    both.core
        .edit_event(
            &reference(&both.core, lone.reference.identity.event),
            None,
            StaleChoice::Refuse,
            both.moved_to_work(&lone),
        )
        .unwrap();

    assert_eq!(titles(&both.core, both.home), Vec::<String>::new());
    assert_eq!(
        titles(&both.core, both.work),
        ["Yoga", "Yoga", "Yoga outside", "Yoga", "Yoga"]
    );
}

/// A stored recurrence ID is untrusted: one that doesn't read stops FreeCal
/// on reading the Event and listing its range, as an unreadable stored time
/// does, not an Event of its own (ticket 215; ADR 0021, case 1).
#[test]
fn an_exception_with_an_unreadable_recurrence_id_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        timed("2026-10-13T08:00:00", "2026-10-13T09:00:00"),
    )
    .unwrap();
    let moved = on(&core, "2026-10-13");
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET recurrence_id = 'not a time' \
             WHERE {}",
            harness.current_entry_version(moved.reference.identity.event)
        ),
    );

    drop(core);

    for key in [id, moved.reference.identity.event] {
        let core = harness.open();
        assert_malfunction(
            &panic_message(|| core.occurrence_details(&OccurrenceIdentity::of_event(key))),
            "recurrence_id",
        );
    }
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrences(date("2026-10-13"), date("2026-10-14"))),
        "recurrence_id",
    );
}

/// An Exception whose Recurring Event's stored time doesn't read stops
/// FreeCal on opening it, not paired as if there were no Recurring Event
/// (ticket 225; ADR 0021, case 1).
#[test]
fn an_exception_of_a_recurring_event_whose_time_doesnt_read_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        timed("2026-10-13T08:00:00", "2026-10-13T09:00:00"),
    )
    .unwrap();
    let moved = on(&core, "2026-10-13");
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET start_at = 'not a time' WHERE {}",
            harness.current_entry_version(id)
        ),
    );

    assert_malfunction(
        &panic_message(|| {
            core.occurrence_details(&OccurrenceIdentity::of_event(
                moved.reference.identity.event,
            ))
        }),
        "start_at",
    );
}

/// An Exception of a Recurring Event whose stored rule doesn't read is
/// neither shown nor deleted as an Event of its own: FreeCal stops (ADR
/// 0021, case 1).
#[test]
fn an_exception_of_a_recurring_event_whose_rule_doesnt_read_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        timed("2026-10-13T08:00:00", "2026-10-13T09:00:00"),
    )
    .unwrap();
    let moved = on(&core, "2026-10-13");
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET rrule = 'FREQ=SOMETIMES' WHERE {}",
            harness.current_entry_version(id)
        ),
    );
    let before: Vec<String> = harness.read_local_store(ENTRY_VERSIONS);
    drop(core);

    let core = harness.open();
    assert_malfunction(
        &panic_message(|| {
            core.occurrence_details(&OccurrenceIdentity::of_event(
                moved.reference.identity.event,
            ))
        }),
        "rrule",
    );
    drop(core);
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.delete_event(&moved.reference)),
        "rrule",
    );
    assert_eq!(harness.read_local_store::<String>(ENTRY_VERSIONS), before);
}

/// `monthly_with_june_cancelled`, with an Exception of its own on 1 June
/// in place of the cancelled Occurrence.
fn monthly_with_june_renamed(core: &Core, calendar_id: CalendarId) {
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:rent\nSUMMARY:Rent\n\
         DTSTART;TZID=Europe/Berlin:20260501T100000\nDTEND;TZID=Europe/Berlin:20260501T110000\n\
         RRULE:FREQ=MONTHLY;COUNT=4\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:rent\nSUMMARY:Rent, raised\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20260601T100000\n\
         DTSTART;TZID=Europe/Berlin:20260601T100000\nDTEND;TZID=Europe/Berlin:20260601T110000\n\
         END:VEVENT\n",
    );
}

/// The title and start of each Occurrence from April to September 2026.
fn titled_starts_from_april(core: &Core) -> Vec<(String, String)> {
    occurrences(core, "2026-04-01", "2026-09-01")
        .into_iter()
        .map(|occurrence| {
            (
                occurrence.title,
                support::start_text(&occurrence.shown_times),
            )
        })
        .collect()
}

#[test]
fn an_exception_the_changed_monthly_rule_doesnt_have_is_counted_and_never_moved() {
    for remove_dropped in [true, false] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        monthly_with_june_renamed(&core, home.id);
        let first = on(&core, "2026-05-01");
        let april = timed("2026-04-30T10:00:00", "2026-04-30T11:00:00");

        let counted = core
            .reschedule_exception_counts(&first.reference, april)
            .unwrap()
            .unwrap();
        let dropped = ScopeExceptions {
            stay: 0,
            dropped: 1,
            cancelled_back: 0,
        };
        assert_eq!(counted.all, Some(dropped), "{remove_dropped}");
        core.reschedule_occurrence(
            &reference(&core, &first.reference.identity),
            removing_dropped(
                choice(&core, &first.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            april,
        )
        .unwrap();

        // No Occurrence of the series on 30 or 31 May takes its title.
        let mut expected = [
            "2026-04-30 10:00:00",
            "2026-05-30 10:00:00",
            "2026-06-30 10:00:00",
            "2026-07-30 10:00:00",
        ]
        .map(|start| ("Rent".to_owned(), start.to_owned()))
        .to_vec();
        if !remove_dropped {
            let single = ("Rent, raised".to_owned(), "2026-06-01 10:00:00".to_owned());
            expected.insert(2, single);
        }
        assert_eq!(
            titled_starts_from_april(&core),
            expected,
            "{remove_dropped}"
        );
    }
}

/// Weekly on Mondays at 18:00 from 5 October 2026, three times, with an
/// Exception of its own on 12 October and one at 20:00 that day, which
/// names no Occurrence.
fn yoga_twice_on_one_day(core: &Core, calendar_id: CalendarId) {
    import(
        core,
        calendar_id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261012T180000\n\
         DTSTART;TZID=Europe/Berlin:20261012T180000\nDTEND;TZID=Europe/Berlin:20261012T190000\n\
         END:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga late\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261012T200000\n\
         DTSTART;TZID=Europe/Berlin:20261012T200000\nDTEND;TZID=Europe/Berlin:20261012T210000\n\
         END:VEVENT\n",
    );
}

/// Neither takes the date 12 October: both end, and the series has its own
/// Occurrence that day (ticket 278).
#[test]
fn two_exceptions_on_one_day_made_all_day_both_end() {
    for remove_dropped in [true, false] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        yoga_twice_on_one_day(&core, home.id);
        let before = described(&harness, &core);
        let first = on(&core, "2026-10-05");
        let draft = EventDraft {
            shown_times: all_day("2026-10-05", "2026-10-06"),
            ..draft_of(&core, &first)
        };

        let counted = core
            .exception_counts(&first.reference, draft.clone())
            .unwrap()
            .unwrap();
        let all = ScopeExceptions {
            stay: 0,
            dropped: 2,
            cancelled_back: 0,
        };
        assert_eq!(counted.all, Some(all), "{remove_dropped}");
        core.edit_occurrence(
            &reference(&core, &first.reference.identity),
            removing_dropped(
                choice(&core, &first.reference.identity, Scope::All, false),
                remove_dropped,
            ),
            draft,
        )
        .unwrap();

        let mut expected = vec![
            ("Yoga".to_owned(), Some(recurrence_id("2026-10-05"))),
            ("Yoga".to_owned(), Some(recurrence_id("2026-10-12"))),
            ("Yoga".to_owned(), Some(recurrence_id("2026-10-19"))),
        ];
        if !remove_dropped {
            let kept = ["Yoga outside", "Yoga late"].map(|title| (title.to_owned(), None));
            expected.splice(2..2, kept);
        }
        let titled: Vec<_> = (described(&harness, &core).into_iter())
            .map(|(title, _, recurrence_id, _)| (title, recurrence_id))
            .collect();
        assert_eq!(titled, expected, "{remove_dropped}");

        // The Store Check runs as the harness drops.
        ctrl_z(&core);
        assert_eq!(described(&harness, &core), before, "{remove_dropped}");
    }
}

/// The Exception at 20:00 deleted, then the series made all-day by an
/// import, with the one at 18:00 on the date 12 October: taking back the
/// deletion alone would bring the other back onto that date, so the Undo
/// asks first, naming the import (ticket 267); taken back over it, the
/// Occurrences decided one by one don't fit together, so the state before
/// stands whole.
#[test]
fn an_undo_that_would_put_two_exceptions_on_one_day_is_a_conflict() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_twice_on_one_day(&core, home.id);
    let before = described(&harness, &core);
    let late = (occurrences(&core, "2026-10-12", "2026-10-13").into_iter())
        .find(|occurrence| occurrence.title == "Yoga late")
        .unwrap();
    core.delete_occurrence(&late.reference).unwrap();
    let deleted = newest_snapshot(&harness);
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;VALUE=DATE:20261005\nDTEND;VALUE=DATE:20261006\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\n\
         RECURRENCE-ID;VALUE=DATE:20261012\n\
         DTSTART;VALUE=DATE:20261012\nDTEND;VALUE=DATE:20261013\nEND:VEVENT\n",
    );
    assert_eq!(
        harness.stored_recurrence_id(on(&core, "2026-10-12").reference.identity.event),
        Some(recurrence_id("2026-10-12"))
    );
    let made_all_day = newest_snapshot(&harness);
    let all_day_now = described(&harness, &core);

    let asked = asks(core.undo_snapshot(deleted, None, None).unwrap());
    let [left_out] = asked.left_out.as_slice() else {
        panic!("the series left out: {asked:?}");
    };
    let LeftOutReason::Conflict { later_changes } = &left_out.reason else {
        panic!("a Conflict: {asked:?}");
    };
    assert!(
        (later_changes.iter()).any(|later| later.snapshot == made_all_day),
        "{asked:?}"
    );
    assert_eq!(described(&harness, &core), all_day_now);

    assert!(matches!(
        core.undo_snapshot(deleted, None, Some(UndoAnswer::TheOthers)),
        Err(CoreError::UndoChangesNothing(id)) if id == deleted
    ));
    assert_eq!(described(&harness, &core), all_day_now);

    // The Store Check runs as the harness drops.
    undone(
        core.undo_snapshot(deleted, None, Some(UndoAnswer::AllOverTheLaterChanges))
            .unwrap(),
    );
    assert_eq!(described(&harness, &core), before);
}

/// No edit changes a Recurring Event's time zone (an `EventDraft` carries
/// none), so the import does: its Exception pairs with the stored one by
/// its instant, and an Undo puts both back in the first zone's form.
#[test]
fn a_new_time_zone_keeps_the_exceptions_whose_instant_the_series_still_has() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga_with_a_tuesday(&core, home.id);
    let before = described(&harness, &core);
    // The Exception's Event keeps its row (ADR 0023).
    let exceptions =
        || harness.read_local_store::<i64>("SELECT id FROM event_entry WHERE is_exception");
    let exception = exceptions();
    assert_eq!(exception.len(), 1);
    let in_utc = support::import(
        &core,
        home.id,
        ics("BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
             DTSTART:20261005T160000Z\nDTEND:20261005T170000Z\n\
             RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga on Tuesday\n\
             RECURRENCE-ID:20261013T160000Z\n\
             DTSTART:20261013T160000Z\nDTEND:20261013T170000Z\n\
             END:VEVENT\n"),
        ExistingEvents::Update,
    );

    assert_eq!(in_utc.removed, 0);
    let tuesday = on(&core, "2026-10-13");
    assert_eq!(tuesday.title, "Yoga on Tuesday");
    assert_eq!(
        harness.stored_recurrence_id(tuesday.reference.identity.event),
        Some(recurrence_id("2026-10-13T16:00:00[UTC]"))
    );
    assert_eq!(exceptions(), exception);
    // The Store Check, as the harness drops, finds each in its one form.
    ctrl_z(&core);
    assert_eq!(described(&harness, &core), before);
    assert_eq!(exceptions(), exception);
    support::redo(&core);
    assert_eq!(
        harness.stored_recurrence_id(on(&core, "2026-10-13").reference.identity.event),
        Some(recurrence_id("2026-10-13T16:00:00[UTC]"))
    );
    assert_eq!(exceptions(), exception);
}

/// A drag from 23:00 to 00:30 changes the date: from an Occurrence other
/// than the first, "all events" isn't offered, and "this and following
/// events" moves them.
#[test]
fn a_drag_across_midnight_moves_only_this_and_following_events() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:night\nSUMMARY:Night shift\n\
         DTSTART;TZID=Europe/Berlin:20261005T230000\nDTEND;TZID=Europe/Berlin:20261005T235000\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n",
    );
    let second = on(&core, "2026-10-12");
    let after_midnight = timed("2026-10-13T00:30:00", "2026-10-13T01:20:00");

    let counted = core
        .reschedule_exception_counts(&second.reference, after_midnight)
        .unwrap()
        .unwrap();
    assert_eq!(counted.all, None);
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        choice(
            &core,
            &second.reference.identity,
            Scope::ThisAndFollowing,
            false,
        ),
        after_midnight,
    )
    .unwrap();

    let expected = [
        timed("2026-10-05T23:00:00", "2026-10-05T23:50:00"),
        after_midnight,
        timed("2026-10-20T00:30:00", "2026-10-20T01:20:00"),
    ];
    let times: Vec<_> = shown(&core).into_iter().map(|(_, times)| times).collect();
    assert_eq!(times, expected);
}

/// Only a cancelled Occurrence that shows again is counted as coming back:
/// not an excluded date that named no Occurrence, which the user never saw
/// as a cancelled event, nor one a new repeat rule doesn't give, where
/// nothing shows.
#[test]
fn only_cancelled_occurrences_that_show_again_are_counted_as_coming_back() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // 12 October cancelled; Tuesday 13 October names no Occurrence.
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
         DTSTART;TZID=Europe/Berlin:20261005T180000\nDTEND;TZID=Europe/Berlin:20261005T190000\n\
         RRULE:FREQ=WEEKLY;COUNT=3\n\
         EXDATE;TZID=Europe/Berlin:20261012T180000,20261013T180000\nEND:VEVENT\n",
    );
    let first = on(&core, "2026-10-05");
    let back = |cancelled_back| ScopeExceptions {
        cancelled_back,
        ..ScopeExceptions::default()
    };

    let later = timed("2026-10-05T18:15:00", "2026-10-05T19:15:00");
    let counted = core
        .reschedule_exception_counts(&first.reference, later)
        .unwrap()
        .unwrap();
    assert_eq!(counted.all, Some(back(1)));
    let every_other_week = EventDraft {
        repeat: Some(Repeat {
            interval: 2,
            ..weekly(RepeatEnd::Count { count: 3 })
        }),
        ..draft_of(&core, &first)
    };
    let counted = core
        .exception_counts(&first.reference, every_other_week)
        .unwrap()
        .unwrap();
    assert_eq!(counted.all, Some(back(0)));
}

/// Ticket 268: an "All events" edit of a Recurring Event with thousands of
/// cancelled Occurrences, as a file may hold (untrusted content), asks its
/// rule about them without walking it once for each.
#[test]
fn moving_all_events_of_an_hourly_event_with_10_000_excluded_dates_takes_seconds() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let first: chrono::NaiveDateTime = "2026-01-01T00:00:00".parse().unwrap();
    let excluded: Vec<String> = (0..10_000)
        .map(|index| {
            let start = first + chrono::TimeDelta::hours(2 * index + 1);
            format!(
                "EXDATE;TZID=Europe/Berlin:{}\n",
                start.format("%Y%m%dT%H%M%S")
            )
        })
        .collect();
    import(
        &core,
        home.id,
        &format!(
            "BEGIN:VEVENT\nUID:hourly\nSUMMARY:Hourly\n\
             DTSTART;TZID=Europe/Berlin:20260101T000000\n\
             DTEND;TZID=Europe/Berlin:20260101T003000\n\
             RRULE:FREQ=HOURLY\n{}END:VEVENT\n",
            excluded.concat()
        ),
    );
    let first = occurrences(&core, "2026-01-01", "2026-01-02").remove(0);
    let began = std::time::Instant::now();

    // A quarter of an hour later: no cancelled Occurrence stays cancelled,
    // each comes back.
    core.reschedule_occurrence(
        &reference(&core, &first.reference.identity),
        choice(&core, &first.reference.identity, Scope::All, false),
        timed("2026-01-01T00:15:00", "2026-01-01T00:45:00"),
    )
    .unwrap();

    let took = began.elapsed();
    let starts: Vec<_> = occurrences(&core, "2026-01-01", "2026-01-02")
        .into_iter()
        .map(|occurrence| occurrence.shown_times)
        .collect();
    assert_eq!(starts.len(), 24);
    assert!(took.as_secs() < 30, "the edit took {took:?}");
}
