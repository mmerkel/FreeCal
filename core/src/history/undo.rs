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
//! the caller answers ([`UndoAnswer`]). Until ticket 182 an Undo is written
//! through the Change Journal's [`JournalTransaction`], so that it is sent
//! like any change.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{SnapshotId, TransactionOrigin, UserAction};
use crate::comparison::{
    EventVersionContent, OccurrenceOutcome, OnConflict, Side, UidOutcome, UidVersions,
    compare_event, occurrence_keys,
};
use crate::event::NormalForm;
use crate::journal::JournalTransaction;
use crate::store::{
    CombinedEventKey, DatabaseTransaction, StoredEvent, StoredSnapshot, Uid, UidEvent,
    second_version_of_an_occurrence,
};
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
/// would take back, the UID it is limited to, the Events it would leave
/// out with why, and how many it would take back ("Undo the others"). Its
/// answer is a call of [`crate::Core::undo_snapshot`] with the same
/// Snapshot and UID and an [`UndoAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AsksFirst {
    pub taken_back: SnapshotId,
    pub origin: TransactionOrigin,
    pub uid: Option<String>,
    pub left_out: Vec<LeftOut>,
    pub others: usize,
}

/// (new term) The answer to an Undo that asks first (ADR 0020, "Asking
/// first"): "Undo the others", which takes back what it can and leaves out
/// the rest, or "… all over the later changes", which takes back, besides,
/// the Events in a Conflict, the state before the Snapshot winning in every
/// Occurrence changed on both sides. Neither writes into a Calendar marked
/// read-only or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum UndoAnswer {
    TheOthers,
    AllOverTheLaterChanges,
}

/// An Event an Undo leaves out, by the key of its Event in its Calendar
/// that isn't an Exception, and why. For one side of a move, the key is
/// the side the Undo takes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub key: CombinedEventKey,
    pub reason: LeftOutReason,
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
    /// Its Calendar was removed, with its Event Versions.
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
/// `key`, and its origin, which names what the user did for one of their
/// own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct LaterChange {
    pub key: CombinedEventKey,
    pub snapshot: SnapshotId,
    pub origin: TransactionOrigin,
}

/// What the Snapshot an Undo makes records of it: the Snapshot it takes
/// back, and whether it was made over a later change (ADR 0020). Which
/// Events it took back, and so whether it was limited to one UID, its
/// Event Versions say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UndoOf {
    pub undoes: SnapshotId,
    pub over_later_change: bool,
}

/// Takes back the Snapshot `target` as the Undo `journal_transaction`
/// writes, limited to the UID `uid` where given, a move whole: any Snapshot
/// in effect, an Incoming Sync Snapshot included. Where it would leave out an Event and
/// `answer` is none, it asks first, writing nothing. Refused, writing
/// nothing, where the Snapshot isn't found or is taken back already, where
/// it didn't change `uid`, and where it would change nothing.
pub(crate) fn undo_snapshot(
    journal_transaction: &mut JournalTransaction,
    target: SnapshotId,
    uid: Option<&str>,
    answer: Option<UndoAnswer>,
) -> Result<UndoReply> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    let target_snapshot = snapshots
        .iter()
        .find(|snapshot| snapshot.id == target)
        .ok_or(CoreError::SnapshotNotFound(target))?;
    let undos = Undos::read(journal_transaction.database_transaction(), &snapshots)?;
    let mut events = undos.in_effect(journal_transaction.database_transaction(), target)?;
    if let Some(uid) = uid {
        let changed = journal_transaction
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
        journal_transaction.database_transaction(),
        &undos,
        target_snapshot,
        &events,
        on_conflict,
    )?;
    write(journal_transaction, target_snapshot, uid, answer, plan)
}

/// Takes back the Snapshot Ctrl+Z takes back next ([`ctrl_z_candidates`]),
/// passing over those whose Undo could write nothing however the user
/// answered ([`Plan::passes_over`]); none when there is none.
pub(crate) fn ctrl_z(journal_transaction: &mut JournalTransaction) -> Result<Option<UndoReply>> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    let undos = Undos::read(journal_transaction.database_transaction(), &snapshots)?;
    let candidates = ctrl_z_candidates(&snapshots);
    first_to_take_back(journal_transaction, &undos, candidates)
}

/// Takes back the Undo redo takes back next ([`redo_candidates`]), passing
/// over those as Ctrl+Z does; none when there is none.
pub(crate) fn redo(journal_transaction: &mut JournalTransaction) -> Result<Option<UndoReply>> {
    let snapshots = journal_transaction.database_transaction().snapshots()?;
    let undos = Undos::read(journal_transaction.database_transaction(), &snapshots)?;
    let candidates = redo_candidates(&snapshots, &undos);
    first_to_take_back(journal_transaction, &undos, candidates)
}

/// Takes back the first of `candidates` that is in effect and whose Undo
/// could write something, whole: none when there is none. Checked at each
/// call, as a read-only mark may have been removed since.
fn first_to_take_back(
    journal_transaction: &mut JournalTransaction,
    undos: &Undos,
    candidates: Vec<&StoredSnapshot>,
) -> Result<Option<UndoReply>> {
    for candidate in candidates {
        let store = journal_transaction.database_transaction();
        let events = undos.in_effect(store, candidate.id)?;
        if events.is_empty() {
            continue;
        }
        let plan = Plan::make(store, undos, candidate, &events, OnConflict::Report)?;
        if plan.passes_over() {
            continue;
        }
        return write(journal_transaction, candidate, None, None, plan).map(Some);
    }
    Ok(None)
}

/// The Snapshots Ctrl+Z may take back (ADR 0020, "Ctrl+Z"), newest first
/// by when each was made, across all Calendars: the user's own; Incoming
/// Sync Snapshots and Undos are passed over.
fn ctrl_z_candidates(snapshots: &[StoredSnapshot]) -> Vec<&StoredSnapshot> {
    let mut candidates: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| snapshot.origin.is_users_own())
        .collect();
    candidates.sort_by_key(|snapshot| std::cmp::Reverse((snapshot.made_at, snapshot.id)));
    candidates
}

/// The Undos redo may take back (ADR 0020, "Redo"), newest first: those
/// in effect that aren't themselves an Undo of an Undo, as that is a redo,
/// and that were made after the user's newest change of their own.
fn redo_candidates<'a>(snapshots: &'a [StoredSnapshot], undos: &Undos) -> Vec<&'a StoredSnapshot> {
    let newest = |snapshot: &StoredSnapshot| (snapshot.made_at, snapshot.id);
    let origin = |id| {
        snapshots
            .iter()
            .find(|snapshot| snapshot.id == id)
            .map(|snapshot| snapshot.origin)
    };
    let users_newest = snapshots
        .iter()
        .filter(|snapshot| snapshot.origin.is_users_own())
        .map(newest)
        .max();
    let mut candidates: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| {
            snapshot.undoes.is_some_and(|undone| {
                origin(undone) != Some(TransactionOrigin::Undo)
                    && undos.in_effect_somewhere(snapshot.id)
                    && users_newest.is_none_or(|users| newest(snapshot) > users)
            })
        })
        .collect();
    candidates.sort_by_key(|snapshot| std::cmp::Reverse(newest(snapshot)));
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

/// The Undos on the line (new term): the Events each Undo changed and,
/// from them, the Events of each Snapshot taken back.
struct Undos {
    undo_events: HashMap<SnapshotId, HashSet<EventOf>>,
    taken_back: TakenBack,
    origins: HashMap<SnapshotId, StoredSnapshot>,
}

impl Undos {
    fn read(store: &DatabaseTransaction, snapshots: &[StoredSnapshot]) -> Result<Self> {
        Ok(Self::new(snapshots, store.undo_uids()?))
    }

    fn new(
        snapshots: &[StoredSnapshot],
        undo_events: HashMap<SnapshotId, HashSet<EventOf>>,
    ) -> Self {
        let taken_back = taken_back(snapshots, &undo_events);
        Self {
            undo_events,
            taken_back,
            origins: snapshots
                .iter()
                .map(|snapshot| (snapshot.id, *snapshot))
                .collect(),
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

    /// The move between Calendars that `snapshot` is, or is an Undo of,
    /// however many Undos down; none for any other Snapshot. A move records
    /// it (ADR 0018), so one whose other Calendar was removed with its Event
    /// Versions isn't taken for a creation or a deletion.
    fn move_of(&self, snapshot: &StoredSnapshot) -> Option<SnapshotId> {
        let mut snapshot = Some(snapshot);
        while let Some(current) = snapshot {
            if current.origin
                == (TransactionOrigin::UserAction {
                    action: UserAction::MovedBetweenCalendars,
                })
            {
                return Some(current.id);
            }
            snapshot = current.undoes.and_then(|undone| self.origins.get(&undone));
        }
        None
    }

    fn origin(&self, snapshot: SnapshotId) -> Option<TransactionOrigin> {
        self.origins.get(&snapshot).map(|snapshot| snapshot.origin)
    }
}

/// The Events of each Snapshot taken back by an Undo in effect, given the
/// Events each Undo changed, `undo_events`. An Undo is in effect for an
/// Event it changed while no Undo in effect took it back for that Event;
/// an Undo takes back an older Snapshot (the Store Check's
/// `undo_takes_back_an_older_snapshot`), so going newest first, each is
/// known before the Snapshot it takes back is reached.
fn taken_back(
    snapshots: &[StoredSnapshot],
    undo_events: &HashMap<SnapshotId, HashSet<EventOf>>,
) -> TakenBack {
    let mut taken_back: TakenBack = HashMap::new();
    for snapshot in snapshots.iter().rev() {
        let Some(undone) = snapshot.undoes else {
            continue;
        };
        // No failure: an Undo with no Event Versions left, all removed with
        // their Calendars (ADR 0018), takes back nothing that remains.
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
}

/// One Event of a Plan, before a move's sides are put together.
enum EventPlan {
    Taken(Vec<Write>),
    LeftOut(LeftOutReason),
}

/// An Event's Plan, and whether the Snapshot taken back left its Calendar
/// without it: in a move, the Calendar its Undo restores it in.
struct PlannedEvent {
    plan: EventPlan,
    restores: bool,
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
            let plan = if store.read_only(*calendar)?.calendar_read_only() {
                EventPlan::LeftOut(LeftOutReason::ReadOnly)
            } else {
                let current = store.events_with_uid(Uid::In(*calendar, uid))?;
                match compared(*calendar, uid, &after, &current, before, on_conflict) {
                    Compared::Writes { writes, won } => {
                        over_later_change |= won;
                        EventPlan::Taken(writes)
                    }
                    Compared::Conflict => EventPlan::LeftOut(LeftOutReason::Conflict {
                        later_changes: later_changes(
                            store, undos, target.id, *calendar, uid, &after, &current,
                        )?,
                    }),
                }
            };
            planned.insert((*calendar, uid.clone()), PlannedEvent { plan, restores });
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
        let mut plan = Self::put_together(&planned, move_sides.as_ref());
        plan.over_later_change = over_later_change;
        plan.writes = planned
            .into_values()
            .flat_map(|event| match event.plan {
                EventPlan::Taken(writes) => writes,
                EventPlan::LeftOut(_) => Vec::new(),
            })
            .collect();
        plan.writes.sort_by_key(Write::order);
        Ok(plan)
    }

    /// The Events `planned` leaves out and how many it takes back, a
    /// move's sides `move_sides` put together, for a move: a side left out
    /// is reported as the other side taken back by itself (ADR 0020, "A
    /// move with one side that can't be written"). The writes are left to
    /// the caller.
    fn put_together(
        planned: &BTreeMap<EventOf, PlannedEvent>,
        move_sides: Option<&BTreeSet<CalendarId>>,
    ) -> Self {
        let mut plan = Plan {
            writes: Vec::new(),
            left_out: Vec::new(),
            others: 0,
            over_later_change: false,
        };
        let takes_something = |event: &PlannedEvent| matches!(&event.plan, EventPlan::Taken(writes) if !writes.is_empty());
        // A move's other side, removed with its Calendar.
        let other_side_removed = move_sides.is_some_and(|calendars| calendars.len() < 2);
        for ((calendar, uid), event) in planned {
            let key = CombinedEventKey::without_recurrence_id(*calendar, uid);
            match &event.plan {
                EventPlan::Taken(_) => {
                    if !takes_something(event) {
                        continue;
                    }
                    plan.others += 1;
                    if other_side_removed {
                        plan.left_out.push(LeftOut {
                            key,
                            reason: LeftOutReason::MoveSide {
                                other_side: Unwritable::Removed,
                                then: MoveSideTakenBack::of(event.restores),
                            },
                        });
                    }
                }
                EventPlan::LeftOut(LeftOutReason::ReadOnly) if move_sides.is_some() => {
                    // A move's other side taken back, by itself.
                    let other = planned
                        .iter()
                        .find(|((other, _), event)| other != calendar && takes_something(event));
                    plan.left_out.push(match other {
                        Some(((other, other_uid), other_event)) => LeftOut {
                            key: CombinedEventKey::without_recurrence_id(*other, other_uid),
                            reason: LeftOutReason::MoveSide {
                                other_side: Unwritable::ReadOnly {
                                    calendar: *calendar,
                                },
                                then: MoveSideTakenBack::of(other_event.restores),
                            },
                        },
                        None => LeftOut {
                            key,
                            reason: LeftOutReason::ReadOnly,
                        },
                    });
                }
                EventPlan::LeftOut(reason) => plan.left_out.push(LeftOut {
                    key,
                    reason: reason.clone(),
                }),
            }
        }
        plan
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
/// `journal_transaction`'s Snapshot, or asks first where it leaves out an
/// Event and the caller gave no `answer`.
fn write(
    journal_transaction: &mut JournalTransaction,
    target: &StoredSnapshot,
    uid: Option<&str>,
    answer: Option<UndoAnswer>,
    plan: Plan,
) -> Result<UndoReply> {
    if answer.is_none() && !plan.left_out.is_empty() {
        return Ok(UndoReply::AsksFirst(AsksFirst {
            taken_back: target.id,
            origin: target.origin,
            uid: uid.map(str::to_owned),
            left_out: plan.left_out,
            others: plan.others,
        }));
    }
    journal_transaction.undoes(UndoOf {
        undoes: target.id,
        over_later_change: plan.over_later_change,
    });
    for write in plan.writes {
        match (write.current, write.new) {
            (Some(current), Some(new)) => journal_transaction.replace(current, &new).map(drop)?,
            (Some(current), None) => journal_transaction.delete(current)?,
            (None, Some(new)) => journal_transaction.create(&write.uid, &new).map(drop)?,
            (None, None) => {}
        }
    }
    let undo = journal_transaction
        .snapshot()
        .ok_or(CoreError::UndoChangesNothing(target.id))?;
    Ok(UndoReply::Undone(Undone {
        undo,
        taken_back: target.id,
        origin: target.origin,
    }))
}

/// The outcome of comparing one Event for an Undo.
enum Compared {
    /// Its writes, and whether a Conflict was `won` over a later change.
    Writes {
        writes: Vec<Write>,
        won: bool,
    },
    Conflict,
}

/// The writes that take back a Snapshot's change to the UID `uid` in the
/// Calendar `calendar`: compared with what it left behind, `base`, the
/// current versions `ours` and the versions it ended, `theirs`. A Conflict
/// is reported, or won by `theirs`, as `on_conflict` says.
fn compared(
    calendar: CalendarId,
    uid: &str,
    base: &[UidEvent],
    ours: &[UidEvent],
    theirs: Vec<UidEvent>,
    on_conflict: OnConflict,
) -> Compared {
    let (base, _) = side(base.to_vec());
    let (ours, our_rows) = side(ours.to_vec());
    let (theirs, their_versions) = side(theirs);
    let (outcome, won) = match compare_event(&base, &ours, &theirs, OnConflict::Report) {
        UidOutcome::Decided(outcome) => (outcome, false),
        UidOutcome::Conflict => match compare_event(&base, &ours, &theirs, on_conflict) {
            UidOutcome::Decided(outcome) => (outcome, true),
            UidOutcome::Conflict => return Compared::Conflict,
        },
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
    Compared::Writes { writes, won }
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
    let keys_of = |versions: &[UidEvent]| -> BTreeMap<Option<NormalForm>, CombinedEventKey> {
        occurrence_keys(versions.iter().map(|version| &version.fields))
            .into_iter()
            .zip(versions)
            .map(|(key, version)| (key, CombinedEventKey::of(calendar, uid, &version.fields)))
            .collect()
    };
    let mut keys = keys_of(base);
    keys.extend(keys_of(ours));
    let mut unfound = changed(base, ours);
    let mut later = Vec::new();
    for snapshot in store.uid_snapshots_after(calendar, uid, target)? {
        if unfound.is_empty() {
            break;
        }
        let (before, after) = store.uid_around_snapshot(calendar, uid, snapshot)?;
        for occurrence in changed(&before, &after) {
            if unfound.remove(&occurrence) {
                later.push(LaterChange {
                    // An Occurrence changed since is in `base` or `ours`,
                    // and a Snapshot that changed it is in the line.
                    key: keys[&occurrence].clone(),
                    snapshot,
                    origin: undos.origin(snapshot).expect("a Snapshot of the line"),
                });
            }
        }
    }
    Ok(later)
}

/// The Occurrences whose versions differ between `from` and `to`, two
/// states of one UID, as the Event Comparison tells them apart.
fn changed(from: &[UidEvent], to: &[UidEvent]) -> BTreeSet<Option<NormalForm>> {
    let (from, _) = side(from.to_vec());
    let (to, _) = side(to.to_vec());
    match compare_event(&from, &to, &from, OnConflict::Report) {
        UidOutcome::Decided(outcome) => outcome
            .into_iter()
            .filter(|(_, outcome)| matches!(outcome, OccurrenceOutcome::Ours))
            .map(|(key, _)| key)
            .collect(),
        UidOutcome::Conflict => unreachable!("`theirs` equal to `base` changes nothing"),
    }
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
    use std::collections::{HashMap, HashSet};

    use super::{
        EventOf, StoredSnapshot, Undos, ctrl_z_candidates, is_taken_back, redo_candidates,
    };
    use crate::CalendarId;
    use crate::history::{SnapshotId, TransactionOrigin};

    const EDIT: TransactionOrigin = TransactionOrigin::EDITED;

    fn event(uid: &str) -> EventOf {
        (CalendarId(1), uid.to_owned())
    }

    /// Snapshots made one a minute apart, each `(origin, undoes)`; each
    /// Undo changed the Event "a".
    fn line(snapshots: &[(TransactionOrigin, Option<i64>)]) -> (Vec<StoredSnapshot>, Undos) {
        let line: Vec<_> = snapshots
            .iter()
            .zip(1..)
            .map(|(&(origin, undoes), id)| StoredSnapshot {
                id: SnapshotId(id),
                made_at: id * 60,
                origin,
                undoes: undoes.map(SnapshotId),
            })
            .collect();
        let undo_events = line
            .iter()
            .filter(|snapshot| snapshot.undoes.is_some())
            .map(|snapshot| (snapshot.id, HashSet::from([event("a")])))
            .collect();
        let undos = Undos::new(&line, undo_events);
        (line, undos)
    }

    fn undo(of: i64) -> (TransactionOrigin, Option<i64>) {
        (TransactionOrigin::Undo, Some(of))
    }

    /// The first candidate whose Event "a" is in effect.
    fn ctrl_z_target(line: &(Vec<StoredSnapshot>, Undos)) -> Option<SnapshotId> {
        let (snapshots, undos) = line;
        ctrl_z_candidates(snapshots)
            .into_iter()
            .find(|snapshot| !is_taken_back(&undos.taken_back, snapshot.id, &event("a")))
            .map(|snapshot| snapshot.id)
    }

    fn redo_target(line: &(Vec<StoredSnapshot>, Undos)) -> Option<SnapshotId> {
        let (snapshots, undos) = line;
        redo_candidates(snapshots, undos)
            .first()
            .map(|snapshot| snapshot.id)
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
        let (mut snapshots, undos) = line(&[(EDIT, None), (EDIT, None)]);
        snapshots[1].made_at = 0;

        assert_eq!(ctrl_z_target(&(snapshots, undos)), Some(SnapshotId(1)));
    }

    /// An Undo takes back only the Events it changed: the Snapshot stays
    /// in effect for the others.
    #[test]
    fn a_snapshot_is_taken_back_per_event() {
        let snapshots = [
            StoredSnapshot {
                id: SnapshotId(1),
                made_at: 60,
                origin: EDIT,
                undoes: None,
            },
            StoredSnapshot {
                id: SnapshotId(2),
                made_at: 120,
                origin: TransactionOrigin::Undo,
                undoes: Some(SnapshotId(1)),
            },
        ];
        let undos = Undos::new(
            &snapshots,
            HashMap::from([(SnapshotId(2), HashSet::from([event("a")]))]),
        );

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
