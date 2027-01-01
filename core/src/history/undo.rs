//! Undo and redo (ADR 0020, "An Undo", "A redo"): a Snapshot that takes
//! back one earlier Snapshot, an Undo Step, whole, and records it in `undoes`:
//! each Event the step changed gets back the very Entry Versions it had
//! just before the step. And which step Ctrl+Z and redo take back next: they
//! scan the line, the [`UndoHistory`].
//!
//! An Event is, as the Local Store keys it, a UID in one Calendar: a move
//! is taken back in both Calendars. An Undo or redo happens only without a
//! Divergence (ADR 0027): where an Event's current Entry Versions aren't
//! exactly those the step left, or FreeCal can't write one of the step's
//! Calendars, the step is blocked ([`UndoReply::Blocked`]): nothing is
//! written, and it stays the next one. An Undo is written through a
//! [`SnapshotWriter`], so that it is sent like any change.
//!
//! **Only a sync changes an Event behind a step's back**, so only it makes
//! a Divergence, whatever steps were passed over before. The user's own
//! changes, Undos and redos are taken back newest first, in the line's
//! order, and an Undo brings back the very Entry Versions. A step taken
//! back past another shares no Event with it: Ctrl+Z and redo pass over a
//! step only while all its Events are in Read-only Calendars, and take back
//! only one with none there. The walks in `core/tests/undo.rs` test this.
//! [`assert_changed_by_a_sync`] stops FreeCal where an Event blocks a step
//! though no sync changed it since; it doesn't tell apart an Event that both
//! a sync and a change of the user's own not taken back stand in the way of.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::SnapshotWriter;
use super::{ContentAfterwards, ContentsAfterwards, SnapshotId, SnapshotOrigin, UserAction};
use crate::store::{DatabaseTransaction, EntryVersionId, StoredSnapshot, UidEvent};
use crate::{CalendarId, Result};

/// What an Undo or a redo took back, for its toast: the Snapshot it took
/// back, the change its toast names ([`NamedChange`]), the title of its
/// Events where they share one ([`shared_title`]), and how many Events the
/// Undo or redo changed in each Calendar, by Calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub taken_back: SnapshotId,
    pub named_change: NamedChange,
    pub title: Option<String>,
    pub changed: Vec<ChangedIn>,
}

/// The change the toast of an Undo or a redo names, by its origin and when
/// it was made: the first change of the user's own from the Snapshot taken
/// back down by `undoes`, so a redo's toast names what it brings back, as
/// the Undo's toast did. Where the line no longer holds that change, the
/// Snapshot taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NamedChange {
    pub origin: SnapshotOrigin,
    /// An instant, in RFC 3339 UTC.
    #[cfg_attr(test, ts(type = "string"))]
    pub made_at: DateTime<Utc>,
}

/// How many Events, UIDs in the Calendar `calendar`, an Undo or
/// a redo changed there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChangedIn {
    pub calendar: CalendarId,
    pub events: usize,
}

/// What Ctrl+Z or redo gives back: the Undo or redo made, why the next step
/// is blocked, with nothing written, or that there is no step to take back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UndoReply {
    Undone(Undone),
    Blocked { reason: BlockedReason },
    NothingToTakeBack,
}

/// Why a step can't be taken back (ADR 0027). Where several
/// reasons apply, a Calendar's is named before an Event's, and a removed
/// Calendar's first, as nothing ends that one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlockedReason {
    /// The step is a move, and one of its Calendars was removed.
    CalendarRemoved,
    /// One of the step's Calendars, named `name`, is a Read-only Calendar;
    /// of several, the first by name.
    CalendarReadOnly { name: String },
    /// The server changed one of the step's Events since, titled `title`;
    /// of several, the first by title.
    ChangedOnServer { title: String },
}

/// Takes back the step Ctrl+Z takes back next
/// ([`UndoHistory::ctrl_z_candidates`]).
pub(crate) fn ctrl_z(snapshot_writer: &mut SnapshotWriter) -> Result<UndoReply> {
    let history = UndoHistory::read(snapshot_writer.database_transaction())?;
    take_back_next(snapshot_writer, &history, history.ctrl_z_candidates())
}

/// Takes back the Undo redo takes back next
/// ([`UndoHistory::redo_candidates`]).
pub(crate) fn redo(snapshot_writer: &mut SnapshotWriter) -> Result<UndoReply> {
    let history = UndoHistory::read(snapshot_writer.database_transaction())?;
    take_back_next(snapshot_writer, &history, history.redo_candidates())
}

/// Takes back the first of `candidates`, or says why it is blocked, passing
/// over those whose every Event is in a Read-only Calendar (ADR 0020,
/// "Snapshots only in Read-only Calendars aren't in the list"). Checked at
/// each call, as a read-only mark may have been removed since.
fn take_back_next<'a>(
    snapshot_writer: &mut SnapshotWriter,
    history: &UndoHistory,
    candidates: impl Iterator<Item = &'a StoredSnapshot>,
) -> Result<UndoReply> {
    for step in candidates {
        let store = snapshot_writer.database_transaction();
        let events = store.snapshot_uids(step.id)?;
        assert!(
            !events.is_empty(),
            "a bug: Snapshot {} changed no Event (the Store Check's `snapshot_has_version_span`)",
            step.id.0
        );
        let calendars: BTreeSet<CalendarId> =
            events.iter().map(|(calendar, _)| *calendar).collect();
        if history.is_move(step) && calendars.len() < 2 {
            let reason = BlockedReason::CalendarRemoved;
            return Ok(UndoReply::Blocked { reason });
        }
        let mut read_only = Vec::new();
        for calendar in &calendars {
            if store.read_only(*calendar)?.calendar_read_only() {
                read_only.push(store.find_calendar(*calendar)?.name);
            }
        }
        // No failure: it is back in its place once the mark goes.
        if read_only.len() == calendars.len() {
            continue;
        }
        // ADR 0020, "An Undo": what the Undo or redo took back is dropped,
        // and with it what taking it back would have to know, as whether it
        // is a move, so Ctrl+Z and redo end here.
        if step.undoes.is_none() && !step.origin.is_users_own() {
            return Ok(UndoReply::NothingToTakeBack);
        }
        if let Some(name) = read_only.into_iter().min() {
            let reason = BlockedReason::CalendarReadOnly { name };
            return Ok(UndoReply::Blocked { reason });
        }
        return take_back(snapshot_writer, history, step, &events);
    }
    Ok(UndoReply::NothingToTakeBack)
}

/// Writes the Undo or redo that takes back `step`, which changed `events`,
/// each in a Calendar that may be written, as `snapshot_writer`'s Snapshot;
/// blocked, writing nothing, where one isn't as the step left it.
fn take_back(
    snapshot_writer: &mut SnapshotWriter,
    history: &UndoHistory,
    step: &StoredSnapshot,
    events: &[EventOf],
) -> Result<UndoReply> {
    let store = snapshot_writer.database_transaction();
    let mut contents = ContentsAfterwards::new();
    let mut titles = Vec::new();
    let mut diverged = Vec::new();
    let mut changed: BTreeMap<CalendarId, usize> = BTreeMap::new();
    for event @ (calendar, uid) in events {
        let (before, after) = store.uid_around_snapshot(*calendar, uid, step.id)?;
        let current = store.events_with_uid(*calendar, uid)?;
        let title = title_of([&current, &after, &before]);
        if ids(&current) != ids(&after) {
            assert_changed_by_a_sync(store, history, step.id, event)?;
            diverged.push(title.clone());
        }
        titles.push(title);
        *changed.entry(*calendar).or_default() += 1;
        contents.extend(as_before(&before, &after));
    }
    if let Some(title) = diverged.into_iter().min() {
        let reason = BlockedReason::ChangedOnServer { title };
        return Ok(UndoReply::Blocked { reason });
    }
    snapshot_writer.undoes(step.id);
    snapshot_writer.write_contents(&contents)?;
    assert!(
        snapshot_writer.made().is_some(),
        "a step left each Event it changed another than before"
    );
    Ok(UndoReply::Undone(Undone {
        taken_back: step.id,
        named_change: history.named_change(step),
        title: shared_title(titles.iter().map(String::as_str)),
        changed: changed
            .into_iter()
            .map(|(calendar, events)| ChangedIn { calendar, events })
            .collect(),
    }))
}

/// Which Entry Versions `versions` are.
fn ids(versions: &[UidEvent]) -> BTreeSet<EntryVersionId> {
    versions.iter().map(|version| version.id).collect()
}

/// What is written so that one Event has the Entry Versions `before` a step
/// again, where it has those `after` it now: each the step ended is brought
/// back, each it began ends. Those it left alone are written nothing.
fn as_before(before: &[UidEvent], after: &[UidEvent]) -> ContentsAfterwards {
    let (ids_before, ids_after) = (ids(before), ids(after));
    let began = after.iter().filter(|after| !ids_before.contains(&after.id));
    let ended = before
        .iter()
        .filter(|before| !ids_after.contains(&before.id));
    let mut contents: ContentsAfterwards = began.map(|after| (after.event_entry, None)).collect();
    contents.extend(ended.map(|before| {
        let brought_back = ContentAfterwards::BroughtBack {
            id: before.id,
            content: before.content.clone(),
        };
        (before.event_entry, Some(brought_back))
    }));
    contents
}

/// Stops FreeCal unless an Incoming Sync Snapshot changed the Event `event`
/// since the Snapshot `step`, which left it other than it is now: the
/// user's own Snapshots since are all taken back (see the module), so one
/// of them blocking a step is a bug (ADR 0021), not something to tell the
/// user as the server's change.
fn assert_changed_by_a_sync(
    store: &DatabaseTransaction,
    history: &UndoHistory,
    step: SnapshotId,
    (calendar, uid): &EventOf,
) -> Result<()> {
    let since = store.uid_snapshots_after(*calendar, uid, step)?;
    // The Undo History holds every Snapshot but the syncs'.
    let synced = since
        .iter()
        .any(|snapshot| !history.steps.contains_key(snapshot));
    assert!(
        synced,
        "a bug: Snapshot {} is blocked in Calendar {} by the user's own Snapshots {since:?}",
        step.0, calendar.0
    );
    Ok(())
}

/// A Calendar and UID: an Event as the Local Store keys it, the unit an
/// Undo or a redo takes back.
type EventOf = (CalendarId, String);

/// The Undo History (ADR 0020, "Ctrl+Z and redo scan the line"): every
/// Snapshot that isn't an Incoming Sync Snapshot, in the line's order, the
/// order of their IDs, not by when each was made: with the computer's clock
/// set back between two, taking back the older one first would find its
/// Event changed by the other. Undos are its Back Undo Steps, every other
/// Snapshot in it is a Forward Undo Step.
struct UndoHistory {
    steps: BTreeMap<SnapshotId, StoredSnapshot>,
    /// The Snapshots taken back: those an Undo or a redo names in `undoes`.
    taken_back: HashSet<SnapshotId>,
}

impl UndoHistory {
    fn read(store: &DatabaseTransaction) -> Result<Self> {
        Ok(Self::new(store.snapshots()?))
    }

    fn new(line: Vec<StoredSnapshot>) -> Self {
        let steps: BTreeMap<_, _> = line
            .into_iter()
            .filter(|snapshot| !snapshot.origin.is_incoming_sync())
            .map(|snapshot| (snapshot.id, snapshot))
            .collect();
        let taken_back = steps.values().filter_map(|step| step.undoes).collect();
        Self { steps, taken_back }
    }

    /// The steps Ctrl+Z may take back, newest first across all Calendars:
    /// the Forward Undo Steps not taken back.
    fn ctrl_z_candidates(&self) -> impl Iterator<Item = &StoredSnapshot> {
        self.steps
            .values()
            .rev()
            .filter(|step| step.origin.is_forward_step() && !self.taken_back.contains(&step.id))
    }

    /// The Undos redo may take back, newest first: those not taken back
    /// that come after the user's newest change of their own.
    fn redo_candidates(&self) -> impl Iterator<Item = &StoredSnapshot> {
        self.steps
            .values()
            .rev()
            .take_while(|step| !step.origin.is_users_own())
            .filter(|step| {
                step.origin == SnapshotOrigin::Undo && !self.taken_back.contains(&step.id)
            })
    }

    /// `step`, then the Snapshot it takes back, and so on down, while the
    /// line holds them.
    fn down_by_undoes<'a>(
        &'a self,
        step: &'a StoredSnapshot,
    ) -> impl Iterator<Item = &'a StoredSnapshot> {
        std::iter::successors(Some(step), |current| {
            current.undoes.and_then(|undone| self.steps.get(&undone))
        })
    }

    /// The change an Undo or a redo of `step` names ([`NamedChange`]).
    fn named_change(&self, step: &StoredSnapshot) -> NamedChange {
        let named = self
            .down_by_undoes(step)
            .find(|current| current.origin.is_users_own())
            .unwrap_or(step);
        NamedChange {
            origin: named.origin,
            made_at: named.made_at,
        }
    }

    /// Whether `step` is a move between Calendars, or takes one back or
    /// brings one back, however many Snapshots down. A move records it (ADR
    /// 0023), so one whose other Calendar was removed with its Entry
    /// Versions isn't taken for a creation or a deletion.
    fn is_move(&self, step: &StoredSnapshot) -> bool {
        self.down_by_undoes(step).any(|current| {
            current.origin
                == (SnapshotOrigin::UserAction {
                    action: UserAction::MovedBetweenCalendars,
                })
        })
    }
}

/// The title an Event, a UID in one Calendar, is named by: that of its
/// Event that isn't an Exception, else of its first Exception, in the first
/// of `sides` holding a version, newest first (as it is now, as the step
/// left it, as it was before).
fn title_of(sides: [&[UidEvent]; 3]) -> String {
    sides
        .into_iter()
        .find_map(|versions| {
            versions
                .iter()
                .find(|version| version.content.fields.recurrence_id.is_none())
                .or(versions.first())
        })
        .expect("a step changes an Event it finds or leaves an Entry Version of")
        .content
        .fields
        .title
        .clone()
}

/// The title every one of `titles` is, none where they differ or there are
/// none: a toast names a Snapshot's Events by it.
fn shared_title<'a>(mut titles: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = titles.next()?;
    titles.all(|title| title == first).then(|| first.to_owned())
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;

    use super::{NamedChange, StoredSnapshot, UndoHistory};
    use crate::history::{SnapshotId, SnapshotOrigin};

    const EDIT: SnapshotOrigin = SnapshotOrigin::EDITED;

    /// Snapshots made one a minute apart, each `(origin, undoes)`, numbered
    /// from 1.
    fn line(snapshots: &[(SnapshotOrigin, Option<i64>)]) -> Vec<StoredSnapshot> {
        snapshots
            .iter()
            .zip(1..)
            .map(|(&(origin, undoes), id)| StoredSnapshot {
                id: SnapshotId(id),
                made_at: DateTime::from_timestamp(id * 60, 0).unwrap(),
                origin,
                undoes: undoes.map(SnapshotId),
            })
            .collect()
    }

    fn undo(of: i64) -> (SnapshotOrigin, Option<i64>) {
        (SnapshotOrigin::Undo, Some(of))
    }

    fn redo(of: i64) -> (SnapshotOrigin, Option<i64>) {
        (SnapshotOrigin::Redo, Some(of))
    }

    /// The Snapshots Ctrl+Z may take back in the line `snapshots`.
    fn ctrl_z(snapshots: &[(SnapshotOrigin, Option<i64>)]) -> Vec<i64> {
        let history = UndoHistory::new(line(snapshots));
        history.ctrl_z_candidates().map(|step| step.id.0).collect()
    }

    /// The Undos redo may take back in the line `snapshots`.
    fn redoes(snapshots: &[(SnapshotOrigin, Option<i64>)]) -> Vec<i64> {
        let history = UndoHistory::new(line(snapshots));
        history.redo_candidates().map(|step| step.id.0).collect()
    }

    #[test]
    fn ctrl_z_passes_over_incoming_syncs_undos_and_what_is_taken_back() {
        let found = ctrl_z(&[
            (SnapshotOrigin::Import, None),
            (EDIT, None),
            (EDIT, None),
            undo(3),
            (SnapshotOrigin::IncomingSync, None),
            (SnapshotOrigin::FirstSync, None),
        ]);

        assert_eq!(found, [2, 1]);
    }

    /// Not the change the redo brought back, which stays taken back.
    #[test]
    fn ctrl_z_takes_back_a_redo() {
        assert_eq!(ctrl_z(&[(EDIT, None), undo(1), redo(2)]), [3]);
        assert_eq!(ctrl_z(&[(EDIT, None), undo(1), redo(2), undo(3)]), [0; 0]);
    }

    /// A redo's toast names the change it brings back, else, where the
    /// line no longer holds that change, the Undo it takes back.
    #[test]
    fn a_redo_names_the_change_it_brings_back() {
        let named = |line: Vec<StoredSnapshot>| {
            let history = UndoHistory::new(line);
            history.named_change(&history.steps[&SnapshotId(4)])
        };
        let made_at = |id: i64| DateTime::from_timestamp(id * 60, 0).unwrap();
        let mut kept = line(&[(EDIT, None), undo(1), redo(2), undo(3)]);

        assert_eq!(
            named(kept.clone()),
            NamedChange {
                origin: EDIT,
                made_at: made_at(1),
            }
        );
        kept.remove(0);
        kept[0].undoes = None;
        assert_eq!(
            named(kept),
            NamedChange {
                origin: SnapshotOrigin::Undo,
                made_at: made_at(4),
            }
        );
    }

    /// By its place in the line, not by when each was made.
    #[test]
    fn ctrl_z_takes_the_newest_in_the_line() {
        let mut line = line(&[(EDIT, None), (EDIT, None)]);
        line[1].made_at = DateTime::UNIX_EPOCH;
        let history = UndoHistory::new(line);

        let newest = history.ctrl_z_candidates().next();
        assert_eq!(newest.map(|step| step.id), Some(SnapshotId(2)));
    }

    #[test]
    fn redo_takes_back_the_newest_undo_not_taken_back() {
        let both = [(EDIT, None), (EDIT, None), undo(2), undo(1)];
        let one_redone = [both.as_slice(), &[redo(4)]].concat();
        let both_redone = [one_redone.as_slice(), &[redo(3)]].concat();
        let undone_again = [both_redone.as_slice(), &[undo(6)]].concat();

        assert_eq!(redoes(&both), [4, 3]);
        assert_eq!(redoes(&one_redone), [3]);
        assert_eq!(redoes(&both_redone), [0; 0]);
        assert_eq!(redoes(&undone_again), [7]);
    }

    /// Syncs don't end it; a change of the user's own does, an import too.
    #[test]
    fn redo_ends_with_the_users_next_change() {
        let then = |origin| redoes(&[(EDIT, None), undo(1), (origin, None)]);

        assert_eq!(then(SnapshotOrigin::IncomingSync), [2]);
        assert_eq!(then(EDIT), [0; 0]);
        assert_eq!(then(SnapshotOrigin::Import), [0; 0]);
    }
}
