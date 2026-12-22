//! The Entry Versions and Snapshots behind the core interface (ticket 178,
//! ADR 0023, "Event Entries, Entry Versions and Version Spans" and
//! "Snapshots"): a write adds Entry Versions and ends the ones they replace,
//! in one Snapshot, and never changes their content; an Undo brings back
//! earlier ones (ADR 0020).

mod support;

use support::reference;

use freecal_core::StaleChoice;
use freecal_core::{EventDraft, RepeatEnd, Scope, ScopeChoice};
use support::{Harness, calendar, ctrl_z, dentist, details, on, redo, yoga};

fn snapshots(harness: &Harness) -> Vec<i64> {
    harness.read_local_store("SELECT id FROM snapshot ORDER BY id")
}

#[test]
fn an_edit_ends_the_entry_version_and_adds_one_behind_the_same_key() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let before = harness.current_entry_version_id(created);

    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        EventDraft {
            title: "Dentist, again".into(),
            ..dentist(home.id)
        },
    )
    .unwrap();

    assert_eq!(details(&core, created).title, "Dentist, again");
    let after = harness.current_entry_version_id(created);
    assert_ne!(after, before);
    let [created_in, edited_in] = snapshots(&harness)[..] else {
        panic!("two Snapshots");
    };
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT \"begin\" FROM entry_version_span \
             WHERE entry_version = {before} AND \"end\" = {edited_in}"
        )),
        [created_in]
    );
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT \"begin\" FROM entry_version_span \
             WHERE entry_version = {after} AND \"end\" IS NULL"
        )),
        [edited_in]
    );
}

#[test]
fn an_edit_that_changes_nothing_makes_no_snapshot_and_no_row() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let before = harness.current_entry_version_id(created);

    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        dentist(home.id),
    )
    .unwrap();

    assert_eq!(snapshots(&harness).len(), 1);
    assert_eq!(harness.current_entry_version_id(created), before);
    assert_eq!(
        harness.read_local_store::<i64>("SELECT COUNT(*) FROM entry_version"),
        [1]
    );
}

#[test]
fn an_edit_of_every_occurrence_writes_all_its_entry_versions_in_one_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        ScopeChoice::This,
        EventDraft {
            location: "Park".into(),
            shown_times: second.shown_times,
            ..yoga_draft(home.id)
        },
    )
    .unwrap();
    let before = snapshots(&harness);

    core.edit_occurrence(
        &reference(&core, &second.reference.identity),
        crate::support::choice(&core, &second.reference.identity, Scope::All, true),
        EventDraft {
            title: "Yoga, renamed".into(),
            shown_times: second.shown_times,
            ..yoga_draft(home.id)
        },
    )
    .unwrap();

    let after = snapshots(&harness);
    assert_eq!(after.len(), before.len() + 1);
    let last = after[after.len() - 1];
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"begin\" = {last} AND \"end\" IS NULL"
        )),
        [2],
        "the Recurring Event and its Exception"
    );
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"end\" = {last}"
        )),
        [2]
    );
}

fn yoga_draft(calendar_id: freecal_core::CalendarId) -> EventDraft {
    support::yoga_draft(calendar_id, RepeatEnd::Count { count: 3 })
}

/// ADR 0023, "Snapshots": the Entry Versions current at Snapshot `N` are
/// those whose Version Span began at or before it and didn't end by it.
#[test]
fn a_calendar_reads_as_it_was_at_each_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let dentist_key = core.create_event(dentist(home.id)).unwrap();
    let lunch = core
        .create_event(EventDraft {
            title: "Lunch".into(),
            ..dentist(home.id)
        })
        .unwrap();
    core.edit_event(
        &reference(&core, dentist_key),
        None,
        StaleChoice::Refuse,
        EventDraft {
            title: "Dentist, again".into(),
            ..dentist(home.id)
        },
    )
    .unwrap();
    core.delete_event(&reference(&core, lunch)).unwrap();

    let at = |snapshot: i64| -> Vec<String> {
        harness.read_local_store(&format!(
            "SELECT title FROM entry_version_span AS span \
               JOIN entry_version ON entry_version.id = span.entry_version \
               JOIN event_entry ON event_entry.id = span.event_entry WHERE calendar_id = {} \
               AND \"begin\" <= {snapshot} AND (\"end\" IS NULL OR \"end\" > {snapshot}) \
             ORDER BY title",
            home.id.0
        ))
    };
    let snapshots = snapshots(&harness);
    assert_eq!(snapshots.len(), 4);
    assert_eq!(at(snapshots[0]), ["Dentist"]);
    assert_eq!(at(snapshots[1]), ["Dentist", "Lunch"]);
    assert_eq!(at(snapshots[2]), ["Dentist, again", "Lunch"]);
    assert_eq!(at(snapshots[3]), ["Dentist, again"]);
}

/// How many Version Spans began and how many ended with the newest
/// Snapshot.
fn newest_snapshot_wrote(harness: &Harness) -> (i64, i64) {
    let newest = *snapshots(harness).last().expect("a Snapshot");
    let count = |column: &str| {
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"{column}\" = {newest}"
        ))[0]
    };
    (count("begin"), count("end"))
}

#[test]
fn a_reschedule_makes_one_snapshot_that_replaces_the_entry_version() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let before = harness.current_entry_version_id(created);

    core.reschedule_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        support::timed("2026-10-05T11:00:00", "2026-10-05T12:00:00"),
    )
    .unwrap();

    assert_eq!(snapshots(&harness).len(), 2);
    assert_eq!(newest_snapshot_wrote(&harness), (1, 1));
    assert_ne!(harness.current_entry_version_id(created), before);
}

#[test]
fn an_import_makes_one_snapshot_with_an_entry_version_per_event() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let file = freecal_core::ImportFile::new(
        "events.ics",
        support::ics(&format!(
            "{}{}",
            support::event("a", "DTSTART:20261005T090000Z", "DTEND:20261005T100000Z"),
            support::event("b", "DTSTART:20261006T090000Z", "DTEND:20261006T100000Z"),
        )),
    );
    let preview = core.preview_import(&file, home.id).unwrap();

    core.run_import(&preview, freecal_core::ExistingEvents::Update)
        .unwrap();

    assert_eq!(snapshots(&harness).len(), 1);
    assert_eq!(newest_snapshot_wrote(&harness), (2, 0));
}

/// ADR 0020, "An Undo": where nothing changed since, an Undo and its redo
/// bring back the Entry Versions themselves, each with a new Version Span,
/// and write none.
#[test]
fn an_undo_and_its_redo_bring_back_the_same_entry_versions() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();
    let first = harness.current_entry_version_id(created);
    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        EventDraft {
            title: "Dentist, again".into(),
            ..dentist(home.id)
        },
    )
    .unwrap();
    let second = harness.current_entry_version_id(created);
    let entry_versions = || harness.read_local_store::<i64>("SELECT COUNT(*) FROM entry_version");

    support::ctrl_z(&core);

    assert_eq!(snapshots(&harness).len(), 3);
    assert_eq!(newest_snapshot_wrote(&harness), (1, 1));
    assert_eq!(harness.current_entry_version_id(created), first);
    assert_eq!(entry_versions(), [2]);

    redo(&core);

    assert_eq!(snapshots(&harness).len(), 4);
    assert_eq!(newest_snapshot_wrote(&harness), (1, 1));
    assert_eq!(harness.current_entry_version_id(created), second);
    assert_eq!(entry_versions(), [2]);
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT \"begin\" FROM entry_version_span WHERE entry_version = {first} \
             ORDER BY \"begin\""
        )),
        [1, 3]
    );
}

/// The current Entry Versions' row IDs, and how many Entry Versions there are.
fn current_rows(harness: &Harness) -> (Vec<i64>, i64) {
    let current = harness.read_local_store("SELECT id FROM current_entry_version ORDER BY id");
    let all = harness.read_local_store::<i64>("SELECT COUNT(*) FROM entry_version");
    (current, all[0])
}

/// Runs `write`, then its Undo and its redo, and checks that each brings
/// back the current Entry Versions of before it as rows, writing none.
fn undo_and_redo_bring_back_rows(harness: &Harness, core: &freecal_core::Core, write: impl Fn()) {
    let before = current_rows(harness);
    write();
    let after = current_rows(harness);
    assert_ne!(after.0, before.0, "the write changed what is current");

    ctrl_z(core);
    assert_eq!(current_rows(harness), (before.0, after.1), "the Undo");
    redo(core);
    assert_eq!(current_rows(harness), after, "the redo");
}

/// ADR 0020, "An Undo": the same for a delete, whose Undo brings the
/// deleted Entry Version back, and for a create, whose redo does.
#[test]
fn a_delete_and_a_create_are_undone_and_redone_with_the_same_entry_versions() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap();

    undo_and_redo_bring_back_rows(&harness, &core, || {
        core.delete_event(&reference(&core, created)).unwrap();
    });
    ctrl_z(&core);
    undo_and_redo_bring_back_rows(&harness, &core, || {
        core.create_event(dentist(home.id)).unwrap();
    });
}

/// ADR 0020, "An Undo": the same for a move to another Calendar, and for
/// an edit of a Recurring Event and its Exception.
#[test]
fn a_move_and_an_edit_of_an_exception_are_undone_and_redone_with_the_same_entry_versions() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let created = core.create_event(dentist(home.id)).unwrap();
    undo_and_redo_bring_back_rows(&harness, &core, || {
        core.edit_event(
            &reference(&core, created),
            None,
            StaleChoice::Refuse,
            dentist(work.id),
        )
        .unwrap();
    });

    yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    let edit = |scope, title: &str, location: &str| {
        core.edit_occurrence(
            &reference(&core, &second.reference.identity),
            crate::support::choice(
                &core,
                &second.reference.identity,
                scope,
                scope == Scope::All,
            ),
            EventDraft {
                title: title.into(),
                location: location.into(),
                shown_times: second.shown_times,
                ..yoga_draft(home.id)
            },
        )
        .unwrap();
    };
    undo_and_redo_bring_back_rows(&harness, &core, || edit(Scope::This, "Yoga", "Park"));
    undo_and_redo_bring_back_rows(&harness, &core, || {
        edit(Scope::All, "Yoga, renamed", "Park");
    });
}

/// ADR 0023, "Consequences": a move to another Calendar is a delete and a
/// create, so each side is an Event of its own, and its Undo and redo put
/// the Entry Versions back on those two, adding no third.
#[test]
fn a_move_its_undo_and_its_redo_write_to_the_same_two_events() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    // The Event of the one current Entry Version, and how many Events there are.
    let events = || {
        let current =
            harness.read_local_store::<i64>("SELECT event_entry FROM current_entry_version");
        let all = harness.read_local_store::<i64>("SELECT COUNT(*) FROM event_entry");
        assert_eq!(current.len(), 1);
        (current[0], all[0])
    };
    let created = core.create_event(dentist(home.id)).unwrap();
    let (origin, _) = events();

    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        dentist(work.id),
    )
    .unwrap();
    let (target, _) = events();
    assert_ne!(target, origin);

    ctrl_z(&core);
    assert_eq!(events(), (origin, 2));
    redo(&core);
    assert_eq!(events(), (target, 2));
}
