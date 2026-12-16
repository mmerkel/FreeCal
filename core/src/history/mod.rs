//! The Calendar History (ADR 0018): the Entry Versions of the user's side
//! and the Snapshots they begin and end in. It is the only writer of the
//! tables `event_entry`, `entry_version` and `snapshot` (ADR 0018, "Who may
//! write"): their SQL lives in [`versions`], which only this module calls,
//! through the [`SnapshotWriter`].
//! Every write of an Event runs as one step through a [`SnapshotWriter`]
//! ([`write_snapshot`]), which makes one Snapshot.

mod event_history;
mod undo;
mod versions;

pub(crate) use event_history::event_history;
pub use event_history::{
    EventHistoryChange, EventHistoryLine, FieldGroupChange, ScheduleShown, ShownGroup,
};

pub use undo::{
    AsksFirst, ChangedIn, LaterChange, LeftOut, LeftOutReason, MoveSideTakenBack, NamedChange,
    UndoAnswer, UndoReply, Undone, Unwritable,
};
pub(crate) use undo::{UndoOf, ctrl_z, redo, undo_snapshot};

use std::convert::Infallible;

use serde::{Deserialize, Serialize};

use crate::event::{EventFields, Source, rule};
use crate::logged::logged;
use crate::store::{
    CombinedEventKey, DatabaseTransaction, Store, StoredEvent, UidEvent,
    second_version_of_an_occurrence,
};
use crate::store::{EntryVersionId, EventEntryId};
use crate::{AccountId, CalendarId, CoreError, Result};

/// The Calendar History's Write Permission (ADR 0015), which the Local
/// Store asks for before it hands out the SQL of a Database Transaction.
/// Its field is private to this module, so that nothing else can make one.
pub(crate) struct HistoryWritePermission(());

/// The [`HistoryWritePermission`] this module's writes pass.
const WRITE_PERMISSION: &HistoryWritePermission = &HistoryWritePermission(());

/// Where a Snapshot's changes came from (ADR 0018, "Snapshots"), which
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
    /// An edit that moves the Event to another Calendar (ADR 0020, "A move
    /// with one side that can't be written").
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
            ("incoming_sync", None) => SnapshotOrigin::IncomingSync,
            _ => return None,
        };
        Some(read)
    }

    /// Whether it is one of the user's own changes, which Ctrl+Z takes
    /// back (ADR 0020, "Ctrl+Z"): a user action or an import.
    pub(crate) fn is_users_own(self) -> bool {
        match self {
            SnapshotOrigin::UserAction { .. } | SnapshotOrigin::Import => true,
            SnapshotOrigin::Undo | SnapshotOrigin::FirstSync | SnapshotOrigin::IncomingSync => {
                false
            }
        }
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

/// A Snapshot (ADR 0018, "Snapshots"), by its place in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "number & { readonly __brand: \"SnapshotId\" }")
)]
#[serde(transparent)]
pub struct SnapshotId(pub i64);

/// The Snapshot Writer: the handle through which one Database Transaction
/// makes one Snapshot. Entry Versions begin and end through it, and the
/// Snapshot row is written with its first change, never for a step that
/// changes nothing. A write never changes a row but for its `end`: it adds
/// the new Entry Version, even when an earlier one holds the same, and ends
/// the one it replaces. A step writes each Event once: ending an Entry
/// Version that began in the same Snapshot is refused by the Local Store,
/// outside an Incoming Sync Snapshot. Each write checks that its Calendar
/// may be written, and, until ticket 192, adds the Unsent Changes.
pub(crate) struct SnapshotWriter<'a> {
    database_transaction: DatabaseTransaction<'a>,
    origin: SnapshotOrigin,
    made_at: i64,
    /// For an Undo, what it takes back.
    undo: Option<UndoOf>,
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

/// Runs `change` in one Database Transaction as one Snapshot of `origin`,
/// made at `made_at` (Unix seconds). If it fails, nothing it did is kept;
/// a step that changes nothing makes no Snapshot.
pub(crate) fn write_snapshot<T>(
    store: &Store,
    origin: SnapshotOrigin,
    made_at: i64,
    change: impl FnOnce(&mut SnapshotWriter) -> Result<T>,
) -> Result<Written<T>> {
    let mut snapshot_writer = SnapshotWriter {
        database_transaction: store.begin()?,
        origin,
        made_at,
        undo: None,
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
    /// Makes the Snapshot the Undo `undo`, before its first change; the
    /// Local Store refuses it for any origin but an Undo.
    pub(crate) fn undoes(&mut self, undo: UndoOf) {
        debug_assert!(self.snapshot.is_none(), "an Undo names its target first");
        self.undo = Some(undo);
    }

    /// The Snapshot it made, none while it changed nothing.
    pub(crate) fn made(&self) -> Option<SnapshotId> {
        self.snapshot
    }

    /// The Database Transaction it writes in, for reads that see its writes
    /// and for writes outside the Calendar History that commit with it, such
    /// as an Incoming Sync's to the Mirror.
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

    /// Adds an Event with the UID `uid`, as a version of the Event Entry its
    /// key names where there is one, as of an Event deleted before.
    pub(crate) fn create(&mut self, uid: &str, event: &StoredEvent) -> Result<CombinedEventKey> {
        self.event_writable(event.calendar_id, uid)?;
        let snapshot = self.snapshot()?;
        let key = CombinedEventKey::of(event.calendar_id, uid, &event.fields);
        let event_entry = match self.database_transaction.event_entry_of(&key)? {
            Some(event_entry) => event_entry,
            None => versions::insert_event_entry(self.sql(), &key)?,
        };
        versions::insert(self.sql(), snapshot, event_entry, &event.fields)?;
        self.changed(None, Some((event_entry, event)))?;
        Ok(key)
    }

    /// Makes `fields` the content of the Event Entry `id`, deleted or not,
    /// as a new Entry Version, ending its current one if it has one: how an
    /// Undo brings back an Event Entry it knows (ADR 0020). Content equal to
    /// the current Entry Version's writes nothing. `EventNotFound` when there
    /// is no Event Entry `id`.
    ///
    /// Stops FreeCal, with nothing written, where only one of the Event Entry
    /// and `fields` is an Exception's: a bug of the caller, which the schema
    /// can't refuse until ticket 277, as an Entry Version's row doesn't say it.
    ///
    /// An Exception's recurrence ID in another form (ADR 0022) is put on its
    /// Event Entry's row. Until ticket 277 that row holds it for every Entry
    /// Version, and only one Event Entry, deleted ones too, can have each:
    /// where another has it, the content becomes that one's.
    pub(crate) fn make_current(&mut self, id: EventEntryId, fields: EventFields) -> Result<()> {
        let key = self
            .database_transaction
            .key_of_event_entry(id)?
            .ok_or(CoreError::EventNotFound)?;
        assert_eq!(
            key.recurrence_id.is_some(),
            fields.recurrence_id.is_some(),
            "an Event Entry stays an Exception, or none"
        );
        self.event_writable(key.calendar_id, &key.uid)?;
        let written = CombinedEventKey::of(key.calendar_id, &key.uid, &fields);
        let current = self.database_transaction.current_version(&key)?;
        if let Some((_, previous)) = &current
            && written == key
            && versions::EntryVersionColumns::of(&previous.fields)
                == versions::EntryVersionColumns::of(&fields)
        {
            return Ok(());
        }
        let snapshot = self.snapshot()?;
        if let Some((version, _)) = &current {
            versions::end(self.sql(), *version, snapshot)?;
        }
        let event_entry = match (
            self.database_transaction.event_entry_of(&written)?,
            &written.recurrence_id,
        ) {
            (Some(event_entry), _) => event_entry,
            (None, Some(recurrence_id)) => {
                versions::conform_event_entry(self.sql(), id, recurrence_id)?;
                id
            }
            (None, None) => id,
        };
        versions::insert(self.sql(), snapshot, event_entry, &fields)?;
        let event = StoredEvent {
            calendar_id: key.calendar_id,
            fields,
        };
        self.changed(
            current.as_ref().map(|(_, previous)| (id, previous)),
            Some((event_entry, &event)),
        )
    }

    /// Changes the Event `key` names, its current Entry Version, to
    /// `event`, possibly moving it to another Calendar or giving it another
    /// recurrence ID, and so another key, under the same UID. A change that
    /// changes nothing writes nothing. `EventNotFound` when `key` names no
    /// current Entry Version. Gives back the Event's key as it is now.
    ///
    /// The new Entry Version belongs to the Event Entry of the new key where
    /// one exists; else a move to another Calendar makes a new Event Entry
    /// (ADR 0023, "Consequences"), and so does a change that makes an
    /// Exception of an Event Entry that isn't one, or the reverse; an
    /// Exception's recurrence ID changing form in the same Calendar (ADR
    /// 0022) is put on its Event Entry's row, which keeps its Entry Versions.
    pub(crate) fn replace(
        &mut self,
        key: &CombinedEventKey,
        event: &StoredEvent,
    ) -> Result<CombinedEventKey> {
        let written = CombinedEventKey::of(event.calendar_id, &key.uid, &event.fields);
        let (id, previous) = self.current(key)?;
        self.event_writable(previous.calendar_id, &key.uid)?;
        if event.calendar_id != previous.calendar_id {
            self.event_writable(event.calendar_id, &key.uid)?;
        }
        if written == *key
            && versions::EntryVersionColumns::of(&previous.fields)
                == versions::EntryVersionColumns::of(&event.fields)
        {
            return Ok(written);
        }
        let snapshot = self.snapshot()?;
        let previous_entry = self.event_entry_of(key)?;
        versions::end(self.sql(), id, snapshot)?;
        let event_entry = match (
            self.database_transaction.event_entry_of(&written)?,
            &written.recurrence_id,
        ) {
            (Some(event_entry), _) => event_entry,
            (None, Some(recurrence_id))
                if written.calendar_id == key.calendar_id && key.recurrence_id.is_some() =>
            {
                versions::conform_event_entry(self.sql(), previous_entry, recurrence_id)?;
                previous_entry
            }
            (None, _) => versions::insert_event_entry(self.sql(), &written)?,
        };
        versions::insert(self.sql(), snapshot, event_entry, &event.fields)?;
        self.changed(
            Some((previous_entry, &previous)),
            Some((event_entry, event)),
        )?;
        Ok(written)
    }

    /// Deletes the Event `key` names; `EventNotFound` when it names no
    /// current Entry Version. The Event Entry stays, with its Entry
    /// Versions.
    pub(crate) fn delete(&mut self, key: &CombinedEventKey) -> Result<()> {
        let (id, previous) = self.current(key)?;
        self.event_writable(previous.calendar_id, &key.uid)?;
        let snapshot = self.snapshot()?;
        let event_entry = self.event_entry_of(key)?;
        versions::end(self.sql(), id, snapshot)?;
        self.changed(Some((event_entry, &previous)), None)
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

    /// Stops FreeCal as a Local Store Malfunction at the recurrence ID of
    /// the Event `key` names, whose current Entry Version is a second one
    /// for its Occurrence among its UID's, in the form of their start (ADR 0022).
    pub(crate) fn second_version_of_an_occurrence(
        &self,
        key: &CombinedEventKey,
    ) -> Result<Infallible> {
        second_version_of_an_occurrence(self.event_entry_of(key)?, key.calendar_id)
    }

    /// The current Entry Version of the Event `key`, read in this
    /// Database Transaction, so after this Snapshot's earlier writes.
    fn current(&self, key: &CombinedEventKey) -> Result<(EntryVersionId, StoredEvent)> {
        self.database_transaction
            .current_version(key)?
            .ok_or(CoreError::EventNotFound)
    }

    /// The ID of the Event Entry `key` names, with a current Entry Version or
    /// deleted; `EventNotFound` when it names none.
    fn event_entry_of(&self, key: &CombinedEventKey) -> Result<EventEntryId> {
        self.database_transaction
            .event_entry_of(key)?
            .ok_or(CoreError::EventNotFound)
    }

    /// Notes that an Event went from `previous` to `new`, each with its
    /// Event Entry, none for an Event created or deleted: their Calendars
    /// changed, and, for every origin but an Incoming Sync, whose changes
    /// are what the server holds, both Event Entries are Unsent Changes in a
    /// server Calendar (ADR 0015), one where both are the same: a write into
    /// a Read-only one was refused already. The Unsent Changes go with ticket
    /// 192.
    fn changed(
        &mut self,
        previous: Option<(EventEntryId, &StoredEvent)>,
        new: Option<(EventEntryId, &StoredEvent)>,
    ) -> Result<()> {
        for (event_entry, event) in previous.into_iter().chain(new) {
            if !self.calendars.contains(&event.calendar_id) {
                self.calendars.push(event.calendar_id);
            }
            if !self.origin.is_incoming_sync() {
                self.database_transaction.add_unsent_change(
                    WRITE_PERMISSION,
                    event_entry,
                    self.made_at,
                )?;
            }
        }
        Ok(())
    }

    /// The Snapshot this writer makes, written with its first change.
    fn snapshot(&mut self) -> Result<SnapshotId> {
        if let Some(snapshot) = self.snapshot {
            return Ok(snapshot);
        }
        let snapshot =
            versions::insert_snapshot(self.sql(), self.origin, self.made_at, self.undo.as_ref())?;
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
}

/// The time zone rules FreeCal was built with, which the derived UTC
/// instants are computed with.
const TIME_ZONE_RULES: &str = chrono_tz::IANA_TZDB_VERSION;

/// Recomputes the current Entry Versions' derived UTC instants when the
/// Local Store's were computed with other time zone rules than this
/// build's, while it opens, in its Database Transaction
/// `database_transaction`. They are computed from the fields, and so no
/// part of what an Entry Version holds: no Snapshot records the change,
/// and one that isn't current keeps those of the rules it was written
/// under. A change is no failure: one info Log line says how many changed.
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
/// of the Calendar History (ADR 0018, "Removing a Calendar"): its Entry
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
    use super::{SnapshotOrigin, TIME_ZONE_RULES, WRITE_PERMISSION, instants_recomputed};
    use super::{Written, versions, write_snapshot};
    use crate::event::{EventFields, EventSchedule, EventTimes, RecurrenceId};
    use crate::store::{CombinedEventKey, Store, StoredEvent};
    use crate::{CalendarId, CoreError};

    fn dentist(calendar_id: CalendarId, title: &str) -> StoredEvent {
        StoredEvent {
            calendar_id,
            fields: EventFields {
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
            },
        }
    }

    /// A Local Store with "Dentist" under the UID `dentist`, and its key.
    fn with_dentist() -> (tempfile::TempDir, Store, CombinedEventKey) {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(&directory.path().join(crate::store::FILE_NAME)).unwrap();
        let calendar_id = store.writable_server_calendar();
        let key = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist"))
        })
        .unwrap()
        .value;
        (directory, store, key)
    }

    /// Ticket 222: a key names whichever Entry Version is current, so one
    /// held across a write still names the Event in the next Snapshot.
    #[test]
    fn a_key_names_the_current_entry_version_after_each_write() {
        let (_directory, store, key) = with_dentist();
        let calendar_id = key.calendar_id;
        for title in ["Dentist, moved", "Dentist, moved again"] {
            write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.replace(&key, &dentist(calendar_id, title))
            })
            .unwrap();
        }

        let Written { calendars, .. } =
            write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.delete(&key)
            })
            .unwrap();

        assert_eq!(calendars, [calendar_id]);
        assert!(
            store
                .events_with_uid(calendar_id, "dentist")
                .unwrap()
                .is_empty()
        );
    }

    /// Ticket 222: a write gives back the Event's key as it is now, here
    /// in the Calendar it moved to.
    #[test]
    fn a_write_gives_back_the_key_of_the_entry_version_it_wrote() {
        let (_directory, store, key) = with_dentist();
        let other = store.writable_server_calendar();

        let Written { value: moved, .. } =
            write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.replace(&key, &dentist(other, "Dentist"))
            })
            .unwrap();

        assert_eq!(
            moved,
            CombinedEventKey::without_recurrence_id(other, "dentist")
        );
        assert!(store.current_version(&moved).unwrap().is_some());
        assert!(store.current_version(&key).unwrap().is_none());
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
                "SELECT event_entry.id, count(*), \
                 max(CASE WHEN \"end\" IS NULL THEN title END) \
                 FROM event_entry JOIN entry_version ON event_entry = event_entry.id \
                 GROUP BY event_entry.id ORDER BY event_entry.id",
            )
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Ticket 281: content is made current for the Event Entry named by its
    /// ID, with a current Entry Version, which ends, or deleted; content it
    /// has already writes nothing.
    #[test]
    fn content_is_made_current_for_a_given_event_entry() {
        let (_directory, store, key) = with_dentist();
        let id = store.event_entry_of(&key).unwrap().unwrap();
        let make_current = |title: &str| {
            let fields = dentist(key.calendar_id, title).fields;
            write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.make_current(id, fields)?;
                Ok(snapshot_writer.made())
            })
            .unwrap()
        };

        assert_eq!(make_current("Doctor").calendars, [key.calendar_id]);
        assert_eq!(event_entries(&store), [(id.0, 2, Some("Doctor".into()))]);
        assert_eq!(make_current("Doctor").value, None);

        write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.delete(&key)
        })
        .unwrap();
        assert_eq!(event_entries(&store), [(id.0, 2, None)]);
        make_current("Dentist");
        assert_eq!(event_entries(&store), [(id.0, 3, Some("Dentist".into()))]);
    }

    /// As every write, it checks that the Calendar may be written.
    #[test]
    fn content_is_not_made_current_in_a_read_only_calendar() {
        let (_directory, store, key) = with_dentist();
        let id = store.event_entry_of(&key).unwrap().unwrap();
        store
            .write(|database_transaction| {
                database_transaction.set_calendar_read_only(key.calendar_id, true)
            })
            .unwrap();

        let refused = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.make_current(id, dentist(key.calendar_id, "Doctor").fields)
        });

        assert!(matches!(refused, Err(CoreError::CalendarReadOnly(_))));
        assert_eq!(event_entries(&store), [(id.0, 1, Some("Dentist".into()))]);
    }

    /// Until ticket 277 one Event Entry has each recurrence ID: where a
    /// deleted one has the form an Undo leaves, the content becomes its own
    /// rather than failing the Undo.
    #[test]
    fn content_whose_recurrence_id_another_event_entry_has_becomes_that_ones() {
        let (_directory, store, key) = with_dentist();
        let recurrence_id = |text| RecurrenceId::read(text).unwrap();
        let mut in_utc = dentist(key.calendar_id, "Yoga outside");
        in_utc.fields.recurrence_id = Some(recurrence_id("2026-10-12T16:00:00[UTC]"));
        let created_and_deleted = || {
            let key = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.create("yoga", &in_utc)
            })
            .unwrap()
            .value;
            let id = store.event_entry_of(&key).unwrap().unwrap();
            write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.delete(&key)
            })
            .unwrap();
            id
        };
        let in_berlin = created_and_deleted();
        store
            .write(|database_transaction| {
                versions::conform_event_entry(
                    database_transaction.history_sql(WRITE_PERMISSION),
                    in_berlin,
                    &recurrence_id("2026-10-12T18:00:00[Europe/Berlin]"),
                )
            })
            .unwrap();
        let other = created_and_deleted();
        assert_ne!(in_berlin, other);

        write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.make_current(in_berlin, in_utc.fields.clone())
        })
        .unwrap();

        assert_eq!(
            event_entries(&store)[1..],
            [
                (in_berlin.0, 1, None),
                (other.0, 2, Some("Yoga outside".into()))
            ]
        );
    }

    /// Content that isn't an Exception's is refused for an Exception's Event
    /// Entry, in every build: it would be stored as the Exception's.
    #[test]
    #[should_panic(expected = "an Event Entry stays an Exception, or none")]
    fn content_without_a_recurrence_id_is_not_made_current_for_an_exception() {
        let (_directory, store, key) = with_dentist();
        let mut exception = dentist(key.calendar_id, "Yoga outside");
        exception.fields.recurrence_id =
            Some(RecurrenceId::read("2026-10-12T16:00:00[UTC]").unwrap());
        let exception = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.create("yoga", &exception)
        })
        .unwrap()
        .value;
        let id = store.event_entry_of(&exception).unwrap().unwrap();

        write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.make_current(id, dentist(key.calendar_id, "Yoga").fields)
        })
        .unwrap();
    }

    /// Ticket 222: a write naming a key with no current Entry Version, an
    /// Occurrence the UID has no Exception for or an Event deleted, fails
    /// with `EventNotFound` and writes nothing.
    #[test]
    fn a_write_naming_a_key_without_a_current_entry_version_fails() {
        let (_directory, store, key) = with_dentist();
        let calendar_id = key.calendar_id;
        let exception = CombinedEventKey {
            recurrence_id: RecurrenceId::read("2026-10-05T09:00:00[Europe/Berlin]"),
            ..key.clone()
        };
        let other_uid = CombinedEventKey::without_recurrence_id(calendar_id, "other");
        for missing in [&exception, &other_uid] {
            let replaced = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.replace(missing, &dentist(calendar_id, "Dentist, moved"))
            });
            assert!(matches!(replaced, Err(CoreError::EventNotFound)));
            let deleted = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
                snapshot_writer.delete(missing)
            });
            assert!(matches!(deleted, Err(CoreError::EventNotFound)));
        }
        write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.delete(&key)
        })
        .unwrap();

        let deleted_again = write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.delete(&key)
        });

        assert!(matches!(deleted_again, Err(CoreError::EventNotFound)));
    }

    /// Ticket 179 (ADR 0018, "Where the invariants are recorded"): a debug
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
