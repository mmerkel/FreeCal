//! The Snapshots behind the core interface (ticket 179, ADR 0023,
//! "Snapshots", "Calendars" and "Removing a Calendar"): each write makes
//! one Snapshot recording its origin, a step changing several Calendars
//! too, and removing a Calendar takes its part of the Calendar History.

mod support;

use support::reference;

use freecal_core::StaleChoice;
use freecal_core::{EventDraft, ExistingEvents, ImportFile, StartedBy};
use support::radicale::{NewCalendar, Radicale};
use support::{Harness, add_account, calendar, dentist, ics};

/// Each Snapshot's origin, with the kind of a user action, in the line's
/// order.
fn origins(harness: &Harness) -> Vec<String> {
    harness.read_local_store(
        "SELECT origin || coalesce(':' || user_action, '') FROM snapshot ORDER BY id",
    )
}

/// The Calendars of the Version Spans beginning or ending in the Snapshot
/// `snapshot`.
fn spanned(harness: &Harness, snapshot: i64) -> Vec<i64> {
    harness.read_local_store(&format!(
        "SELECT DISTINCT calendar_id FROM entry_version_span \
           JOIN event_entry ON event_entry.id = entry_version_span.event_entry \
         WHERE \"begin\" = {snapshot} OR \"end\" = {snapshot} ORDER BY calendar_id"
    ))
}

#[test]
fn each_user_action_makes_one_snapshot_recording_its_kind() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let key = core.create_event(dentist(home.id)).unwrap();

    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        EventDraft {
            title: "Dentist, again".into(),
            ..dentist(home.id)
        },
    )
    .unwrap();
    core.reschedule_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        support::timed("2026-10-05T11:00:00", "2026-10-05T12:00:00"),
    )
    .unwrap();
    core.delete_event(&reference(&core, key)).unwrap();

    assert_eq!(
        origins(&harness),
        [
            "user:created",
            "user:edited",
            "user:rescheduled",
            "user:deleted"
        ]
    );
}

#[test]
fn an_import_and_its_undo_make_one_snapshot_each_with_their_origin() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let file = ImportFile::new(
        "events.ics",
        ics(&format!(
            "{}{}",
            support::event("a", "DTSTART:20261005T090000Z", "DTEND:20261005T100000Z"),
            support::event("b", "DTSTART:20261006T090000Z", "DTEND:20261006T100000Z"),
        )),
    );
    let preview = core.preview_import(&file, home.id).unwrap();
    core.run_import(&preview, ExistingEvents::Update).unwrap();

    support::ctrl_z(&core);

    assert_eq!(origins(&harness), ["import", "undo"]);
}

#[test]
fn a_move_between_calendars_is_one_snapshot_spanning_both() {
    let harness = Harness::new();
    let core = harness.open();
    let (home, work) = (calendar(&core, "Home"), calendar(&core, "Work"));
    let key = core.create_event(dentist(home.id)).unwrap();

    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        dentist(work.id),
    )
    .unwrap();

    assert_eq!(
        origins(&harness),
        ["user:created", "user:moved_between_calendars"]
    );
    let mut both = [home.id.0, work.id.0];
    both.sort();
    assert_eq!(spanned(&harness, 2), both);
}

/// ADR 0023, "Removing a Calendar": a Snapshot that spanned the removed
/// Calendar and another keeps only the other's Entry Versions.
#[test]
fn removing_a_calendar_removes_its_entry_versions_and_the_snapshots_left_empty() {
    let harness = Harness::new();
    let core = harness.open();
    let (home, work) = (calendar(&core, "Home"), calendar(&core, "Work"));
    core.create_event(EventDraft {
        title: "Lunch".into(),
        ..dentist(home.id)
    })
    .unwrap();
    let key = core.create_event(dentist(home.id)).unwrap();
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        dentist(work.id),
    )
    .unwrap();

    core.delete_calendar(home.id).unwrap();

    assert_eq!(
        harness.read_local_store::<i64>("SELECT id FROM snapshot"),
        [3]
    );
    assert_eq!(spanned(&harness, 3), [work.id.0]);
    assert_eq!(
        harness.read_local_store::<i64>("SELECT COUNT(*) FROM entry_version"),
        [1]
    );
}

/// Until ticket 194, each page of a First Sync is an Incoming Sync
/// Snapshot of its own, as every write is; this one has one page.
#[test]
fn a_first_sync_and_an_incoming_sync_make_incoming_sync_snapshots() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = radicale.create_calendar(
        &user,
        NewCalendar {
            name: Some("Work"),
            ..NewCalendar::default()
        },
    );
    let standup = |uid: &str| {
        ics(&support::event(
            uid,
            "DTSTART:20261005T070000Z",
            "DTEND:20261005T073000Z",
        ))
    };
    radicale.put_event(&user, &work, "standup", standup("standup"));
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let account = add_account(&core, radicale, &user);
    core.add_calendars(account, std::slice::from_ref(&work))
        .unwrap();
    assert_eq!(origins(&harness), ["incoming_sync"]);
    radicale.put_event(&user, &work, "retro", standup("retro"));

    core.sync_account(account, StartedBy::User).unwrap();

    assert_eq!(origins(&harness), ["incoming_sync", "incoming_sync"]);
}

/// The Harness runs the Store Check after every test and fails the test on
/// a violation (layout plan, "Seams for `/tdd`", 2).
#[test]
#[should_panic(expected = "the Store Check found violations")]
fn the_harness_fails_a_test_that_leaves_a_violation() {
    let harness = Harness::new();
    harness.open();

    harness.arrange_local_store("INSERT INTO snapshot (made_at, origin) VALUES (0, 'import');");
}
