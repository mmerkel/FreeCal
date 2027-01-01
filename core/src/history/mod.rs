//! The Calendar History (ADR 0023): the Entry Versions of the user's side,
//! the Version Spans in which each was the user's version, and the
//! Snapshots those open and end in (ADR 0023). It is the only writer of the
//! tables `event_entry`, `entry_version`, `entry_version_span`,
//! `incoming_entry_version` and `snapshot` (ADR 0023, "Who may write"):
//! their SQL lives in [`versions`], which only this module calls, for what
//! makes a Snapshot through the [`SnapshotWriter`]. On an Event Entry's row
//! it also keeps the server's Current-Version Mark, which moves without a
//! Snapshot: with what an Incoming Sync took in
//! ([`SnapshotWriter::server_holds_current`]) and with what was sent
//! ([`server_took`]).
//! Every write of an Event runs as one step through a [`SnapshotWriter`]
//! ([`write_snapshot`]), which makes one Snapshot.

mod event_history;
mod undo;
mod versions;

pub(crate) use event_history::event_history;
pub use event_history::{
    EventHistoryChange, EventHistoryLine, FieldGroupChange, ScheduleShown, ShownGroup,
};

pub use undo::{BlockedReason, ChangedIn, NamedChange, UndoReply, Undone};
pub(crate) use undo::{ctrl_z, redo};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::comparison::EntryVersionContent;
use crate::event::{EventFields, Source, rule};
use crate::logged::logged;
use crate::store::{
    CurrentVersions, DatabaseTransaction, EntryVersionId, EventEntryId, Store, StoredEvent,
    UidEvent,
};
use crate::{AccountId, CalendarId, CoreError, Result};

/// The Calendar History's Write Permission (ADR 0015), which the Local
/// Store asks for before it hands out the SQL of a Database Transaction.
/// Its field is private to this module, so that nothing else can make one.
pub(crate) struct HistoryWritePermission(());

/// The [`HistoryWritePermission`] this module's writes pass.
const WRITE_PERMISSION: &HistoryWritePermission = &HistoryWritePermission(());

/// Where a Snapshot's changes came from (ADR 0023, "Snapshots"), which
/// also decides where they may write. A Backup restore comes with
/// ticket 11, "Stop waiting and mark read-only" with ticket 200.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SnapshotOrigin {
    /// One of the user's own changes, of the kind `action`, which a toast
    /// and Ctrl+Z name.
    UserAction {
        action: UserAction,
    },
    Import,
    Undo,
    /// A redo: it takes back an Undo (ADR 0020, "A redo").
    Redo,
    /// A page of a Calendar's First Sync: its Snapshot is an Incoming Sync
    /// Snapshot, one per page until ticket 194.
    FirstSync,
    /// An Incoming Sync of one Calendar after its First Sync, what its
    /// server changed.
    IncomingSync,
}

/// The kind of a user action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum UserAction {
    Created,
    Edited,
    /// A drag or a resize in the grid.
    Rescheduled,
    /// An edit that moves the Event to another Calendar. Its Undo is
    /// blocked where one of the two can't be written (ADR 0027).
    MovedBetweenCalendars,
    Deleted,
}

impl UserAction {
    /// Every kind, for reading one back.
    const ALL: [UserAction; 5] = [
        UserAction::Created,
        UserAction::Edited,
        UserAction::Rescheduled,
        UserAction::MovedBetweenCalendars,
        UserAction::Deleted,
    ];

    fn stored_as(self) -> &'static str {
        match self {
            UserAction::Created => "created",
            UserAction::Edited => "edited",
            UserAction::Rescheduled => "rescheduled",
            UserAction::MovedBetweenCalendars => "moved_between_calendars",
            UserAction::Deleted => "deleted",
        }
    }
}

#[cfg(test)]
impl SnapshotOrigin {
    /// An edit by the user, the origin most tests' Snapshots have.
    pub(crate) const EDITED: Self = SnapshotOrigin::UserAction {
        action: UserAction::Edited,
    };
}

impl SnapshotOrigin {
    /// How a Snapshot stores it, in `snapshot.origin` and, for a user
    /// action, `snapshot.user_action`: a First Sync page's Snapshot is an
    /// Incoming Sync Snapshot.
    pub(crate) fn stored_as(self) -> (&'static str, Option<&'static str>) {
        match self {
            SnapshotOrigin::UserAction { action } => ("user", Some(action.stored_as())),
            SnapshotOrigin::Import => ("import", None),
            SnapshotOrigin::Undo => ("undo", None),
            SnapshotOrigin::Redo => ("redo", None),
            SnapshotOrigin::FirstSync | SnapshotOrigin::IncomingSync => ("incoming_sync", None),
        }
    }

    /// The origin a Snapshot stores as `origin` with the kind of a user
    /// action `action` ([`SnapshotOrigin::stored_as`]); none for one
    /// FreeCal doesn't store. A First Sync's reads as an Incoming Sync.
    pub(crate) fn read_stored(origin: &str, action: Option<&str>) -> Option<Self> {
        let read = match (origin, action) {
            ("user", Some(action)) => SnapshotOrigin::UserAction {
                action: UserAction::ALL
                    .into_iter()
                    .find(|kind| kind.stored_as() == action)?,
            },
            ("import", None) => SnapshotOrigin::Import,
            ("undo", None) => SnapshotOrigin::Undo,
            ("redo", None) => SnapshotOrigin::Redo,
            ("incoming_sync", None) => SnapshotOrigin::IncomingSync,
            _ => return None,
        };
        Some(read)
    }

    /// Whether it is one of the user's own changes, a user action or an
    /// import, which ends redo (ADR 0020, "Ctrl+Z and redo scan the line").
    pub(crate) fn is_users_own(self) -> bool {
        match self {
            SnapshotOrigin::UserAction { .. } | SnapshotOrigin::Import => true,
            SnapshotOrigin::Undo
            | SnapshotOrigin::Redo
            | SnapshotOrigin::FirstSync
            | SnapshotOrigin::IncomingSync => false,
        }
    }

    /// Whether it is a Forward Undo Step, which Ctrl+Z takes back: a
    /// change of the user's own or a redo (ADR 0020, "Ctrl+Z and redo scan
    /// the line").
    pub(crate) fn is_forward_step(self) -> bool {
        self.is_users_own() || self == SnapshotOrigin::Redo
    }

    /// Whether it is an Incoming Sync, whose changes come from the server
    /// and so aren't Unsent Changes.
    pub(crate) fn is_incoming_sync(self) -> bool {
        matches!(
            self,
            SnapshotOrigin::FirstSync | SnapshotOrigin::IncomingSync
        )
    }
}

/// A Snapshot (ADR 0023, "Snapshots"), by its place in the line. A read
/// names the newest made, which may since be dropped, and 0 before the
/// first, as `AUTOINCREMENT` starts at 1 ([`Store::read_snapshot`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "number & { readonly __brand: \"SnapshotId\" }")
)]
#[serde(transparent)]
pub struct SnapshotId(pub i64);

/// (new term) The content each of some Event Entries has after a write of the
/// Snapshot Writer, none for one deleted ([`SnapshotWriter::write_contents`]).
pub(crate) type ContentsAfterwards = BTreeMap<EventEntryId, Option<ContentAfterwards>>;

/// (new term) The content one Event Entry has after
/// [`SnapshotWriter::write_contents`].
pub(crate) enum ContentAfterwards {
    /// An Entry Version of the Event Entry, brought back with a new Version
    /// Span: what an Undo and a redo do (ADR 0020). `content` is the Entry
    /// Version's own.
    BroughtBack {
        id: EntryVersionId,
        content: EntryVersionContent,
    },
    /// Content written as a new Entry Version.
    New(EntryVersionContent),
}

impl ContentAfterwards {
    fn content(&self) -> &EntryVersionContent {
        match self {
            Self::BroughtBack { content, .. } | Self::New(content) => content,
        }
    }
}

/// The Snapshot Writer: the handle through which one Database Transaction
/// makes one Snapshot. Version Spans open and end through it, and the
/// Snapshot row is written with its first change, never for a step that
/// changes nothing. A write of an Event changes no row but a Version Span's
/// `end`; it adds the derived UTC instants of each Version Span it opens and
/// deletes those of each one it ends. It adds the new Entry Version, even when an
/// earlier one holds the same, ends the open Version Span of the one it
/// replaces and opens one on the new; only an Undo or a redo opens one on an
/// Entry Version it brings back (ADR 0023), as [`Self::bring_back`] asserts. A
/// step writes each Event once: ending a Version Span that began with the
/// same Snapshot is refused by the Local Store. Each write of an Event checks
/// that its Calendar may be written, and, until ticket 192, adds the Unsent
/// Changes.
pub(crate) struct SnapshotWriter<'a> {
    database_transaction: DatabaseTransaction<'a>,
    origin: SnapshotOrigin,
    made_at: i64,
    /// For an Undo or a redo, the Snapshot it takes back.
    undoes: Option<SnapshotId>,
    /// The Snapshot its caller read at ([`SnapshotRead`]).
    read: SnapshotId,
    snapshot: Option<SnapshotId>,
    /// The Calendars whose Events it changed, in the order they were first
    /// changed.
    calendars: Vec<CalendarId>,
}

/// What [`write_snapshot`] did (new term: Written): the Calendars whose
/// Events changed, in the order they were first changed, and the step's
/// value.
pub(crate) struct Written<T> {
    pub calendars: Vec<CalendarId>,
    pub value: T,
}

/// The Snapshot a Snapshot Writer's caller read at,
/// which every one is handed ([`write_snapshot`]; ADR 0024, "A Save over a
/// changed Event is a Stale Edit").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnapshotRead {
    /// A read the window made and handed back, as an Occurrence Reference
    /// names it: untrusted, so a change compares only with what the Local
    /// Store gives at it ([`Store::events_with_uid_at`]).
    Handed(SnapshotId),
    /// The caller's claim that it read nothing before the Snapshot Writer's
    /// own Database Transaction, so the newest Snapshot made in it stands
    /// for the read. True of a creation, which depends on no read, and of an
    /// Incoming Sync, which compares inside its own write. Untrue, until
    /// the tickets named, of an import (318 hands it the preview's
    /// Snapshot) and of an Undo and a redo (313 hands the Snapshot the
    /// window read). The core makes it for these alone; tests make it too.
    NothingReadBefore,
}

/// Runs `change` in one Database Transaction as one Snapshot of `origin`,
/// made at `made_at` (Unix seconds), handed the Snapshot `read` its caller
/// read at ([`SnapshotWriter::read`]). If it fails, nothing it did is kept;
/// a step that changes nothing makes no Snapshot.
pub(crate) fn write_snapshot<T>(
    store: &Store,
    origin: SnapshotOrigin,
    made_at: i64,
    read: SnapshotRead,
    change: impl FnOnce(&mut SnapshotWriter) -> Result<T>,
) -> Result<Written<T>> {
    let database_transaction = store.begin()?;
    let read = match read {
        SnapshotRead::Handed(snapshot) => snapshot,
        SnapshotRead::NothingReadBefore => database_transaction.read_snapshot()?,
    };
    let mut snapshot_writer = SnapshotWriter {
        database_transaction,
        origin,
        made_at,
        undoes: None,
        read,
        snapshot: None,
        calendars: Vec::new(),
    };
    let value = change(&mut snapshot_writer)?;
    let SnapshotWriter {
        database_transaction,
        calendars,
        ..
    } = snapshot_writer;
    database_transaction.commit()?;
    Ok(Written { calendars, value })
}

impl<'a> SnapshotWriter<'a> {
    /// Makes the Snapshot the Undo or the redo that takes back `undone`,
    /// before its first change; the Local Store refuses it for any other
    /// origin.
    pub(crate) fn undoes(&mut self, undone: SnapshotId) {
        debug_assert!(
            self.snapshot.is_none(),
            "an Undo or a redo names its target first"
        );
        self.undoes = Some(undone);
    }

    /// The Snapshot its caller read at, which a change it is handed
    /// compares with as what was read.
    pub(crate) fn read(&self) -> SnapshotId {
        self.read
    }

    /// The Snapshot it made, none while it changed nothing.
    pub(crate) fn made(&self) -> Option<SnapshotId> {
        self.snapshot
    }

    /// The Database Transaction it writes in, for reads that see its writes
    /// and for writes outside the Calendar History that commit with it, such
    /// as an Incoming Sync's of the Server Objects.
    pub(crate) fn database_transaction(&self) -> &DatabaseTransaction<'a> {
        &self.database_transaction
    }

    /// The Snapshot's origin.
    pub(crate) fn origin(&self) -> SnapshotOrigin {
        self.origin
    }

    /// Records, with the Snapshot, that an Incoming Sync of a Calendar
    /// finished with the sync token `token`.
    pub(crate) fn synced(&self, calendar_id: CalendarId, token: Option<&str>) -> Result<()> {
        self.database_transaction.set_synced(calendar_id, token)
    }

    /// (new term, code only) Records, with an Incoming Sync, that the server
    /// holds the Events of `uid` in the Calendar `calendar_id` as they are
    /// now: the server's Current-Version Marks of the UID move to its current
    /// Entry Versions, and go where it has none. Called once the user's side
    /// was made equal to what the server holds, which only its callers keep:
    /// it departs from "no operation that moves the server's marks alone"
    /// (ADR 0019, "The invariant") until ticket 189, whose writer does both
    /// in one. Makes no Snapshot by itself.
    ///
    /// # Panics
    ///
    /// Panics in a Snapshot that isn't an Incoming Sync's.
    pub(crate) fn server_holds_current(&self, calendar_id: CalendarId, uid: &str) -> Result<()> {
        assert!(
            self.origin.is_incoming_sync(),
            "only an Incoming Sync makes the user's side what the server holds"
        );
        let current = CurrentVersions::of(&self.events_with_uid(calendar_id, uid)?);
        versions::move_server_marks(self.sql(), calendar_id, uid, &current)
    }

    /// Adds an Event with the UID `uid`. One that isn't an Exception is a
    /// version of the Event Entry of its Calendar and UID where there is one,
    /// as of an Event deleted before. An Exception is always a new Event
    /// Entry, also where one of its Occurrence was deleted (ADR 0023).
    /// The Calendar holds the Unimplemented Fields with the prefixes its
    /// Provider does, whether the Event is new to it by a move, an import or
    /// an Incoming Sync (`UnimplementedFields::held_by`, ADR 0017).
    /// Gives back the Event Entry it wrote.
    pub(crate) fn create(&mut self, uid: &str, event: &StoredEvent) -> Result<EventEntryId> {
        let StoredEvent {
            calendar_id,
            content,
        } = event;
        self.event_writable(*calendar_id, uid)?;
        let provider = self.database_transaction.provider_of(*calendar_id)?;
        let content = EntryVersionContent {
            fields: content.fields.clone(),
            unimplemented: content.unimplemented.held_by(provider),
        };
        let event_entry = self.event_entry_to_add_to(*calendar_id, uid, &content.fields)?;
        self.open_new_version(event_entry, &content)?;
        self.changed(event_entry, event.calendar_id)?;
        Ok(event_entry)
    }

    /// (new term) Writes `contents`: how an Undo or a redo leaves the
    /// Event Entries it knows (ADR 0020), or an Incoming Sync those of a UID
    /// (ADR 0019), deleted ones current again, and the one write
    /// that ends and opens Version Spans, which [`Self::replace`] and
    /// [`Self::delete`] go through too. Content equal to the
    /// current Entry Version's writes nothing. An Entry Version brought back
    /// gets a new Version Span, and only an Undo or a redo brings one back
    /// (ADR 0023, asserted by [`Self::bring_back`]);
    /// other content is a new Entry Version. Every open Version Span that
    /// ends does so before any opens, so that an Exception may take the
    /// recurrence ID another gives up, in any order. `EventNotFound` when
    /// there is no Event Entry of an ID. The Local Store refuses content
    /// with a recurrence ID for one that isn't an Exception, and the reverse.
    pub(crate) fn write_contents(&mut self, contents: &ContentsAfterwards) -> Result<()> {
        let mut opened = Vec::new();
        for (&id, afterwards) in contents {
            let current = self.database_transaction.current_version_of(id)?;
            let (calendar_id, uid) = match &current {
                Some(version) => (version.calendar_id, version.uid.clone()),
                // A deleted Event's.
                None => (self.database_transaction.calendar_and_uid_of(id)?)
                    .ok_or(CoreError::EventNotFound)?,
            };
            self.event_writable(calendar_id, &uid)?;
            let held = current.as_ref().map(|version| &version.content);
            if held.map(versions::EntryVersionColumns::of)
                == (afterwards.as_ref())
                    .map(|afterwards| versions::EntryVersionColumns::of(afterwards.content()))
            {
                continue;
            }
            if current.is_some() {
                let snapshot = self.snapshot()?;
                versions::end(self.sql(), id, snapshot)?;
                self.changed(id, calendar_id)?;
            }
            opened.extend((afterwards.as_ref()).map(|afterwards| (id, calendar_id, afterwards)));
        }
        for (id, calendar_id, afterwards) in opened {
            match afterwards {
                ContentAfterwards::BroughtBack {
                    id: version,
                    content,
                } => self.bring_back(id, *version, &content.fields)?,
                ContentAfterwards::New(content) => self.open_new_version(id, content)?,
            }
            self.changed(id, calendar_id)?;
        }
        Ok(())
    }

    /// Changes the Event of the Event Entry `id`, its current Entry
    /// Version, to `event`, possibly moving it to another Calendar or giving
    /// it another recurrence ID, under the same UID. A change that changes
    /// nothing writes nothing. `EventNotFound` when `id` names no current
    /// Entry Version, as for an Event deleted, moved or dropped. Gives back
    /// the Event Entry the Event is in now.
    ///
    /// The Event Entry stays the same, also where an Exception's recurrence ID
    /// changes form (ADR 0022). Only a move to another Calendar (ADR 0023,
    /// "Consequences") and a change that makes an Exception of an Event that
    /// isn't one, or the reverse, go on in another, as
    /// [`SnapshotWriter::create`] adds it.
    pub(crate) fn replace(
        &mut self,
        id: EventEntryId,
        event: &StoredEvent,
    ) -> Result<EventEntryId> {
        let previous = self.current(id)?;
        let stays = event.calendar_id == previous.calendar_id
            && event.content.fields.recurrence_id.is_some()
                == previous.content.fields.recurrence_id.is_some();
        if !stays {
            self.delete(id)?;
            return self.create(&previous.uid, event);
        }
        let content = ContentAfterwards::New(event.content.clone());
        self.write_contents(&BTreeMap::from([(id, Some(content))]))?;
        Ok(id)
    }

    /// Deletes the Event of the Event Entry `id`; `EventNotFound` when `id`
    /// names no current Entry Version. The Event Entry stays, with its
    /// Entry Versions.
    pub(crate) fn delete(&mut self, id: EventEntryId) -> Result<()> {
        // Checked here, as `write_contents` brings back a deleted one.
        self.current(id)?;
        self.write_contents(&BTreeMap::from([(id, None)]))
    }

    /// Writes `content` as a new Entry Version of the Event Entry `event_entry`
    /// and opens its Version Span with this Snapshot, after the old one
    /// ended; an Incoming Sync Snapshot also records that it took it in
    /// (ADR 0023, "What an Incoming Sync took in").
    fn open_new_version(
        &mut self,
        event_entry: EventEntryId,
        content: &EntryVersionContent,
    ) -> Result<()> {
        let snapshot = self.snapshot()?;
        let id = versions::insert(self.sql(), event_entry, content)?;
        versions::open(self.sql(), id, event_entry, &content.fields, snapshot)?;
        if self.origin.is_incoming_sync() {
            versions::take_in(self.sql(), snapshot, id)?;
        }
        Ok(())
    }

    /// Opens a new Version Span of the Entry Version `version`, whose fields
    /// are `fields`, of the Event Entry `event_entry` with this Snapshot,
    /// after the old one ended. The Local Store refuses an Entry Version of
    /// another Event Entry.
    fn bring_back(
        &mut self,
        event_entry: EventEntryId,
        version: EntryVersionId,
        fields: &EventFields,
    ) -> Result<()> {
        assert!(
            self.undoes.is_some(),
            "only an Undo or a redo brings back an Entry Version (ADR 0023)"
        );
        let snapshot = self.snapshot()?;
        versions::open(self.sql(), version, event_entry, fields, snapshot)
    }

    /// (new term) The Event Entry an Event with the UID `uid` and `fields`
    /// is added to in the Calendar `calendar_id`: the one of its Calendar
    /// and UID for one that isn't an Exception, where there is one, else a
    /// new one. An Exception, which has a recurrence ID, is always a new
    /// one: the Snapshot Writer finds no Event Entry by recurrence ID.
    fn event_entry_to_add_to(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        fields: &EventFields,
    ) -> Result<EventEntryId> {
        let is_exception = fields.recurrence_id.is_some();
        let existing = if is_exception {
            None
        } else {
            self.database_transaction
                .event_entry_not_exception(calendar_id, uid)?
        };
        match existing {
            Some(event_entry) => Ok(event_entry),
            None => versions::insert_event_entry(self.sql(), calendar_id, uid, is_exception),
        }
    }

    /// Refuses writes into a missing Calendar, and into a Read-only one for
    /// every origin but an Incoming Sync, which loads what the server has,
    /// as [`crate::read_only::ReadOnly`] decides. Every write checks this
    /// itself, through [`SnapshotWriter::event_writable`]; a change that
    /// targets a Calendar, such as an import, checks it first, so that it is
    /// refused even when it would write nothing.
    pub(crate) fn writable(&self, id: CalendarId) -> Result<()> {
        self.database_transaction
            .read_only(id)?
            .may_edit(id, self.origin)
    }

    /// Refuses writes to the Events of the UID `uid` in the Calendar `id`
    /// as [`SnapshotWriter::writable`] does, and while they have guests
    /// (see [`crate::guests`]), which only an Incoming Sync may change, as
    /// [`crate::read_only::ReadOnly`] decides, which reads the guests only
    /// when they decide. Every write of an Entry Version checks this.
    fn event_writable(&self, id: CalendarId, uid: &str) -> Result<()> {
        self.database_transaction
            .read_only(id)?
            .may_edit_event(id, self.origin, || {
                self.database_transaction.has_guests(id, uid)
            })
    }

    /// The current Entry Version of the Event Entry `id`, read in this
    /// Database Transaction, so after this Snapshot's earlier writes.
    fn current(&self, id: EventEntryId) -> Result<UidEvent> {
        self.database_transaction
            .current_version_of(id)?
            .ok_or(CoreError::EventNotFound)
    }

    /// Notes that a Version Span of `event_entry`, of the Calendar
    /// `calendar_id`, began or ended: the Calendar changed, and, for every
    /// origin but an Incoming Sync, whose changes are what the server holds,
    /// the Event Entry is an Unsent Change in a server Calendar (ADR 0015):
    /// a write into a Read-only one was refused already. The Unsent Changes
    /// go with ticket 192.
    fn changed(&mut self, event_entry: EventEntryId, calendar_id: CalendarId) -> Result<()> {
        if !self.calendars.contains(&calendar_id) {
            self.calendars.push(calendar_id);
        }
        if !self.origin.is_incoming_sync() {
            self.database_transaction.add_unsent_change(
                WRITE_PERMISSION,
                event_entry,
                self.made_at,
            )?;
        }
        Ok(())
    }

    /// The Snapshot this writer makes, written with its first change.
    fn snapshot(&mut self) -> Result<SnapshotId> {
        if let Some(snapshot) = self.snapshot {
            return Ok(snapshot);
        }
        let snapshot =
            versions::insert_snapshot(self.sql(), self.origin, self.made_at, self.undoes)?;
        Ok(*self.snapshot.insert(snapshot))
    }

    fn sql(&self) -> &rusqlite::Transaction<'a> {
        self.database_transaction.history_sql(WRITE_PERMISSION)
    }
}

impl Source for SnapshotWriter<'_> {
    fn events_with_uid(&self, calendar_id: CalendarId, uid: &str) -> Result<Vec<UidEvent>> {
        self.database_transaction.events_with_uid(calendar_id, uid)
    }

    fn calendar_and_uid_of(&self, id: EventEntryId) -> Result<Option<(CalendarId, String)>> {
        self.database_transaction.calendar_and_uid_of(id)
    }

    fn events_with_uid_at(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Option<Vec<UidEvent>>> {
        (self.database_transaction).events_with_uid_at(calendar_id, uid, snapshot)
    }
}

/// The time zone rules FreeCal was built with, which the derived UTC
/// instants are computed with.
const TIME_ZONE_RULES: &str = chrono_tz::IANA_TZDB_VERSION;

/// Recomputes the derived UTC instants of the current Entry Versions when
/// the Local Store's were computed with other time zone rules than this
/// build's, while it opens, in its Database Transaction
/// `database_transaction`. They are computed from the fields, and so no
/// part of what an Entry Version holds: no Snapshot records the change.
/// Only current Entry Versions have them; opening a Version Span computes
/// them under this build's rules.
/// A change is no failure: one info Log line says how many changed.
pub(crate) fn recompute_instants(database_transaction: &DatabaseTransaction) -> Result<()> {
    let recorded = database_transaction.time_zone_rules()?;
    if recorded == TIME_ZONE_RULES {
        return Ok(());
    }
    let mut changed = 0;
    for (id, fields, held) in database_transaction.current_event_instants()? {
        let instants = rule::span(&fields);
        if instants != held {
            let sql = database_transaction.history_sql(WRITE_PERMISSION);
            versions::write_instants(sql, id, instants)?;
            changed += 1;
        }
    }
    if changed > 0 {
        log::info!("{}", instants_recomputed(&recorded, changed));
    }
    database_transaction.set_time_zone_rules(TIME_ZONE_RULES)
}

/// (new term, code only) Records, in the Database Transaction
/// `database_transaction` that writes what became of their Server Object, with
/// its new ETag if it has one, that the server took `sent`, the Entry Versions
/// of the UID `uid` in the Calendar `calendar_id` as they were sent, none for a
/// delete: the server's Current-Version Marks of the UID move to them, also
/// where the user changed the Events since. No Snapshot is made, as the
/// Calendar History holds what was sent already. Called per sent UID until
/// ticket 192.
pub(crate) fn server_took(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    uid: &str,
    sent: &CurrentVersions,
) -> Result<()> {
    let sql = database_transaction.history_sql(WRITE_PERMISSION);
    versions::move_server_marks(sql, calendar_id, uid, sent)
}

/// The Log line of [`recompute_instants`]: the time zone rules the Local
/// Store `recorded`, untrusted, this build's, and how many current Entry
/// Versions' instants `changed`.
fn instants_recomputed(recorded: &str, changed: usize) -> String {
    format!(
        "Recomputed the instants of the current Entry Versions, as the time zone rules \
         changed from {} to {TIME_ZONE_RULES}: {changed} changed",
        logged(recorded)
    )
}

/// Deletes the Calendar `calendar` in `database_transaction` with its part
/// of the Calendar History (ADR 0023, "Removing a Calendar"): its Entry
/// Versions, and the Snapshots left without Entry Versions; a Snapshot
/// that spanned another Calendar too keeps that one's. It isn't a
/// Snapshot, and can't be undone. Its Server Objects go with the Calendar
/// row, by the schema's cascade.
fn remove_calendar(database_transaction: &DatabaseTransaction, calendar: CalendarId) -> Result<()> {
    versions::remove_calendar(database_transaction.history_sql(WRITE_PERMISSION), calendar)?;
    database_transaction.delete_calendar_row(WRITE_PERMISSION, calendar)
}

/// Deletes a Calendar with its Events and its part of the Calendar History
/// ([`remove_calendar`]).
pub(crate) fn delete_calendar(store: &Store, id: CalendarId) -> Result<()> {
    store.write(|database_transaction| remove_calendar(database_transaction, id))
}

/// Deletes a server Account with its Calendars, each as
/// [`delete_calendar`] does, all or none.
pub(crate) fn delete_account(store: &Store, id: AccountId) -> Result<()> {
    store.write(|database_transaction| {
        for calendar in database_transaction.account_calendars(id)? {
            remove_calendar(database_transaction, calendar)?;
        }
        database_transaction.delete_account_row(WRITE_PERMISSION, id)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{ContentAfterwards, SnapshotId, SnapshotRead, Written, write_snapshot};
    use super::{SnapshotOrigin, TIME_ZONE_RULES, WRITE_PERMISSION, instants_recomputed};
    use crate::comparison::EntryVersionContent;
    use crate::event::{EventFields, EventSchedule, EventTimes, RecurrenceId};
    use crate::store::{EntryVersionId, EventEntryId, Store, StoredEvent, UidEvent};
    use crate::{CalendarId, CoreError, Result};

    fn dentist(calendar_id: CalendarId, title: &str) -> StoredEvent {
        StoredEvent {
            calendar_id,
            content: EntryVersionContent::of_fields(EventFields {
                title: title.to_owned(),
                schedule: EventSchedule::once(EventTimes::timed_in(
                    "2026-10-05T09:00:00",
                    "2026-10-05T10:00:00",
                    "Europe/Berlin",
                )),
                location: String::new(),
                description: String::new(),
                description_html: false,
                zone_pinned: false,
                recurrence_id: None,
            }),
        }
    }

    /// A Local Store with "Dentist" under the UID `dentist`, with its
    /// Calendar and its Event Entry.
    fn with_dentist() -> (tempfile::TempDir, Store, CalendarId, EventEntryId) {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(&directory.path().join(crate::store::FILE_NAME)).unwrap();
        let calendar_id = store.writable_server_calendar();
        let id = write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist")),
        )
        .unwrap()
        .value;
        (directory, store, calendar_id, id)
    }

    /// The current Entry Version of the Event Entry `id`, none for one
    /// without.
    fn current(store: &Store, id: EventEntryId) -> Option<UidEvent> {
        store.current_version_of(id).unwrap()
    }

    /// Tickets 222 and 290: an Event Entry's ID names whichever Entry
    /// Version is current, so one held across a write still names the Event
    /// in the next Snapshot.
    #[test]
    fn an_id_names_the_current_entry_version_after_each_write() {
        let (_directory, store, calendar_id, id) = with_dentist();
        for title in ["Dentist, moved", "Dentist, moved again"] {
            write_snapshot(
                &store,
                SnapshotOrigin::EDITED,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| snapshot_writer.replace(id, &dentist(calendar_id, title)),
            )
            .unwrap();
        }

        let Written { calendars, .. } = write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.delete(id),
        )
        .unwrap();

        assert_eq!(calendars, [calendar_id]);
        assert!(
            store
                .events_with_uid(calendar_id, "dentist")
                .unwrap()
                .is_empty()
        );
    }

    /// Ticket 287: a write gives back the Event Entry the Event is in
    /// afterwards: its own for a change, also one that changes nothing, and
    /// another in the Calendar it moved to (ADR 0023, "Consequences").
    #[test]
    fn a_write_gives_back_the_event_entry_it_wrote() {
        let (_directory, store, calendar_id, own) = with_dentist();
        let other = store.writable_server_calendar();
        let replaced = |calendar_id, title| {
            write_snapshot(
                &store,
                SnapshotOrigin::EDITED,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| snapshot_writer.replace(own, &dentist(calendar_id, title)),
            )
            .unwrap()
            .value
        };

        assert_eq!(replaced(calendar_id, "Dentist"), own);
        assert_eq!(replaced(calendar_id, "Doctor"), own);
        let Written { value: moved, .. } = write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.replace(own, &dentist(other, "Doctor")),
        )
        .unwrap();

        assert_ne!(moved, own);
        assert_eq!(current(&store, moved).unwrap().calendar_id, other);
        assert!(current(&store, own).is_none());
    }

    /// Each Event Entry's ID and how many Entry Versions it has, with the
    /// title of its current one, none for one deleted.
    #[expect(
        clippy::disallowed_methods,
        reason = "test code may read the Local Store directly"
    )]
    fn event_entries(store: &Store) -> Vec<(i64, i64, Option<String>)> {
        let database_transaction = store.begin().unwrap();
        let sql = database_transaction.history_sql(WRITE_PERMISSION);
        let mut stmt = sql
            .prepare(
                "SELECT event_entry.id, count(*), max(CASE WHEN EXISTS \
                   (SELECT 1 FROM entry_version_span AS open \
                    WHERE open.entry_version = entry_version.id AND open.\"end\" IS NULL) \
                 THEN title END) \
                 FROM event_entry JOIN entry_version ON event_entry = event_entry.id \
                 GROUP BY event_entry.id ORDER BY event_entry.id",
            )
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// A Version Span as stored: its Entry Version, `begin` and `end`.
    type VersionSpanRow = (i64, i64, Option<i64>);

    /// Every Version Span: its Entry Version, `begin` and `end`, in the
    /// order they were opened; and every Entry Version taken in, with the
    /// Snapshot that took it in.
    #[expect(
        clippy::disallowed_methods,
        reason = "test code may read the Local Store directly"
    )]
    fn version_spans_and_taken_in(store: &Store) -> (Vec<VersionSpanRow>, Vec<(i64, i64)>) {
        let database_transaction = store.begin().unwrap();
        let sql = database_transaction.history_sql(WRITE_PERMISSION);
        let spans = sql
            .prepare(
                "SELECT entry_version, \"begin\", \"end\" FROM entry_version_span ORDER BY rowid",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let taken_in = sql
            .prepare(
                "SELECT snapshot, entry_version FROM incoming_entry_version ORDER BY entry_version",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        (spans, taken_in)
    }

    /// Ticket 272 (ADR 0023, "Two Current-Version Marks"): each write ends
    /// the Event's open Version Span and opens one on its new Entry
    /// Version; only an Incoming Sync Snapshot names what it took in.
    #[test]
    fn a_write_ends_the_open_version_span_and_opens_another() {
        let (_directory, store, calendar_id, id) = with_dentist();
        write_snapshot(
            &store,
            SnapshotOrigin::IncomingSync,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.replace(id, &dentist(calendar_id, "Dentist, moved")),
        )
        .unwrap();
        write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.delete(id),
        )
        .unwrap();

        assert_eq!(
            version_spans_and_taken_in(&store),
            (vec![(1, 1, Some(2)), (2, 2, Some(3))], vec![(2, 2)])
        );
    }

    /// Ticket 272 (ADR 0023, "What an Incoming Sync took in"): every
    /// Incoming Sync Snapshot, the First Sync's too, names the Entry Version
    /// it took in; no other Snapshot does.
    #[test]
    fn only_an_incoming_sync_snapshot_names_what_it_took_in() {
        for (origin, takes_in) in [
            (SnapshotOrigin::EDITED, false),
            (SnapshotOrigin::Import, false),
            (SnapshotOrigin::FirstSync, true),
            (SnapshotOrigin::IncomingSync, true),
        ] {
            let (_directory, store, calendar_id, id) = with_dentist();
            write_snapshot(
                &store,
                origin,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| {
                    snapshot_writer.replace(id, &dentist(calendar_id, "Dentist, moved"))
                },
            )
            .unwrap();

            let taken_in = version_spans_and_taken_in(&store).1;
            assert_eq!(
                taken_in,
                if takes_in { vec![(2, 2)] } else { vec![] },
                "{origin:?}"
            );
        }
    }

    /// Ticket 272 (ADR 0023): a step writes each Event once; a Version Span
    /// ending with the Snapshot it began with is refused by the Local Store.
    #[test]
    fn an_event_written_twice_in_one_snapshot_is_refused() {
        let (_directory, store, calendar_id, id) = with_dentist();
        for origin in [SnapshotOrigin::EDITED, SnapshotOrigin::IncomingSync] {
            let refused = write_snapshot(
                &store,
                origin,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| {
                    snapshot_writer.replace(id, &dentist(calendar_id, "Doctor"))?;
                    snapshot_writer.replace(id, &dentist(calendar_id, "Dentist again"))
                },
            );

            assert!(refused.is_err());
        }
    }

    /// Writes `contents` in a Snapshot of its own; none where that wrote nothing.
    fn write_contents(
        store: &Store,
        contents: impl IntoIterator<Item = (EventEntryId, Option<EventFields>)>,
    ) -> Result<Option<SnapshotId>> {
        let contents = (contents.into_iter())
            .map(|(id, fields)| {
                let content = fields.map(EntryVersionContent::of_fields);
                (id, content.map(ContentAfterwards::New))
            })
            .collect();
        write_snapshot(
            store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| {
                snapshot_writer.write_contents(&contents)?;
                Ok(snapshot_writer.made())
            },
        )
        .map(|written| written.value)
    }

    /// Tickets 281 and 277: an Event Entry named by its ID, with a current
    /// Entry Version, which ends, or deleted, has the content given
    /// afterwards; content it has already writes nothing.
    #[test]
    fn content_is_written_to_a_given_event_entry() {
        let (_directory, store, calendar_id, id) = with_dentist();
        let write = |title: Option<&str>| {
            let fields = title.map(|title| dentist(calendar_id, title).content.fields);
            write_contents(&store, [(id, fields)]).unwrap()
        };

        assert!(write(Some("Doctor")).is_some());
        assert_eq!(event_entries(&store), [(id.0, 2, Some("Doctor".into()))]);
        assert_eq!(write(Some("Doctor")), None);

        assert!(write(None).is_some());
        assert_eq!(event_entries(&store), [(id.0, 2, None)]);
        assert_eq!(write(None), None);

        assert!(write(Some("Dentist")).is_some());
        assert_eq!(event_entries(&store), [(id.0, 3, Some("Dentist".into()))]);
    }

    /// ADR 0023: only an Undo or a redo brings back an Entry Version; every
    /// other write makes a new one.
    #[test]
    #[should_panic(expected = "only an Undo or a redo brings back an Entry Version")]
    fn an_entry_version_is_brought_back_only_by_an_undo_or_a_redo() {
        let (_directory, store, calendar_id, id) = with_dentist();
        let brought_back = ContentAfterwards::BroughtBack {
            id: EntryVersionId(1),
            content: dentist(calendar_id, "Dentist").content,
        };
        write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| {
                snapshot_writer.write_contents(&BTreeMap::from([(id, None)]))?;
                snapshot_writer.write_contents(&BTreeMap::from([(id, Some(brought_back))]))
            },
        )
        .unwrap();
    }

    /// As every write, it checks that the Calendar may be written.
    #[test]
    fn content_is_not_written_in_a_read_only_calendar() {
        let (_directory, store, calendar_id, id) = with_dentist();
        store
            .write(|database_transaction| {
                database_transaction.set_calendar_read_only(calendar_id, true)
            })
            .unwrap();

        let fields = dentist(calendar_id, "Doctor").content.fields;
        let refused = write_contents(&store, [(id, Some(fields))]);

        assert!(matches!(refused, Err(CoreError::CalendarReadOnly(_))));
        assert_eq!(event_entries(&store), [(id.0, 1, Some("Dentist".into()))]);
    }

    /// "Yoga" on 12 October 2026 at the UTC hour `hour`, an Exception.
    fn yoga_exception(calendar_id: CalendarId, hour: u32) -> StoredEvent {
        let mut exception = dentist(calendar_id, "Yoga");
        exception.content.fields.recurrence_id =
            RecurrenceId::read(&format!("2026-10-12T{hour:02}:00:00[UTC]"));
        assert!(exception.content.fields.recurrence_id.is_some());
        exception
    }

    fn created(store: &Store, uid: &str, event: &StoredEvent) -> EventEntryId {
        write_snapshot(
            store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.create(uid, event),
        )
        .unwrap()
        .value
    }

    /// Ticket 277: the Local Store refuses a second current Exception on an
    /// Occurrence at once, so two that swap their recurrence IDs need both
    /// open Version Spans ended first.
    #[test]
    fn two_exceptions_may_swap_their_recurrence_ids() {
        let (_directory, store, calendar_id, _) = with_dentist();
        let [at_6, at_16] = [6, 16].map(|hour| yoga_exception(calendar_id, hour));
        let first = created(&store, "yoga", &at_6);
        let second = created(&store, "yoga", &at_16);

        write_contents(
            &store,
            [
                (first, Some(at_16.content.fields.clone())),
                (second, Some(at_6.content.fields.clone())),
            ],
        )
        .unwrap();

        let recurrence_id = |id| current(&store, id).unwrap().content.fields.recurrence_id;
        assert_eq!(
            [recurrence_id(first), recurrence_id(second)],
            [
                at_16.content.fields.recurrence_id,
                at_6.content.fields.recurrence_id
            ]
        );
    }

    /// Ticket 277: an Exception made again on its Occurrence is another Event
    /// Entry, an Event that isn't one goes on in its own.
    #[test]
    fn only_an_exception_made_again_is_another_event_entry() {
        let (_directory, store, calendar_id, _) = with_dentist();
        let exception = yoga_exception(calendar_id, 16);
        for (uid, event, same) in [
            ("again", dentist(calendar_id, "Yoga"), true),
            ("yoga", exception, false),
        ] {
            let first = created(&store, uid, &event);
            write_contents(&store, [(first, None)]).unwrap();

            assert_eq!(created(&store, uid, &event) == first, same, "{uid}");
        }
    }

    /// Content that isn't an Exception's is refused for an Exception's Event
    /// Entry: it would be stored as the Exception's.
    #[test]
    fn content_without_a_recurrence_id_is_refused_for_an_exception() {
        let (_directory, store, calendar_id, _) = with_dentist();
        let exception = created(&store, "yoga", &yoga_exception(calendar_id, 16));
        let before = event_entries(&store);

        let fields = dentist(calendar_id, "Yoga outside").content.fields;
        let refused = write_contents(&store, [(exception, Some(fields))]).unwrap_err();

        assert!(
            format!("{refused:?}").contains("exactly when its Event Entry is an Exception"),
            "{refused:?}"
        );
        assert_eq!(event_entries(&store), before);
    }

    /// Tickets 222 and 290: a write naming an Event Entry without a current
    /// Entry Version, one deleted or moved, or an ID with no Event Entry, as
    /// a dropped one's, which is never given out again, fails with
    /// `EventNotFound` and writes nothing.
    #[test]
    fn a_write_naming_an_id_without_a_current_entry_version_fails() {
        let (_directory, store, calendar_id, deleted) = with_dentist();
        write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.delete(deleted),
        )
        .unwrap();
        let moved = created(&store, "doctor", &dentist(calendar_id, "Doctor"));
        let other = store.writable_server_calendar();
        write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| snapshot_writer.replace(moved, &dentist(other, "Doctor")),
        )
        .unwrap();
        let dropped = EventEntryId(moved.0 + 100);
        let before = event_entries(&store);

        for missing in [deleted, moved, dropped] {
            let replaced = write_snapshot(
                &store,
                SnapshotOrigin::EDITED,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| {
                    snapshot_writer.replace(missing, &dentist(calendar_id, "Dentist, moved"))
                },
            );
            assert!(
                matches!(replaced, Err(CoreError::EventNotFound)),
                "{missing:?}"
            );
            let refused = write_snapshot(
                &store,
                SnapshotOrigin::EDITED,
                0,
                SnapshotRead::NothingReadBefore,
                |snapshot_writer| snapshot_writer.delete(missing),
            );
            assert!(
                matches!(refused, Err(CoreError::EventNotFound)),
                "{missing:?}"
            );
        }

        assert_eq!(event_entries(&store), before);
    }

    /// Ticket 290: in one Snapshot that moves a Recurring Event to another
    /// Calendar, which puts it in another Event Entry, the writes after it
    /// name its Exceptions by their IDs, each moved or deleted; the old IDs
    /// name no current Event afterwards.
    #[test]
    fn writes_after_a_move_in_one_snapshot_name_each_event_by_its_id() {
        let (_directory, store, calendar_id, _) = with_dentist();
        let other = store.writable_server_calendar();
        let yoga = |calendar_id| {
            let mut yoga = dentist(calendar_id, "Yoga");
            yoga.content.fields.schedule = EventSchedule::repeating(
                *yoga.content.fields.schedule.times(),
                "FREQ=DAILY".to_owned(),
            )
            .unwrap();
            yoga
        };
        let recurring = created(&store, "yoga", &yoga(calendar_id));
        let exception = |calendar_id, day| {
            let mut exception = dentist(calendar_id, "Yoga, in room 3");
            exception.content.fields.recurrence_id =
                RecurrenceId::read(&format!("2026-10-{day}T09:00:00[Europe/Berlin]"));
            exception
        };
        let [moving, deleting] =
            [12, 13].map(|day| created(&store, "yoga", &exception(calendar_id, day)));

        let written = write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| {
                let recurring = snapshot_writer.replace(recurring, &yoga(other))?;
                let moved = snapshot_writer.replace(moving, &exception(other, 12))?;
                snapshot_writer.delete(deleting)?;
                Ok([recurring, moved])
            },
        )
        .unwrap()
        .value;

        let calendar_of = |id| current(&store, id).map(|event| event.calendar_id);
        assert_eq!(written.map(calendar_of), [Some(other), Some(other)]);
        assert_eq!(
            [recurring, moving, deleting].map(calendar_of),
            [None, None, None]
        );
    }

    /// Ticket 179 (ADR 0023, "Where the invariants are recorded"): a debug
    /// build runs the Store Check when a Database Transaction that wrote the
    /// Calendar History commits, and panics on a violation, here a Snapshot
    /// without Entry Versions.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "the Store Check found violations")
    )]
    fn a_debug_build_panics_on_a_commit_that_breaks_an_invariant() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(&directory.path().join(crate::store::FILE_NAME)).unwrap();
        let database_transaction = store.begin().unwrap();
        database_transaction
            .history_sql(WRITE_PERMISSION)
            .execute(
                "INSERT INTO snapshot (made_at, origin) VALUES (0, 'import')",
                [],
            )
            .unwrap();

        database_transaction.commit().unwrap();
    }

    /// The recorded rules are untrusted, so the Log line quotes and cuts
    /// them (`logged`).
    #[test]
    fn the_recompute_log_line_quotes_the_recorded_rules() {
        let line = instants_recomputed("2020a\nforged line", 3);

        assert_eq!(
            line,
            format!(
                "Recomputed the instants of the current Entry Versions, as the time zone \
                 rules changed from \"2020a\\nforged line\" to {TIME_ZONE_RULES}: 3 changed"
            )
        );
    }
}
