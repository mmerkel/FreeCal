//! Undo (ADR 0020): a Snapshot that takes back one earlier Snapshot, its
//! content the outcome of the Event Comparison ([`compare_event`]) of each
//! Event that Snapshot changed, with the Event's versions just after it as
//! `base`, its current versions as `ours` and its versions just before it
//! as `theirs`; and which Snapshot Ctrl+Z and redo take back next.
//!
//! An Event is compared per Calendar and UID, as the Local Store keys it: a
//! move is taken back in both Calendars, each as its own Event. Until
//! ticket 181 asks first, an Undo that would leave out an Event (a
//! Conflict, a Calendar marked read-only or removed) is refused whole; and
//! until ticket 182 it is written through the Change Journal's
//! [`JournalTransaction`], so that it is sent like any change.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use super::{SnapshotId, TransactionOrigin, UserAction};
use crate::comparison::{
    EventVersionContent, OccurrenceOutcome, OnConflict, UidOutcome, UidVersions, compare_event,
    occurrence_keys,
};
use crate::event::NormalForm;
use crate::journal::JournalTransaction;
use crate::store::{StoredEvent, StoredSnapshot, Uid, UidEvent, second_version_of_an_occurrence};
use crate::unimplemented::UnimplementedFields;
use crate::{CalendarId, CoreError, EventId, Result};

/// What an Undo took back: the Undo's own Snapshot, the Snapshot it took
/// back and that Snapshot's origin, which its toast names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub undo: SnapshotId,
    pub taken_back: SnapshotId,
    pub origin: TransactionOrigin,
}

/// Takes back the Snapshot `target` as the Undo `journal_transaction`
/// writes: any Snapshot in effect, an Incoming Sync Snapshot included.
/// Refused, writing nothing, where it isn't found or is taken back already,
/// where it would change nothing, and, until ticket 181, where it would
/// leave out an Event.
pub(crate) fn undo_snapshot(
    journal_transaction: &mut JournalTransaction,
    target: SnapshotId,
) -> Result<Undone> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    take_back(journal_transaction, &snapshots, target)
}

/// Takes back the Snapshot Ctrl+Z takes back next ([`ctrl_z_target`]);
/// none when there is none.
pub(crate) fn ctrl_z(journal_transaction: &mut JournalTransaction) -> Result<Option<Undone>> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    ctrl_z_target(&snapshots)
        .map(|target| take_back(journal_transaction, &snapshots, target))
        .transpose()
}

/// Takes back the Undo redo takes back next ([`redo_target`]); none when
/// there is none.
pub(crate) fn redo(journal_transaction: &mut JournalTransaction) -> Result<Option<Undone>> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    redo_target(&snapshots)
        .map(|target| take_back(journal_transaction, &snapshots, target))
        .transpose()
}

/// The Snapshot Ctrl+Z takes back (ADR 0020, "Ctrl+Z"): the newest of the
/// user's own in effect, across all Calendars, by when each was made;
/// Incoming Sync Snapshots and Undos are passed over.
fn ctrl_z_target(snapshots: &[StoredSnapshot]) -> Option<SnapshotId> {
    let taken_back = taken_back(snapshots);
    snapshots
        .iter()
        .filter(|snapshot| snapshot.origin.is_users_own() && !taken_back.contains(&snapshot.id))
        .max_by_key(|snapshot| (snapshot.made_at, snapshot.id))
        .map(|snapshot| snapshot.id)
}

/// The Undo redo takes back (ADR 0020, "Redo"): the newest Undo in effect
/// that isn't itself an Undo of an Undo, as that is a redo; none once the
/// user made a change of their own after it.
fn redo_target(snapshots: &[StoredSnapshot]) -> Option<SnapshotId> {
    let taken_back = taken_back(snapshots);
    let newest = |snapshot: &&StoredSnapshot| (snapshot.made_at, snapshot.id);
    let origin = |id| {
        snapshots
            .iter()
            .find(|snapshot| snapshot.id == id)
            .map(|snapshot| snapshot.origin)
    };
    let undo = snapshots
        .iter()
        .filter(|snapshot| {
            snapshot.undoes.is_some_and(|undone| {
                origin(undone) != Some(TransactionOrigin::Undo)
                    && !taken_back.contains(&snapshot.id)
            })
        })
        .max_by_key(newest)?;
    let changed_since = snapshots
        .iter()
        .any(|snapshot| snapshot.origin.is_users_own() && newest(&snapshot) > newest(&undo));
    (!changed_since).then_some(undo.id)
}

/// The Snapshots taken back by an Undo in effect. An Undo takes back an
/// older Snapshot (the Store Check's `undo_takes_back_an_older_snapshot`),
/// so going newest first, each Undo is known to be in effect or not before
/// the Snapshot it takes back is reached.
fn taken_back(snapshots: &[StoredSnapshot]) -> HashSet<SnapshotId> {
    let mut taken_back = HashSet::new();
    for snapshot in snapshots.iter().rev() {
        if let Some(undone) = snapshot.undoes
            && !taken_back.contains(&snapshot.id)
        {
            taken_back.insert(undone);
        }
    }
    taken_back
}

/// One write of an Undo: the Event of the current Event Version `current`,
/// none for one the Undo creates, becomes `new`, none for a deletion.
struct Write {
    uid: String,
    current: Option<EventId>,
    new: Option<StoredEvent>,
}

impl Write {
    /// Deletions first, then replacements, then creations, so that no
    /// write meets a current Event Version that another write ends.
    fn order(&self) -> u8 {
        match (self.current, &self.new) {
            (Some(_), None) => 0,
            (Some(_), Some(_)) => 1,
            (None, _) => 2,
        }
    }
}

/// Takes back `target`, one of `snapshots`, as the Undo `journal_transaction`
/// writes ([`undo_snapshot`]).
fn take_back(
    journal_transaction: &mut JournalTransaction,
    snapshots: &[StoredSnapshot],
    target: SnapshotId,
) -> Result<Undone> {
    let target_snapshot = snapshots
        .iter()
        .find(|snapshot| snapshot.id == target)
        .ok_or(CoreError::SnapshotNotFound(target))?;
    if taken_back(snapshots).contains(&target) {
        return Err(CoreError::SnapshotTakenBack(target));
    }
    journal_transaction.undoes(target);
    let uids = journal_transaction
        .database_transaction()
        .snapshot_uids(target)?;
    // A move records it (ADR 0018), so one whose other Calendar was removed
    // with its Event Versions isn't taken for a creation or a deletion.
    let calendars: HashSet<CalendarId> = uids.iter().map(|(calendar, _)| *calendar).collect();
    if target_snapshot.origin
        == (TransactionOrigin::UserAction {
            action: UserAction::MovedBetweenCalendars,
        })
        && calendars.len() < 2
    {
        return Err(CoreError::MovedFromOrToRemovedCalendar(target));
    }
    let mut writes = Vec::new();
    for (calendar, uid) in uids {
        let store = journal_transaction.database_transaction();
        let (before, after) = store.uid_around_snapshot(calendar, &uid, target)?;
        let current = store.events_with_uid(Uid::In(calendar, &uid))?;
        writes.extend(compared(target, calendar, &uid, after, current, before)?);
    }
    writes.sort_by_key(Write::order);
    for write in writes {
        match (write.current, write.new) {
            (Some(current), Some(new)) => journal_transaction.replace(current, &new).map(drop)?,
            (Some(current), None) => journal_transaction.delete(current)?,
            (None, Some(new)) => journal_transaction.create(&write.uid, &new).map(drop)?,
            (None, None) => {}
        }
    }
    let undo = journal_transaction
        .snapshot()
        .ok_or(CoreError::UndoChangesNothing(target))?;
    Ok(Undone {
        undo,
        taken_back: target,
        origin: target_snapshot.origin,
    })
}

/// The writes that take back the change of the Snapshot `target` to the
/// UID `uid` in the Calendar `calendar`: compared with what it left behind,
/// `base`, the current versions `ours` and the versions it ended,
/// `theirs`. Refused as a Conflict where the comparison finds one.
fn compared(
    target: SnapshotId,
    calendar: CalendarId,
    uid: &str,
    base: Vec<UidEvent>,
    ours: Vec<UidEvent>,
    theirs: Vec<UidEvent>,
) -> Result<Vec<Write>> {
    let (base, _) = side(base);
    let (ours, our_rows) = side(ours);
    let (theirs, their_versions) = side(theirs);
    let UidOutcome::Decided(outcome) = compare_event(&base, &ours, &theirs, OnConflict::Report)
    else {
        return Err(CoreError::ChangedSinceSnapshot(target));
    };
    let mut writes = Vec::new();
    for (key, outcome) in outcome {
        let new = match outcome {
            OccurrenceOutcome::Unchanged | OccurrenceOutcome::Ours | OccurrenceOutcome::Agreed => {
                continue;
            }
            OccurrenceOutcome::Theirs => their_versions
                .get(&key)
                .map(|version| version.fields.clone()),
            OccurrenceOutcome::Combined(content) => Some(content.fields),
        };
        writes.push(Write {
            uid: uid.to_owned(),
            current: our_rows.get(&key).map(|row| row.id),
            new: new.map(|fields| StoredEvent {
                calendar_id: calendar,
                fields,
            }),
        });
    }
    Ok(writes)
}

/// One side of the comparison, with its Event Versions under the key of
/// their Occurrence, for pairing the outcome with them.
type ComparedSide = (UidVersions, BTreeMap<Option<NormalForm>, UidEvent>);

/// One side of the comparison from the Event Versions `versions` of one
/// UID, which were all current at one time. Two of them for one Occurrence
/// break the Local Store's invariant that the Store Check checks: a Local
/// Store Malfunction, and FreeCal stops. Event Versions don't hold the
/// Unimplemented Fields yet (ticket 186).
fn side(versions: Vec<UidEvent>) -> ComparedSide {
    let keys = occurrence_keys(versions.iter().map(|version| &version.fields));
    let compared = UidVersions::new(versions.iter().map(|version| EventVersionContent {
        fields: version.fields.clone(),
        unimplemented: UnimplementedFields::default(),
    }))
    .unwrap_or_else(|second| second_version_of_an_occurrence(&versions[second]));
    (compared, keys.into_iter().zip(versions).collect())
}

#[cfg(test)]
mod tests {
    use super::{StoredSnapshot, ctrl_z_target, redo_target};
    use crate::history::{SnapshotId, TransactionOrigin};

    const EDIT: TransactionOrigin = TransactionOrigin::EDITED;

    /// Snapshots made one a minute apart, each `(origin, undoes)`.
    fn line(snapshots: &[(TransactionOrigin, Option<i64>)]) -> Vec<StoredSnapshot> {
        snapshots
            .iter()
            .zip(1..)
            .map(|(&(origin, undoes), id)| StoredSnapshot {
                id: SnapshotId(id),
                made_at: id * 60,
                origin,
                undoes: undoes.map(SnapshotId),
            })
            .collect()
    }

    fn undo(of: i64) -> (TransactionOrigin, Option<i64>) {
        (TransactionOrigin::Undo, Some(of))
    }

    #[test]
    fn ctrl_z_passes_over_incoming_syncs_undos_and_what_is_taken_back() {
        let snapshots = line(&[
            (TransactionOrigin::Import, None),
            (EDIT, None),
            (EDIT, None),
            undo(3),
            (TransactionOrigin::IncomingSync, None),
            (TransactionOrigin::FirstSync, None),
        ]);

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(2)));
    }

    /// A redo brings its Snapshot back into effect.
    #[test]
    fn ctrl_z_takes_back_what_a_redo_brought_back() {
        let snapshots = line(&[(EDIT, None), undo(1), undo(2)]);

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(1)));
    }

    /// By when each was made, not by its place in the line.
    #[test]
    fn ctrl_z_takes_the_newest_by_when_it_was_made() {
        let mut snapshots = line(&[(EDIT, None), (EDIT, None)]);
        snapshots[1].made_at = 0;

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(1)));
    }

    #[test]
    fn redo_takes_back_the_newest_undo_in_effect_but_not_a_redo() {
        let both = line(&[(EDIT, None), (EDIT, None), undo(2), undo(1)]);
        let one_redone = line(&[(EDIT, None), (EDIT, None), undo(2), undo(1), undo(4)]);
        let both_redone = line(&[
            (EDIT, None),
            (EDIT, None),
            undo(2),
            undo(1),
            undo(4),
            undo(3),
        ]);

        assert_eq!(redo_target(&both), Some(SnapshotId(4)));
        assert_eq!(redo_target(&one_redone), Some(SnapshotId(3)));
        assert_eq!(redo_target(&both_redone), None);
    }

    /// Syncs don't end it; a change of the user's own does, an import too.
    #[test]
    fn redo_ends_with_the_users_next_change() {
        let synced = line(&[
            (EDIT, None),
            undo(1),
            (TransactionOrigin::IncomingSync, None),
        ]);
        let edited = line(&[(EDIT, None), undo(1), (EDIT, None)]);
        let imported = line(&[(EDIT, None), undo(1), (TransactionOrigin::Import, None)]);

        assert_eq!(redo_target(&synced), Some(SnapshotId(2)));
        assert_eq!(redo_target(&edited), None);
        assert_eq!(redo_target(&imported), None);
    }

    /// The Change Journal's undo names no Snapshot it takes back (until
    /// ticket 182): it takes back nothing, and isn't redone.
    #[test]
    fn an_undo_naming_no_snapshot_takes_back_nothing() {
        let snapshots = line(&[(EDIT, None), (TransactionOrigin::Undo, None)]);

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(1)));
        assert_eq!(redo_target(&snapshots), None);
    }
}
