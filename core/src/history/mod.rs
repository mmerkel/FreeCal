//! The Calendar History (ADR 0018): the Event Versions of the user's side
//! and the Snapshots they begin and end in. It is the only writer of the
//! tables `event_version` and `snapshot` (ADR 0018, "Who may write"): their
//! SQL lives in [`versions`], which only this module calls, through the
//! [`SnapshotWriter`].
//!
//! Until ticket 182 the Change Journal ([`crate::journal`]) records beside
//! it, and its [`JournalTransaction`](crate::journal::JournalTransaction)
//! makes every write through a [`SnapshotWriter`].

mod versions;

use serde::Serialize;

use crate::journal::JournalEventId;
use crate::store::{DatabaseTransaction, StoredEvent};
use crate::{CalendarId, EventId, Result};

/// The Calendar History's Write Permission (ADR 0015), which the Local
/// Store asks for before it hands out the SQL of a Database Transaction.
/// Its field is private to this module, so that nothing else can make one.
pub(crate) struct HistoryWritePermission(());

/// The [`HistoryWritePermission`] this module's writes pass.
const WRITE_PERMISSION: &HistoryWritePermission = &HistoryWritePermission(());

/// Where a Snapshot's changes came from (ADR 0018, "Snapshots"), which
/// also decides where they may write; the Change Journal records it for
/// its Journal Transactions until ticket 182. A Backup restore comes with
/// ticket 11, "Stop waiting and mark read-only" with ticket 200.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TransactionOrigin {
    /// One of the user's own changes, of the kind `action`, which a toast
    /// and Ctrl+Z name.
    UserAction {
        action: UserAction,
    },
    Import,
    Undo,
    /// A page of a Calendar's First Sync: its Snapshot is an Incoming Sync
    /// Snapshot, one per page until ticket 194; the Change Journal doesn't
    /// record it (ADR 0009).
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
    Moved,
    Deleted,
}

impl UserAction {
    fn stored_as(self) -> &'static str {
        match self {
            UserAction::Created => "created",
            UserAction::Edited => "edited",
            UserAction::Moved => "moved",
            UserAction::Deleted => "deleted",
        }
    }
}

#[cfg(test)]
impl TransactionOrigin {
    /// An edit by the user, the Transaction Origin most tests record.
    pub(crate) const EDITED: Self = TransactionOrigin::UserAction {
        action: UserAction::Edited,
    };
}

impl TransactionOrigin {
    /// How a Snapshot stores it, in `snapshot.origin` and, for a user
    /// action, `snapshot.user_action`: a First Sync page's Snapshot is an
    /// Incoming Sync Snapshot.
    pub(crate) fn stored_as(self) -> (&'static str, Option<&'static str>) {
        match self {
            TransactionOrigin::UserAction { action } => ("user", Some(action.stored_as())),
            TransactionOrigin::Import => ("import", None),
            TransactionOrigin::Undo => ("undo", None),
            TransactionOrigin::FirstSync | TransactionOrigin::IncomingSync => {
                ("incoming_sync", None)
            }
        }
    }

    /// Whether it is an Incoming Sync, whose changes come from the server
    /// and so aren't Unsent Changes.
    pub(crate) fn is_incoming_sync(self) -> bool {
        matches!(
            self,
            TransactionOrigin::FirstSync | TransactionOrigin::IncomingSync
        )
    }
}

/// A Snapshot (ADR 0018, "Snapshots"), by its place in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SnapshotId(i64);

/// The Snapshot Writer: the handle through which one Database Transaction
/// makes one Snapshot. Event Versions begin and end through it, and the
/// Snapshot row is written with its first change, never for a step that
/// changes nothing. A write never changes a row but for its `end`: it adds
/// the new Event Version, even when an earlier one holds the same, and ends
/// the one it replaces. A step writes each Event once: ending an Event
/// Version that began in the same Snapshot is refused by the Local Store,
/// outside an Incoming Sync Snapshot.
pub(crate) struct SnapshotWriter<'a> {
    database_transaction: DatabaseTransaction<'a>,
    origin: TransactionOrigin,
    made_at: i64,
    snapshot: Option<SnapshotId>,
}

impl<'a> SnapshotWriter<'a> {
    /// Opens with the Database Transaction `database_transaction`, for a
    /// Snapshot of `origin` made at `made_at` (Unix seconds).
    pub(crate) fn open(
        database_transaction: DatabaseTransaction<'a>,
        origin: TransactionOrigin,
        made_at: i64,
    ) -> Self {
        Self {
            database_transaction,
            origin,
            made_at,
            snapshot: None,
        }
    }

    /// The Database Transaction it writes in, for reads that see its writes
    /// and for writes outside the Calendar History that commit with it.
    pub(crate) fn database_transaction(&self) -> &DatabaseTransaction<'a> {
        &self.database_transaction
    }

    /// Ends it, keeping everything written in its Database Transaction.
    pub(crate) fn commit(self) -> Result<()> {
        self.database_transaction.commit()
    }

    /// Makes `event`, with the UID `uid` and the derived UTC instants
    /// `instants`, a current Event Version, in place of the current Event
    /// Version `replaces`, none for a new Event. Gives the new Event
    /// Version's row ID and the ID by which the Change Journal names its
    /// Event (glue until ticket 182).
    pub(crate) fn put(
        &mut self,
        replaces: Option<EventId>,
        uid: &str,
        event: &StoredEvent,
        instants: (i64, i64),
    ) -> Result<(EventId, JournalEventId)> {
        let snapshot = self.snapshot()?;
        let carried = match replaces {
            Some(id) => {
                let journal_event_id = self.journal_event_id(id)?;
                versions::end(self.sql(), id, snapshot)?;
                Some(journal_event_id)
            }
            None => None,
        };
        let new = versions::insert(self.sql(), snapshot, carried, uid, event, instants)?;
        let journal_event_id = match carried {
            Some(journal_event_id) => journal_event_id,
            None => self.journal_event_id(new)?,
        };
        Ok((new, journal_event_id))
    }

    /// Ends the current Event Version `id`, as its Event is deleted. Gives
    /// the ID by which the Change Journal names its Event (glue until ticket
    /// 182).
    pub(crate) fn remove(&mut self, id: EventId) -> Result<JournalEventId> {
        let journal_event_id = self.journal_event_id(id)?;
        let snapshot = self.snapshot()?;
        versions::end(self.sql(), id, snapshot)?;
        Ok(journal_event_id)
    }

    /// Makes `event` the current Event Version of the Event the Change
    /// Journal names `journal_event_id`, which has none, as its undo puts
    /// back a deleted Event. Glue until ticket 182, with the Change Journal.
    pub(crate) fn put_back(
        &mut self,
        journal_event_id: JournalEventId,
        uid: &str,
        event: &StoredEvent,
        instants: (i64, i64),
    ) -> Result<EventId> {
        let snapshot = self.snapshot()?;
        versions::insert(
            self.sql(),
            snapshot,
            Some(journal_event_id),
            uid,
            event,
            instants,
        )
    }

    /// The ID by which the Change Journal names the Event of the current
    /// Event Version `id`. Glue until ticket 182.
    fn journal_event_id(&self, id: EventId) -> Result<JournalEventId> {
        self.database_transaction.journal_event_id(id)
    }

    /// The Snapshot this writer makes, written with its first change.
    fn snapshot(&mut self) -> Result<SnapshotId> {
        if let Some(snapshot) = self.snapshot {
            return Ok(snapshot);
        }
        let snapshot = versions::insert_snapshot(self.sql(), self.origin, self.made_at)?;
        Ok(*self.snapshot.insert(snapshot))
    }

    fn sql(&self) -> &rusqlite::Transaction<'a> {
        self.database_transaction.history_sql(WRITE_PERMISSION)
    }
}

/// Writes the current Event Version `id`'s derived UTC instants, which
/// are computed from its fields with the time zone rules of the build, and
/// so no part of what it holds: no Snapshot records them.
pub(crate) fn write_instants(
    database_transaction: &DatabaseTransaction,
    id: EventId,
    instants: (i64, i64),
) -> Result<()> {
    versions::write_instants(
        database_transaction.history_sql(WRITE_PERMISSION),
        id,
        instants,
    )
}

/// Deletes the Calendar `calendar`'s part of the Calendar History (ADR
/// 0018, "Removing a Calendar"): its Event Versions, and the Snapshots left
/// without Event Versions; a Snapshot that spanned another Calendar too
/// keeps that one's. It isn't a Snapshot, and can't be undone.
pub(crate) fn remove_calendar(
    database_transaction: &DatabaseTransaction,
    calendar: CalendarId,
) -> Result<()> {
    versions::remove_calendar(database_transaction.history_sql(WRITE_PERMISSION), calendar)
}

#[cfg(test)]
mod tests {
    use super::WRITE_PERMISSION;
    use crate::store::Store;

    /// Ticket 179 (ADR 0018, "Where the invariants are recorded"): a debug
    /// build runs the Store Check when a Database Transaction that wrote the
    /// Calendar History commits, and panics on a violation, here a Snapshot
    /// without Event Versions.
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
}
