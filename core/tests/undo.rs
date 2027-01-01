//! Undo and redo (ADRs 0020 and 0027): each is a Snapshot that takes back an
//! earlier one, a step, whole, and records it; Ctrl+Z takes back the newest
//! change of the user's own or redo not taken back yet, redo the newest
//! Undo. A step with an Event the server changed since, or a Calendar
//! FreeCal can't write, is blocked.

mod support;

use support::reference;

use freecal_core::{
    BlockedReason, CalendarId, ChangedIn, Core, CoreError, EventDraft, EventEntryId,
    ExistingEvents, ImportFile, NamedChange, OccurrenceKind, RepeatEnd, Scope, ScopeChoice, Signal,
    SnapshotId, SnapshotOrigin, StartedBy, UndoReply, UserAction,
};
use support::{
    Harness, OnServer, blocked, calendar, choice, ctrl_z, date, dentist, details, draft,
    drop_snapshot, event, ics, newest_snapshot as newest, on, redo, start_text, timed, titles,
    yoga, yoga_draft,
};

/// Home and Work, the Dentist moved from Home to Work; the move's
/// Snapshot.
fn moved(harness: &Harness, core: &Core) -> (CalendarId, CalendarId, SnapshotId) {
    let home = calendar(core, "Home");
    let work = calendar(core, "Work");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(core, created);
    core.edit_event(
        &reference(core, created.reference.identity.event),
        draft(work.id, "Dentist", created.shown_times),
    )
    .unwrap();
    (home.id, work.id, newest(harness))
}

/// Each kind of user action, Ctrl+Z, then redo.
mod each_kind_of_change {
    use super::*;

    #[test]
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
    fn an_edit() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        let created = details(&core, created);
        core.edit_event(
            &reference(&core, created.reference.identity.event),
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
    fn a_reschedule() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.reschedule_event(
            &reference(&core, created),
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
    fn a_deletion() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap();
        core.delete_event(&reference(&core, created)).unwrap();

        ctrl_z(&core);
        assert_eq!(titles(&core, home.id), ["Dentist"]);

        redo(&core);
        assert!(titles(&core, home.id).is_empty());
    }

    /// The move is taken back in both Calendars in one Undo.
    #[test]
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

/// Ctrl+Z and redo each send the Signal for every Calendar they change; a
/// blocked one sends none.
#[test]
fn an_undo_signals_the_calendars_it_changes() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let (home, work, _) = moved(&harness, &core);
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
    ctrl_z(&core);
    assert_eq!(received(), both);

    harness.signals.clear();
    redo(&core);
    assert_eq!(received(), both);

    core.set_calendar_read_only(work, true).unwrap();
    harness.signals.clear();
    blocked(core.ctrl_z().unwrap());
    assert!(received().is_empty());
}

/// What an Undo and a redo report for their toasts: when the Snapshot
/// taken back was made, the title its Events share, and how many Events
/// each Calendar had changed.
mod what_it_reports {
    use super::*;

    #[test]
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
    fn for_a_redo_the_change_it_brings_back() {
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
        assert_eq!(ctrl_z(&core).named_change, the_move);
    }

    #[test]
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
}

/// A Version Span whose Snapshot was dropped (ADR 0023, "Keeping and
/// dropping") began before every Snapshot kept: its Entry Version is the
/// one an Undo of a later change brings back.
#[test]
fn an_undo_brings_back_a_version_whose_snapshot_was_dropped() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    let creation = newest(&harness);
    core.edit_event(
        &reference(&core, created.reference.identity.event),
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();
    drop(core);
    drop_snapshot(&harness, creation);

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
    /// Event Entry, under its ID, with no new one.
    #[track_caller]
    fn assert_kept(harness: &Harness, core: &Core, date: &str, delete: impl FnOnce(&EventEntryId)) {
        let key = on(core, date).reference.identity.event;
        let count = event_entries(harness);

        delete(&key);
        ctrl_z(core);
        assert_eq!(on(core, date).reference.identity.event, key);

        ctrl_z(core);
        redo(core);
        assert_eq!(on(core, date).reference.identity.event, key);
        assert_eq!(event_entries(harness), count);
    }

    #[test]
    fn of_a_single_event() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();

        assert_kept(&harness, &core, "2026-10-05", |key| {
            core.delete_event(&reference(&core, *key)).unwrap();
        });
    }

    #[test]
    fn of_a_recurring_event() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        yoga(&core, home.id, RepeatEnd::Count { count: 3 });

        assert_kept(&harness, &core, "2026-10-05", |key| {
            core.delete_event(&reference(&core, *key)).unwrap();
        });
    }

    /// Yoga in `home`, its Occurrence on 12 October an Exception, "Yoga
    /// outside"; the Recurring Event's ID.
    fn yoga_outside(core: &Core, home: CalendarId) -> EventEntryId {
        let yoga = yoga(core, home, RepeatEnd::Count { count: 3 });
        let second = on(core, "2026-10-12");
        core.edit_occurrence(
            &reference(core, &second.reference.identity),
            ScopeChoice::This,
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
    fn of_an_exception() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        yoga_outside(&core, home.id);
        let exception = on(&core, "2026-10-12");

        assert_kept(&harness, &core, "2026-10-12", |_| {
            core.delete_occurrence(&exception.reference).unwrap();
        });
    }

    /// ADR 0022: also where the Undo leaves the Exception's recurrence ID in
    /// another form than the Event Entry last had.
    #[test]
    fn of_an_exception_deleted_after_a_change_of_time_zone_taken_back_with_it() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        yoga_outside(&core, home.id);
        let in_berlin = on(&core, "2026-10-12").reference.identity.event;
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
        core.delete_occurrence(&on(&core, "2026-10-12").reference)
            .unwrap();
        let count = event_entries(&harness);

        ctrl_z(&core);
        ctrl_z(&core);

        assert_eq!(on(&core, "2026-10-12").title, "Yoga outside");
        assert_eq!(on(&core, "2026-10-12").reference.identity.event, in_berlin);
        assert_eq!(event_entries(&harness), count);
    }

    /// An Undo of a move ends the target's Event Entry and makes the
    /// origin's current again; its redo the reverse.
    #[test]
    fn of_both_sides_of_a_move() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let created = core.create_event(dentist(home.id)).unwrap();
        let created = details(&core, created);
        let in_home = created.reference.identity.event;
        core.edit_event(
            &reference(&core, in_home),
            draft(work.id, "Dentist", created.shown_times),
        )
        .unwrap();
        let in_work = on(&core, "2026-10-05").reference.identity.event;

        ctrl_z(&core);
        assert_eq!(on(&core, "2026-10-05").reference.identity.event, in_home);

        redo(&core);
        assert_eq!(on(&core, "2026-10-05").reference.identity.event, in_work);
        assert_eq!(event_entries(&harness), 2);
    }
}

/// Ticket 277: each Entry Version holds its own recurrence ID, and an
/// Exception deleted and made again is another Event Entry (ADR 0023), so an
/// Undo leaves each Event Entry exactly as it was and never combines two.
mod an_exceptions_event_entry {
    use std::sync::atomic::{AtomicUsize, Ordering};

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
        let undone = |reply: Result<UndoReply, CoreError>, step: &str| match reply {
            Ok(UndoReply::Undone(_)) => Ok(()),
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
    /// panic too, as the Store Check's when the Local Store is dropped. The
    /// pairs are shared among the processor's cores, as they take half a
    /// minute on one.
    #[test]
    fn is_as_before_between_every_two_states() {
        let states = states();
        let pairs: Vec<_> = (states.iter())
            .flat_map(|first| states.iter().map(move |second| (first, second)))
            .collect();
        let next = AtomicUsize::new(0);
        let walk_pairs = || {
            let mut failures = Vec::new();
            while let Some(((first_name, first), (second_name, second))) =
                pairs.get(next.fetch_add(1, Ordering::Relaxed))
            {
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
            failures
        };
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let failures: Vec<String> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..cores).map(|_| scope.spawn(walk_pairs)).collect();
            (threads.into_iter())
                .flat_map(|thread| thread.join().unwrap())
                .collect()
        });
        assert!(
            failures.is_empty(),
            "{} of {} pairs fail:\n{}",
            failures.len(),
            pairs.len(),
            failures.join("\n")
        );
    }
}

/// The Undo is a Snapshot in the Local Store like any other.
#[test]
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

/// Every Snapshot in the line's order: its origin and, for an Undo or a
/// redo, the Snapshot it records as taken back.
fn origins_and_undoes(harness: &Harness) -> Vec<String> {
    harness.read_local_store::<String>(
        "SELECT id || ' ' || origin || coalesce(' of ' || undoes, '') FROM snapshot ORDER BY id",
    )
}

/// ADR 0020, "What is taken back is recorded by `undoes`": Ctrl+Z right
/// after a redo takes back that redo, not the change again, and each step is
/// taken back once.
#[test]
fn ctrl_z_and_redo_each_take_back_the_one_before() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    core.create_event(dentist(home.id)).unwrap();
    rename(&core, "2026-10-05", "Doctor");

    for id in [2, 4, 6] {
        assert_eq!(ctrl_z(&core).taken_back, SnapshotId(id));
        assert_eq!(titles(&core, home.id), ["Dentist"]);
        assert_eq!(redo(&core).taken_back, SnapshotId(id + 1));
        assert_eq!(titles(&core, home.id), ["Doctor"]);
    }
    ctrl_z(&core);
    ctrl_z(&core);
    assert!(titles(&core, home.id).is_empty());

    assert_eq!(
        origins_and_undoes(&harness),
        [
            "1 user",
            "2 user",
            "3 undo of 2",
            "4 redo of 3",
            "5 undo of 4",
            "6 redo of 5",
            "7 undo of 6",
            "8 redo of 7",
            "9 undo of 8",
            "10 undo of 1",
        ]
    );
}

/// Removing a Calendar takes the Snapshots only in it out of the line, the
/// Undos and redos with what they took back; Ctrl+Z and redo go on with the
/// rest. The Harness runs the Store Check.
#[test]
fn removing_a_calendar_leaves_a_line_to_go_on_with() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    core.create_event(dentist(home.id)).unwrap();
    core.create_event(dentist(work.id)).unwrap();
    ctrl_z(&core);
    redo(&core);
    ctrl_z(&core);
    ctrl_z(&core);
    redo(&core);

    core.delete_calendar(work.id).unwrap();

    let line = ["1 user", "6 undo of 1", "7 redo of 6"];
    assert_eq!(origins_and_undoes(&harness), line);
    assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
    assert_eq!(ctrl_z(&core).taken_back, SnapshotId(7));
    assert!(titles(&core, home.id).is_empty());
    redo(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
}

/// ADR 0020, "An Undo": redo stops at an Undo whose taken-back Snapshot was
/// dropped, rather than pass over it to an older Undo.
#[test]
fn redo_stops_at_an_undo_of_a_dropped_snapshot() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    core.create_event(dentist(home.id)).unwrap();
    let dropped = newest(&harness);
    let lunch = timed("2026-10-06T12:00:00", "2026-10-06T13:00:00");
    core.create_event(draft(home.id, "Lunch", lunch)).unwrap();
    ctrl_z(&core);
    ctrl_z(&core);
    drop(core);
    drop_snapshot(&harness, dropped);

    let core = harness.open();
    let line = ["2 user", "3 undo of 2", "4 undo"];
    assert_eq!(origins_and_undoes(&harness), line);
    assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
    assert!(titles(&core, home.id).is_empty());
}

/// ADR 0020, "An Undo": likewise Ctrl+Z at a redo whose Undo was dropped.
#[test]
fn ctrl_z_stops_at_a_redo_of_a_dropped_undo() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    core.create_event(dentist(home.id)).unwrap();
    let created = newest(&harness);
    ctrl_z(&core);
    let undo = newest(&harness);
    redo(&core);
    drop(core);
    drop_snapshot(&harness, created);
    drop_snapshot(&harness, undo);

    let core = harness.open();
    assert_eq!(origins_and_undoes(&harness), ["3 redo"]);
    assert_eq!(core.ctrl_z().unwrap(), UndoReply::NothingToTakeBack);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
}

/// Each Ctrl+Z takes back the next older of the user's own Snapshots, not
/// the Undo before it; redo brings them back newest Undo first.
#[test]
fn ctrl_z_passes_over_undos() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let created = details(&core, created);
    core.edit_event(
        &reference(&core, created.reference.identity.event),
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();

    ctrl_z(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
    ctrl_z(&core);
    assert!(titles(&core, home.id).is_empty());
    assert_eq!(core.ctrl_z().unwrap(), UndoReply::NothingToTakeBack);

    redo(&core);
    assert_eq!(titles(&core, home.id), ["Dentist"]);
    redo(&core);
    assert_eq!(titles(&core, home.id), ["Doctor"]);
    assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
}

/// A change of the user's own ends redo.
#[test]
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

    assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
}

/// The Undo writes Unsent Changes like any change, so that it is sent.
#[test]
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
    fn is_passed_over_by_ctrl_z() {
        let on_server = synced();
        let home = calendar(&on_server.core, "Home");
        on_server.core.create_event(dentist(home.id)).unwrap();
        ctrl_z(&on_server.core);

        assert_eq!(
            on_server.core.ctrl_z().unwrap(),
            UndoReply::NothingToTakeBack
        );
        assert_eq!(on_server.titles(), ["standup"]);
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

/// The UID of the Version Spans the Snapshot `snapshot` began, all of one UID.
fn uid_begun_by(harness: &Harness, snapshot: SnapshotId) -> String {
    let uids = harness.read_local_store::<String>(&format!(
        "SELECT DISTINCT uid FROM entry_version_span JOIN event_entry ON event_entry.id = entry_version_span.event_entry WHERE \"begin\" = {}",
        snapshot.0
    ));
    assert_eq!(uids.len(), 1);
    uids[0].clone()
}

/// ADR 0020, "Snapshots only in Read-only Calendars aren't in the list".
mod passing_over {
    use super::*;

    #[test]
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
        assert_eq!(core.ctrl_z().unwrap(), UndoReply::NothingToTakeBack);

        core.set_calendar_read_only(work.id, false).unwrap();
        assert_eq!(ctrl_z(&core).taken_back, in_work);
    }

    /// The same where the server refuses changes, not the user's mark.
    #[test]
    fn ctrl_z_and_redo_pass_over_a_calendar_the_server_refuses_changes_to() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let work = calendar(&core, "Work");
        let server_refuses = |refuses: u8| {
            harness.arrange_local_store(&format!(
                "UPDATE calendar SET server_read_only = {refuses} WHERE name = 'Work'"
            ));
        };
        core.create_event(dentist(work.id)).unwrap();
        let in_work = newest(&harness);

        server_refuses(1);
        assert_eq!(core.ctrl_z().unwrap(), UndoReply::NothingToTakeBack);
        server_refuses(0);
        assert_eq!(ctrl_z(&core).taken_back, in_work);
        server_refuses(1);
        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
        server_refuses(0);
        redo(&core);
        assert_eq!(titles(&core, work.id), ["Dentist"]);
    }

    /// An Undo whose taken-back Snapshot was dropped isn't in the list
    /// either while its Calendar is read-only, so redo doesn't stop at it.
    #[test]
    fn redo_passes_over_an_undo_of_a_dropped_snapshot_too() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        core.create_event(dentist(work.id)).unwrap();
        let dropped = newest(&harness);
        let lunch = timed("2026-10-06T12:00:00", "2026-10-06T13:00:00");
        core.create_event(draft(home.id, "Lunch", lunch)).unwrap();
        ctrl_z(&core);
        ctrl_z(&core);
        drop(core);
        drop_snapshot(&harness, dropped);

        let core = harness.open();
        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
        core.set_calendar_read_only(work.id, true).unwrap();
        redo(&core);
        assert_eq!(titles(&core, home.id), ["Lunch"]);
        core.set_calendar_read_only(work.id, false).unwrap();
        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
    }

    /// Ctrl+Z passes over a change only in a Read-only Calendar, but redo
    /// ends at it as at any change of the user's own.
    #[test]
    fn a_change_only_in_a_read_only_calendar_still_ends_redo() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        core.create_event(dentist(home.id)).unwrap();
        ctrl_z(&core);
        core.create_event(dentist(work.id)).unwrap();
        core.set_calendar_read_only(work.id, true).unwrap();

        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
        assert!(titles(&core, home.id).is_empty());
    }

    /// Steps passed over and taken back later, among steps in another
    /// Calendar taken back meanwhile: none is blocked, by Ctrl+Z nor redo.
    #[test]
    fn steps_passed_over_are_taken_back_later_and_redone() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let lunch = timed("2026-10-06T12:00:00", "2026-10-06T13:00:00");
        core.create_event(draft(home.id, "Lunch", lunch)).unwrap();
        core.create_event(dentist(work.id)).unwrap();
        rename(&core, "2026-10-05", "Doctor");
        core.set_calendar_read_only(work.id, true).unwrap();
        ctrl_z(&core);
        assert!(titles(&core, home.id).is_empty());
        assert_eq!(titles(&core, work.id), ["Doctor"]);

        core.set_calendar_read_only(work.id, false).unwrap();
        ctrl_z(&core);
        assert_eq!(titles(&core, work.id), ["Dentist"]);
        ctrl_z(&core);
        assert!(titles(&core, work.id).is_empty());

        // The newest Undos are passed over in turn, then redone.
        core.set_calendar_read_only(work.id, true).unwrap();
        redo(&core);
        assert_eq!(titles(&core, home.id), ["Lunch"]);
        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
        core.set_calendar_read_only(work.id, false).unwrap();
        redo(&core);
        redo(&core);
        assert_eq!(titles(&core, work.id), ["Doctor"]);
        assert_eq!(core.redo().unwrap(), UndoReply::NothingToTakeBack);
    }
}

/// Renames the Event on `date` to `title`.
fn rename(core: &Core, date: &str, title: &str) {
    let event = details(core, on(core, date).reference.identity.event);
    core.edit_event(
        &event.reference,
        draft(event.calendar_id, title, event.shown_times),
    )
    .unwrap();
}

/// ADR 0027: only a sync changes an Event behind a step's back. FreeCal
/// stops where a step is blocked by the user's own changes, so what these
/// tests take back also shows that it doesn't.
mod without_a_sync_no_event_blocks {
    use super::*;

    /// Newest is by the line's order: the rename, though made earlier by
    /// the clock.
    #[test]
    fn also_with_the_clock_set_back() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        harness.clock.set("2026-10-03T15:00:00+02:00");
        core.create_event(dentist(home.id)).unwrap();
        harness.clock.set("2026-10-03T14:00:00+02:00");
        rename(&core, "2026-10-05", "Doctor");

        ctrl_z(&core);
        assert_eq!(titles(&core, home.id), ["Dentist"]);
        harness.clock.set("2026-10-03T13:00:00+02:00");
        ctrl_z(&core);
        assert!(titles(&core, home.id).is_empty());

        redo(&core);
        assert_eq!(titles(&core, home.id), ["Dentist"]);
        redo(&core);
        assert_eq!(titles(&core, home.id), ["Doctor"]);
    }

    /// A linear congruential generator, each call's number below the one it is
    /// handed: the same walk of a `seed` each run.
    fn choices(seed: u64) -> impl FnMut(u64) -> u64 {
        let mut state = seed;
        move |among| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % among
        }
    }

    /// Walks of creations, renames, moves, deletions, read-only marks and
    /// clock changes, with Ctrl+Z and redo between them: a step is only ever
    /// blocked by a mark.
    #[test]
    fn whatever_the_user_does() {
        let (mut taken_back, mut blocked_by_a_mark) = (0, 0);
        for seed in 1..=12_u64 {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let calendars = [calendar(&core, "Home").id, calendar(&core, "Work").id];
            let mut marked = [false; 2];
            let mut choose = choices(seed);
            for step in 0..80 {
                let day = ["2026-10-05", "2026-10-06"][usize::try_from(choose(2)).unwrap()];
                let here = usize::try_from(choose(2)).unwrap();
                let shown = date(day);
                let event = core
                    .occurrences(shown, shown.succ_opt().unwrap())
                    .unwrap()
                    .pop()
                    .map(|found| details(&core, found.reference.identity.event));
                let writable = |id: CalendarId| !marked[usize::from(id == calendars[1])];
                let reply = match (choose(12), event) {
                    (0..=3, _) => Some(core.ctrl_z().unwrap()),
                    (4..=6, _) => Some(core.redo().unwrap()),
                    (7, _) => {
                        marked[here] = !marked[here];
                        core.set_calendar_read_only(calendars[here], marked[here])
                            .unwrap();
                        None
                    }
                    (8, _) => {
                        let hour = choose(24);
                        harness
                            .clock
                            .set(&format!("2026-10-03T{hour:02}:00:00+02:00"));
                        None
                    }
                    (9.., None) if !marked[here] => {
                        let times = timed(&format!("{day}T09:00:00"), &format!("{day}T10:00:00"));
                        core.create_event(draft(calendars[here], "New", times))
                            .unwrap();
                        None
                    }
                    (9, Some(event)) if writable(event.calendar_id) => {
                        core.delete_event(&event.reference).unwrap();
                        None
                    }
                    (_, Some(event)) if writable(event.calendar_id) && !marked[here] => {
                        core.edit_event(
                            &event.reference,
                            draft(calendars[here], &format!("Step {step}"), event.shown_times),
                        )
                        .unwrap();
                        None
                    }
                    _ => None,
                };
                match reply {
                    Some(UndoReply::Undone(_)) => taken_back += 1,
                    Some(UndoReply::Blocked { reason }) => {
                        assert!(
                            matches!(reason, BlockedReason::CalendarReadOnly { .. }),
                            "walk {seed}, step {step}: {reason:?}"
                        );
                        blocked_by_a_mark += 1;
                    }
                    Some(UndoReply::NothingToTakeBack) | None => {}
                }
            }
        }
        assert!(taken_back > 100, "{taken_back}");
        assert!(blocked_by_a_mark > 5, "{blocked_by_a_mark}");
    }

    /// The import's file of `step`: a single Event and a Recurring Event with
    /// an Exception, the same UIDs each time.
    fn file(step: u64) -> ImportFile {
        let series = "BEGIN:VEVENT\nUID:series\nDTEND:20261006T080000Z\n";
        ImportFile::new(
            "events.ics",
            ics(&format!(
                "BEGIN:VEVENT\nUID:single\nSUMMARY:Import {step}\n\
                 DTSTART:20261007T070000Z\nDTEND:20261007T080000Z\nEND:VEVENT\n\
                 {series}SUMMARY:Import {step}\nDTSTART:20261006T070000Z\n\
                 RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:series\nSUMMARY:Changed {step}\n\
                 RECURRENCE-ID:20261013T070000Z\nDTSTART:20261013T090000Z\n\
                 DTEND:20261013T100000Z\nEND:VEVENT\n"
            )),
        )
    }

    /// Walks over Recurring Events too: creations, imports, edits and
    /// reschedules in every scope, moves, deletions of one Occurrence and of
    /// an Event, read-only marks, and a Calendar deleted on the way. A step is
    /// only ever blocked by a mark, or a move by the deleted Calendar.
    #[test]
    fn whatever_the_user_does_with_recurring_events_imports_and_a_deleted_calendar() {
        let (mut taken_back, mut changes) = (0, 0);
        for seed in 1..=4_u64 {
            let harness = Harness::new();
            let core = harness.open_without_starting_calendars();
            let mut calendars = [calendar(&core, "Home").id, calendar(&core, "Work").id];
            let mut marked = [false; 2];
            let mut choose = choices(seed);
            for step in 0..90 {
                if step == 60 {
                    core.delete_calendar(calendars[1]).unwrap();
                    calendars[1] = calendar(&core, "Work").id;
                    marked[1] = false;
                }
                let here = usize::try_from(choose(2)).unwrap();
                let there = calendars[here];
                let mut shown = core
                    .occurrences(date("2026-10-01"), date("2026-12-01"))
                    .unwrap();
                shown.retain(|found| !marked[usize::from(found.calendar_id == calendars[1])]);
                let found = match shown.len() {
                    0 => None,
                    among => {
                        let nth = choose(u64::try_from(among).unwrap());
                        Some(shown.swap_remove(usize::try_from(nth).unwrap()))
                    }
                };
                let scope = [Scope::This, Scope::ThisAndFollowing, Scope::All]
                    [usize::try_from(choose(3)).unwrap()];
                let title = format!("Step {step}");
                let before = newest(&harness);
                let reply = match (choose(14), found) {
                    (0..=3, _) => Some(core.ctrl_z().unwrap()),
                    (4..=5, _) => Some(core.redo().unwrap()),
                    (6, _) => {
                        marked[here] = !marked[here];
                        core.set_calendar_read_only(there, marked[here]).unwrap();
                        None
                    }
                    (7, _) if !marked[here] => {
                        yoga(&core, there, RepeatEnd::Count { count: 4 });
                        None
                    }
                    (8, _) if !marked[here] => {
                        let preview = core.preview_import(&file(step), there).unwrap();
                        core.run_import(&preview, ExistingEvents::Update).unwrap();
                        None
                    }
                    (9, Some(found)) => {
                        if found.reference.kind == OccurrenceKind::Single || scope == Scope::All {
                            core.delete_event(&found.reference).unwrap();
                        } else {
                            core.delete_occurrence(&found.reference).unwrap();
                        }
                        None
                    }
                    (10.., Some(found)) => {
                        let read = core.occurrence_details(&found.reference.identity).unwrap();
                        let to = if marked[here] {
                            read.calendar_id
                        } else {
                            there
                        };
                        let changed = EventDraft {
                            repeat: read.repeat,
                            ..draft(to, &title, read.shown_times)
                        };
                        if found.reference.kind == OccurrenceKind::Single {
                            core.edit_event(&read.reference, changed).unwrap();
                        } else {
                            let chosen =
                                choice(&core, &read.reference.identity, scope, choose(2) == 0);
                            core.edit_occurrence(&read.reference, chosen, changed)
                                .unwrap();
                        }
                        None
                    }
                    _ => None,
                };
                match reply {
                    Some(UndoReply::Undone(_)) => taken_back += 1,
                    Some(UndoReply::Blocked { reason }) => assert!(
                        matches!(reason, BlockedReason::CalendarReadOnly { .. })
                            || (step >= 60 && reason == BlockedReason::CalendarRemoved),
                        "walk {seed}, step {step}: {reason:?}"
                    ),
                    Some(UndoReply::NothingToTakeBack) => {}
                    None => changes += usize::from(newest(&harness) != before),
                }
            }
        }
        assert!(taken_back > 40, "{taken_back}");
        assert!(changes > 60, "{changes}");
    }
}

/// ADR 0027: a step with an Event the server changed since is blocked, and
/// stays the next one.
mod blocked_by_the_server {
    use super::*;

    fn sync(on_server: &OnServer) {
        on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();
    }

    /// The name on the server and content of the Event holding the line
    /// `line`.
    fn holding(on_server: &OnServer, line: &str) -> (String, String) {
        let (radicale, user, url) = (on_server.radicale, &on_server.user, &on_server.url);
        radicale
            .event_names(url)
            .into_iter()
            .map(|name| {
                let (_, content) = radicale.get_event(user, url, &name);
                (name, content)
            })
            .find(|(_, content)| content.lines().any(|held| held == line))
            .unwrap_or_else(|| panic!("an Event with {line} on the server"))
    }

    /// On the server, puts `new` in place of the line `line` of the Event
    /// holding it, and syncs.
    fn server_changes(on_server: &OnServer, line: &str, new: &str) {
        let (name, content) = holding(on_server, line);
        let changed = content.replacen(&format!("{line}\r\n"), &format!("{new}\r\n"), 1);
        assert_ne!(changed, content);
        (on_server.radicale).put_event(
            &on_server.user,
            &on_server.url,
            &name,
            changed.into_bytes(),
        );
        sync(on_server);
    }

    fn changed_on_server(title: &str) -> BlockedReason {
        BlockedReason::ChangedOnServer {
            title: title.to_owned(),
        }
    }

    /// Asserts that Ctrl+Z is blocked with `title` and writes nothing, that
    /// a step made after it is taken back, and that it is then blocked again.
    fn assert_blocked(on_server: &OnServer, title: &str) {
        let core = &on_server.core;
        let before = newest(&on_server.harness);
        for _ in 0..2 {
            assert_eq!(blocked(core.ctrl_z().unwrap()), changed_on_server(title));
        }
        assert_eq!(newest(&on_server.harness), before);
        assert_eq!(on_server.unsent(on_server.work), 0);

        let home = calendar(core, "Home").id;
        let later = timed("2026-10-20T12:00:00", "2026-10-20T13:00:00");
        core.create_event(draft(home, "Later", later)).unwrap();
        let later = newest(&on_server.harness);
        assert_eq!(ctrl_z(core).taken_back, later);
        assert_eq!(blocked(core.ctrl_z().unwrap()), changed_on_server(title));
    }

    /// The step changed the title, the server the Location.
    #[test]
    fn having_changed_another_field_group() {
        let on_server = OnServer::with(&[]).writable();
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        rename(&on_server.core, "2026-10-05", "Doctor");
        sync(&on_server);
        server_changes(
            &on_server,
            "SUMMARY:Doctor",
            "SUMMARY:Doctor\r\nLOCATION:Room 2",
        );

        assert_blocked(&on_server, "Doctor");
        assert_eq!(on_server.event("Doctor").location.text, "Room 2");
    }

    /// The step changed the Recurring Event, the server one Occurrence.
    #[test]
    fn having_changed_one_exception() {
        let on_server = OnServer::with(&[(
            "yoga",
            ics(
                "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART:20261005T160000Z\n\
                 DTEND:20261005T170000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n",
            ),
        )])
        .writable();
        let core = &on_server.core;
        let yoga = details(core, on(core, "2026-10-05").reference.identity.event);
        let pilates = EventDraft {
            repeat: yoga.repeat,
            ..draft(on_server.work, "Pilates", yoga.shown_times)
        };
        support::edit_all(core, yoga.reference.identity.event, pilates).unwrap();
        sync(&on_server);
        server_changes(
            &on_server,
            "END:VCALENDAR",
            "BEGIN:VEVENT\r\nUID:yoga\r\nSUMMARY:Outside\r\n\
             RECURRENCE-ID:20261012T160000Z\r\nDTSTART:20261012T160000Z\r\n\
             DTEND:20261012T170000Z\r\nEND:VEVENT\r\nEND:VCALENDAR",
        );
        assert_eq!(on(core, "2026-10-12").title, "Outside");

        assert_blocked(&on_server, "Pilates");
        assert_eq!(on_server.titles(), ["Pilates", "Outside", "Pilates"]);
    }

    /// Named as the step left it.
    #[test]
    fn having_deleted_it() {
        let on_server = OnServer::with(&[]).writable();
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        sync(&on_server);
        let (name, _) = holding(&on_server, "SUMMARY:Dentist");
        (on_server.radicale).delete_event(&on_server.user, &on_server.url, &name);
        sync(&on_server);

        assert_blocked(&on_server, "Dentist");
        assert!(on_server.titles().is_empty());
    }

    /// The other Event of the import isn't taken back either. Of two the
    /// server changed, the first by title is named.
    #[test]
    fn having_changed_some_events_of_an_import() {
        let on_server = OnServer::with(&[]).writable();
        import_a_and_b(&on_server.harness, &on_server.core, on_server.work);
        sync(&on_server);
        server_changes(&on_server, "SUMMARY:a", "SUMMARY:Standup");

        assert_blocked(&on_server, "Standup");
        assert_eq!(on_server.titles(), ["Standup", "b"]);

        server_changes(&on_server, "SUMMARY:b", "SUMMARY:Retro");
        assert_blocked(&on_server, "Retro");
    }

    /// The server's change back to what the step left is a change too: Entry
    /// Versions are compared, not their content.
    #[test]
    fn having_changed_it_there_and_back() {
        let on_server = OnServer::with(&[]).writable();
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        sync(&on_server);
        server_changes(&on_server, "SUMMARY:Dentist", "SUMMARY:Doctor");
        server_changes(&on_server, "SUMMARY:Doctor", "SUMMARY:Dentist");

        assert_blocked(&on_server, "Dentist");
    }

    #[test]
    fn a_redo_too() {
        let on_server = OnServer::with(&[]).writable();
        let core = &on_server.core;
        core.create_event(dentist(on_server.work)).unwrap();
        rename(core, "2026-10-05", "Doctor");
        ctrl_z(core);
        sync(&on_server);
        server_changes(
            &on_server,
            "SUMMARY:Dentist",
            "SUMMARY:Dentist\r\nLOCATION:Room 2",
        );
        let before = newest(&on_server.harness);

        for _ in 0..2 {
            assert_eq!(blocked(core.redo().unwrap()), changed_on_server("Dentist"));
        }
        assert_eq!(newest(&on_server.harness), before);
    }

    /// A Calendar's reason comes before an Event's.
    #[test]
    fn is_named_after_a_read_only_calendar() {
        let on_server = OnServer::with(&[]).writable();
        let core = &on_server.core;
        let home = calendar(core, "Home").id;
        core.create_event(dentist(home)).unwrap();
        let created = details(core, on(core, "2026-10-05").reference.identity.event);
        core.edit_event(
            &created.reference,
            draft(on_server.work, "Dentist", created.shown_times),
        )
        .unwrap();
        sync(&on_server);
        server_changes(&on_server, "SUMMARY:Dentist", "SUMMARY:Doctor");

        core.set_calendar_read_only(home, true).unwrap();
        assert_eq!(blocked(core.ctrl_z().unwrap()), read_only("Home"));
        core.set_calendar_read_only(home, false).unwrap();
        assert_eq!(blocked(core.ctrl_z().unwrap()), changed_on_server("Doctor"));
    }
}

fn read_only(name: &str) -> BlockedReason {
    BlockedReason::CalendarReadOnly {
        name: name.to_owned(),
    }
}

/// ADR 0027: a step with a Calendar FreeCal can't write is blocked whole.
mod blocked_by_a_calendar {
    use super::*;

    /// Either side of a move, marked by the user or refused by the server.
    #[test]
    fn partly_read_only_until_it_no_longer_is() {
        for column in ["read_only", "server_read_only"] {
            for name in ["Home", "Work"] {
                let harness = Harness::new();
                let core = harness.open_without_starting_calendars();
                let (home, work, moved) = moved(&harness, &core);
                let set = |to: u8| {
                    harness.arrange_local_store(&format!(
                        "UPDATE calendar SET {column} = {to} WHERE name = '{name}'"
                    ));
                };
                set(1);
                for _ in 0..2 {
                    assert_eq!(blocked(core.ctrl_z().unwrap()), read_only(name));
                }
                assert_eq!(newest(&harness), moved);

                set(0);
                assert_eq!(ctrl_z(&core).taken_back, moved);
                set(1);
                assert_eq!(blocked(core.redo().unwrap()), read_only(name));
                set(0);
                redo(&core);
                assert!(titles(&core, home).is_empty());
                assert_eq!(titles(&core, work), ["Dentist"]);
            }
        }
    }

    /// Also where the Calendar left is a Read-only Calendar.
    #[test]
    fn a_move_whose_other_calendar_was_removed() {
        for remove_origin in [true, false] {
            for undone_first in [false, true] {
                let harness = Harness::new();
                let core = harness.open_without_starting_calendars();
                let (home, work, _) = moved(&harness, &core);
                if undone_first {
                    ctrl_z(&core);
                }
                let (removed, left) = match remove_origin {
                    true => (home, work),
                    false => (work, home),
                };
                core.delete_calendar(removed).unwrap();
                let shown = titles(&core, left);
                let before = newest(&harness);

                for read_only in [false, true] {
                    core.set_calendar_read_only(left, read_only).unwrap();
                    let reply = match undone_first {
                        true => core.redo(),
                        false => core.ctrl_z(),
                    };
                    assert_eq!(blocked(reply.unwrap()), BlockedReason::CalendarRemoved);
                }
                assert_eq!(newest(&harness), before);
                assert_eq!(titles(&core, left), shown);
            }
        }
    }

    /// An import into several Calendars, written into the Local Store by
    /// hand, as no import makes one: with one removed since, the rest is the
    /// whole step.
    #[test]
    fn not_an_import_of_which_one_calendar_was_removed() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home").id;
        let work = calendar(&core, "Work").id;
        let step = import_a_and_b(&harness, &core, home);
        let second = import_a_and_b(&harness, &core, work);
        harness.arrange_local_store(&format!(
            "UPDATE entry_version_span SET \"begin\" = {} WHERE \"begin\" = {second}; \
             DELETE FROM snapshot WHERE id = {second}",
            step.0,
            second = second.0
        ));
        core.delete_calendar(home).unwrap();

        let undone = ctrl_z(&core);
        assert_eq!(undone.taken_back, step);
        assert_eq!(
            undone.changed,
            [ChangedIn {
                calendar: work,
                events: 2,
            }]
        );
        assert!(titles(&core, work).is_empty());
        redo(&core);
        assert_eq!(titles(&core, work), ["a", "b"]);
    }
}
