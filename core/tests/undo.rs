//! Undo and redo (ADR 0020): an Undo is a Snapshot that takes back an
//! earlier one, combined by Field Group with what changed since; Ctrl+Z
//! takes back the user's newest own Snapshot, redo the newest Undo.
//! An Undo that would leave out an Event asks first, writing nothing.

mod support;

use freecal_core::{
    AsksFirst, CalendarId, ChangedIn, CombinedEventKey, Core, CoreError, EventDraft,
    ExistingEvents, ImportFile, LaterChange, LeftOut, LeftOutReason, MoveSideTakenBack,
    NamedChange, RepeatEnd, Scope, Signal, SnapshotId, SnapshotOrigin, StartedBy, UndoAnswer,
    UndoReply, Unwritable, UserAction,
};
use support::{
    Harness, OnServer, asks, calendar, ctrl_z, date, dentist, draft, event, ics,
    newest_snapshot as newest, on, recurrence_id, redo, start_text, timed, titles, undo, undone,
    yoga, yoga_draft,
};

/// Home and Work, the Dentist moved from Home to Work; the move's
/// Snapshot.
fn moved(harness: &Harness, core: &Core) -> (CalendarId, CalendarId, SnapshotId) {
    let home = calendar(core, "Home");
    let work = calendar(core, "Work");
    let created = core.create_event(dentist(home.id)).unwrap();
    core.edit_event(
        &created.combined_event_key,
        draft(work.id, "Dentist", created.shown_times),
    )
    .unwrap();
    (home.id, work.id, newest(harness))
}

/// Each kind of user action, Ctrl+Z, then redo.
mod each_kind_of_change {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_creation() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();

        let undone = ctrl_z(&core);
        assert_eq!(
            undone.named_change.origin,
            SnapshotOrigin::UserAction {
                action: UserAction::Created
            }
        );
        assert!(titles(&core, home.id).is_empty());

        redo(&core);
        assert_eq!(titles(&core, home.id), ["Dentist"]);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn an_edit() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.edit_event(
            &created.combined_event_key,
            draft(home.id, "Doctor", created.shown_times),
        )
        .unwrap();

        assert_eq!(
            ctrl_z(&core).named_change.origin,
            SnapshotOrigin::UserAction {
                action: UserAction::Edited
            }
        );
        assert_eq!(titles(&core, home.id), ["Dentist"]);

        redo(&core);
        assert_eq!(titles(&core, home.id), ["Doctor"]);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_reschedule() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.reschedule_event(
            &created.combined_event_key,
            timed("2026-10-06T09:00:00", "2026-10-06T10:00:00"),
        )
        .unwrap();

        assert_eq!(
            ctrl_z(&core).named_change.origin,
            SnapshotOrigin::UserAction {
                action: UserAction::Rescheduled
            }
        );
        assert_eq!(
            start_text(&on(&core, "2026-10-05").shown_times),
            "2026-10-05 09:00:00"
        );

        redo(&core);
        assert_eq!(
            start_text(&on(&core, "2026-10-06").shown_times),
            "2026-10-06 09:00:00"
        );
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_deletion() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.delete_event(&created.combined_event_key).unwrap();

        ctrl_z(&core);
        assert_eq!(titles(&core, home.id), ["Dentist"]);

        redo(&core);
        assert!(titles(&core, home.id).is_empty());
    }

    /// The move is taken back in both Calendars in one Undo.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_move_between_calendars() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, _) = moved(&harness, &core);

        assert_eq!(
            ctrl_z(&core).named_change.origin,
            SnapshotOrigin::UserAction {
                action: UserAction::MovedBetweenCalendars
            }
        );
        assert_eq!(titles(&core, home), ["Dentist"]);
        assert!(titles(&core, work).is_empty());

        redo(&core);
        assert!(titles(&core, home).is_empty());
        assert_eq!(titles(&core, work), ["Dentist"]);
    }

    /// An import is taken back whole, every Event it added or updated.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn an_import_of_several_events() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let body = |kept: &str| {
            format!(
                "{}{}",
                event(
                    "kept",
                    &format!("DTSTART:202610{kept}T070000Z"),
                    &format!("DTEND:202610{kept}T080000Z")
                ),
                event("new", "DTSTART:20261007T070000Z", "DTEND:20261007T080000Z")
            )
        };
        let import = |body: &str| {
            let preview = core
                .preview_import(&ImportFile::new("events.ics", ics(body)), home.id)
                .unwrap();
            core.run_import(&preview, ExistingEvents::Update).unwrap();
        };
        import(&event(
            "kept",
            "DTSTART:20261005T070000Z",
            "DTEND:20261005T080000Z",
        ));
        import(&body("06"));
        let starts = |core: &Core| {
            core.occurrences(date("2026-10-01"), date("2026-11-01"))
                .unwrap()
                .into_iter()
                .map(|occurrence| start_text(&occurrence.shown_times))
                .collect::<Vec<_>>()
        };
        let imported = starts(&core);

        assert_eq!(ctrl_z(&core).named_change.origin, SnapshotOrigin::Import);
        assert_eq!(starts(&core), ["2026-10-05 09:00:00"]);

        redo(&core);
        assert_eq!(starts(&core), imported);
    }
}

/// Ctrl+Z, redo and the Undo of a Snapshot each send the Signal for every
/// Calendar they change; a refused one sends none.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn an_undo_signals_the_calendars_it_changes() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let (home, work, moved) = moved(&harness, &core);
    let both = vec![vec![home, work]];
    // The Calendars of each Signal, in any order.
    let received = || -> Vec<Vec<CalendarId>> {
        harness
            .signals
            .received()
            .into_iter()
            .map(|signal| match signal {
                Signal::OccurrencesChanged { mut calendar_ids } => {
                    calendar_ids.sort();
                    calendar_ids
                }
                other => panic!("unexpected Signal {other:?}"),
            })
            .collect()
    };

    harness.signals.clear();
    let undone = ctrl_z(&core);
    assert_eq!(received(), both);

    harness.signals.clear();
    redo(&core);
    assert_eq!(received(), both);

    harness.signals.clear();
    core.undo_snapshot(undone.undo, None, None).unwrap_err();
    assert!(received().is_empty());

    core.undo_snapshot(moved, None, None).unwrap();
    assert_eq!(received(), both);
}

/// What an Undo and a redo report for their toasts: when the Snapshot
/// taken back was made, the title its Events share, and how many Events
/// each Calendar had changed.
mod what_it_reports {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn for_a_move_both_sides_with_their_title() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        harness.clock.set("2026-10-03T14:02:00+02:00");
        let (home, work, _) = moved(&harness, &core);
        harness.clock.set("2026-10-03T15:00:00+02:00");

        let undone = ctrl_z(&core);
        assert_eq!(
            undone.named_change.made_at.to_rfc3339(),
            "2026-10-03T12:02:00+00:00"
        );
        assert_eq!(undone.title.as_deref(), Some("Dentist"));
        let one_in = |calendar| ChangedIn {
            calendar,
            events: 1,
        };
        let mut both = vec![one_in(home), one_in(work)];
        both.sort_by_key(|changed| changed.calendar);
        assert_eq!(undone.changed, both);

        let redone = redo(&core);
        assert_eq!(redone.title.as_deref(), Some("Dentist"));
        assert_eq!(redone.changed, both);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn for_an_undo_of_an_undo_the_change_it_brings_back() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        harness.clock.set("2026-10-03T14:02:00+02:00");
        moved(&harness, &core);
        let the_move = NamedChange {
            origin: SnapshotOrigin::UserAction {
                action: UserAction::MovedBetweenCalendars,
            },
            made_at: "2026-10-03T12:02:00Z".parse().unwrap(),
        };

        assert_eq!(ctrl_z(&core).named_change, the_move);
        let redone = redo(&core);
        assert_eq!(redone.named_change, the_move);
        let undone_again = match core.undo_snapshot(redone.undo, None, None).unwrap() {
            UndoReply::Undone(undone) => undone,
            UndoReply::AsksFirst(asked) => panic!("asked first: {asked:?}"),
        };
        assert_eq!(undone_again.named_change, the_move);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn for_an_import_the_number_of_events_without_a_title() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        import_a_and_b(&harness, &core, home.id);

        let undone = ctrl_z(&core);
        assert_eq!(undone.title, None);
        assert_eq!(
            undone.changed,
            [ChangedIn {
                calendar: home.id,
                events: 2,
            }]
        );
    }

    /// Asking first names the Snapshot as the toast would, and each Event
    /// left out by its title: as it is now, else as the Snapshot left it,
    /// else as it was before.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn when_asking_first() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        harness.clock.set("2026-10-03T14:02:00+02:00");
        let (_, work, moved) = moved(&harness, &core);
        core.set_calendar_read_only(work, true).unwrap();

        let asked = asks(core.undo_snapshot(moved, None, None).unwrap());
        assert_eq!(
            asked.named_change.made_at.to_rfc3339(),
            "2026-10-03T12:02:00+00:00"
        );
        assert_eq!(asked.title.as_deref(), Some("Dentist"));
        // The side restored in Home, where it isn't now.
        assert_eq!(asked.left_out[0].title, "Dentist");

        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let imported = import_a_and_b(&harness, &core, home.id);
        let a = on(&core, "2026-10-05");
        core.edit_event(
            &a.combined_event_key,
            draft(home.id, "Renamed", a.shown_times),
        )
        .unwrap();
        let asked = asks(core.undo_snapshot(imported, None, None).unwrap());
        assert_eq!(asked.title, None);
        assert_eq!(asked.left_out[0].title, "Renamed");
    }
}

/// An Entry Version whose Snapshot was dropped (ADR 0018, "Keeping and
/// dropping") began before every Snapshot kept: it is the version an
/// Undo of a later change brings back.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn an_undo_brings_back_a_version_whose_snapshot_was_dropped() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let creation = newest(&harness);
    core.edit_event(
        &created.combined_event_key,
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();
    drop(core);
    harness.arrange_local_store(&format!(
        "UPDATE entry_version SET \"begin\" = NULL WHERE \"begin\" = {0};
         DELETE FROM snapshot WHERE id = {0};",
        creation.0
    ));

    let core = harness.open();
    ctrl_z(&core);

    assert_eq!(titles(&core, home.id), ["Dentist"]);
}

/// ADR 0020: an Undo brings back the Event Entry it names, by its ID, and
/// makes no new one.
mod brings_back_the_same_event_entry {
    use super::*;

    /// How many Event Entries there are, deleted ones too.
    fn event_entries(harness: &Harness) -> i64 {
        harness.read_local_store::<i64>("SELECT count(*) FROM event_entry")[0]
    }

    /// Deletes, as `delete` does, the Event shown on `date`, then Ctrl+Z,
    /// Ctrl+Z of its creation, and redo: each time it comes back as the same
    /// Event Entry.
    #[track_caller]
    fn assert_kept(
        harness: &Harness,
        core: &Core,
        date: &str,
        delete: impl FnOnce(&CombinedEventKey),
    ) {
        let key = on(core, date).combined_event_key;
        let event_entry = harness.event_entry(&key);
        let count = event_entries(harness);

        delete(&key);
        ctrl_z(core);
        assert_eq!(harness.event_entry(&key), event_entry);

        ctrl_z(core);
        redo(core);
        assert_eq!(harness.event_entry(&key), event_entry);
        assert_eq!(event_entries(harness), count);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_a_single_event() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();

        assert_kept(&harness, &core, "2026-10-05", |key| {
            core.delete_event(key).unwrap();
        });
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_a_recurring_event() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        yoga(&core, home.id, RepeatEnd::Count { count: 3 });

        assert_kept(&harness, &core, "2026-10-05", |key| {
            core.delete_event(key).unwrap();
        });
    }

    /// Yoga in `home`, its Occurrence on 12 October an Exception, "Yoga
    /// outside"; the Recurring Event's key.
    fn yoga_outside(core: &Core, home: CalendarId) -> CombinedEventKey {
        let yoga = yoga(core, home, RepeatEnd::Count { count: 3 });
        let second = on(core, "2026-10-12");
        core.edit_occurrence(
            &yoga,
            support::rid(&second),
            support::choice(Scope::This, false),
            EventDraft {
                title: "Yoga outside".into(),
                shown_times: second.shown_times,
                ..yoga_draft(home, RepeatEnd::Count { count: 3 })
            },
        )
        .unwrap();
        yoga
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_an_exception() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let yoga = yoga_outside(&core, home.id);
        let exception = on(&core, "2026-10-12");

        assert_kept(&harness, &core, "2026-10-12", |_| {
            core.delete_occurrence(&yoga, support::rid(&exception))
                .unwrap();
        });
    }

    /// ADR 0022: also where the Undo leaves the Exception's recurrence ID in
    /// another form than the Event Entry last had.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_an_exception_deleted_after_a_change_of_time_zone_taken_back_with_it() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let yoga = yoga_outside(&core, home.id);
        let in_berlin = on(&core, "2026-10-12").combined_event_key;
        let event_entry = harness.event_entry(&in_berlin);
        support::import(
            &core,
            home.id,
            ics(&format!(
                "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:Yoga\n\
                 DTSTART:20261005T160000Z\nDTEND:20261005T170000Z\n\
                 RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:{uid}\nSUMMARY:Yoga outside\n\
                 RECURRENCE-ID:20261012T160000Z\n\
                 DTSTART:20261012T160000Z\nDTEND:20261012T170000Z\nEND:VEVENT\n",
                uid = uid_begun_by(&harness, newest(&harness))
            )),
            ExistingEvents::Update,
        );
        let in_utc = newest(&harness);
        core.delete_occurrence(&yoga, support::rid(&on(&core, "2026-10-12")))
            .unwrap();
        let count = event_entries(&harness);

        undone(
            core.undo_snapshot(in_utc, None, Some(UndoAnswer::AllOverTheLaterChanges))
                .unwrap(),
        );

        assert_eq!(on(&core, "2026-10-12").title, "Yoga outside");
        assert_eq!(harness.event_entry(&in_berlin), event_entry);
        assert_eq!(event_entries(&harness), count);
    }

    /// An Undo of a move ends the target's Event Entry and makes the
    /// origin's current again; its redo the reverse.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_both_sides_of_a_move() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let created = core.create_event(dentist(home.id)).unwrap();
        let in_home = created.combined_event_key;
        let origin = harness.event_entry(&in_home);
        core.edit_event(&in_home, draft(work.id, "Dentist", created.shown_times))
            .unwrap();
        let in_work = on(&core, "2026-10-05").combined_event_key;
        let target = harness.event_entry(&in_work);

        ctrl_z(&core);
        assert_eq!(on(&core, "2026-10-05").combined_event_key, in_home);
        assert_eq!(harness.event_entry(&in_home), origin);

        redo(&core);
        assert_eq!(on(&core, "2026-10-05").combined_event_key, in_work);
        assert_eq!(harness.event_entry(&in_work), target);
        assert_eq!(event_entries(&harness), 2);
    }
}

/// Ticket 277: each Entry Version holds its own recurrence ID, and an
/// Exception deleted and made again is another Event Entry (ADR 0023), so an
/// Undo leaves each Event Entry exactly as it was and never combines two.
mod an_exceptions_event_entry {
    use super::*;

    /// "Yoga", weekly on Mondays at 18:00 in Berlin, with `rest` after its
    /// rule's line and its Exceptions `exceptions`, each the wall time of its
    /// recurrence ID on 12 October and its title.
    fn weekly(rest: &str, exceptions: &[(&str, &str)]) -> Vec<u8> {
        let exceptions: String = exceptions
            .iter()
            .map(|(time, title)| {
                format!(
                    "BEGIN:VEVENT\nUID:yoga\nSUMMARY:{title}\n\
                     RECURRENCE-ID;TZID=Europe/Berlin:20261012T{time}\n\
                     DTSTART;TZID=Europe/Berlin:20261012T200000\n\
                     DTEND;TZID=Europe/Berlin:20261012T210000\nEND:VEVENT\n"
                )
            })
            .collect();
        ics(&format!(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\n\
             DTSTART;TZID=Europe/Berlin:20261005T180000\n\
             DTEND;TZID=Europe/Berlin:20261005T190000\n\
             RRULE:FREQ=WEEKLY;COUNT=3\n{rest}END:VEVENT\n{exceptions}"
        ))
    }

    /// The same made all-day, with one Exception on 12 October.
    fn weekly_all_day() -> Vec<u8> {
        ics(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART;VALUE=DATE:20261005\n\
             DTEND;VALUE=DATE:20261006\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga outside\n\
             RECURRENCE-ID;VALUE=DATE:20261012\nDTSTART;VALUE=DATE:20261012\n\
             DTEND;VALUE=DATE:20261013\nEND:VEVENT\n",
        )
    }

    /// Each current Entry Version: its Event Entry, recurrence ID, title and
    /// start.
    fn current(harness: &Harness) -> Vec<String> {
        harness.read_local_store(
            "SELECT concat_ws(' ', event_entry, coalesce(recurrence_id, '-'), title, start_at) \
             FROM current_entry_version ORDER BY event_entry",
        )
    }

    const AT_8: (&str, &str) = ("080000", "Yoga outside");
    const AT_18: (&str, &str) = ("180000", "Yoga in the hall");

    /// Boxes 5 and 6 of ticket 277: the Exception at 08:00 alone, then
    /// beside one at 18:00, the start the all-day date stands for.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_as_before_an_import_that_made_its_series_all_day() {
        for exceptions in [&[AT_8][..], &[AT_8, AT_18]] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = calendar(&core, "Home");
            let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
            import(weekly("", exceptions));
            let before = current(&harness);
            assert_eq!(before.len(), 1 + exceptions.len(), "{before:?}");
            assert!(
                before[1].contains("2026-10-12T08:00:00[Europe/Berlin]"),
                "{before:?}"
            );
            import(weekly_all_day());
            let all_day = current(&harness);
            assert_eq!(all_day.len(), 2, "{all_day:?}");

            ctrl_z(&core);
            assert_eq!(current(&harness), before);

            redo(&core);
            assert_eq!(current(&harness), all_day);
        }
    }

    /// Box 7 of ticket 277: the same through an Incoming Sync.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_as_before_an_incoming_sync_that_made_its_series_all_day() {
        for exceptions in [&[AT_8][..], &[AT_8, AT_18]] {
            let synced = OnServer::with(&[("yoga", weekly("", exceptions))]).writable();
            let before = current(&synced.harness);
            assert_eq!(before.len(), 1 + exceptions.len(), "{before:?}");
            (synced.radicale).put_event(&synced.user, &synced.url, "yoga", weekly_all_day());
            (synced.core)
                .sync_account(synced.account, StartedBy::FreeCal)
                .unwrap();
            let all_day = current(&synced.harness);
            assert_eq!(all_day.len(), 2, "{all_day:?}");

            undo(&synced.core, newest(&synced.harness));
            assert_eq!(current(&synced.harness), before);

            redo(&synced.core);
            assert_eq!(current(&synced.harness), all_day);
        }
    }

    /// "Yoga", weekly from 11 October 2026, its start and its Exceptions
    /// `exceptions` written with `zone`: each Exception the date or time of
    /// its recurrence ID, with its parameters, and its title. Their own times
    /// are the same whatever the zone.
    fn around_the_clock_change(start: Option<&str>, exceptions: &[(&str, &str)]) -> Vec<u8> {
        let series = start.map_or_else(String::new, |start| {
            format!(
                "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART{start}\nDURATION:PT1H\n\
                 RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n"
            )
        });
        let exceptions: String = exceptions
            .iter()
            .map(|(recurrence_id, title)| {
                format!(
                    "BEGIN:VEVENT\nUID:yoga\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
                     DTSTART:20261026T100000Z\nDTEND:20261026T110000Z\nEND:VEVENT\n"
                )
            })
            .collect();
        ics(&format!("{series}{exceptions}"))
    }

    /// Found in the review of ticket 277: an Undo takes the recurrence ID it
    /// gives back from the Entry Version that has it, as the form can't be
    /// computed back (ADR 0022): not in the hour a clock change repeats, nor
    /// for a date or a floating time stored without a Recurring Event. That
    /// holds where the Exception's other fields never changed.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn has_its_stored_recurrence_id_again_where_the_form_cant_be_computed_back() {
        const UTC: Option<&str> = Some(":20261011T013000Z");
        const BERLIN: &str = ";TZID=Europe/Berlin:20261011T";
        for (start, recurrence_id, stored, berlin) in [
            (
                UTC,
                ":20261025T013000Z",
                "2026-10-25T01:30:00[UTC]",
                "023000",
            ),
            (None, ";VALUE=DATE:20261025", "2026-10-25", "180000"),
            (None, ":20261025T180000", "2026-10-25T18:00:00", "180000"),
        ] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = calendar(&core, "Home");
            let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
            import(around_the_clock_change(
                start,
                &[(recurrence_id, "Yoga outside")],
            ));
            let before = current(&harness);
            assert!(
                before.last().unwrap().contains(&format!(" {stored} ")),
                "{before:?}"
            );
            import(around_the_clock_change(
                Some(&format!("{BERLIN}{berlin}")),
                &[(
                    &format!(";TZID=Europe/Berlin:20261025T{berlin}"),
                    "Yoga outside",
                )],
            ));
            let in_berlin = current(&harness);
            assert!(in_berlin[0] != before[0] && in_berlin.len() == 2);

            ctrl_z(&core);
            assert_eq!(current(&harness), before);

            redo(&core);
            assert_eq!(current(&harness), in_berlin);
        }
    }

    /// Found in the review of ticket 277: two Exceptions in the hour a clock
    /// change repeats have one form in the zone with the change. Both are
    /// valid, so the Undo restores both, and doesn't stop FreeCal.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_as_before_beside_another_in_the_hour_a_clock_change_repeats() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
        import(around_the_clock_change(
            Some(":20261011T003000Z"),
            &[
                (":20261025T003000Z", "Yoga outside"),
                (":20261025T013000Z", "Yoga in the hall"),
            ],
        ));
        let before = current(&harness);
        assert_eq!(before.len(), 3, "{before:?}");
        import(around_the_clock_change(
            Some(";TZID=Europe/Berlin:20261011T023000"),
            &[(";TZID=Europe/Berlin:20261025T023000", "Yoga outside")],
        ));
        let in_berlin = current(&harness);
        assert_eq!(in_berlin.len(), 2, "{in_berlin:?}");

        ctrl_z(&core);
        assert_eq!(current(&harness), before);

        redo(&core);
        assert_eq!(current(&harness), in_berlin);
    }

    /// Found in the review of ticket 277: the question names the later
    /// changes by comparing the states between too, of which a timed one may
    /// have two Exceptions on a day where all that is compared is all-day.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_asked_about_where_a_state_between_had_two_on_its_day() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
        let all_day = |title: &str| {
            let file = String::from_utf8(weekly_all_day()).unwrap();
            file.replace("Yoga outside", title).into_bytes()
        };
        import(all_day("Yoga outside"));
        let before = current(&harness);
        import(all_day("Yoga inside"));
        let edit = newest(&harness);
        import(weekly("", &[AT_8, AT_18]));
        import(all_day("Yoga in the garden"));

        let asked = asks(core.undo_snapshot(edit, None, None).unwrap());
        let LeftOutReason::Conflict { later_changes } = &asked.left_out[0].reason else {
            panic!("a Conflict: {asked:?}");
        };
        assert!(!later_changes.is_empty());

        let all = Some(UndoAnswer::AllOverTheLaterChanges);
        undone(core.undo_snapshot(edit, None, all).unwrap());
        assert_eq!(current(&harness), before);
    }

    /// The file `yoga`, with a Dentist titled `dentist` in it.
    fn with_dentist(yoga: &[u8], dentist: &str) -> Vec<u8> {
        let yoga = String::from_utf8(yoga.to_vec()).unwrap();
        let dentist = format!(
            "BEGIN:VEVENT\r\nUID:dentist\r\nSUMMARY:{dentist}\r\n\
             DTSTART:20261006T080000Z\r\nDTEND:20261006T090000Z\r\nEND:VEVENT\r\n"
        );
        let (events, end) = yoga.split_at(yoga.find("END:VCALENDAR").unwrap());
        format!("{events}{dentist}{end}").into_bytes()
    }

    /// Box 8 of ticket 277: the Undo of a deletion asks where another
    /// Exception has the Occurrence by now, also one with the same content, and
    /// either answer works.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn isnt_put_beside_another_on_its_occurrence_without_asking() {
        for again in ["Yoga in the hall", "Yoga outside"] {
            for answer in [UndoAnswer::TheOthers, UndoAnswer::AllOverTheLaterChanges] {
                let harness = Harness::new();
                let core = harness.open_without_starting_calendars();
                let home = calendar(&core, "Home");
                let import = |yoga: Vec<u8>, dentist: &str| {
                    let file = with_dentist(&yoga, dentist);
                    support::import(&core, home.id, file, ExistingEvents::Update);
                };
                let excluded = "EXDATE;TZID=Europe/Berlin:20261012T180000\n";
                import(weekly("", &[("180000", "Yoga outside")]), "Dentist");
                let before = current(&harness);
                import(weekly(excluded, &[]), "Doctor");
                let deletion = newest(&harness);
                import(weekly("", &[("180000", again)]), "Doctor");
                let now = current(&harness);
                assert_eq!(now.len(), 3);
                assert_ne!(now[2], before[2], "another Event Entry");

                let asked = asks(core.undo_snapshot(deletion, None, None).unwrap());
                let [left_out] = asked.left_out.as_slice() else {
                    panic!("one Event is left out: {asked:?}");
                };
                assert_eq!((left_out.uid.as_str(), asked.others), ("yoga", 1));
                let LeftOutReason::Conflict { later_changes } = &left_out.reason else {
                    panic!("a Conflict: {asked:?}");
                };
                assert!(!later_changes.is_empty());
                assert_eq!(current(&harness), now, "asking writes nothing");

                undone(core.undo_snapshot(deletion, None, Some(answer)).unwrap());
                let left = current(&harness);
                let dentist = |rows: &[String]| {
                    let row = rows.iter().find(|row| row.contains(" - D"));
                    row.unwrap().clone()
                };
                assert_eq!(dentist(&left), dentist(&before));
                let yoga = |rows: &[String]| {
                    let rows = rows.iter().filter(|row| !row.contains(" - D"));
                    rows.cloned().collect::<Vec<_>>()
                };
                let expected = match answer {
                    UndoAnswer::TheOthers => &now,
                    UndoAnswer::AllOverTheLaterChanges => &before,
                };
                assert_eq!(yoga(&left), yoga(expected));
            }
        }
    }

    /// The all-day form has one Exception a day: an Undo back to it asks where
    /// the day has another by now, rather than leave two of one recurrence ID.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn isnt_put_beside_another_of_its_day_where_the_series_is_all_day_again() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
        import(weekly_all_day());
        let before = current(&harness);
        import(weekly("", &[AT_18]));
        let timed = newest(&harness);
        import(weekly("", &[AT_8, AT_18]));
        assert_eq!(current(&harness).len(), 3);

        let asked = asks(core.undo_snapshot(timed, None, None).unwrap());
        assert!(
            matches!(asked.left_out[0].reason, LeftOutReason::Conflict { .. }),
            "{asked:?}"
        );

        let all = Some(UndoAnswer::AllOverTheLaterChanges);
        undone(core.undo_snapshot(timed, None, all).unwrap());
        assert_eq!(current(&harness), before);
    }

    /// The Event Comparison pairs by Occurrence, so it would combine the
    /// edit taken back with the content of the Exception made again, another
    /// Event Entry.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn isnt_combined_with_one_made_again_on_its_occurrence() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let import = |file| support::import(&core, home.id, file, ExistingEvents::Update);
        import(weekly("", &[("180000", "Yoga outside")]));
        let before = current(&harness);
        import(weekly("", &[("180000", "Yoga in the hall")]));
        let edit = newest(&harness);
        import(weekly("EXDATE;TZID=Europe/Berlin:20261012T180000\n", &[]));
        let again = String::from_utf8(weekly("", &[("180000", "Yoga in the hall")])).unwrap();
        import(
            again
                .replace("hall\r\n", "hall\r\nLOCATION:Park\r\n")
                .into_bytes(),
        );
        assert_eq!(on(&core, "2026-10-12").title, "Yoga in the hall");
        let now = current(&harness);

        let asked = asks(core.undo_snapshot(edit, None, None).unwrap());
        assert!(
            matches!(asked.left_out[0].reason, LeftOutReason::Conflict { .. }),
            "{asked:?}"
        );
        assert_eq!(current(&harness), now);

        let all = Some(UndoAnswer::AllOverTheLaterChanges);
        undone(core.undo_snapshot(edit, None, all).unwrap());
        assert_eq!(current(&harness), before);
    }

    /// The states of `yoga` that `is_as_before_between_every_two_states`
    /// walks, each named, with its file: for each start, a weekly series of
    /// 4 with no Exception, the first, the second or both, and the same
    /// Exceptions without their series. The two in UTC are in the hour
    /// Berlin's clock change repeats; every Exception has the same times,
    /// so that only recurrence IDs differ.
    fn states() -> Vec<(String, Vec<u8>)> {
        const BERLIN: &str = ";TZID=Europe/Berlin:2026";
        let starts = [
            (
                "UTC",
                ":20261011T003000Z",
                "PT1H",
                [":20261025T003000Z", ":20261025T013000Z"],
            ),
            (
                "Berlin",
                &format!("{BERLIN}1011T023000"),
                "PT1H",
                [
                    &format!("{BERLIN}1025T023000"),
                    &format!("{BERLIN}1025T180000"),
                ],
            ),
            (
                "floating",
                ":20261011T023000",
                "PT1H",
                [":20261025T023000", ":20261025T180000"],
            ),
            (
                "all-day",
                ";VALUE=DATE:20261011",
                "P1D",
                [";VALUE=DATE:20261025", ";VALUE=DATE:20261018"],
            ),
        ];
        let subsets: [&[usize]; 4] = [&[], &[0], &[1], &[0, 1]];
        let mut states = Vec::new();
        for (zone, start, duration, recurrence_ids) in starts {
            for with_series in [true, false] {
                for &subset in &subsets[usize::from(!with_series)..] {
                    let series = with_series.then(|| {
                        format!(
                            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART{start}\n\
                             DURATION:{duration}\nRRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n"
                        )
                    });
                    let exceptions: String = (subset.iter())
                        .map(|&index| {
                            format!(
                                "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Exception {index}\n\
                                 RECURRENCE-ID{}\nDTSTART:20261026T100000Z\n\
                                 DTEND:20261026T110000Z\nEND:VEVENT\n",
                                recurrence_ids[index]
                            )
                        })
                        .collect();
                    let name = format!(
                        "{zone}, {}, Exceptions {subset:?}",
                        if with_series { "series" } else { "no series" }
                    );
                    let file = ics(&format!("{}{exceptions}", series.unwrap_or_default()));
                    states.push((name, file));
                }
            }
        }
        states
    }

    /// Each current Entry Version: its Event Entry, recurrence ID, title,
    /// start and zone.
    fn current_with_zone(harness: &Harness) -> Vec<String> {
        harness.read_local_store(
            "SELECT concat_ws(' ', event_entry, coalesce(recurrence_id, '-'), title, start_at, \
             coalesce(start_zone, '-')) FROM current_entry_version ORDER BY event_entry",
        )
    }

    /// Imports `first`, then `second` with "update", then Ctrl+Z and redo:
    /// what failed, if anything. A second import that changes nothing is
    /// passed over.
    fn undo_and_redo(first: &[u8], second: &[u8]) -> Result<(), String> {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let import = |file: &[u8], step: &str| {
            let file = ImportFile::new("events.ics", file.to_vec());
            let preview = (core.preview_import(&file, home.id))
                .map_err(|error| format!("the {step} preview: {error}"))?;
            (core.run_import(&preview, ExistingEvents::Update))
                .map_err(|error| format!("the {step} import: {error}"))
        };
        import(first, "first")?;
        let before = current_with_zone(&harness);
        import(second, "second")?;
        let after = current_with_zone(&harness);
        if after == before {
            return Ok(());
        }
        let undone = |reply: Result<Option<UndoReply>, CoreError>, step: &str| match reply {
            Ok(Some(UndoReply::Undone(_))) => Ok(()),
            other => Err(format!("{step}: {other:?}")),
        };
        undone(core.ctrl_z(), "Ctrl+Z")?;
        let undone_to = current_with_zone(&harness);
        if undone_to != before {
            return Err(format!("Ctrl+Z gives {undone_to:?}, not {before:?}"));
        }
        undone(core.redo(), "redo")?;
        let redone_to = current_with_zone(&harness);
        if redone_to != after {
            return Err(format!("redo gives {redone_to:?}, not {after:?}"));
        }
        Ok(())
    }

    /// Ticket 284: for every two states of a UID, Ctrl+Z after an import
    /// from the first to the second leaves the current Entry Versions as
    /// before it, and redo as after it. Every pair that fails is named, a
    /// panic too, as the Store Check's when the Local Store is dropped.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_as_before_between_every_two_states() {
        let states = states();
        let mut failures = Vec::new();
        for (first_name, first) in &states {
            for (second_name, second) in &states {
                let walked = std::panic::catch_unwind(|| undo_and_redo(first, second));
                let failure = match walked {
                    Ok(Ok(())) => continue,
                    Ok(Err(failure)) => failure,
                    Err(panic) => (panic.downcast_ref::<String>().cloned())
                        .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                        .unwrap_or_default(),
                };
                failures.push(format!("{first_name} → {second_name}: {failure}"));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} pairs fail:\n{}",
            failures.len(),
            states.len() * states.len(),
            failures.join("\n")
        );
    }
}

/// The Undo is a Snapshot in the Local Store like any other.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn ctrl_z_and_redo_go_on_across_a_restart() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    core.create_event(dentist(home.id)).unwrap();
    ctrl_z(&core);
    drop(core);

    let core = harness.open();
    redo(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
    drop(core);

    let core = harness.open();
    ctrl_z(&core);
    assert!(titles(&core, home.id).is_empty());
}

/// Each Ctrl+Z takes back the next older of the user's own Snapshots, not
/// the Undo before it; redo brings them back newest Undo first.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn ctrl_z_passes_over_undos() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    core.edit_event(
        &created.combined_event_key,
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();

    ctrl_z(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
    ctrl_z(&core);
    assert!(titles(&core, home.id).is_empty());
    assert!(core.ctrl_z().unwrap().is_none());

    redo(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
    redo(&core);
    assert_eq!(titles(&core, home.id), ["Doctor"]);
    assert!(core.redo().unwrap().is_none());
}

/// A change of the user's own ends redo.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn redo_ends_with_the_users_next_change() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    core.create_event(dentist(home.id)).unwrap();
    ctrl_z(&core);

    core.create_event(draft(
        home.id,
        "Lunch",
        timed("2026-10-06T12:00:00", "2026-10-06T13:00:00"),
    ))
    .unwrap();

    assert!(core.redo().unwrap().is_none());
}

/// The Undo writes Unsent Changes like any change, so that it is sent.
#[test]
#[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
fn an_undo_is_sent() {
    let on_server = OnServer::with(&[]).writable();
    let sync = || {
        on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();
    };
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    sync();
    assert_eq!(on_server.radicale.event_names(&on_server.url).len(), 1);

    ctrl_z(&on_server.core);
    assert_eq!(on_server.unsent(on_server.work), 1);
    sync();

    assert!(on_server.radicale.event_names(&on_server.url).is_empty());
}

mod an_incoming_sync_snapshot {
    use super::*;

    fn synced() -> OnServer {
        OnServer::with(&[(
            "standup",
            ics(&event(
                "standup",
                "DTSTART:20261006T070000Z",
                "DTEND:20261006T080000Z",
            )),
        )])
        .writable()
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_passed_over_by_ctrl_z() {
        let on_server = synced();
        let home = calendar(&on_server.core, "Home");
        on_server.core.create_event(dentist(home.id)).unwrap();
        ctrl_z(&on_server.core);

        assert!(on_server.core.ctrl_z().unwrap().is_none());
        assert_eq!(on_server.titles(), ["standup"]);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn can_be_taken_back() {
        let on_server = synced();
        let sync = newest(&on_server.harness);

        let undone = undo(&on_server.core, sync);

        assert_eq!(undone.named_change.origin, SnapshotOrigin::IncomingSync);
        assert!(on_server.titles().is_empty());
        assert_eq!(on_server.unsent(on_server.work), 1);
    }

    /// A zero-length Entry Version, the server's side of a Server Event
    /// Merge (ADR 0018), is in neither the state before the Snapshot nor
    /// the state after it: the Undo neither brings it back nor counts it as
    /// a second version of its Occurrence. Arranged, as the sync makes no
    /// Server Event Merge yet.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn leaves_out_its_zero_length_entry_versions() {
        let on_server = synced();
        let sync = newest(&on_server.harness);
        let columns = "event_entry, all_day, start_at, end_at, start_zone, end_zone, \
                       start_utc, end_utc, location, description, description_html, \
                       zone_pinned, rrule, exdates";
        on_server.harness.arrange_local_store(&format!(
            "INSERT INTO entry_version (title, \"begin\", \"end\", {columns}) \
             SELECT 'On the server', {0}, {0}, {columns} FROM entry_version",
            sync.0
        ));

        on_server.core.undo_snapshot(sync, None, None).unwrap();

        assert!(on_server.titles().is_empty());
    }
}

mod a_later_change {
    use super::*;

    /// The title goes back, the Location changed since stays.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn to_another_field_group_is_kept() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        let key = created.combined_event_key;
        core.edit_event(&key, draft(home.id, "Doctor", created.shown_times))
            .unwrap();
        let retitled = newest(&harness);
        core.edit_event(
            &key,
            freecal_core::EventDraft {
                location: "Room 2".to_owned(),
                ..draft(home.id, "Doctor", created.shown_times)
            },
        )
        .unwrap();

        core.undo_snapshot(retitled, None, None).unwrap();

        let event = core
            .event(&on(&core, "2026-10-05").combined_event_key)
            .unwrap();
        assert_eq!(event.title, "Dentist");
        assert_eq!(event.location.text, "Room 2");
    }
}

mod refused {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_snapshot_taken_back_already() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();
        let created = newest(&harness);
        core.undo_snapshot(created, None, None).unwrap();

        assert!(matches!(
            core.undo_snapshot(created, None, None),
            Err(CoreError::SnapshotTakenBack(id)) if id == created
        ));
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn a_snapshot_not_kept() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();

        assert!(matches!(
            core.undo_snapshot(SnapshotId(99), None, None),
            Err(CoreError::SnapshotNotFound(SnapshotId(99)))
        ));
    }

    /// The Event it created was deleted since: nothing is left to take
    /// back, and no Snapshot is written.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn an_undo_that_changes_nothing() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        let creation = newest(&harness);
        core.delete_event(&created.combined_event_key).unwrap();
        let deletion = newest(&harness);

        assert!(matches!(
            core.undo_snapshot(creation, None, None),
            Err(CoreError::UndoChangesNothing(id)) if id == creation
        ));
        assert_eq!(newest(&harness), deletion);
    }
}

/// Imports the Events "a" (5 October) and "b" (6 October) into `calendar`,
/// giving the import's Snapshot.
fn import_a_and_b(harness: &Harness, core: &Core, calendar: CalendarId) -> SnapshotId {
    let import = core
        .preview_import(
            &ImportFile::new(
                "events.ics",
                ics(&format!(
                    "{}{}",
                    event("a", "DTSTART:20261005T070000Z", "DTEND:20261005T080000Z"),
                    event("b", "DTSTART:20261006T070000Z", "DTEND:20261006T080000Z")
                )),
            ),
            calendar,
        )
        .unwrap();
    core.run_import(&import, ExistingEvents::Update).unwrap();
    newest(harness)
}

/// The key of the Event of the UID `uid` in `calendar` that isn't an
/// Exception, as an Undo names one it leaves out.
fn key_of(core: &Core, calendar: CalendarId, date: &str) -> CombinedEventKey {
    let occurrence = on(core, date);
    let event = core.event(&occurrence.combined_event_key).unwrap();
    assert_eq!(event.calendar_id, calendar);
    occurrence.combined_event_key
}

/// The UID of the Entry Versions the Snapshot `snapshot` began, all of one UID.
fn uid_begun_by(harness: &Harness, snapshot: SnapshotId) -> String {
    let uids = harness.read_local_store::<String>(&format!(
        "SELECT DISTINCT uid FROM entry_version JOIN event_entry ON event_entry.id = entry_version.event_entry WHERE \"begin\" = {}",
        snapshot.0
    ));
    assert_eq!(uids.len(), 1);
    uids[0].clone()
}

/// The newest Snapshot's record of being made over a later change.
fn newest_undo_over_later_change(harness: &Harness) -> i64 {
    harness.read_local_store::<i64>(
        "SELECT undo_over_later_change FROM snapshot ORDER BY id DESC LIMIT 1",
    )[0]
}

/// ADR 0020, "Asking first": an Event changed since in the same Field
/// Group is left out, nothing written until answered.
mod asking_first {
    use super::*;

    /// ADR 0022: a change of the Recurring Event's time zone gives its
    /// Exceptions their recurrence IDs in the new zone; an Undo of an
    /// earlier change to one of them finds that as a later change. (The
    /// window keeps a timed Event's zone; a change of zone comes from a file
    /// or a server.)
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn of_a_change_to_an_exception_finds_its_recurring_events_later_change_of_zone() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let id = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
        let second = on(&core, "2026-10-12");
        core.edit_occurrence(
            &id,
            support::rid(&second),
            crate::support::choice(Scope::This, false),
            EventDraft {
                title: "Yoga outside".into(),
                shown_times: second.shown_times,
                ..yoga_draft(home.id, RepeatEnd::Count { count: 3 })
            },
        )
        .unwrap();
        let renamed = newest(&harness);
        support::import(
            &core,
            home.id,
            ics(&format!(
                "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:Yoga\n\
                 DTSTART:20261005T160000Z\nDTEND:20261005T170000Z\n\
                 RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:{uid}\nSUMMARY:Yoga outside\n\
                 RECURRENCE-ID:20261012T160000Z\n\
                 DTSTART:20261012T160000Z\nDTEND:20261012T170000Z\nEND:VEVENT\n",
                uid = uid_begun_by(&harness, renamed)
            )),
            ExistingEvents::Update,
        );
        let in_utc = newest(&harness);
        let outside = on(&core, "2026-10-12");
        assert_eq!(outside.title, "Yoga outside");
        assert_eq!(
            outside.recurrence_id,
            Some(recurrence_id("2026-10-12T16:00:00[UTC]"))
        );

        let asked = asks(core.undo_snapshot(renamed, None, None).unwrap());

        let [left_out] = asked.left_out.as_slice() else {
            panic!("one Exception left out: {asked:?}");
        };
        let LeftOutReason::Conflict { later_changes } = &left_out.reason else {
            panic!("a Conflict: {asked:?}");
        };
        assert!(
            later_changes.iter().all(|later| later.snapshot == in_utc),
            "{asked:?}"
        );
        assert_eq!(on(&core, "2026-10-12").title, "Yoga outside");
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn leaves_out_an_event_changed_later_then_takes_back_the_rest_then_all() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let imported = import_a_and_b(&harness, &core, home.id);
        let a = on(&core, "2026-10-05");
        core.edit_event(
            &a.combined_event_key,
            draft(home.id, "Renamed", a.shown_times),
        )
        .unwrap();
        let renamed = newest(&harness);
        let a = key_of(&core, home.id, "2026-10-05");

        let asked = asks(core.undo_snapshot(imported, None, None).unwrap());
        assert_eq!(
            asked,
            AsksFirst {
                taken_back: imported,
                named_change: NamedChange {
                    origin: SnapshotOrigin::Import,
                    made_at: "2026-10-03T10:00:00Z".parse().unwrap(),
                },
                title: None,
                uid: None,
                left_out: vec![LeftOut {
                    key: a.clone(),
                    calendar: home.id,
                    uid: uid_begun_by(&harness, renamed),
                    title: "Renamed".to_owned(),
                    reason: LeftOutReason::Conflict {
                        later_changes: vec![LaterChange {
                            key: a.clone(),
                            snapshot: renamed,
                            origin: SnapshotOrigin::UserAction {
                                action: UserAction::Edited,
                            },
                            replaced: false,
                        }],
                    },
                }],
                others: 1,
            }
        );
        assert_eq!(newest(&harness), renamed);
        assert_eq!(titles(&core, home.id), ["Renamed", "b"]);

        undone(
            core.undo_snapshot(imported, None, Some(UndoAnswer::TheOthers))
                .unwrap(),
        );
        assert_eq!(titles(&core, home.id), ["Renamed"]);
        assert_eq!(newest_undo_over_later_change(&harness), 0);

        // What it left out stays in effect: asked about again, alone.
        let asked = asks(core.undo_snapshot(imported, None, None).unwrap());
        assert_eq!(asked.left_out.len(), 1);
        assert_eq!(asked.others, 0);

        undone(
            core.undo_snapshot(imported, None, Some(UndoAnswer::AllOverTheLaterChanges))
                .unwrap(),
        );
        assert!(titles(&core, home.id).is_empty());
        assert_eq!(newest_undo_over_later_change(&harness), 1);
        assert!(matches!(
            core.undo_snapshot(imported, None, None),
            Err(CoreError::SnapshotTakenBack(id)) if id == imported
        ));
    }

    /// Ctrl+Z asks as an Undo from the Calendar History does.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn from_ctrl_z() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        let creation = newest(&harness);
        // The edit, a Snapshot of the server's, isn't the user's own.
        harness.arrange_local_store(&format!(
            "UPDATE snapshot SET origin = 'incoming_sync', user_action = NULL WHERE id = {}",
            core.edit_event(
                &created.combined_event_key,
                draft(home.id, "Doctor", created.shown_times),
            )
            .map(|_| newest(&harness).0)
            .unwrap()
        ));

        let asked = asks(core.ctrl_z().unwrap().unwrap());
        assert_eq!(asked.taken_back, creation);
        assert_eq!(titles(&core, home.id), ["Doctor"]);
    }

    /// An Event in a Calendar marked read-only is left out, naming it.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn in_a_calendar_marked_read_only() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();
        let created = newest(&harness);
        core.set_calendar_read_only(home.id, true).unwrap();

        let asked = asks(core.undo_snapshot(created, None, None).unwrap());
        assert_eq!(
            asked.left_out,
            [LeftOut {
                key: key_of(&core, home.id, "2026-10-05"),
                calendar: home.id,
                uid: uid_begun_by(&harness, created),
                title: "Dentist".to_owned(),
                reason: LeftOutReason::ReadOnly,
            }]
        );
        assert_eq!(asked.others, 0);
        assert!(matches!(
            core.undo_snapshot(created, None, Some(UndoAnswer::TheOthers)),
            Err(CoreError::UndoChangesNothing(id)) if id == created
        ));
        assert_eq!(titles(&core, home.id), ["Dentist"]);
    }
}

/// ADR 0020, "A move with one side that can't be written".
mod a_move_with_one_side_unwritable {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn into_a_read_only_calendar_is_restored_in_its_origin_only() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, moved) = moved(&harness, &core);
        core.set_calendar_read_only(work, true).unwrap();

        let asked = asks(core.undo_snapshot(moved, None, None).unwrap());
        assert_eq!(asked.left_out.len(), 1);
        assert_eq!(
            asked.left_out[0].reason,
            LeftOutReason::MoveSide {
                other_side: Unwritable::ReadOnly { calendar: work },
                then: MoveSideTakenBack::RestoredInOrigin,
            }
        );
        assert_eq!(asked.others, 1);

        undone(
            core.undo_snapshot(moved, None, Some(UndoAnswer::TheOthers))
                .unwrap(),
        );
        assert_eq!(titles(&core, home), ["Dentist"]);
        assert_eq!(titles(&core, work), ["Dentist"]);
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn whose_origin_was_removed_is_reported_as_a_move() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, moved) = moved(&harness, &core);
        core.delete_calendar(home).unwrap();

        let asked = asks(core.undo_snapshot(moved, None, None).unwrap());
        assert_eq!(
            asked.left_out,
            [LeftOut {
                key: key_of(&core, work, "2026-10-05"),
                calendar: work,
                uid: uid_begun_by(&harness, moved),
                title: "Dentist".to_owned(),
                reason: LeftOutReason::MoveSide {
                    other_side: Unwritable::Removed,
                    then: MoveSideTakenBack::DeletedFromTarget,
                },
            }]
        );

        undone(
            core.undo_snapshot(moved, None, Some(UndoAnswer::TheOthers))
                .unwrap(),
        );
        assert!(titles(&core, work).is_empty());
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn whose_target_was_removed_is_reported_as_a_move() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, moved) = moved(&harness, &core);
        core.delete_calendar(work).unwrap();

        let asked = asks(core.undo_snapshot(moved, None, None).unwrap());
        assert_eq!(asked.left_out.len(), 1);
        assert_eq!(
            asked.left_out[0].reason,
            LeftOutReason::MoveSide {
                other_side: Unwritable::Removed,
                then: MoveSideTakenBack::RestoredInOrigin,
            }
        );

        undone(
            core.undo_snapshot(moved, None, Some(UndoAnswer::TheOthers))
                .unwrap(),
        );
        assert_eq!(titles(&core, home), ["Dentist"]);
    }

    /// The redo of an Undo that restored a move's origin only, its target
    /// read-only, names no side as removed: the move's sides are read from
    /// the move, not from the Undo, which changed one Calendar.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn the_redo_of_its_undo_in_the_origin_only_takes_that_back() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, moved) = moved(&harness, &core);
        core.set_calendar_read_only(work, true).unwrap();
        let undo = undone(
            core.undo_snapshot(moved, None, Some(UndoAnswer::TheOthers))
                .unwrap(),
        )
        .undo;

        assert_eq!(
            undone(core.undo_snapshot(undo, None, None).unwrap()).taken_back,
            undo
        );
        assert!(titles(&core, home).is_empty());
        assert_eq!(titles(&core, work), ["Dentist"]);
    }

    /// The redo of a move's Undo is a move too.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn an_undo_of_one_is_reported_as_a_move() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let (home, work, _) = moved(&harness, &core);
        let undo = ctrl_z(&core).undo;
        core.delete_calendar(work).unwrap();

        let asked = asks(core.undo_snapshot(undo, None, None).unwrap());
        assert_eq!(
            asked.left_out,
            [LeftOut {
                key: key_of(&core, home, "2026-10-05"),
                calendar: home,
                uid: uid_begun_by(&harness, undo),
                title: "Dentist".to_owned(),
                reason: LeftOutReason::MoveSide {
                    other_side: Unwritable::Removed,
                    then: MoveSideTakenBack::DeletedFromTarget,
                },
            }]
        );
    }
}

/// ADR 0020, "Limited to one Event".
mod limited_to_one_uid {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn takes_back_that_event_of_an_import_and_ctrl_z_the_rest() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let imported = import_a_and_b(&harness, &core, home.id);

        undone(core.undo_snapshot(imported, Some("a"), None).unwrap());
        assert_eq!(titles(&core, home.id), ["b"]);

        assert_eq!(ctrl_z(&core).taken_back, imported);
        assert!(titles(&core, home.id).is_empty());
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn takes_back_a_move_in_both_calendars() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.create_event(draft(home.id, "Lunch", created.shown_times))
            .unwrap();
        core.edit_event(
            &created.combined_event_key,
            draft(work.id, "Dentist", created.shown_times),
        )
        .unwrap();
        let moved = newest(&harness);
        let uid = harness.read_local_store::<String>(&format!(
            "SELECT uid FROM entry_version JOIN event_entry ON event_entry.id = entry_version.event_entry WHERE \"begin\" = {}",
            moved.0
        ))[0]
            .clone();

        undone(core.undo_snapshot(moved, Some(&uid), None).unwrap());

        assert_eq!(titles(&core, home.id), ["Lunch", "Dentist"]);
        assert!(titles(&core, work.id).is_empty());
    }

    /// A move into a Calendar holding its UID gives the Event a new one
    /// there; limited to either UID, the Undo takes back both sides, as a
    /// move is one Event (ADR 0020, "Limited to one Event").
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn takes_back_both_sides_of_a_move_that_gave_a_new_uid() {
        for limited_to_the_new_uid in [false, true] {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let home = calendar(&core, "Home");
            let work = calendar(&core, "Work");
            import_a_and_b(&harness, &core, home.id);
            import_a_and_b(&harness, &core, work.id);
            let a_at_home = core
                .occurrences(date("2026-10-05"), date("2026-10-06"))
                .unwrap()
                .into_iter()
                .find(|occurrence| occurrence.calendar_id == home.id)
                .unwrap();
            core.edit_event(
                &a_at_home.combined_event_key,
                draft(work.id, "a", a_at_home.shown_times),
            )
            .unwrap();
            let moved = newest(&harness);
            let new_uid = harness.read_local_store::<String>(&format!(
                "SELECT uid FROM entry_version JOIN event_entry ON event_entry.id = entry_version.event_entry WHERE \"begin\" = {} AND calendar_id = {}",
                moved.0, work.id.0
            ))[0]
                .clone();
            assert_ne!(new_uid, "a");
            let uid = if limited_to_the_new_uid {
                &new_uid
            } else {
                "a"
            };

            undone(core.undo_snapshot(moved, Some(uid), None).unwrap());

            assert_eq!(titles(&core, home.id), ["a", "b"], "limited to {uid}");
            assert_eq!(titles(&core, work.id), ["a", "b"], "limited to {uid}");
        }
    }

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn is_refused_for_a_uid_the_snapshot_didnt_change() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let imported = import_a_and_b(&harness, &core, home.id);

        assert!(matches!(
            core.undo_snapshot(imported, Some("c"), None),
            Err(CoreError::UndoUidNotChanged(id)) if id == imported
        ));
    }
}

/// ADR 0020, "Ctrl+Z" and "Redo": passing over what can't be taken back.
mod passing_over {
    use super::*;

    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn ctrl_z_passes_over_a_snapshot_only_in_a_read_only_calendar_until_the_mark_goes() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        core.create_event(dentist(home.id)).unwrap();
        let in_home = newest(&harness);
        core.create_event(dentist(work.id)).unwrap();
        let in_work = newest(&harness);
        core.set_calendar_read_only(work.id, true).unwrap();

        assert_eq!(ctrl_z(&core).taken_back, in_home);
        assert!(core.ctrl_z().unwrap().is_none());

        core.set_calendar_read_only(work.id, false).unwrap();
        assert_eq!(ctrl_z(&core).taken_back, in_work);
    }

    /// The server deleted the Event the newest Snapshot created, so its
    /// Undo would change nothing: Ctrl+Z takes back the change before.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn ctrl_z_passes_over_a_creation_deleted_on_the_server_since() {
        let on_server = OnServer::with(&[]).writable();
        let core = &on_server.core;
        let home = calendar(core, "Home");
        core.create_event(draft(home.id, "Lunch", dentist(home.id).shown_times))
            .unwrap();
        let lunch = newest(&on_server.harness);
        core.create_event(dentist(on_server.work)).unwrap();
        core.sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();
        let [name] = &on_server.radicale.event_names(&on_server.url)[..] else {
            panic!("the Dentist on the server");
        };
        on_server
            .radicale
            .delete_event(&on_server.user, &on_server.url, name);
        core.sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();
        assert!(on_server.titles().is_empty());

        assert_eq!(ctrl_z(core).taken_back, lunch);
        assert!(titles(core, home.id).is_empty());
    }

    /// The server made the change an Undo took back again, so its redo
    /// would change nothing: redo takes back the Undo before. The undo and
    /// the redo of the rename reach the server.
    #[test]
    #[ignore = "until ticket 275: Undo, redo and An Event's History read the Version Spans"]
    fn redo_passes_over_an_undo_whose_redo_the_server_made_since() {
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
        let sync = || {
            core.sync_account(on_server.account, StartedBy::FreeCal)
                .unwrap();
        };
        let home = calendar(core, "Home");
        let standup = on_server.event("standup");
        core.edit_event(
            &standup.combined_event_key,
            draft(on_server.work, "Retro", standup.shown_times),
        )
        .unwrap();
        core.create_event(dentist(home.id)).unwrap();
        let dentist_back = ctrl_z(core).undo;
        ctrl_z(core);
        sync();
        assert!(
            on_server
                .radicale
                .get_event(&on_server.user, &on_server.url, "standup")
                .1
                .contains("SUMMARY:standup")
        );
        let retro = event(
            "standup",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )
        .replace("SUMMARY:standup", "SUMMARY:Retro");
        on_server
            .radicale
            .put_event(&on_server.user, &on_server.url, "standup", ics(&retro));
        sync();
        assert_eq!(on_server.titles(), ["Retro"]);

        assert_eq!(redo(core).taken_back, dentist_back);
        assert_eq!(titles(core, home.id), ["Dentist"]);
    }
}
