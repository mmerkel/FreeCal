//! The Event Versions and Snapshots behind the core interface (ticket 178,
//! ADR 0018, "Event Versions" and "Snapshots"): a write adds Event Versions
//! and ends the ones they replace, in one Snapshot, and never changes a row.

mod support;

use freecal_core::{Calendar, Colour, CombinedEventKey, Core, EventDraft, RepeatEnd, Scope};
use support::{Harness, dentist, on, yoga};

fn calendar(core: &Core, name: &str) -> Calendar {
    let local = core.list_accounts().unwrap()[0].id;
    core.create_calendar(local, name, Colour::parse("#3366cc").unwrap())
        .unwrap()
}

fn snapshots(harness: &Harness) -> Vec<i64> {
    harness.read_local_store("SELECT id FROM snapshot ORDER BY id")
}

/// The row ID of the current Event Version that `key` names.
fn current_row(harness: &Harness, key: &CombinedEventKey) -> i64 {
    let condition = harness.event_row(key);
    condition.strip_prefix("id = ").unwrap().parse().unwrap()
}

#[test]
fn an_edit_ends_the_event_version_and_adds_one_behind_the_same_key() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    let before = current_row(&harness, &created.combined_event_key);

    let edited = core
        .edit_event(
            &created.combined_event_key,
            EventDraft {
                title: "Dentist, again".into(),
                ..dentist(home.id)
            },
        )
        .unwrap()
        .value;

    assert_eq!(edited.combined_event_key, created.combined_event_key);
    let after = current_row(&harness, &created.combined_event_key);
    assert_ne!(after, before);
    let [created_in, edited_in] = snapshots(&harness)[..] else {
        panic!("two Snapshots");
    };
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT \"begin\" FROM event_version WHERE id = {before} AND \"end\" = {edited_in}"
        )),
        [created_in]
    );
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT \"begin\" FROM event_version WHERE id = {after} AND \"end\" IS NULL"
        )),
        [edited_in]
    );
}

#[test]
fn an_edit_that_changes_nothing_makes_no_snapshot_and_no_row() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    let before = current_row(&harness, &created.combined_event_key);

    core.edit_event(&created.combined_event_key, dentist(home.id))
        .unwrap();

    assert_eq!(snapshots(&harness).len(), 1);
    assert_eq!(current_row(&harness, &created.combined_event_key), before);
    assert_eq!(
        harness.read_local_store::<i64>("SELECT COUNT(*) FROM event_version"),
        [1]
    );
}

#[test]
fn an_edit_of_every_occurrence_writes_all_its_event_versions_in_one_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let key = yoga(&core, home.id, RepeatEnd::Count { count: 3 });
    let second = on(&core, "2026-10-12");
    core.edit_occurrence(
        &key,
        second.recurrence_id.as_deref().unwrap(),
        Scope::This,
        false,
        EventDraft {
            location: "Park".into(),
            shown_times: second.shown_times,
            ..yoga_draft(home.id)
        },
    )
    .unwrap();
    let before = snapshots(&harness);

    core.edit_occurrence(
        &key,
        second.recurrence_id.as_deref().unwrap(),
        Scope::All,
        true,
        EventDraft {
            title: "Yoga, renamed".into(),
            ..yoga_draft(home.id)
        },
    )
    .unwrap();

    let after = snapshots(&harness);
    assert_eq!(after.len(), before.len() + 1);
    let last = after[after.len() - 1];
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM event_version WHERE \"begin\" = {last} AND \"end\" IS NULL"
        )),
        [2],
        "the Recurring Event and its Exception"
    );
    assert_eq!(
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM event_version WHERE \"end\" = {last}"
        )),
        [2]
    );
}

fn yoga_draft(calendar_id: freecal_core::CalendarId) -> EventDraft {
    EventDraft {
        repeat: Some(support::weekly(RepeatEnd::Count { count: 3 })),
        ..support::draft(
            calendar_id,
            "Yoga",
            support::timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
        )
    }
}

/// ADR 0018, "Snapshots": the Event Versions current at Snapshot `N` are
/// those that began at or before it and didn't end by it.
#[test]
fn a_calendar_reads_as_it_was_at_each_snapshot() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let dentist_key = core
        .create_event(dentist(home.id))
        .unwrap()
        .value
        .combined_event_key;
    let lunch = core
        .create_event(EventDraft {
            title: "Lunch".into(),
            ..dentist(home.id)
        })
        .unwrap()
        .value
        .combined_event_key;
    core.edit_event(
        &dentist_key,
        EventDraft {
            title: "Dentist, again".into(),
            ..dentist(home.id)
        },
    )
    .unwrap();
    core.delete_event(&lunch).unwrap();

    let at = |snapshot: i64| -> Vec<String> {
        harness.read_local_store(&format!(
            "SELECT title FROM event_version WHERE calendar_id = {} \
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

/// How many Event Versions began and how many ended with the newest
/// Snapshot.
fn newest_snapshot_wrote(harness: &Harness) -> (i64, i64) {
    let newest = *snapshots(harness).last().expect("a Snapshot");
    let count = |column: &str| {
        harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM event_version WHERE \"{column}\" = {newest}"
        ))[0]
    };
    (count("begin"), count("end"))
}

#[test]
fn a_reschedule_makes_one_snapshot_that_replaces_the_event_version() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    let before = current_row(&harness, &created.combined_event_key);

    core.reschedule_event(
        &created.combined_event_key,
        support::timed("2026-10-05T11:00:00", "2026-10-05T12:00:00"),
    )
    .unwrap();

    assert_eq!(snapshots(&harness).len(), 2);
    assert_eq!(newest_snapshot_wrote(&harness), (1, 1));
    assert_ne!(current_row(&harness, &created.combined_event_key), before);
}

#[test]
fn an_import_makes_one_snapshot_with_an_event_version_per_event() {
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

#[test]
fn an_undo_makes_one_snapshot_that_puts_the_earlier_content_back_in_a_new_row() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core.create_event(dentist(home.id)).unwrap().value;
    let first = current_row(&harness, &created.combined_event_key);
    let edit = core
        .edit_event(
            &created.combined_event_key,
            EventDraft {
                title: "Dentist, again".into(),
                ..dentist(home.id)
            },
        )
        .unwrap()
        .journal_transaction
        .unwrap();

    core.undo(
        freecal_core::UndoTarget::JournalTransaction { id: edit },
        None,
    )
    .unwrap();

    assert_eq!(snapshots(&harness).len(), 3);
    assert_eq!(newest_snapshot_wrote(&harness), (1, 1));
    let now = current_row(&harness, &created.combined_event_key);
    assert_ne!(now, first, "a copy, not the earlier row");
    assert_eq!(
        harness.read_local_store::<String>(&format!(
            "SELECT title FROM event_version WHERE id = {now}"
        )),
        ["Dentist"]
    );
}
