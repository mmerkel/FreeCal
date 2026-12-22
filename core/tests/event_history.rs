//! An Event's History (ADR 0023, "An Event's History"; US-148): one line
//! per Version Span read from the Calendar History, newest first, each with
//! the time and origin of the Snapshot it began with and the Field Groups
//! that differ from the line before. It has no undo of its own.

mod support;

use support::reference;

use freecal_core::StaleChoice;
use freecal_core::{
    CoreError, EventDraft, EventHistoryChange, EventHistoryLine, ExistingEvents, FieldGroupChange,
    RepeatEnd, ScopeChoice, ShownTimes, SnapshotOrigin, StartedBy, UserAction,
};
use support::{
    Harness, OnServer, calendar, ctrl_z, dentist, details, draft, drop_snapshot, event,
    fingerprint, ics, newest_snapshot, number, on, timed, utc, yoga, yoga_draft,
};

/// A line as one short text: its origin, what it did, and " (series)" for
/// a line of the Recurring Event in an Exception's History.
fn described(line: &EventHistoryLine) -> String {
    let origin = match line.origin {
        SnapshotOrigin::UserAction { action } => match action {
            UserAction::Created => "created",
            UserAction::Edited => "edited",
            UserAction::Rescheduled => "rescheduled",
            UserAction::MovedBetweenCalendars => "moved between calendars",
            UserAction::Deleted => "deleted",
        },
        SnapshotOrigin::Import => "import",
        SnapshotOrigin::Undo => "undo",
        SnapshotOrigin::FirstSync | SnapshotOrigin::IncomingSync => "server",
    };
    let change = match &line.change {
        EventHistoryChange::Appeared { title } => format!("appeared {title}"),
        EventHistoryChange::Deleted => "gone".to_owned(),
        EventHistoryChange::Changed { changes } => {
            let changes: Vec<String> = changes
                .iter()
                .map(|change| match change {
                    FieldGroupChange::Times { .. } => "times".to_owned(),
                    FieldGroupChange::Title { before, after } => format!("title {before}→{after}"),
                    FieldGroupChange::Location { before, after } => {
                        format!("location {before}→{after}")
                    }
                    FieldGroupChange::Description { before, after } => {
                        format!("description {before}→{after}")
                    }
                    FieldGroupChange::Unshown { of } => format!("unshown {of:?}"),
                })
                .collect();
            format!("changed {}", changes.join(", "))
        }
    };
    let series = if line.of_recurring_event {
        " (series)"
    } else {
        ""
    };
    format!("{origin}: {change}{series}")
}

fn described_all(lines: &[EventHistoryLine]) -> Vec<String> {
    lines.iter().map(described).collect()
}

#[test]
fn of_a_single_event_lists_its_versions_newest_first_with_time_and_origin() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    harness.clock.set("2026-10-03T12:00:00+02:00");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    let key = created.reference.identity.event;
    harness.clock.set("2026-10-03T13:00:00+02:00");
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        EventDraft {
            location: "Main Street 1".into(),
            description: "Bring the card".into(),
            ..draft(home.id, "Doctor", created.shown_times)
        },
    )
    .unwrap();
    harness.clock.set("2026-10-03T14:00:00+02:00");
    let later = timed("2026-10-05T11:00:00", "2026-10-05T12:00:00");
    core.reschedule_event(&reference(&core, key), None, StaleChoice::Refuse, later)
        .unwrap();

    let history = core.event_history(key).unwrap();

    assert_eq!(
        described_all(&history),
        [
            "rescheduled: changed times",
            "edited: changed title Dentist→Doctor, location →Main Street 1, \
             description →Bring the card",
            "created: appeared Dentist",
        ]
    );
    assert_eq!(
        history.iter().map(|line| line.made_at).collect::<Vec<_>>(),
        [
            utc("2026-10-03T12:00:00Z"),
            utc("2026-10-03T11:00:00Z"),
            utc("2026-10-03T10:00:00Z"),
        ]
    );
    let EventHistoryChange::Changed { changes } = &history[0].change else {
        panic!("a change: {history:?}");
    };
    let [FieldGroupChange::Times { before, after }] = changes.as_slice() else {
        panic!("the times changed: {changes:?}");
    };
    assert_eq!(
        before.shown_times,
        timed("2026-10-05T09:00:00", "2026-10-05T10:00:00")
    );
    assert_eq!(after.shown_times, later);
}

#[test]
fn of_an_occurrence_is_its_recurring_events() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let key = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    core.edit_event(
        &reference(&core, key),
        Some(&fingerprint(&core, key)),
        StaleChoice::Refuse,
        EventDraft {
            repeat: None,
            ..yoga_draft(home.id, RepeatEnd::Count { count: 3 })
        },
    )
    .unwrap();
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        yoga_draft(home.id, RepeatEnd::Count { count: 2 }),
    )
    .unwrap();

    let history = core
        .event_history(on(&core, "2026-10-12").reference.identity.event)
        .unwrap();

    assert_eq!(history, core.event_history(key).unwrap());
    assert_eq!(
        described_all(&history),
        [
            "edited: changed times",
            "edited: changed times",
            "created: appeared Yoga",
        ]
    );
    let EventHistoryChange::Changed { changes } = &history[0].change else {
        panic!("a change: {history:?}");
    };
    let [FieldGroupChange::Times { before, after }] = changes.as_slice() else {
        panic!("the times changed: {changes:?}");
    };
    assert_eq!(before.repeat, None);
    assert_eq!(
        after.repeat,
        Some(support::weekly(RepeatEnd::Count { count: 2 }))
    );
}

/// An Exception's History: its own versions, then the Recurring Event's
/// from before the Exception existed, and none of the Recurring Event's
/// after.
#[test]
fn of_an_exception_is_its_own_then_its_recurring_events_from_before() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let series = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let renamed = |title: &str, shown_times: ShownTimes| EventDraft {
        title: title.into(),
        shown_times,
        ..yoga_draft(home.id, RepeatEnd::Count { count: 3 })
    };
    core.edit_event(
        &reference(&core, series),
        Some(&fingerprint(&core, series)),
        StaleChoice::Refuse,
        renamed(
            "Yoga class",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
        ),
    )
    .unwrap();
    let second = on(&core, "2026-10-12");
    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        renamed("Yoga outside", second.shown_times),
    )
    .unwrap();
    let exception = on(&core, "2026-10-12").reference.identity.event;
    core.edit_event(
        &reference(&core, exception),
        None,
        StaleChoice::Refuse,
        renamed("Yoga in the park", second.shown_times),
    )
    .unwrap();
    core.edit_event(
        &reference(&core, series),
        Some(&fingerprint(&core, series)),
        StaleChoice::Refuse,
        EventDraft {
            location: "Gym".into(),
            ..renamed(
                "Yoga class",
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            )
        },
    )
    .unwrap();

    let history = core.event_history(exception).unwrap();

    assert_eq!(
        described_all(&history),
        [
            // The Recurring Event's new Location, which the Exception took.
            "edited: changed location →Gym",
            "edited: changed title Yoga outside→Yoga in the park",
            // Compared with the Occurrence as the Recurring Event gave it.
            "edited: changed title Yoga class→Yoga outside",
            "edited: changed title Yoga→Yoga class (series)",
            "created: appeared Yoga (series)",
        ]
    );
}

/// "Yoga", weekly on Mondays at 18:00 in Berlin, with `rest` after its
/// rule's line, and its Exception on 12 October titled `exception`, none for none.
fn yoga_file(rest: &str, exception: Option<&str>) -> Vec<u8> {
    let at = |property: &str, day: &str, hour: u32| {
        format!("{property};TZID=Europe/Berlin:{day}T{hour}0000\n")
    };
    let times = |day| at("DTSTART", day, 18) + &at("DTEND", day, 19);
    let exception = exception.map_or(String::new(), |title| {
        format!(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:{title}\n{}{}END:VEVENT\n",
            at("RECURRENCE-ID", "20261012", 18),
            times("20261012")
        )
    });
    ics(&format!(
        "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n{}RRULE:FREQ=WEEKLY;COUNT=3\n{rest}\
         END:VEVENT\n{exception}",
        times("20261005")
    ))
}

/// Ticket 277: an Exception deleted and made again on its Occurrence is
/// another Event Entry (ADR 0023), so its History has nothing of the one
/// before it.
#[test]
fn of_an_exception_made_again_has_nothing_of_the_deleted_one() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
    import(yoga_file("", Some("Yoga outside")));
    let first = on(&core, "2026-10-12").reference.identity.event;
    import(yoga_file(
        "EXDATE;TZID=Europe/Berlin:20261012T180000\n",
        None,
    ));
    assert_eq!(
        described_all(&core.event_history(first).unwrap()),
        ["import: gone", "import: appeared Yoga outside"],
        "of the deleted one, while there is no other"
    );

    import(yoga_file("", Some("Yoga in the hall")));

    let again = on(&core, "2026-10-12").reference.identity.event;
    assert_ne!(again, first, "another Event Entry on the same Occurrence");
    let history = described_all(&core.event_history(again).unwrap());
    assert!(!history.is_empty());
    assert!(
        history
            .iter()
            .all(|line| !line.contains("outside") && !line.contains("gone")),
        "{history:?}"
    );
}

/// Of several Exceptions of one Occurrence, made and deleted in turn, the
/// first's ID reads its own History only, also when an Undo brought back
/// its older Entry Version (ADR 0020), whose row comes before the other's.
#[test]
fn of_an_exception_made_and_deleted_again_is_its_own_after_an_undo() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
    let exdate = "EXDATE;TZID=Europe/Berlin:20261012T180000\n";
    import(yoga_file("", Some("Yoga outside")));
    let first = on(&core, "2026-10-12").reference.identity.event;
    import(yoga_file(exdate, None));
    import(yoga_file("", Some("Yoga in the hall")));
    import(yoga_file(exdate, None));
    for _ in 0..3 {
        ctrl_z(&core);
    }
    assert_eq!(on(&core, "2026-10-12").title, "Yoga outside");
    support::redo(&core);

    let history = described_all(&core.event_history(first).unwrap());
    assert!(
        history.iter().any(|line| line.contains("outside"))
            && history.iter().all(|line| !line.contains("hall")),
        "{history:?}"
    );
}

/// Ticket 277: a change of the Recurring Event's time zone gives its
/// Exception an Entry Version with the recurrence ID in another form, which
/// names the same Occurrence and so is no line.
#[test]
fn a_recurrence_id_in_another_form_is_no_line() {
    let exception = |zone: &str, hour: u32, (start, end): (u32, u32)| {
        ics(&format!(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
             DTSTART{zone}:20261005T{hour}0000{z}\nDTEND{zone}:20261005T{after}0000{z}\n\
             RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\n\
             RECURRENCE-ID{zone}:20261012T{hour}0000{z}\n\
             DTSTART:20261012T{start}0000Z\nDTEND:20261012T{end}0000Z\nEND:VEVENT\n",
            after = hour + 1,
            z = if zone.is_empty() { "Z" } else { "" },
        ))
    };
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
    import(exception(";TZID=Europe/Berlin", 18, (17, 18)));
    let in_berlin = on(&core, "2026-10-12").reference.identity.event;

    import(exception("", 16, (17, 18)));

    let in_utc = on(&core, "2026-10-12").reference.identity.event;
    assert_eq!(in_utc, in_berlin, "named by its Event Entry, re-formed");
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT count(*) FROM entry_version \
             WHERE event_entry = {}",
            number(in_berlin)
        )),
        [2]
    );
    assert_eq!(
        described_all(&core.event_history(in_utc).unwrap()),
        ["import: appeared Yoga outside"]
    );

    // Beside another change, it isn't one of the changes shown.
    import(exception(";TZID=Europe/Berlin", 18, (18, 19)));
    let history = core
        .event_history(on(&core, "2026-10-12").reference.identity.event)
        .unwrap();
    assert_eq!(
        described_all(&history),
        ["import: changed times", "import: appeared Yoga outside"]
    );
}

/// An Exception's first line compares it with its Occurrence as the
/// Recurring Event gave it then: a moved Occurrence reads as its times
/// changed, from the Occurrence's to the new ones.
#[test]
fn an_exceptions_first_line_is_what_it_changed_of_its_occurrence() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    let later = timed("2026-10-13T08:00:00", "2026-10-13T09:00:00");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        later,
    )
    .unwrap();

    let history = core
        .event_history(on(&core, "2026-10-13").reference.identity.event)
        .unwrap();

    assert_eq!(
        described_all(&history),
        [
            "rescheduled: changed times",
            "created: appeared Yoga (series)"
        ]
    );
    let EventHistoryChange::Changed { changes } = &history[0].change else {
        panic!("a change: {history:?}");
    };
    let [FieldGroupChange::Times { before, after }] = changes.as_slice() else {
        panic!("only the times changed: {changes:?}");
    };
    assert_eq!(before.shown_times, second.shown_times);
    assert_eq!((before.repeat, before.custom_repeat), (None, false));
    assert!(before.excluded_dates.is_empty());
    assert_eq!(after.shown_times, later);
}

/// An Exception that arrived with its Recurring Event has no Occurrence it
/// changed from before it: its first line reads "appeared".
#[test]
fn an_exception_that_came_with_its_recurring_event_appeared() {
    let on_server = OnServer::with(&[(
        "weekly",
        ics(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T070000Z\n\
             DTEND:20261005T080000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:weekly\nSUMMARY:Moved\nRECURRENCE-ID:20261012T070000Z\n\
             DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n",
        ),
    )]);
    let moved = on_server.event("Moved");

    let history = on_server
        .core
        .event_history(moved.reference.identity.event)
        .unwrap();

    assert_eq!(described_all(&history), ["server: appeared Moved"]);
}

#[test]
fn a_delete_followed_by_an_undo_shows_as_gone_then_the_version_again() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let key = core.create_event(dentist(home.id)).unwrap();
    core.delete_event(&reference(&core, key)).unwrap();
    ctrl_z(&core);

    assert_eq!(
        described_all(&core.event_history(key).unwrap()),
        [
            "undo: appeared Dentist",
            "deleted: gone",
            "created: appeared Dentist",
        ]
    );
}

/// ADR 0023, "Consequences": an edit back by hand is a line of its own, and
/// so is a version an Undo brings back.
#[test]
fn an_edit_back_by_hand_and_an_undo_each_show_a_line() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    let key = created.reference.identity.event;
    let titled = |title: &str| draft(home.id, title, created.shown_times);
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        titled("Doctor"),
    )
    .unwrap();
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        titled("Dentist"),
    )
    .unwrap();
    ctrl_z(&core);

    assert_eq!(
        described_all(&core.event_history(key).unwrap()),
        [
            "undo: changed title Dentist→Doctor",
            "edited: changed title Doctor→Dentist",
            "edited: changed title Dentist→Doctor",
            "created: appeared Dentist",
        ]
    );
}

#[test]
fn a_version_from_an_incoming_sync_is_from_the_server() {
    let on_server = OnServer::with(&[(
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )),
    )])
    .writable();
    let core = &on_server.core;
    let standup = on_server.event("standup");
    core.edit_event(
        &reference(core, standup.reference.identity.event),
        None,
        StaleChoice::Refuse,
        draft(on_server.work, "Retro", standup.shown_times),
    )
    .unwrap();
    core.sync_account(on_server.account, StartedBy::FreeCal)
        .unwrap();

    let history = core
        .event_history(standup.reference.identity.event)
        .unwrap();

    assert_eq!(
        described_all(&history),
        [
            "edited: changed title standup→Retro",
            "server: appeared standup"
        ]
    );
    assert_eq!(history[1].origin, SnapshotOrigin::IncomingSync);
}

/// A change made on the server, fetched by an Incoming Sync, is a line of
/// its own, from the server.
#[test]
fn a_change_on_the_server_is_a_line_from_the_server() {
    let on_server = OnServer::with(&[(
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )),
    )]);
    let core = &on_server.core;
    let standup = on_server.event("standup");
    on_server.radicale.put_event(
        &on_server.user,
        &on_server.url,
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )
        .replace("SUMMARY:standup", "SUMMARY:Retro")),
    );
    core.sync_account(on_server.account, StartedBy::FreeCal)
        .unwrap();

    let history = core
        .event_history(standup.reference.identity.event)
        .unwrap();

    assert_eq!(
        described_all(&history),
        [
            "server: changed title standup→Retro",
            "server: appeared standup"
        ]
    );
    assert_eq!(history[0].origin, SnapshotOrigin::IncomingSync);
}

/// A change only in what the History doesn't show, here the Event Time
/// Zone of the same instants, is a line that says so, with no values.
#[test]
fn a_change_only_in_what_isnt_shown_has_no_values() {
    let on_server = OnServer::with(&[(
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )),
    )]);
    let core = &on_server.core;
    let standup = on_server.event("standup");
    on_server.radicale.put_event(
        &on_server.user,
        &on_server.url,
        "standup",
        ics(&event(
            "standup",
            "DTSTART;TZID=Europe/London:20261006T080000",
            "DTEND;TZID=Europe/London:20261006T090000",
        )),
    );
    core.sync_account(on_server.account, StartedBy::FreeCal)
        .unwrap();

    let history = core
        .event_history(standup.reference.identity.event)
        .unwrap();

    assert_eq!(
        described_all(&history),
        ["server: changed unshown Times", "server: appeared standup"]
    );
}

/// Ticket 184, decision 1: the History is of the Event's Calendar, so a move
/// ends the Event's History in the source Calendar and starts it in the
/// target.
#[test]
fn a_move_between_calendars_ends_the_sources_history_and_starts_the_targets() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    core.edit_event(
        &reference(&core, created.reference.identity.event),
        None,
        StaleChoice::Refuse,
        draft(work.id, "Dentist", created.shown_times),
    )
    .unwrap();
    let moved = on(&core, "2026-10-05").reference.identity.event;
    assert_eq!(on(&core, "2026-10-05").calendar_id, work.id);

    assert_eq!(
        described_all(
            &core
                .event_history(created.reference.identity.event)
                .unwrap()
        ),
        ["moved between calendars: gone", "created: appeared Dentist"]
    );
    assert_eq!(
        described_all(&core.event_history(moved).unwrap()),
        ["moved between calendars: appeared Dentist"]
    );
}

/// A current Entry Version whose Snapshot was dropped began before every
/// Snapshot kept: the Event has a History, with no line for it until
/// ticket 185's "since before".
#[test]
fn of_an_event_whose_snapshot_was_dropped_is_not_refused() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let key = core.create_event(dentist(home.id)).unwrap();
    drop(core);
    drop_snapshot(&harness, newest_snapshot(&harness));

    let core = harness.open();

    assert_eq!(core.event_history(key).unwrap(), []);
}

/// An Event names the Snapshot that made it as it is now, the `begin` of
/// its open Version Span, so that a shown History is read again when it
/// changes: also when an Undo brings back what was there before, and for an
/// Occurrence, its Recurring Event's.
#[test]
fn an_event_names_the_snapshot_that_made_it_as_it_is() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    let key = created.reference.identity.event;
    assert_eq!(details(&core, key).made_by, Some(newest_snapshot(&harness)));

    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();
    let edited = newest_snapshot(&harness);
    assert_eq!(details(&core, key).made_by, Some(edited));

    ctrl_z(&core);
    let undo = newest_snapshot(&harness);
    assert_ne!(undo, edited);
    assert_eq!(details(&core, key).made_by, Some(undo));

    let series = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let made = newest_snapshot(&harness);
    let second = on(&core, "2026-10-12");
    assert_eq!(second.reference.identity.event, series);
    assert_eq!(
        details(&core, second.reference.identity.event).made_by,
        Some(made)
    );
}

/// An Event whose Snapshot was dropped names none.
#[test]
fn an_event_whose_snapshot_was_dropped_names_none_as_made_by() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let key = core.create_event(dentist(home.id)).unwrap();
    drop(core);
    drop_snapshot(&harness, newest_snapshot(&harness));

    let core = harness.open();

    assert_eq!(details(&core, key).made_by, None);
}

/// An Exception of a Recurring Event whose Snapshot was dropped is compared
/// with its Occurrence as the Recurring Event gave it.
#[test]
fn an_exceptions_first_line_is_what_it_changed_after_its_series_snapshot_was_dropped() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    drop(core);
    drop_snapshot(&harness, newest_snapshot(&harness));
    let core = harness.open();
    let second = on(&core, "2026-10-12");
    let later = timed("2026-10-13T08:00:00", "2026-10-13T09:00:00");
    core.reschedule_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        later,
    )
    .unwrap();

    let history = core
        .event_history(on(&core, "2026-10-13").reference.identity.event)
        .unwrap();

    assert_eq!(described_all(&history), ["rescheduled: changed times"]);
}

#[test]
fn of_an_event_never_stored_is_refused() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let key = core.create_event(dentist(home.id)).unwrap();
    core.delete_calendar(home.id).unwrap();

    assert!(matches!(
        core.event_history(key),
        Err(CoreError::EventNotFound)
    ));
}
