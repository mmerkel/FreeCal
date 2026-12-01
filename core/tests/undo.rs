//! Undo and redo (ADR 0020): an Undo is a Snapshot that takes back an
//! earlier one, combined by Field Group with what changed since; Ctrl+Z
//! takes back the user's newest own Snapshot, redo the newest Undo.
//! Refusals in place of asking first last until ticket 181.

mod support;

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, ExistingEvents, ImportFile, RepeatEnd, Scope, Signal,
    SnapshotId, StartedBy, TransactionOrigin, Undone, UserAction,
};
use support::{
    Harness, OnServer, assert_malfunction, calendar, date, dentist, draft, event, ics, on,
    panic_message, start_text, timed, titles, yoga_draft,
};

/// The newest Snapshot.
fn newest(harness: &Harness) -> SnapshotId {
    SnapshotId(harness.read_local_store::<i64>("SELECT max(id) FROM snapshot")[0])
}

/// The Snapshot `ctrl_z` took back.
fn ctrl_z(core: &Core) -> Undone {
    core.ctrl_z()
        .unwrap()
        .expect("a Snapshot to take back")
        .value
}

fn redo(core: &Core) -> Undone {
    core.redo().unwrap().expect("an Undo to take back").value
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
            undone.origin,
            TransactionOrigin::UserAction {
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
        let created = core.create_event(dentist(home.id)).unwrap().value;
        core.edit_event(
            &created.combined_event_key,
            draft(home.id, "Doctor", created.shown_times),
        )
        .unwrap();

        assert_eq!(
            ctrl_z(&core).origin,
            TransactionOrigin::UserAction {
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
        let created = core.create_event(dentist(home.id)).unwrap().value;
        core.reschedule_event(
            &created.combined_event_key,
            timed("2026-10-06T09:00:00", "2026-10-06T10:00:00"),
        )
        .unwrap();

        assert_eq!(
            ctrl_z(&core).origin,
            TransactionOrigin::UserAction {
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
        let created = core.create_event(dentist(home.id)).unwrap().value;
        core.delete_event(&created.combined_event_key).unwrap();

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
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let created = core.create_event(dentist(home.id)).unwrap().value;
        core.edit_event(
            &created.combined_event_key,
            draft(work.id, "Dentist", created.shown_times),
        )
        .unwrap();

        assert_eq!(
            ctrl_z(&core).origin,
            TransactionOrigin::UserAction {
                action: UserAction::MovedBetweenCalendars
            }
        );
        assert_eq!(titles(&core, home.id), ["Dentist"]);
        assert!(titles(&core, work.id).is_empty());

        redo(&core);
        assert!(titles(&core, home.id).is_empty());
        assert_eq!(titles(&core, work.id), ["Dentist"]);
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

        assert_eq!(ctrl_z(&core).origin, TransactionOrigin::Import);
        assert_eq!(starts(&core), ["2026-10-05 09:00:00"]);

        redo(&core);
        assert_eq!(starts(&core), imported);
    }
}

/// Ctrl+Z, redo and the Undo of a Snapshot each send the Signal for every
/// Calendar they change; a refused one sends none.
#[test]
fn an_undo_signals_the_calendars_it_changes() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    core.edit_event(
        &created.combined_event_key,
        draft(work.id, "Dentist", created.shown_times),
    )
    .unwrap();
    let moved = newest(&harness);
    let both = vec![vec![home.id, work.id]];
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
    core.undo_snapshot(undone.undo).unwrap_err();
    assert!(received().is_empty());

    core.undo_snapshot(moved).unwrap();
    assert_eq!(received(), both);
}

/// An Event Version whose Snapshot was dropped (ADR 0018, "Keeping and
/// dropping") began before every Snapshot kept: it is the version an
/// Undo of a later change brings back.
#[test]
fn an_undo_brings_back_a_version_whose_snapshot_was_dropped() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    let creation = newest(&harness);
    core.edit_event(
        &created.combined_event_key,
        draft(home.id, "Doctor", created.shown_times),
    )
    .unwrap();
    drop(core);
    harness.arrange_local_store(&format!(
        "UPDATE event_version SET \"begin\" = NULL WHERE \"begin\" = {0};
         DELETE FROM snapshot WHERE id = {0};",
        creation.0
    ));

    let core = harness.open();
    ctrl_z(&core);

    assert_eq!(titles(&core, home.id), ["Dentist"]);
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

/// Each Ctrl+Z takes back the next older of the user's own Snapshots, not
/// the Undo before it; redo brings them back newest Undo first.
#[test]
fn ctrl_z_passes_over_undos() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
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

        assert!(on_server.core.ctrl_z().unwrap().is_none());
        assert_eq!(on_server.titles(), ["standup"]);
    }

    #[test]
    fn can_be_taken_back() {
        let on_server = synced();
        let sync = SnapshotId(
            on_server
                .harness
                .read_local_store::<i64>("SELECT max(id) FROM snapshot")[0],
        );

        let undone = on_server.core.undo_snapshot(sync).unwrap().value;

        assert_eq!(undone.origin, TransactionOrigin::IncomingSync);
        assert!(on_server.titles().is_empty());
        assert_eq!(on_server.unsent(on_server.work), 1);
    }

    /// A zero-length Event Version, the server's side of a Server Event
    /// Merge (ADR 0018), is in neither the state before the Snapshot nor
    /// the state after it: the Undo neither brings it back nor counts it as
    /// a second version of its Occurrence. Arranged, as the sync makes no
    /// Server Event Merge yet.
    #[test]
    fn leaves_out_its_zero_length_event_versions() {
        let on_server = synced();
        let sync = SnapshotId(
            on_server
                .harness
                .read_local_store::<i64>("SELECT max(id) FROM snapshot")[0],
        );
        let columns = "calendar_id, uid, all_day, start_at, end_at, start_zone, end_zone, \
                       start_utc, end_utc, location, description, description_html, \
                       zone_pinned, rrule, exdates, recurrence_id";
        on_server.harness.arrange_local_store(&format!(
            "INSERT INTO event_version (title, \"begin\", \"end\", {columns}) \
             SELECT 'On the server', {0}, {0}, {columns} FROM event_version",
            sync.0
        ));

        on_server.core.undo_snapshot(sync).unwrap();

        assert!(on_server.titles().is_empty());
    }
}

mod a_later_change {
    use super::*;

    /// The title goes back, the Location changed since stays.
    #[test]
    fn to_another_field_group_is_kept() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap().value;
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

        core.undo_snapshot(retitled).unwrap();

        let event = core
            .event(&on(&core, "2026-10-05").combined_event_key)
            .unwrap();
        assert_eq!(event.title, "Dentist");
        assert_eq!(event.location.text, "Room 2");
    }

    /// Until ticket 181 asks first, a Conflict refuses the Undo whole: the
    /// other Event it changed stays as it is.
    #[test]
    fn to_the_same_field_group_refuses_the_undo() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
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
                home.id,
            )
            .unwrap();
        core.run_import(&import, ExistingEvents::Update).unwrap();
        let imported = newest(&harness);
        let a = on(&core, "2026-10-05");
        core.edit_event(
            &a.combined_event_key,
            draft(home.id, "Renamed", a.shown_times),
        )
        .unwrap();

        assert!(matches!(
            core.undo_snapshot(imported),
            Err(CoreError::ChangedSinceSnapshot(id)) if id == imported
        ));
        assert_eq!(titles(&core, home.id), ["Renamed", "b"]);
    }
}

mod refused {
    use super::*;

    #[test]
    fn a_snapshot_taken_back_already() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();
        let created = newest(&harness);
        core.undo_snapshot(created).unwrap();

        assert!(matches!(
            core.undo_snapshot(created),
            Err(CoreError::SnapshotTakenBack(id)) if id == created
        ));
    }

    #[test]
    fn a_snapshot_not_kept() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();

        assert!(matches!(
            core.undo_snapshot(SnapshotId(99)),
            Err(CoreError::SnapshotNotFound(SnapshotId(99)))
        ));
    }

    /// The Event it created was deleted since: nothing is left to take
    /// back, and no Snapshot is written.
    #[test]
    fn an_undo_that_changes_nothing() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let created = core.create_event(dentist(home.id)).unwrap().value;
        let creation = newest(&harness);
        core.delete_event(&created.combined_event_key).unwrap();
        let deletion = newest(&harness);

        assert!(matches!(
            core.undo_snapshot(creation),
            Err(CoreError::UndoChangesNothing(id)) if id == creation
        ));
        assert_eq!(newest(&harness), deletion);
    }

    #[test]
    fn in_a_calendar_marked_read_only() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        core.create_event(dentist(home.id)).unwrap();
        core.set_calendar_read_only(home.id, true).unwrap();

        assert!(matches!(
            core.ctrl_z(),
            Err(CoreError::CalendarReadOnly(id)) if id == home.id
        ));
        assert_eq!(titles(&core, home.id), ["Dentist"]);
    }

    /// The move's other half went with its Calendar's Event Versions.
    #[test]
    fn a_move_from_a_calendar_removed_since() {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let home = calendar(&core, "Home");
        let work = calendar(&core, "Work");
        let created = core.create_event(dentist(home.id)).unwrap().value;
        core.edit_event(
            &created.combined_event_key,
            draft(work.id, "Dentist", created.shown_times),
        )
        .unwrap();
        let moved = newest(&harness);
        core.delete_calendar(home.id).unwrap();

        assert!(matches!(
            core.undo_snapshot(moved),
            Err(CoreError::MovedFromOrToRemovedCalendar(id)) if id == moved
        ));
        assert_eq!(titles(&core, work.id), ["Dentist"]);
    }
}

/// Two current Event Versions of one Occurrence, their recurrence IDs in
/// two zones, break an invariant of the Local Store: Ctrl+Z stops FreeCal
/// as a Local Store Malfunction (ADR 0021, case 1), not refused as a
/// change since.
#[test]
fn two_versions_of_one_occurrence_stop_freecal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home");
    let yoga = yoga_draft(home.id, RepeatEnd::Count { count: 3 });
    core.create_event(yoga.clone()).unwrap();
    let second = on(&core, "2026-10-12");
    core.edit_occurrence(
        &second.combined_event_key,
        second.recurrence_id.as_deref().unwrap(),
        Scope::This,
        false,
        EventDraft {
            title: "Yoga in the park".into(),
            shown_times: second.shown_times,
            ..yoga
        },
    )
    .unwrap();
    let columns = "\"begin\", calendar_id, uid, title, all_day, start_at, end_at, start_zone, \
                   end_zone, start_utc, end_utc, location, description, description_html, \
                   zone_pinned, rrule, exdates";
    harness.break_local_store(
        "event_versions_read_back",
        &format!(
            "INSERT INTO event_version ({columns}, recurrence_id) \
             SELECT {columns}, '2026-10-12T12:00:00[America/New_York]' FROM event_version \
             WHERE recurrence_id IS NOT NULL AND \"end\" IS NULL"
        ),
    );

    let message = panic_message(|| core.ctrl_z());
    assert_malfunction(&message, "recurrence_id");
    assert!(message.contains("event_version"), "{message}");
}
