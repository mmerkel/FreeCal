//! Undo (ADR 0020): a Snapshot that takes back one earlier Snapshot, its
//! content the outcome of the Event Comparison ([`compare_event`]) of each
//! Event that Snapshot changed, with the Event's versions just after it as
//! `base`, its current versions as `ours` and its versions just before it
//! as `theirs`; and which Snapshot Ctrl+Z and redo take back next.
//!
//! An Event is compared per Calendar and UID, as the Local Store keys it: a
//! move is taken back in both Calendars, each as its own Event. A Snapshot
//! is in effect for each of its Events that no Undo in effect changed in
//! taking it back ([`TakenBack`]), so what an Undo left out stays in effect.
//! An Undo that would leave out an Event (a Conflict, a Calendar marked
//! read-only or removed) writes nothing and reports it ([`AsksFirst`]) until
//! the caller answers ([`UndoAnswer`]). An Undo is written through a
//! [`SnapshotWriter`], so that it is sent like any change.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::SnapshotWriter;
use super::versions::EntryVersionColumns;
use super::{
    ContentAfterwards, ContentsAfterwards, SnapshotId, SnapshotOrigin, UserAction, row_content,
};
use crate::comparison::{
    OccurrenceOutcome, OnConflict, Side, UidOutcome, UidVersions, compare_event,
};
use crate::event::{EventFields, EventSchedule, RecurrenceId};
use crate::store::{
    DatabaseTransaction, EventEntryId, StoredSnapshot, UidEvent, second_version_of_an_occurrence,
};
use crate::{CalendarId, CoreError, Result};

/// What an Undo took back, for its toast: the Undo's own Snapshot, the
/// Snapshot it took back, the change its toast names ([`NamedChange`]),
/// the title of its Events where they share one ([`shared_title`]), and
/// how many Events the Undo changed in each Calendar, by Calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Undone {
    pub undo: SnapshotId,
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

/// (new term) What a call for an Undo, Ctrl+Z or redo gives back: the Undo
/// made, or, where it would leave out an Event, what it would leave out,
/// with nothing written (ADR 0020, "Asking first").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UndoReply {
    Undone(Undone),
    AsksFirst(AsksFirst),
}

/// An Undo that would leave out Events, asking first: the Snapshot it
/// would take back, named as [`Undone`] names it, the UID it is limited
/// to, the Events it would leave out with why, and how many it would take
/// back ("Undo the others"). Its
/// answer is a call of [`crate::Core::undo_snapshot`] with the same
/// Snapshot and UID and an [`UndoAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AsksFirst {
    pub taken_back: SnapshotId,
    pub named_change: NamedChange,
    pub title: Option<String>,
    pub uid: Option<String>,
    pub left_out: Vec<LeftOut>,
    pub others: usize,
}

/// (new term) The answer to an Undo that asks first (ADR 0020, "Asking
/// first"): "Undo the others", which takes back what it can and leaves out
/// the rest, or "… all over the later changes", which takes back, besides,
/// the Events in a Conflict, the state before the Snapshot winning by the
/// Field Groups in every Occurrence changed on both sides: each group it
/// changes is its, and the later changes to other groups stay. Neither
/// writes into a Calendar marked read-only or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum UndoAnswer {
    TheOthers,
    AllOverTheLaterChanges,
}

/// An Event an Undo leaves out, by the ID of the Event it is named by
/// ([`named_by`]), whose details the dialog opens, with its Calendar, its
/// UID, which an Undo limited to it takes ("Restore my version"), and that
/// Event's title, and why. For one side of a move, they are the side the
/// Undo takes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub event: EventEntryId,
    pub calendar: CalendarId,
    pub uid: String,
    pub title: String,
    pub reason: LeftOutReason,
}

impl LeftOut {
    fn new((calendar, uid): &EventOf, event: &PlannedEvent, reason: LeftOutReason) -> Self {
        Self {
            event: event.named_by,
            calendar: *calendar,
            uid: uid.clone(),
            title: event.title.clone(),
            reason,
        }
    }
}

/// Why an Undo leaves out an Event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LeftOutReason {
    /// Changed since in a way the Undo can't combine with (ADR 0020, "Where
    /// both changed"): each Occurrence changed since, with the first
    /// Snapshot after the one taken back that changed it.
    Conflict { later_changes: Vec<LaterChange> },
    /// Its Calendar is a Read-only Calendar.
    ReadOnly,
    /// The other side of a move can't be written (ADR 0020, "A move with
    /// one side that can't be written"), and the Undo takes back this side
    /// only, as `then` says.
    MoveSide {
        other_side: Unwritable,
        then: MoveSideTakenBack,
    },
}

/// Why one side of a move can't be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Unwritable {
    /// The Read-only Calendar `calendar`.
    ReadOnly { calendar: CalendarId },
    /// Its Calendar was removed, with its Entry Versions.
    Removed,
}

/// What taking back the one side of a move that can be written does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MoveSideTakenBack {
    /// The Event is restored in the Calendar it came from.
    RestoredInOrigin,
    /// The Event is deleted from the Calendar it went to, and so gone.
    DeletedFromTarget,
}

/// The first Snapshot after the one taken back that changed the Occurrence
/// of the Event `event`, and its origin, which names what the user did for one of their
/// own; `replaced` where it put the server's version in place of the
/// user's (a Server Event Replacement, ADR 0019), which the dialog offers
/// to restore. None is recorded before ticket 190, which sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LaterChange {
    pub event: EventEntryId,
    pub snapshot: SnapshotId,
    pub origin: SnapshotOrigin,
    pub replaced: bool,
}

/// What the Snapshot an Undo makes records of it: the Snapshot it takes
/// back, and whether it was made over a later change (ADR 0020). Which
/// Events it took back, and so whether it was limited to one UID, the
/// Version Spans that end and begin with it say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UndoOf {
    pub undoes: SnapshotId,
    pub over_later_change: bool,
}

/// Takes back the Snapshot `target` as the Undo `snapshot_writer`
/// writes, limited to the UID `uid` where given, a move whole: any Snapshot
/// in effect, an Incoming Sync Snapshot included. Where it would leave out an Event and
/// `answer` is none, it asks first, writing nothing. Refused, writing
/// nothing, where the Snapshot isn't found or is taken back already, where
/// it didn't change `uid`, and where it would change nothing.
pub(crate) fn undo_snapshot(
    snapshot_writer: &mut SnapshotWriter,
    target: SnapshotId,
    uid: Option<&str>,
    answer: Option<UndoAnswer>,
) -> Result<UndoReply> {
    let undos = Undos::read(snapshot_writer.database_transaction())?;
    let target_snapshot = undos
        .snapshots
        .get(&target)
        .ok_or(CoreError::SnapshotNotFound(target))?;
    let mut events = undos.in_effect(snapshot_writer.database_transaction(), target)?;
    if let Some(uid) = uid {
        let changed = snapshot_writer
            .database_transaction()
            .snapshot_uids(target)?
            .iter()
            .any(|(_, changed)| changed == uid);
        if !changed {
            return Err(CoreError::UndoUidNotChanged(target));
        }
        // A move is one Event, whatever its UIDs: one into a Calendar
        // holding its UID gives it a new one there, and both sides are
        // taken back (ADR 0020, "Limited to one Event").
        if undos.move_of(target_snapshot).is_none() {
            events.retain(|(_, changed)| changed == uid);
        }
    }
    if events.is_empty() {
        return Err(CoreError::SnapshotTakenBack(target));
    }
    let on_conflict = match answer {
        Some(UndoAnswer::AllOverTheLaterChanges) => OnConflict::Win(Side::Theirs),
        None | Some(UndoAnswer::TheOthers) => OnConflict::Report,
    };
    let plan = Plan::make(
        snapshot_writer.database_transaction(),
        &undos,
        target_snapshot,
        &events,
        on_conflict,
    )?;
    write(snapshot_writer, target_snapshot, uid, answer, plan)
}

/// Takes back the Snapshot Ctrl+Z takes back next ([`ctrl_z_candidates`]),
/// passing over those whose Undo could write nothing however the user
/// answered ([`Plan::passes_over`]); none when there is none.
pub(crate) fn ctrl_z(snapshot_writer: &mut SnapshotWriter) -> Result<Option<UndoReply>> {
    let undos = Undos::read(snapshot_writer.database_transaction())?;
    first_to_take_back(snapshot_writer, &undos, ctrl_z_candidates(&undos))
}

/// Takes back the Undo redo takes back next ([`redo_candidates`]), passing
/// over those as Ctrl+Z does; none when there is none.
pub(crate) fn redo(snapshot_writer: &mut SnapshotWriter) -> Result<Option<UndoReply>> {
    let undos = Undos::read(snapshot_writer.database_transaction())?;
    first_to_take_back(snapshot_writer, &undos, redo_candidates(&undos))
}

/// Takes back the first of `candidates` that is in effect and whose Undo
/// could write something, whole: none when there is none. Checked at each
/// call, as a read-only mark may have been removed since.
fn first_to_take_back(
    snapshot_writer: &mut SnapshotWriter,
    undos: &Undos,
    candidates: Vec<&StoredSnapshot>,
) -> Result<Option<UndoReply>> {
    for candidate in candidates {
        let store = snapshot_writer.database_transaction();
        let events = undos.in_effect(store, candidate.id)?;
        if events.is_empty() {
            continue;
        }
        let plan = Plan::make(store, undos, candidate, &events, OnConflict::Report)?;
        if plan.passes_over() {
            continue;
        }
        return write(snapshot_writer, candidate, None, None, plan).map(Some);
    }
    Ok(None)
}

/// What orders Snapshots by when each was made, those of one second by
/// their place in the line.
fn age(snapshot: &StoredSnapshot) -> (DateTime<Utc>, SnapshotId) {
    (snapshot.made_at, snapshot.id)
}

/// The Snapshots Ctrl+Z may take back (ADR 0020, "Ctrl+Z"), newest first
/// by when each was made, across all Calendars: the user's own; Incoming
/// Sync Snapshots and Undos are passed over.
fn ctrl_z_candidates(undos: &Undos) -> Vec<&StoredSnapshot> {
    let mut candidates: Vec<_> = undos
        .snapshots
        .values()
        .filter(|snapshot| snapshot.origin.is_users_own())
        .collect();
    candidates.sort_by_key(|snapshot| Reverse(age(snapshot)));
    candidates
}

/// The Undos redo may take back (ADR 0020, "Redo"), newest first: those
/// in effect that aren't themselves an Undo of an Undo, as that is a redo,
/// and that were made after the user's newest change of their own.
fn redo_candidates(undos: &Undos) -> Vec<&StoredSnapshot> {
    let users_newest = ctrl_z_candidates(undos)
        .first()
        .map(|snapshot| age(snapshot));
    let mut candidates: Vec<_> = undos
        .snapshots
        .values()
        .filter(|snapshot| {
            snapshot.undoes.is_some_and(|undone| {
                undos.origin(undone) != Some(SnapshotOrigin::Undo)
                    && undos.in_effect_somewhere(snapshot.id)
                    && users_newest.is_none_or(|users| age(snapshot) > users)
            })
        })
        .collect();
    candidates.sort_by_key(|snapshot| Reverse(age(snapshot)));
    candidates
}

/// A Calendar and UID: an Event as the Local Store keys it, the unit an
/// Undo takes back or leaves out.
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

    /// The move between Calendars that `snapshot` is, or is an Undo of,
    /// however many Undos down; none for any other Snapshot. A move records
    /// it (ADR 0023), so one whose other Calendar was removed with its Entry
    /// Versions isn't taken for a creation or a deletion.
    fn move_of(&self, snapshot: &StoredSnapshot) -> Option<SnapshotId> {
        self.down_the_undos(snapshot)
            .find(|current| {
                current.origin
                    == (SnapshotOrigin::UserAction {
                        action: UserAction::MovedBetweenCalendars,
                    })
            })
            .map(|current| current.id)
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

/// What an Undo writes to one Event, a UID in the Calendar `calendar`
/// ([`SnapshotWriter::write_contents`]).
struct Write {
    calendar: CalendarId,
    contents: ContentsAfterwards,
}

/// What an Undo of one Snapshot would do, worked out before anything is
/// written: its writes, the Events it leaves out, and how many it takes
/// back.
struct Plan {
    writes: Vec<Write>,
    left_out: Vec<LeftOut>,
    /// How many Events it takes back: `AsksFirst::others`.
    others: usize,
    /// Whether an Event in Conflict is taken back over its later change.
    over_later_change: bool,
    /// The title the Events share, as [`shared_title`] says.
    title: Option<String>,
    named_change: NamedChange,
}

/// One Event of a Plan, before a move's sides are put together.
enum EventPlan {
    /// Taken back, with what that writes; none where it is as the Undo
    /// would make it.
    Taken(Option<Write>),
    LeftOut(LeftOutReason),
}

/// An Event's Plan, and whether the Snapshot taken back left its Calendar
/// without it: in a move, the Calendar its Undo restores it in.
struct PlannedEvent {
    plan: EventPlan,
    restores: bool,
    /// The Event Entry of the Event it is named by ([`named_by`]).
    named_by: EventEntryId,
    /// That Event's title.
    title: String,
}

impl MoveSideTakenBack {
    /// What taking back a move's side does, as [`PlannedEvent::restores`]
    /// says.
    fn of(restores: bool) -> Self {
        if restores {
            Self::RestoredInOrigin
        } else {
            Self::DeletedFromTarget
        }
    }
}

impl Plan {
    /// The Plan of the Undo of `target` for its Events `events`, in
    /// effect, a Conflict reported or won as `on_conflict` says.
    fn make(
        store: &DatabaseTransaction,
        undos: &Undos,
        target: &StoredSnapshot,
        events: &[EventOf],
        on_conflict: OnConflict,
    ) -> Result<Self> {
        let mut planned: BTreeMap<EventOf, PlannedEvent> = BTreeMap::new();
        let mut over_later_change = false;
        for (calendar, uid) in events {
            let (before, after) = store.uid_around_snapshot(*calendar, uid, target.id)?;
            let restores = after.is_empty();
            let current = store.events_with_uid(*calendar, uid)?;
            let named_by = named_by([&current, &after, &before])
                .expect("a Snapshot changes an Event of each UID it holds");
            let plan = if store.read_only(*calendar)?.calendar_read_only() {
                EventPlan::LeftOut(LeftOutReason::ReadOnly)
            } else {
                match compared(&after, &current, &before, on_conflict) {
                    Compared::Decided { contents, won } => {
                        over_later_change |= won;
                        EventPlan::Taken(contents.map(|contents| Write {
                            calendar: *calendar,
                            contents,
                        }))
                    }
                    Compared::Conflict => EventPlan::LeftOut(LeftOutReason::Conflict {
                        later_changes: later_changes(
                            store, undos, target.id, *calendar, uid, &after, &current,
                        )?,
                    }),
                }
            };
            planned.insert(
                (*calendar, uid.clone()),
                PlannedEvent {
                    plan,
                    restores,
                    named_by: named_by.event_entry,
                    title: named_by.fields.title.clone(),
                },
            );
        }
        // A move's sides, one per Calendar, whatever their UIDs: a move
        // into a Calendar holding its UID gives it a new one. Read from the
        // move itself, as an Undo of it may have changed one side only.
        let move_sides = match undos.move_of(target) {
            Some(moved) => Some(
                store
                    .snapshot_uids(moved)?
                    .into_iter()
                    .map(|(calendar, _)| calendar)
                    .collect(),
            ),
            None => None,
        };
        let (left_out, others) = Self::put_together(&planned, move_sides.as_ref());
        let title = shared_title(planned.values().map(|event| event.title.as_str()));
        let writes = planned
            .into_values()
            .filter_map(|event| match event.plan {
                EventPlan::Taken(write) => write,
                EventPlan::LeftOut(_) => None,
            })
            .collect();
        Ok(Self {
            writes,
            left_out,
            others,
            over_later_change,
            title,
            named_change: undos.named_change(target),
        })
    }

    /// The Events `planned` leaves out and how many it takes back, a
    /// move's sides `move_sides` put together, for a move: a side left out
    /// is reported as the other side taken back by itself (ADR 0020, "A
    /// move with one side that can't be written").
    fn put_together(
        planned: &BTreeMap<EventOf, PlannedEvent>,
        move_sides: Option<&BTreeSet<CalendarId>>,
    ) -> (Vec<LeftOut>, usize) {
        let mut left_out = Vec::new();
        let mut others = 0;
        let takes_something =
            |event: &PlannedEvent| matches!(&event.plan, EventPlan::Taken(Some(_)));
        // A move's other side, removed with its Calendar.
        let other_side_removed = move_sides.is_some_and(|calendars| calendars.len() < 2);
        for (event_of, event) in planned {
            let (calendar, _) = event_of;
            match &event.plan {
                // Nothing to count or report.
                EventPlan::Taken(None) => {}
                EventPlan::Taken(Some(_)) => {
                    others += 1;
                    if other_side_removed {
                        left_out.push(LeftOut::new(
                            event_of,
                            event,
                            LeftOutReason::MoveSide {
                                other_side: Unwritable::Removed,
                                then: MoveSideTakenBack::of(event.restores),
                            },
                        ));
                    }
                }
                EventPlan::LeftOut(LeftOutReason::ReadOnly) if move_sides.is_some() => {
                    // A move's other side taken back, by itself.
                    let other = planned
                        .iter()
                        .find(|((other, _), event)| other != calendar && takes_something(event));
                    left_out.push(match other {
                        Some((other, other_event)) => LeftOut::new(
                            other,
                            other_event,
                            LeftOutReason::MoveSide {
                                other_side: Unwritable::ReadOnly {
                                    calendar: *calendar,
                                },
                                then: MoveSideTakenBack::of(other_event.restores),
                            },
                        ),
                        None => LeftOut::new(event_of, event, LeftOutReason::ReadOnly),
                    });
                }
                EventPlan::LeftOut(reason) => {
                    left_out.push(LeftOut::new(event_of, event, reason.clone()));
                }
            }
        }
        (left_out, others)
    }

    /// Whether Ctrl+Z and redo pass over its Snapshot: its Undo could
    /// write nothing however the user answered, as every Event it would
    /// change is in a Calendar marked read-only or removed, or as it would
    /// change nothing (ADR 0020, "Ctrl+Z").
    fn passes_over(&self) -> bool {
        self.writes.is_empty()
            && !self
                .left_out
                .iter()
                .any(|left_out| matches!(left_out.reason, LeftOutReason::Conflict { .. }))
    }
}

/// Writes the Undo `plan` of `target`, limited to `uid` where given, as
/// `snapshot_writer`'s Snapshot, or asks first where it leaves out an
/// Event and the caller gave no `answer`.
fn write(
    snapshot_writer: &mut SnapshotWriter,
    target: &StoredSnapshot,
    uid: Option<&str>,
    answer: Option<UndoAnswer>,
    plan: Plan,
) -> Result<UndoReply> {
    if answer.is_none() && !plan.left_out.is_empty() {
        return Ok(UndoReply::AsksFirst(AsksFirst {
            taken_back: target.id,
            named_change: plan.named_change,
            title: plan.title,
            uid: uid.map(str::to_owned),
            left_out: plan.left_out,
            others: plan.others,
        }));
    }
    snapshot_writer.undoes(UndoOf {
        undoes: target.id,
        over_later_change: plan.over_later_change,
    });
    let mut changed: BTreeMap<CalendarId, usize> = BTreeMap::new();
    for write in plan.writes {
        snapshot_writer.write_contents(&write.contents)?;
        *changed.entry(write.calendar).or_default() += 1;
    }
    let undo = snapshot_writer
        .made()
        .ok_or(CoreError::UndoChangesNothing(target.id))?;
    Ok(UndoReply::Undone(Undone {
        undo,
        taken_back: target.id,
        named_change: plan.named_change,
        title: plan.title,
        changed: changed
            .into_iter()
            .map(|(calendar, events)| ChangedIn { calendar, events })
            .collect(),
    }))
}

/// The version an Event, a UID in one Calendar, is named by, with its ID
/// and title: its Event that isn't an Exception, else its first Exception,
/// in the first of `sides` holding a version, newest first (as it is now,
/// as the Snapshot left it, as it was before). None where none holds one,
/// which an Undo never meets: the Snapshot changed the UID, so it held a
/// version before or after it.
fn named_by(sides: [&[UidEvent]; 3]) -> Option<&UidEvent> {
    sides.into_iter().find_map(|versions| {
        versions
            .iter()
            .find(|version| version.fields.recurrence_id.is_none())
            .or(versions.first())
    })
}

/// The title every one of `titles` is, none where they differ or there are
/// none: a toast names a Snapshot's Events by it.
fn shared_title<'a>(mut titles: impl Iterator<Item = &'a str>) -> Option<String> {
    let first = titles.next()?;
    titles.all(|title| title == first).then(|| first.to_owned())
}

/// The outcome of comparing one Event for an Undo.
enum Compared {
    /// What it writes, none where it would change nothing, and whether a
    /// Conflict was `won` over a later change.
    Decided {
        contents: Option<ContentsAfterwards>,
        won: bool,
    },
    Conflict,
}

/// What takes back a Snapshot's change to one Event: compared with what it
/// left behind, `base`, the current versions `ours` and the versions whose
/// Version Spans it ended, `theirs`. A Conflict is reported, or won by `theirs`, as
/// `on_conflict` says.
///
/// The Event Comparison pairs versions by Occurrence, and an Exception
/// deleted and made again is another Event Entry of the same Occurrence (ADR
/// 0023). The Undo counts the Event Entry as part of the version: it never
/// combines two, so where another took the Occurrence since, that is a
/// Conflict too, whatever the content ([`of_one_event_entry`]), and where
/// `theirs` wins, its version is taken whole there.
///
/// The form the recurrence IDs are compared in only pairs: what is left has
/// each recurrence ID as one of the sides stores it, `theirs` where nothing
/// since put it into another form, as an old form can't be computed back
/// (ADR 0022).
fn compared(
    base: &[UidEvent],
    ours: &[UidEvent],
    theirs: &[UidEvent],
    on_conflict: OnConflict,
) -> Compared {
    let schedule = compared_schedule([ours, theirs, base]);
    let (base, base_versions) = side(base.to_vec(), schedule.as_ref());
    let (our_side, our_versions) = side(ours.to_vec(), schedule.as_ref());
    let (their_side, their_versions) = side(theirs.to_vec(), schedule.as_ref());
    let reports = matches!(on_conflict, OnConflict::Report);
    let (outcome, mut won) = match compare_event(&base, &our_side, &their_side, OnConflict::Report)
    {
        UidOutcome::Decided(outcome) => (outcome, false),
        UidOutcome::Conflict => match compare_event(&base, &our_side, &their_side, on_conflict) {
            UidOutcome::Decided(outcome) => (outcome, true),
            UidOutcome::Conflict => return Compared::Conflict,
        },
    };
    let mut left: Vec<UidEvent> = Vec::new();
    let mut changes = false;
    for (occurrence, outcome) in outcome {
        let base = base_versions.get(&occurrence);
        let ours = our_versions.get(&occurrence);
        let theirs = their_versions.get(&occurrence);
        let ids = [base, ours, theirs].map(|version| version.map(|version| version.event_entry));
        let outcome = match of_one_event_entry(outcome, ids) {
            Some(outcome) => outcome,
            None if reports => return Compared::Conflict,
            None => {
                won = true;
                OccurrenceOutcome::Theirs
            }
        };
        let recurrence_id = match (base, ours, theirs) {
            (Some(base), Some(ours), Some(theirs))
                if ours.event_entry == theirs.event_entry
                    && ours.fields.recurrence_id == base.fields.recurrence_id =>
            {
                &theirs.fields.recurrence_id
            }
            (_, Some(ours), _) => &ours.fields.recurrence_id,
            (_, None, _) => &None,
        };
        let with_recurrence_id = |ours: &UidEvent, fields: &EventFields| UidEvent {
            id: ours.id,
            event_entry: ours.event_entry,
            calendar_id: ours.calendar_id,
            uid: ours.uid.clone(),
            fields: EventFields {
                recurrence_id: recurrence_id.clone(),
                ..fields.clone()
            },
        };
        match outcome {
            OccurrenceOutcome::Unchanged | OccurrenceOutcome::Ours | OccurrenceOutcome::Agreed => {
                changes |= ours.is_some_and(|ours| ours.fields.recurrence_id != *recurrence_id);
                left.extend(ours.map(|ours| with_recurrence_id(ours, &ours.fields)));
            }
            OccurrenceOutcome::Theirs => {
                changes = true;
                left.extend(theirs.cloned());
            }
            OccurrenceOutcome::Combined(content) => {
                let ours = ours.expect("a combined Occurrence has a version on every side");
                changes = true;
                left.push(with_recurrence_id(ours, &content.fields));
            }
        }
    }
    if !changes {
        return Compared::Decided {
            contents: None,
            won,
        };
    }
    let left = match in_one_form(left) {
        Ok(left) => left,
        Err(_) if reports => return Compared::Conflict,
        Err(_) => {
            won = true;
            as_before(theirs)
        }
    };
    Compared::Decided {
        contents: Some(contents_afterwards(ours, theirs, left)),
        won,
    }
}

/// (new term) What an Undo leaves of one Event where the versions the
/// comparison leaves don't fit together: the whole Event as `theirs`, the
/// versions whose Version Spans the Snapshot ended, which were current at
/// one time and so fit.
/// Where `theirs` wins, the Event Comparison decides a Recurring Event
/// changed on one side against an Exception on the other Occurrence by
/// Occurrence, and those decisions can leave versions that don't fit, as
/// two Exceptions on one day of an all-day series.
fn as_before(theirs: &[UidEvent]) -> Vec<UidEvent> {
    in_one_form(theirs.to_vec())
        .unwrap_or_else(|second| second_version_of_an_occurrence(second.id, second.calendar_id))
}

/// (new term) What is written so that the versions `left` are all that is
/// current of one Event, whose current versions are `ours`, and the
/// versions whose Version Spans the Snapshot taken back ended `theirs`: a
/// version of `theirs` left as its row holds it is brought back, any other
/// is new content, which writes nothing where it equals the current Entry
/// Version's (ADR 0020).
fn contents_afterwards(
    ours: &[UidEvent],
    theirs: &[UidEvent],
    left: Vec<UidEvent>,
) -> ContentsAfterwards {
    let mut contents: ContentsAfterwards =
        ours.iter().map(|ours| (ours.event_entry, None)).collect();
    contents.extend(left.into_iter().map(|version| {
        let as_stored = theirs.iter().any(|stored| {
            stored.id == version.id
                && EntryVersionColumns::of(&stored.fields)
                    == EntryVersionColumns::of(&version.fields)
        });
        let content = match as_stored {
            true => ContentAfterwards::BroughtBack {
                id: version.id,
                fields: version.fields,
            },
            false => ContentAfterwards::New(version.fields),
        };
        (version.event_entry, Some(content))
    }));
    contents
}

/// (new term) The `outcome` of an Occurrence whose versions in `base`, `ours`
/// and `theirs` are of the Event Entries given, none where a side has no
/// version, the Event Entry counted as part of the version; none when it
/// would combine the versions of two, or drop a later one: a Conflict.
fn of_one_event_entry(
    outcome: OccurrenceOutcome,
    [base, ours, theirs]: [Option<EventEntryId>; 3],
) -> Option<OccurrenceOutcome> {
    use OccurrenceOutcome::{Agreed, Combined, Ours, Theirs, Unchanged};
    match outcome {
        Unchanged | Agreed if ours == theirs => Some(Ours),
        Unchanged | Theirs if ours == base => Some(Theirs),
        Unchanged | Ours if theirs == base => Some(Ours),
        Combined(content) if ours == base && theirs == base => Some(Combined(content)),
        Unchanged | Agreed | Theirs | Ours | Combined(_) => None,
    }
}

/// (new term) `versions`, what an Undo leaves of one Event, each Exception's
/// recurrence ID in the form the one that isn't an Exception gives it (ADR
/// 0022); the first version that doesn't fit beside those before it, as its
/// Event Entry or its Occurrence is one of theirs, where there is one.
fn in_one_form(versions: Vec<UidEvent>) -> std::result::Result<Vec<UidEvent>, Box<UidEvent>> {
    let schedule = (versions.iter())
        .find(|version| version.fields.recurrence_id.is_none())
        .map(|version| version.fields.schedule.clone());
    let ids: Vec<&RecurrenceId> = (versions.iter())
        .filter_map(|version| version.fields.recurrence_id.as_ref())
        .collect();
    let mut conforming = RecurrenceId::conforming_first_wins(&ids, schedule.as_ref());
    let (mut event_entries, mut whole) = (BTreeSet::new(), false);
    let mut conformed = Vec::new();
    for version in &versions {
        let (recurrence_id, fits) = match version.fields.recurrence_id.as_ref() {
            Some(stored) => {
                let (form, first) = conforming(stored);
                (Some(form), first)
            }
            None => (None, !std::mem::replace(&mut whole, true)),
        };
        if !fits || !event_entries.insert(version.event_entry) {
            return Err(Box::new(version.clone()));
        }
        let mut version = version.clone();
        version.fields.recurrence_id = recurrence_id;
        conformed.push(version);
    }
    Ok(conformed)
}

/// Each Occurrence of the UID `uid` in the Calendar `calendar` changed
/// since the Snapshot `target`, from `base`, what it left, to `ours`, the
/// current versions, with the first Snapshot after `target` that changed
/// it.
fn later_changes(
    store: &DatabaseTransaction,
    undos: &Undos,
    target: SnapshotId,
    calendar: CalendarId,
    uid: &str,
    base: &[UidEvent],
    ours: &[UidEvent],
) -> Result<Vec<LaterChange>> {
    // One Event Schedule for every Snapshot's comparison, so that each names an
    // Occurrence alike (ADR 0022).
    let schedule = compared_schedule([ours, base]);
    // A later change names its Occurrence as it is stored, current or as
    // the Snapshot left it, not in the form compared.
    let (base, mut stored) = side(base.to_vec(), schedule.as_ref());
    let (ours, current) = side(ours.to_vec(), schedule.as_ref());
    let mut unfound = changed_between((&base, &stored), (&ours, &current));
    stored.extend(current);
    let mut later = Vec::new();
    for snapshot in store.uid_snapshots_after(calendar, uid, target)? {
        if unfound.is_empty() {
            break;
        }
        let (before, after) = store.uid_around_snapshot(calendar, uid, snapshot)?;
        for occurrence in changed(&before, &after, schedule.as_ref()) {
            if unfound.remove(&occurrence) {
                later.push(LaterChange {
                    // An Occurrence changed since is in `base` or `ours`.
                    event: stored[&occurrence].event_entry,
                    snapshot,
                    origin: undos.origin(snapshot).expect("a Snapshot of the line"),
                    replaced: false,
                });
            }
        }
    }
    Ok(later)
}

/// The Occurrences whose versions differ between `from` and `to`, two
/// states of one UID, as the Event Comparison tells them apart, their
/// recurrence IDs in the form `schedule` gives them ([`side`]), or are of
/// different Event Entries.
fn changed(
    from: &[UidEvent],
    to: &[UidEvent],
    schedule: Option<&EventSchedule>,
) -> BTreeSet<Option<RecurrenceId>> {
    let (from, from_versions) = side(from.to_vec(), schedule);
    let (to, to_versions) = side(to.to_vec(), schedule);
    changed_between((&from, &from_versions), (&to, &to_versions))
}

/// [`changed`] between two sides already in the form compared.
fn changed_between(
    (from, from_versions): (&UidVersions, &VersionsByOccurrence),
    (to, to_versions): (&UidVersions, &VersionsByOccurrence),
) -> BTreeSet<Option<RecurrenceId>> {
    let event_entry = |versions: &VersionsByOccurrence, occurrence: &Option<RecurrenceId>| {
        versions.get(occurrence).map(|version| version.event_entry)
    };
    match compare_event(from, to, from, OnConflict::Report) {
        UidOutcome::Decided(outcome) => outcome
            .into_iter()
            .filter(|(occurrence, outcome)| {
                matches!(outcome, OccurrenceOutcome::Ours)
                    || event_entry(from_versions, occurrence)
                        != event_entry(to_versions, occurrence)
            })
            .map(|(key, _)| key)
            .collect(),
        UidOutcome::Conflict => unreachable!("`theirs` equal to `base` changes nothing"),
    }
}

/// One side of the comparison, with its Entry Versions as stored under the
/// key of their Occurrence, for pairing the outcome with them.
type ComparedSide = (UidVersions, VersionsByOccurrence);

/// (new term) The Entry Versions of one side, as stored, by the recurrence
/// ID of their Occurrence in the form compared ([`side`]).
type VersionsByOccurrence = BTreeMap<Option<RecurrenceId>, UidEvent>;

/// The Event Schedule whose start gives the recurrence IDs of `sides`,
/// states of one UID, the form they are compared in: the first with a
/// timed start of their Events that aren't Exceptions, else the first,
/// none when none has one. A timed start's form gives each instant its own
/// wall time, but in an hour a clock change repeats; an all-day start's
/// gives two on one day one date, so it is taken only where every side's
/// start is all-day. [`side`] tells two that one form is given to apart.
fn compared_schedule<const N: usize>(sides: [&[UidEvent]; N]) -> Option<EventSchedule> {
    let schedules = sides.into_iter().flatten().filter_map(|version| {
        (version.fields.recurrence_id.is_none()).then_some(&version.fields.schedule)
    });
    let mut first = None;
    for schedule in schedules {
        if !schedule.times().is_all_day() {
            return Some(schedule.clone());
        }
        first.get_or_insert(schedule);
    }
    first.cloned()
}

/// One side of the comparison from the Entry Versions `versions` of one
/// UID, which were all current at one time, their recurrence IDs in the
/// form the Event Schedule `schedule` gives them, so that the sides of a UID
/// whose Event that isn't an Exception changed its zone or kind, or arrived
/// or went, between them pair by Occurrence (ADR 0022). That form can be
/// one for two valid Exceptions of another form: two in the hour a clock
/// change repeats, or two on one day beside an all-day start. The first in
/// the order of their recurrence IDs has it, the one an import or an
/// Incoming Sync that gives them that form keeps too
/// ([`crate::event::Loaded`]), and the others stay in the form stored, so
/// that none is lost. Two stored with one recurrence ID were never current
/// at one time: a Local Store Malfunction, and FreeCal stops. Entry Versions
/// don't hold the Unimplemented Fields yet (ticket 186).
fn side(mut versions: Vec<UidEvent>, schedule: Option<&EventSchedule>) -> ComparedSide {
    versions.sort_by(|one, other| one.fields.recurrence_id.cmp(&other.fields.recurrence_id));
    let ids: Vec<&RecurrenceId> = (versions.iter())
        .filter_map(|version| version.fields.recurrence_id.as_ref())
        .collect();
    let mut conforming = RecurrenceId::conforming_first_wins(&ids, schedule);
    let occurrences: Vec<Option<RecurrenceId>> = (versions.iter())
        .map(|version| {
            let stored = version.fields.recurrence_id.as_ref()?;
            Some(match conforming(stored) {
                (conformed, true) => conformed,
                (_, false) => stored.clone(),
            })
        })
        .collect();
    let compared = UidVersions::new(
        versions
            .iter()
            .zip(&occurrences)
            .map(|(version, occurrence)| row_content(&version.fields, occurrence.clone())),
    )
    .unwrap_or_else(|second| {
        second_version_of_an_occurrence(versions[second].id, versions[second].calendar_id)
    });
    (compared, occurrences.into_iter().zip(versions).collect())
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

    /// By when each was made, not by its place in the line.
    #[test]
    fn ctrl_z_takes_the_newest_by_when_it_was_made() {
        let mut undos = line(&[(EDIT, None), (EDIT, None)]);
        undos.snapshots.get_mut(&SnapshotId(2)).unwrap().made_at = DateTime::UNIX_EPOCH;

        assert_eq!(ctrl_z_target(&undos), Some(SnapshotId(1)));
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
