//! Undo (ADR 0027): a Snapshot that takes back one earlier Snapshot, a
//! step, whole: each Event the step changed gets back the very Entry
//! Versions it had just before the step. And which step Ctrl+Z and redo
//! take back next.
//!
//! An Event is, as the Local Store keys it, a UID in one Calendar: a move
//! is taken back in both Calendars. An Undo happens only without a
//! Divergence: where an Event's current Entry Versions aren't exactly those
//! the step left, or FreeCal can't write one of the step's Calendars, the
//! step is blocked ([`UndoReply::Blocked`]): nothing is written, and it
//! stays the next one. An Undo is written through a [`SnapshotWriter`], so
//! that it is sent like any change.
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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::SnapshotWriter;
use super::{ContentAfterwards, ContentsAfterwards, SnapshotId, SnapshotOrigin, UserAction};
use crate::store::{DatabaseTransaction, EntryVersionId, StoredSnapshot, UidEvent};
use crate::{CalendarId, Result};

/// What an Undo took back, for its toast: the Snapshot it took back, the
/// change its toast names ([`NamedChange`]), the title of its Events where
/// they share one ([`shared_title`]), and how many Events the Undo changed
/// in each Calendar, by Calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub taken_back: SnapshotId,
    pub named_change: NamedChange,
    pub title: Option<String>,
    pub changed: Vec<ChangedIn>,
}

/// The change an Undo's toast names, by its origin and when it
/// was made: the Snapshot taken back, or, where that is an Undo, the change
/// it brings back, so a redo's toast names it as the first Undo's toast
/// did: following the Undos down, the first Snapshot that isn't an Undo.
/// Where the line no longer holds that Snapshot, the Snapshot taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NamedChange {
    pub origin: SnapshotOrigin,
    /// An instant, in RFC 3339 UTC.
    #[cfg_attr(test, ts(type = "string"))]
    pub made_at: DateTime<Utc>,
}

/// (new term) How many Events, UIDs in the Calendar `calendar`, an Undo
/// changed there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChangedIn {
    pub calendar: CalendarId,
    pub events: usize,
}

/// What Ctrl+Z or redo gives back: the Undo made, why the next step is
/// blocked, with nothing written, or that there is no step to take back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UndoReply {
    Undone(Undone),
    Blocked { reason: BlockedReason },
    NothingToTakeBack,
}

/// (new term) Why a step can't be taken back (ADR 0027). Where several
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

/// Takes back the step Ctrl+Z takes back next ([`ctrl_z_candidates`]).
pub(crate) fn ctrl_z(snapshot_writer: &mut SnapshotWriter) -> Result<UndoReply> {
    let undos = Undos::read(snapshot_writer.database_transaction())?;
    take_back_next(snapshot_writer, &undos, ctrl_z_candidates(&undos))
}

/// Takes back the Undo redo takes back next ([`redo_candidates`]).
pub(crate) fn redo(snapshot_writer: &mut SnapshotWriter) -> Result<UndoReply> {
    let undos = Undos::read(snapshot_writer.database_transaction())?;
    take_back_next(snapshot_writer, &undos, redo_candidates(&undos))
}

/// Takes back the first of `candidates` that is in effect, or says why it
/// is blocked, passing over those whose every Event is in a Read-only
/// Calendar. Checked at each call, as a read-only mark may have been removed
/// since.
fn take_back_next(
    snapshot_writer: &mut SnapshotWriter,
    undos: &Undos,
    candidates: Vec<&StoredSnapshot>,
) -> Result<UndoReply> {
    for step in candidates {
        let store = snapshot_writer.database_transaction();
        let events = undos.in_effect(store, step.id)?;
        // No failure: it is taken back already, or its Events went with
        // their Calendars.
        if events.is_empty() {
            continue;
        }
        let calendars: BTreeSet<CalendarId> =
            events.iter().map(|(calendar, _)| *calendar).collect();
        if undos.is_move(step) && calendars.len() < 2 {
            let reason = BlockedReason::CalendarRemoved;
            return Ok(UndoReply::Blocked { reason });
        }
        let mut read_only = Vec::new();
        for calendar in &calendars {
            if store.read_only(*calendar)?.calendar_read_only() {
                read_only.push(store.find_calendar(*calendar)?.name);
            }
        }
        // No failure: ADR 0027 passes over it until the mark goes.
        if read_only.len() == calendars.len() {
            continue;
        }
        if let Some(name) = read_only.into_iter().min() {
            let reason = BlockedReason::CalendarReadOnly { name };
            return Ok(UndoReply::Blocked { reason });
        }
        return take_back(snapshot_writer, undos, step, &events);
    }
    Ok(UndoReply::NothingToTakeBack)
}

/// Writes the Undo of `step`, whose Events in effect are `events`, each in
/// a Calendar that may be written, as `snapshot_writer`'s Snapshot; blocked,
/// writing nothing, where one isn't as the step left it.
fn take_back(
    snapshot_writer: &mut SnapshotWriter,
    undos: &Undos,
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
            assert_changed_by_a_sync(store, undos, step.id, event)?;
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
        named_change: undos.named_change(step),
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
            fields: before.fields.clone(),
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
    undos: &Undos,
    step: SnapshotId,
    (calendar, uid): &EventOf,
) -> Result<()> {
    let since = store.uid_snapshots_after(*calendar, uid, step)?;
    let synced = since.iter().any(|snapshot| {
        undos
            .origin(*snapshot)
            .is_some_and(SnapshotOrigin::is_incoming_sync)
    });
    assert!(
        synced,
        "a bug: Snapshot {} is blocked in Calendar {} by the user's own Snapshots {since:?}",
        step.0, calendar.0
    );
    Ok(())
}

/// The steps Ctrl+Z may take back (ADR 0027), newest first across all
/// Calendars: the user's own Snapshots; Incoming Sync Snapshots and Undos
/// are passed over. Newest by the line's order, not by when each was made:
/// with the computer's clock set back between two, taking back the older
/// one first would find its Event changed by the other.
fn ctrl_z_candidates(undos: &Undos) -> Vec<&StoredSnapshot> {
    undos
        .snapshots
        .values()
        .rev()
        .filter(|snapshot| snapshot.origin.is_users_own())
        .collect()
}

/// The Undos redo may take back (ADR 0027), newest first in the line's
/// order: those in effect that aren't themselves an Undo of an Undo, as that
/// is a redo, and that come after the user's newest change of their own.
fn redo_candidates(undos: &Undos) -> Vec<&StoredSnapshot> {
    let users_newest = ctrl_z_candidates(undos).first().map(|snapshot| snapshot.id);
    undos
        .snapshots
        .values()
        .rev()
        .take_while(|snapshot| Some(snapshot.id) != users_newest)
        .filter(|snapshot| {
            snapshot.undoes.is_some_and(|undone| {
                undos.origin(undone) != Some(SnapshotOrigin::Undo)
                    && undos.in_effect_somewhere(snapshot.id)
            })
        })
        .collect()
}

/// A Calendar and UID: an Event as the Local Store keys it, the unit an
/// Undo takes back.
type EventOf = (CalendarId, String);

/// The Events each Snapshot has taken back by an Undo in effect.
type TakenBack = HashMap<SnapshotId, HashSet<EventOf>>;

/// Whether `snapshot`'s change to `event` is taken back by an Undo in
/// effect, as `taken_back` says.
fn is_taken_back(taken_back: &TakenBack, snapshot: SnapshotId, event: &EventOf) -> bool {
    taken_back
        .get(&snapshot)
        .is_some_and(|events| events.contains(event))
}

/// The Undos on the line (new term): every Snapshot in the line's order,
/// the Events each Undo changed and, from them, the Events of each Snapshot
/// taken back.
struct Undos {
    snapshots: BTreeMap<SnapshotId, StoredSnapshot>,
    undo_events: HashMap<SnapshotId, HashSet<EventOf>>,
    taken_back: TakenBack,
}

impl Undos {
    fn read(store: &DatabaseTransaction) -> Result<Self> {
        Ok(Self::new(store.snapshots()?, store.undo_uids()?))
    }

    fn new(
        snapshots: Vec<StoredSnapshot>,
        undo_events: HashMap<SnapshotId, HashSet<EventOf>>,
    ) -> Self {
        let snapshots = snapshots
            .into_iter()
            .map(|snapshot| (snapshot.id, snapshot))
            .collect();
        let taken_back = taken_back(&snapshots, &undo_events);
        Self {
            snapshots,
            undo_events,
            taken_back,
        }
    }

    /// The Events of the Snapshot `snapshot` in effect: those it changed
    /// that no Undo in effect took back.
    fn in_effect(&self, store: &DatabaseTransaction, snapshot: SnapshotId) -> Result<Vec<EventOf>> {
        Ok(store
            .snapshot_uids(snapshot)?
            .into_iter()
            .filter(|event| !is_taken_back(&self.taken_back, snapshot, event))
            .collect())
    }

    /// Whether the Undo `undo` is in effect for any of the Events it
    /// changed.
    fn in_effect_somewhere(&self, undo: SnapshotId) -> bool {
        self.undo_events.get(&undo).is_some_and(|events| {
            events
                .iter()
                .any(|event| !is_taken_back(&self.taken_back, undo, event))
        })
    }

    /// `snapshot`, then the Snapshot it undoes, and so on down, while the
    /// line holds them.
    fn down_the_undos<'a>(
        &'a self,
        snapshot: &'a StoredSnapshot,
    ) -> impl Iterator<Item = &'a StoredSnapshot> {
        std::iter::successors(Some(snapshot), |current| {
            current
                .undoes
                .and_then(|undone| self.snapshots.get(&undone))
        })
    }

    /// The change an Undo of `snapshot` names ([`NamedChange`]): the
    /// first Snapshot down the Undos that isn't an Undo, else `snapshot`.
    fn named_change(&self, snapshot: &StoredSnapshot) -> NamedChange {
        let named = self
            .down_the_undos(snapshot)
            .last()
            .filter(|current| current.undoes.is_none())
            .unwrap_or(snapshot);
        NamedChange {
            origin: named.origin,
            made_at: named.made_at,
        }
    }

    /// Whether `snapshot` is a move between Calendars, or an Undo of one,
    /// however many Undos down. A move records it (ADR 0023), so one whose
    /// other Calendar was removed with its Entry Versions isn't taken for a
    /// creation or a deletion.
    fn is_move(&self, snapshot: &StoredSnapshot) -> bool {
        self.down_the_undos(snapshot).any(|current| {
            current.origin
                == (SnapshotOrigin::UserAction {
                    action: UserAction::MovedBetweenCalendars,
                })
        })
    }

    fn origin(&self, snapshot: SnapshotId) -> Option<SnapshotOrigin> {
        self.snapshots
            .get(&snapshot)
            .map(|snapshot| snapshot.origin)
    }
}

/// The Events of each Snapshot taken back by an Undo in effect, given the
/// Events each Undo changed, `undo_events`. An Undo is in effect for an
/// Event it changed while no Undo in effect took it back for that Event;
/// an Undo takes back an older Snapshot (the Store Check's
/// `undo_takes_back_an_older_snapshot`), so going newest first, each is
/// known before the Snapshot it takes back is reached.
fn taken_back(
    snapshots: &BTreeMap<SnapshotId, StoredSnapshot>,
    undo_events: &HashMap<SnapshotId, HashSet<EventOf>>,
) -> TakenBack {
    let mut taken_back: TakenBack = HashMap::new();
    for snapshot in snapshots.values().rev() {
        let Some(undone) = snapshot.undoes else {
            continue;
        };
        // No failure: an Undo with no Entry Versions left, all removed with
        // their Calendars (ADR 0023), takes back nothing that remains.
        let Some(events) = undo_events.get(&snapshot.id) else {
            continue;
        };
        let in_effect: Vec<EventOf> = events
            .iter()
            .filter(|event| !is_taken_back(&taken_back, snapshot.id, event))
            .cloned()
            .collect();
        taken_back.entry(undone).or_default().extend(in_effect);
    }
    taken_back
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
                .find(|version| version.fields.recurrence_id.is_none())
                .or(versions.first())
        })
        .expect("a step changes an Event it finds or leaves an Entry Version of")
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
    use std::collections::HashSet;

    use chrono::DateTime;

    use super::{
        EventOf, NamedChange, StoredSnapshot, Undos, ctrl_z_candidates, is_taken_back,
        redo_candidates,
    };
    use crate::CalendarId;
    use crate::history::{SnapshotId, SnapshotOrigin};

    const EDIT: SnapshotOrigin = SnapshotOrigin::EDITED;

    fn event(uid: &str) -> EventOf {
        (CalendarId(1), uid.to_owned())
    }

    /// Snapshots made one a minute apart, each `(origin, undoes)`; each
    /// Undo changed the Event "a".
    fn line(snapshots: &[(SnapshotOrigin, Option<i64>)]) -> Undos {
        let line: Vec<_> = snapshots
            .iter()
            .zip(1..)
            .map(|(&(origin, undoes), id)| StoredSnapshot {
                id: SnapshotId(id),
                made_at: DateTime::from_timestamp(id * 60, 0).unwrap(),
                origin,
                undoes: undoes.map(SnapshotId),
            })
            .collect();
        let undo_events = line
            .iter()
            .filter(|snapshot| snapshot.undoes.is_some())
            .map(|snapshot| (snapshot.id, HashSet::from([event("a")])))
            .collect();
        Undos::new(line, undo_events)
    }

    fn undo(of: i64) -> (SnapshotOrigin, Option<i64>) {
        (SnapshotOrigin::Undo, Some(of))
    }

    /// The first candidate whose Event "a" is in effect.
    fn ctrl_z_target(undos: &Undos) -> Option<SnapshotId> {
        ctrl_z_candidates(undos)
            .into_iter()
            .find(|snapshot| !is_taken_back(&undos.taken_back, snapshot.id, &event("a")))
            .map(|snapshot| snapshot.id)
    }

    fn redo_target(undos: &Undos) -> Option<SnapshotId> {
        redo_candidates(undos).first().map(|snapshot| snapshot.id)
    }

    #[test]
    fn ctrl_z_passes_over_incoming_syncs_undos_and_what_is_taken_back() {
        let snapshots = line(&[
            (SnapshotOrigin::Import, None),
            (EDIT, None),
            (EDIT, None),
            undo(3),
            (SnapshotOrigin::IncomingSync, None),
            (SnapshotOrigin::FirstSync, None),
        ]);

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(2)));
    }

    /// A redo brings its Snapshot back into effect.
    #[test]
    fn ctrl_z_takes_back_what_a_redo_brought_back() {
        let snapshots = line(&[(EDIT, None), undo(1), undo(2)]);

        assert_eq!(ctrl_z_target(&snapshots), Some(SnapshotId(1)));
    }

    /// A redo's toast names the change it brings back, else, where the
    /// line no longer holds that change, the Undo it takes back.
    #[test]
    fn an_undo_of_an_undo_names_the_change_it_brings_back() {
        let mut undos = line(&[(EDIT, None), undo(1), undo(2)]);
        let named = |undos: &Undos| undos.named_change(&undos.snapshots[&SnapshotId(3)]);
        let made_at = |id: i64| DateTime::from_timestamp(id * 60, 0).unwrap();

        assert_eq!(
            named(&undos),
            NamedChange {
                origin: EDIT,
                made_at: made_at(1),
            }
        );
        undos.snapshots.remove(&SnapshotId(1));
        assert_eq!(
            named(&undos),
            NamedChange {
                origin: SnapshotOrigin::Undo,
                made_at: made_at(3),
            }
        );
    }

    /// By its place in the line, not by when each was made.
    #[test]
    fn ctrl_z_takes_the_newest_in_the_line() {
        let mut undos = line(&[(EDIT, None), (EDIT, None)]);
        undos.snapshots.get_mut(&SnapshotId(2)).unwrap().made_at = DateTime::UNIX_EPOCH;

        assert_eq!(ctrl_z_target(&undos), Some(SnapshotId(2)));
    }

    /// An Undo takes back only the Events it changed: the Snapshot stays
    /// in effect for the others.
    #[test]
    fn a_snapshot_is_taken_back_per_event() {
        let undos = line(&[(EDIT, None), undo(1)]);

        assert_eq!(
            undos.taken_back[&SnapshotId(1)],
            HashSet::from([event("a")])
        );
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
        let synced = line(&[(EDIT, None), undo(1), (SnapshotOrigin::IncomingSync, None)]);
        let edited = line(&[(EDIT, None), undo(1), (EDIT, None)]);
        let imported = line(&[(EDIT, None), undo(1), (SnapshotOrigin::Import, None)]);

        assert_eq!(redo_target(&synced), Some(SnapshotId(2)));
        assert_eq!(redo_target(&edited), None);
        assert_eq!(redo_target(&imported), None);
    }
}
