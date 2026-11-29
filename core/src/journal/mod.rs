//! The Change Journal (ADR 0009) and the only writer of Events: every change
//! to an Event goes through a [`JournalTransaction`] in [`record`], which
//! keeps the Event's previous Event Version and a hash of its new one, so
//! that no change can skip the Journal. Changes made together, such as an
//! import, are one Journal Transaction, which runs inside one Database
//! Transaction. The Journal doesn't record Server Objects (ADR 0015):
//! an Event Version holds FreeCal's fields only, and Event Rows find their
//! Corresponding Server Object in the Mirror by their UID. An Incoming Sync
//! writes the Mirror in the Journal Transaction's Database Transaction,
//! outside the Journal Transaction. Every Journal Transaction but an Incoming Sync's adds
//! the Combined Event Keys of the Events it changes to the Unsent Changes,
//! what FreeCal has to send.
//!
//! This module is a Guard and holds no SQL: it reads and writes through the
//! Local Store's SQL, whose writes to the tables it guards take a
//! [`JournalWritePermission`], which only this module can make.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::event::{Source, rule};
use crate::history::{self, SnapshotWriter};
use crate::store::{CombinedEventKey, DatabaseTransaction, Store, StoredEvent, Uid, UidEvent};
use crate::sync::SendFailure;
use crate::{AccountId, CalendarId, CoreError, EventId, Result};

mod list;
mod undo;

pub use list::{
    JournalEventModificationKind, ListedJournalEventModification, ListedJournalTransaction,
    UndoHistory, UndoHistoryStep,
};
pub(crate) use list::{change_journal, event_history, journal_transaction_events, undo_history};
pub(crate) use undo::undo;
pub use undo::{
    DangerousUndo, LaterJournalTransaction, SkipReason, SkippedEvent, UndoOutcome, UndoTarget,
};

/// How long the Change Journal keeps a Journal Transaction, in seconds: 90
/// days (ADR 0009).
const KEPT_FOR: i64 = 90 * 24 * 60 * 60;

/// The Change Journal's Write Permission (ADR 0015), which the writes of
/// the tables it guards take. Its field is private to this module, so that
/// nothing else can make one.
pub(crate) struct JournalWritePermission(());

/// The [`JournalWritePermission`] this module's writes pass.
const WRITE_PERMISSION: &JournalWritePermission = &JournalWritePermission(());

/// The time zone rules FreeCal was built with, which the derived UTC columns
/// are computed with.
const TIME_ZONE_RULES: &str = chrono_tz::IANA_TZDB_VERSION;

/// Recomputes every Event's derived UTC instants when the Local Store's were
/// computed with other time zone rules than this build's, while it opens, in
/// its Database Transaction `database_transaction`. The Journal doesn't
/// record them, so this writes outside any Journal Transaction. An Event Row
/// whose time can't be read keeps what it had.
pub(crate) fn recompute_instants(database_transaction: &DatabaseTransaction) -> Result<()> {
    if database_transaction.time_zone_rules()? == TIME_ZONE_RULES {
        return Ok(());
    }
    for (id, fields) in database_transaction.all_event_fields()? {
        if let Ok(instants) = rule::span(&fields) {
            history::write_instants(database_transaction, id, instants)?;
        }
    }
    database_transaction.set_time_zone_rules(TIME_ZONE_RULES)
}

/// A Journal Transaction: what undoes a change, or changes made together.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "number & { readonly __brand: \"JournalTransactionId\" }")
)]
#[serde(transparent)]
pub struct JournalTransactionId(pub i64);

/// The ID by which the Change Journal names an Event, never given out again
/// (ticket 85), carried from each Event Version to the one that replaces it
/// (new term: Journal Event ID). Glue until ticket 182, which removes it
/// with the Change Journal.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Hash)]
pub(crate) struct JournalEventId(pub i64);

/// What a change to Events returns: its value, and the Journal Transaction
/// that undoes it, none when it changed nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Changed<T> {
    pub journal_transaction: Option<JournalTransactionId>,
    pub value: T,
}

/// Where a Journal Transaction's changes came from, which decides where they
/// may write.
/// Snapshot restore and Conflict resolution come with their tickets.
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
    /// A Calendar's First Sync: it writes like any Transaction Origin but
    /// records nothing (ADR 0009), so its Journal Transaction is never
    /// stored.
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
    fn recorded_as(self) -> &'static str {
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
    /// How a stored Journal Transaction records it, with the kind of a user
    /// action; none for a Transaction Origin that isn't recorded.
    fn recorded_as(self) -> Option<(&'static str, Option<&'static str>)> {
        match self {
            TransactionOrigin::UserAction { action } => Some(("user", Some(action.recorded_as()))),
            TransactionOrigin::Import => Some(("import", None)),
            TransactionOrigin::Undo => Some(("undo", None)),
            TransactionOrigin::IncomingSync => Some(("incoming_sync", None)),
            TransactionOrigin::FirstSync => None,
        }
    }

    /// The Transaction Origin a stored Journal Transaction records as
    /// `recorded`, with the kind of a user action `action`. One FreeCal
    /// didn't write reads as a user action, whose Journal Transactions are
    /// undone only whole, and a kind it didn't write as an edit.
    pub(crate) fn recorded(recorded: &str, action: Option<&str>) -> Self {
        match recorded {
            "import" => TransactionOrigin::Import,
            "undo" => TransactionOrigin::Undo,
            "incoming_sync" => TransactionOrigin::IncomingSync,
            _ => TransactionOrigin::UserAction {
                action: match action {
                    Some("created") => UserAction::Created,
                    Some("moved") => UserAction::Moved,
                    Some("deleted") => UserAction::Deleted,
                    _ => UserAction::Edited,
                },
            },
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

/// What [`record`] did: the Journal Transaction, none when nothing changed,
/// and the Calendars whose Events changed, in the order they were first
/// changed.
pub(crate) struct Recorded<T> {
    pub journal_transaction: Option<JournalTransactionId>,
    pub calendars: Vec<CalendarId>,
    pub value: T,
}

/// Runs `change` in one Database Transaction as one Journal Transaction of
/// `origin`, made at `made_at` (Unix seconds). If it fails, nothing it did is
/// kept. A Journal Transaction that changed nothing isn't stored. Journal
/// Transactions older than 90 days by then go, as [`remove_expired`] says.
pub(crate) fn record<T>(
    store: &Store,
    origin: TransactionOrigin,
    made_at: i64,
    change: impl FnOnce(&mut JournalTransaction) -> Result<T>,
) -> Result<Recorded<T>> {
    let database_transaction = store.begin()?;
    database_transaction.delete_journal_before(WRITE_PERMISSION, made_at - KEPT_FOR)?;
    let mut journal_transaction = JournalTransaction {
        snapshot_writer: SnapshotWriter::open(database_transaction, made_at),
        origin,
        made_at,
        undoes: None,
        id: None,
        calendars: Vec::new(),
    };
    let value = change(&mut journal_transaction)?;
    let JournalTransaction {
        snapshot_writer,
        id,
        calendars,
        ..
    } = journal_transaction;
    snapshot_writer.commit()?;
    Ok(Recorded {
        journal_transaction: id,
        calendars,
        value,
    })
}

/// Removes the Journal Transactions older than 90 days at `now` (Unix
/// seconds) with their Journal Event Modifications (ADR 0009), as the Local
/// Store opens; [`record`] removes them too, so that a FreeCal running for
/// months keeps none longer.
pub(crate) fn remove_expired(store: &Store, now: i64) -> Result<()> {
    store.write(|database_transaction| {
        database_transaction.delete_journal_before(WRITE_PERMISSION, now - KEPT_FOR)
    })
}

/// Deletes a Calendar with its Events. This isn't recorded (ADR 0009): the
/// Journal Event Modifications of its Events go too, and Journal Transactions
/// left without Journal Event Modifications. So do the Journal Event
/// Modifications that would put an Event back into it, such as one moved out or
/// deleted, with that Event's earlier Journal Event Modifications, which are
/// undone only through them; its later Journal Event Modifications stay.
pub(crate) fn delete_calendar(store: &Store, id: CalendarId) -> Result<()> {
    store.write(|database_transaction| delete_calendar_within(database_transaction, id))
}

/// Deletes a server Account with its Calendars, each as
/// [`delete_calendar`] does, all or none.
pub(crate) fn delete_account(store: &Store, id: AccountId) -> Result<()> {
    store.write(|database_transaction| {
        for calendar in database_transaction.account_calendars(id)? {
            delete_calendar_within(database_transaction, calendar)?;
        }
        database_transaction.delete_account_row(WRITE_PERMISSION, id)
    })
}

/// [`delete_calendar`] in the Database Transaction `database_transaction`.
fn delete_calendar_within(
    database_transaction: &DatabaseTransaction,
    id: CalendarId,
) -> Result<()> {
    database_transaction.delete_calendar_events(WRITE_PERMISSION, id)?;
    database_transaction.delete_calendar_row(WRITE_PERMISSION, id)
}

/// The Event Rows of one Calendar and UID as the Sender read them to send
/// them (new term: Sent Event Rows), each Event Version by its hash, so
/// that [`sent`] can tell whether they changed while it sent them.
pub(crate) struct SentEventRows {
    calendar_id: CalendarId,
    uid: String,
    versions: Vec<(EventId, Vec<u8>)>,
}

/// The Event Rows of the UID `uid` in the Calendar `calendar_id` as they
/// are now, which the Sender is about to send.
pub(crate) fn sending(store: &Store, calendar_id: CalendarId, uid: &str) -> Result<SentEventRows> {
    let versions = store
        .events_with_uid(Uid::In(calendar_id, uid))?
        .into_iter()
        .map(|event_row| {
            let version = StoredEvent {
                calendar_id: event_row.calendar_id,
                fields: event_row.fields,
            };
            (event_row.id, hash(uid, &version))
        })
        .collect();
    Ok(SentEventRows {
        calendar_id,
        uid: uid.to_owned(),
        versions,
    })
}

/// Records that the Sender sent `sent`, with the Mirror's writes in the
/// Database Transaction `database_transaction`: the Unsent Changes of its
/// Calendar and UID go, whatever their recurrence IDs, unless its Event
/// Rows changed since they were read, as a change made while they were
/// sent is sent with the next Outgoing Sync. The Change Journal records
/// nothing: every change is in it already, since it was made.
pub(crate) fn sent(database_transaction: &DatabaseTransaction, sent: &SentEventRows) -> Result<()> {
    let current = sending(database_transaction, sent.calendar_id, &sent.uid)?;
    if current.versions != sent.versions {
        return Ok(());
    }
    database_transaction.delete_unsent_changes(WRITE_PERMISSION, sent.calendar_id, &sent.uid)
}

/// Records that the Sender tried to send the Unsent Changes of the UID
/// `uid` in the Calendar `calendar_id` and didn't, because of
/// `send_failure`: it is kept with them, in place of the last one, until
/// a send succeeds and they go.
pub(crate) fn not_sent(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    uid: &str,
    send_failure: &SendFailure,
) -> Result<()> {
    database_transaction.set_send_failure(
        WRITE_PERMISSION,
        calendar_id,
        uid,
        &send_failure.stored(),
    )
}

/// One Journal Transaction being recorded, in its Database Transaction,
/// which [`record`] commits. Each write reads the Event's previous Event
/// Version itself, and writes the Event Versions through the
/// [`SnapshotWriter`], so that the Journal Transaction is one Snapshot.
pub(crate) struct JournalTransaction<'a> {
    snapshot_writer: SnapshotWriter<'a>,
    origin: TransactionOrigin,
    made_at: i64,
    /// For an undo, the Journal Transaction it was asked to undo.
    undoes: Option<JournalTransactionId>,
    id: Option<JournalTransactionId>,
    calendars: Vec<CalendarId>,
}

impl JournalTransaction<'_> {
    /// The Database Transaction it runs in: for reads of the Local Store
    /// that see the Journal Transaction's writes, and for writes outside the
    /// Journal Transaction that commit with it, such as an Incoming Sync's to
    /// the Mirror.
    pub fn database_transaction(&self) -> &DatabaseTransaction<'_> {
        self.snapshot_writer.database_transaction()
    }

    /// Its Transaction Origin.
    pub fn origin(&self) -> TransactionOrigin {
        self.origin
    }

    /// Records, with the Journal Transaction's changes, that an Incoming Sync
    /// of a Calendar finished with the sync token `token`.
    pub fn synced(&self, calendar_id: CalendarId, token: Option<&str>) -> Result<()> {
        self.snapshot_writer
            .database_transaction()
            .set_synced(calendar_id, token)
    }

    /// Adds an Event with the UID `uid`.
    /// Adds an Event with the UID `uid`. Gives its Event Version's row ID.
    pub fn create(&mut self, uid: &str, event: &StoredEvent) -> Result<EventId> {
        self.event_writable(event.calendar_id, uid)?;
        let id = self
            .snapshot_writer
            .put(None, uid, event, rule::span(&event.fields)?)?;
        let journal_event_id = self.snapshot_writer.journal_event_id(id)?;
        self.record_journal_event_modification(journal_event_id, uid, None, Some(event))?;
        Ok(id)
    }

    /// Changes the Event of the current Event Version `id`, possibly moving
    /// it to another Calendar. Gives the row ID of its current Event Version
    /// after the change, a new one unless the change changes nothing, which
    /// isn't recorded.
    #[must_use = "the Event Version `id` is no longer current after a change"]
    pub fn replace(&mut self, id: EventId, event: &StoredEvent) -> Result<EventId> {
        let (uid, previous) = self.previous(id)?;
        self.event_writable(previous.calendar_id, &uid)?;
        if event.calendar_id != previous.calendar_id {
            self.event_writable(event.calendar_id, &uid)?;
        }
        if hash(&uid, &previous) == hash(&uid, event) {
            return Ok(id);
        }
        let journal_event_id = self.snapshot_writer.journal_event_id(id)?;
        let new = self
            .snapshot_writer
            .put(Some(id), &uid, event, rule::span(&event.fields)?)?;
        self.record_journal_event_modification(
            journal_event_id,
            &uid,
            Some(&previous),
            Some(event),
        )?;
        Ok(new)
    }

    /// Deletes the Event of the current Event Version `id`.
    pub fn delete(&mut self, id: EventId) -> Result<()> {
        let (uid, previous) = self.previous(id)?;
        self.event_writable(previous.calendar_id, &uid)?;
        let journal_event_id = self.snapshot_writer.journal_event_id(id)?;
        self.snapshot_writer.remove(id)?;
        self.record_journal_event_modification(journal_event_id, &uid, Some(&previous), None)
    }

    /// Writes an earlier Event Version back as the Event the Change Journal
    /// names `id`, as undoing the Journal Transaction `undone`: in place of
    /// its current Event Version while it has one with the UID `uid`,
    /// otherwise as that Event again. No other Event has that ID, as IDs are
    /// never given out again (ticket 85). An Event Version that isn't an
    /// Exception is refused while its Calendar has another Event Row with
    /// the UID that isn't one, as the Local Store keeps it to one (ticket
    /// 104).
    fn put_back(
        &mut self,
        undone: JournalTransactionId,
        id: JournalEventId,
        uid: &str,
        event: &StoredEvent,
    ) -> Result<()> {
        let current = self
            .database_transaction()
            .current_event(id, uid)?
            .map(|(row, _)| row);
        if event.fields.recurrence_id.is_none() {
            let event_rows = self.events_with_uid(Uid::In(event.calendar_id, uid))?;
            if event_rows.iter().any(|event_row| {
                Some(event_row.id) != current && event_row.fields.recurrence_id.is_none()
            }) {
                return Err(CoreError::ChangedSinceJournalTransaction(undone));
            }
        }
        if let Some(row) = current {
            return self.replace(row, event).map(drop);
        }
        self.event_writable(event.calendar_id, uid)?;
        // An Event Version FreeCal can't read the time of was stored like
        // that; it reads as unreadable again rather than stopping the undo.
        let instants = rule::span(&event.fields).unwrap_or_default();
        self.snapshot_writer.put_back(id, uid, event, instants)?;
        self.record_journal_event_modification(id, uid, None, Some(event))
    }

    fn previous(&self, id: EventId) -> Result<(String, StoredEvent)> {
        self.snapshot_writer
            .database_transaction()
            .event_and_uid(id)?
            .ok_or(CoreError::EventNotFound)
    }

    /// Refuses writes into a missing Calendar, and into a Read-only one for
    /// every Transaction Origin but an Incoming Sync, which loads what the
    /// server has, as [`crate::read_only::ReadOnly`] decides. Every write
    /// checks this itself, through [`JournalTransaction::event_writable`]; a
    /// change that targets a Calendar, such as an import, checks it first,
    /// so that it is refused even when it would write nothing.
    pub fn writable(&self, id: CalendarId) -> Result<()> {
        self.snapshot_writer
            .database_transaction()
            .read_only(id)?
            .may_edit(id, self.origin)
    }

    /// Refuses writes to the Events of the UID `uid` in the Calendar `id`
    /// as [`JournalTransaction::writable`] does, and while they have guests
    /// (see [`crate::guests`]), which only an Incoming Sync may change, as
    /// [`crate::read_only::ReadOnly`] decides, which reads the guests only
    /// when they decide. Every write of an Event Row checks this.
    fn event_writable(&self, id: CalendarId, uid: &str) -> Result<()> {
        self.snapshot_writer
            .database_transaction()
            .read_only(id)?
            .may_edit_event(id, self.origin, || {
                self.snapshot_writer
                    .database_transaction()
                    .has_guests(id, uid)
            })
    }

    /// Records that the Event `id` went from `previous` to `new`, none for an
    /// Event created or deleted, as a Journal Event Modification, starting the
    /// Journal Transaction with its first one. A Transaction Origin that isn't
    /// recorded only notes the Calendars.
    ///
    /// Every Transaction Origin but an Incoming Sync also adds both Event
    /// Versions' Combined Event Keys to the Unsent Changes, in a server
    /// Calendar (ADR 0015): a write into a Read-only one was refused already.
    /// An Incoming Sync's changes are what the server holds.
    fn record_journal_event_modification(
        &mut self,
        id: JournalEventId,
        uid: &str,
        previous: Option<&StoredEvent>,
        new: Option<&StoredEvent>,
    ) -> Result<()> {
        for event in previous.into_iter().chain(new) {
            if !self.calendars.contains(&event.calendar_id) {
                self.calendars.push(event.calendar_id);
            }
            if !self.origin.is_incoming_sync() {
                let combined_event_key =
                    CombinedEventKey::of(event.calendar_id, uid, &event.fields);
                self.snapshot_writer
                    .database_transaction()
                    .add_unsent_change(WRITE_PERMISSION, &combined_event_key, self.made_at)?;
            }
        }
        let Some((origin, action)) = self.origin.recorded_as() else {
            return Ok(());
        };
        let journal_transaction = match self.id {
            Some(journal_transaction) => journal_transaction,
            None => *self.id.insert(
                self.snapshot_writer
                    .database_transaction()
                    .insert_journal_transaction(
                        WRITE_PERMISSION,
                        origin,
                        action,
                        self.made_at,
                        self.undoes,
                    )?,
            ),
        };
        self.snapshot_writer
            .database_transaction()
            .insert_journal_event_modification(
                WRITE_PERMISSION,
                journal_transaction,
                id,
                uid,
                previous,
                new,
                new.map(|event| hash(uid, event)),
            )
    }
}

impl Source for JournalTransaction<'_> {
    fn events_with_uid(&self, uid: Uid) -> Result<Vec<UidEvent>> {
        self.snapshot_writer
            .database_transaction()
            .events_with_uid(uid)
    }
}

/// One Event's change in a Journal Transaction, as the Change Journal holds it.
#[derive(Clone)]
pub(crate) struct JournalEventModification {
    /// Its own ID, in the order Journal Event Modifications are made.
    pub id: i64,
    pub journal_transaction: JournalTransactionId,
    /// Its Journal Transaction's Transaction Origin.
    pub origin: TransactionOrigin,
    /// When its Journal Transaction was made, in Unix seconds.
    pub made_at: i64,
    pub event_id: JournalEventId,
    /// The Event's UID, which its hashes cover.
    pub uid: String,
    /// Its Event Version before the change; none when the change created it.
    pub previous: Option<StoredEvent>,
    /// The hash of its Event Version after the change; none when the change
    /// deleted it.
    pub hash: Option<Vec<u8>>,
    /// The Calendar and title of its Event Version after the change; none
    /// when the change deleted it.
    pub made: Option<(CalendarId, String)>,
    pub undone: bool,
}

/// The version of [`hash`]'s format, its first byte.
const HASH_FORMAT: u8 = 2;

/// The SHA-256 hash of an Event Version: its Calendar, UID and fields, as
/// a list of items each prefixed with its length, after [`HASH_FORMAT`].
/// FreeCal's fields only: which Server Object holds the Event isn't part of
/// it (ADR 0015). Format 1 covered the Server Object too.
///
/// A field added to Events joins the list. Before the first release it goes
/// into the baseline schema; after it, it bumps [`HASH_FORMAT`], and its
/// migration adds it to the Change Journal's Journal Event Modifications too,
/// whose hashes then have to be made again in code.
fn hash(uid: &str, event: &StoredEvent) -> Vec<u8> {
    let fields = &event.fields;
    let when = &fields.when;
    let mut hasher = Sha256::new();
    hasher.update([HASH_FORMAT]);
    let mut item = |bytes: &[u8]| {
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    };
    // An absent value is told apart from an empty one by its first byte.
    let optional = |value: &Option<String>| match value {
        None => vec![0],
        Some(zone) => [&[1], zone.as_bytes()].concat(),
    };
    item(&event.calendar_id.0.to_be_bytes());
    item(uid.as_bytes());
    item(fields.title.as_bytes());
    item(&[when.all_day.into()]);
    item(when.start.as_bytes());
    item(when.end.as_bytes());
    item(&optional(&when.start_zone));
    item(&optional(&when.end_zone));
    item(fields.location.as_bytes());
    item(fields.description.as_bytes());
    item(&[fields.description_html.into()]);
    item(&[fields.zone_pinned.into()]);
    item(&optional(&fields.rule));
    item(fields.exdates.as_bytes());
    let recurrence_id = fields.recurrence_id.as_ref();
    item(&optional(
        &recurrence_id.map(|obtained| obtained.as_obtained().to_owned()),
    ));
    hasher.finalize().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{EventFields, RecurrenceId, ServerObject, StoredWhen};
    use crate::store::UnsentChangeRow;
    use crate::sync;

    /// Undoes the Journal Transaction `id` whole, approving it when it is a
    /// Dangerous Undo.
    fn undo_whole(
        store: &Store,
        id: JournalTransactionId,
        made_at: i64,
    ) -> Result<Recorded<UndoOutcome>> {
        let target = UndoTarget::JournalTransaction { id };
        let undone = undo(store, target.clone(), None, made_at)?;
        match &undone.value {
            UndoOutcome::Dangerous { danger, .. } => undo(store, target, Some(danger), made_at),
            UndoOutcome::Undone { .. } => Ok(undone),
        }
    }

    fn dentist() -> StoredEvent {
        StoredEvent {
            calendar_id: CalendarId(2),
            fields: EventFields {
                title: "Dentist".to_owned(),
                when: StoredWhen {
                    all_day: false,
                    start: "2026-10-05T09:00:00".to_owned(),
                    end: "2026-10-05T10:30:00".to_owned(),
                    start_zone: Some("Europe/Berlin".to_owned()),
                    end_zone: Some("Europe/Berlin".to_owned()),
                },
                location: "Main Street 1".to_owned(),
                description: "<b>Bring the card</b>".to_owned(),
                description_html: true,
                zone_pinned: false,
                rule: Some("FREQ=WEEKLY;INTERVAL=2".to_owned()),
                exdates: "2026-10-19T09:00:00".to_owned(),
                recurrence_id: None,
            },
        }
    }

    /// The Server Object holding [`dentist`], as a server gives it.
    fn dentist_object() -> ServerObject {
        ServerObject {
            href: "/user/work/dentist.ics".to_owned(),
            etag: Some("\"1\"".to_owned()),
            data: "BEGIN:VCALENDAR\r\nX-UNKNOWN:kept\r\nEND:VCALENDAR\r\n".to_owned(),
        }
    }

    const EXCEPTION: &str = "2026-10-19T09:00:00";

    /// `event` with another title.
    fn renamed(event: &StoredEvent) -> StoredEvent {
        let mut renamed = event.clone();
        renamed.fields.title = "Dentist, renamed".to_owned();
        renamed
    }

    /// `event` as the Exception with the recurrence ID `rid`.
    fn exception(event: &StoredEvent, rid: &str) -> StoredEvent {
        let mut exception = event.clone();
        exception.fields.rule = None;
        exception.fields.recurrence_id = Some(RecurrenceId::read(rid).unwrap());
        exception
    }

    fn hex(hash: Vec<u8>) -> String {
        hash.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Stored hashes must stay comparable: a change here needs a new
    /// [`HASH_FORMAT`] and a migration.
    #[test]
    fn the_hash_format_is_pinned() {
        assert_eq!(
            hex(hash("dentist", &dentist())),
            "f7e0c2e491d467b8c3f69ffe92aa06fc17219b6f1613034bf2b49ddb1628dc37"
        );
    }

    /// A First Sync writes, into a Read-only Calendar too, and records
    /// nothing.
    #[test]
    fn a_first_sync_writes_without_recording() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let mut event = dentist();
        event.calendar_id = store.list_calendars().unwrap()[0].id;
        store
            .write(|database_transaction| {
                database_transaction.set_calendar_read_only(event.calendar_id, true)
            })
            .unwrap();
        let conn = store.connection();

        let recorded = record(
            &store,
            TransactionOrigin::FirstSync,
            0,
            |journal_transaction| journal_transaction.create("dentist", &event),
        )
        .unwrap();

        assert_eq!(recorded.journal_transaction, None);
        assert_eq!(recorded.calendars, [event.calendar_id]);
        assert_eq!(
            store.find_event(recorded.value).unwrap().fields.title,
            "Dentist"
        );
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM journal_transaction"), 0);
        assert_eq!(count("SELECT COUNT(*) FROM journal_event_modification"), 0);
    }

    /// A Local Store with [`dentist`] pulled by an Incoming Sync into its first
    /// Calendar, in its Server Object.
    struct Pulled {
        _directory: tempfile::TempDir,
        store: Store,
        id: EventId,
        event: StoredEvent,
    }

    impl Pulled {
        fn new() -> Self {
            let directory = tempfile::TempDir::new().unwrap();
            let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
            let calendar_id = store.list_calendars().unwrap()[0].id;
            let (id, event) = record(
                &store,
                TransactionOrigin::IncomingSync,
                0,
                |journal_transaction| {
                    sync::caldav::testing::mirror(
                        journal_transaction,
                        calendar_id,
                        &dentist_object(),
                        "dentist",
                    )?;
                    let mut event = dentist();
                    event.calendar_id = calendar_id;
                    Ok((journal_transaction.create("dentist", &event)?, event))
                },
            )
            .unwrap()
            .value;
            Self {
                _directory: directory,
                store,
                id,
                event,
            }
        }

        /// Mirrors a Server Object at `href` in `calendar_id` as the one of
        /// `uid`.
        fn mirror(&self, calendar_id: CalendarId, href: &str, uid: &str) -> Result<()> {
            let object = ServerObject {
                href: href.to_owned(),
                ..dentist_object()
            };
            record(
                &self.store,
                TransactionOrigin::IncomingSync,
                0,
                |journal_transaction| {
                    sync::caldav::testing::mirror(journal_transaction, calendar_id, &object, uid)
                },
            )
            .map(|recorded| recorded.value)
        }

        /// The Server Object of `uid` in the Calendar `calendar_id`.
        fn server_object(&self, calendar_id: CalendarId, uid: &str) -> Option<ServerObject> {
            self.store.server_object(calendar_id, uid).unwrap()
        }

        /// The Corresponding Server Object of [`dentist`].
        fn corresponding_server_object(&self) -> Option<ServerObject> {
            self.server_object(self.event.calendar_id, "dentist")
        }
    }

    #[test]
    fn an_incoming_sync_mirrors_the_server_object_with_its_uid_and_records_nothing() {
        let pulled = Pulled::new();
        let again = ServerObject {
            etag: Some("\"2\"".to_owned()),
            ..dentist_object()
        };

        let mirrored = record(
            &pulled.store,
            TransactionOrigin::IncomingSync,
            0,
            |journal_transaction| {
                sync::caldav::testing::mirror(
                    journal_transaction,
                    pulled.event.calendar_id,
                    &again,
                    "dentist",
                )
            },
        )
        .unwrap();

        assert_eq!(
            mirrored.journal_transaction, None,
            "the Journal doesn't record Server Objects"
        );
        assert_eq!(pulled.corresponding_server_object(), Some(again));
    }

    /// ADR 0015: an Event Row isn't linked to its Server Object, so no
    /// Transaction Origin's change moves it to another, and none is in the
    /// way of an undo.
    #[test]
    fn event_rows_find_their_server_object_by_their_uid_whatever_changed_them() {
        for origin in [
            TransactionOrigin::EDITED,
            TransactionOrigin::Import,
            TransactionOrigin::IncomingSync,
        ] {
            let pulled = Pulled::new();
            let renamed = renamed(&pulled.event);
            let journal_transaction = record(&pulled.store, origin, 0, |journal_transaction| {
                journal_transaction.replace(pulled.id, &renamed)
            })
            .unwrap()
            .journal_transaction
            .unwrap();
            undo_whole(&pulled.store, journal_transaction, 0).unwrap();
            let [event_row] = &pulled
                .store
                .events_with_uid(Uid::In(pulled.event.calendar_id, "dentist"))
                .unwrap()[..]
            else {
                panic!("one Event Row");
            };

            assert_eq!(
                pulled.store.server_object_of_event(event_row.id).unwrap(),
                Some(dentist_object()),
                "{origin:?}"
            );
        }
    }

    #[test]
    fn an_event_row_moved_to_another_calendar_has_no_server_object_there() {
        let pulled = Pulled::new();
        let mut moved = pulled.event.clone();
        moved.calendar_id = pulled.store.list_calendars().unwrap()[1].id;

        let id = record(
            &pulled.store,
            TransactionOrigin::EDITED,
            0,
            |journal_transaction| journal_transaction.replace(pulled.id, &moved),
        )
        .unwrap()
        .value;

        assert_eq!(pulled.store.server_object_of_event(id).unwrap(), None);
    }

    /// As a CalDAV Server Object holds a Recurring Event with its Exceptions.
    #[test]
    fn a_new_event_row_belongs_to_the_server_object_holding_its_uid() {
        let pulled = Pulled::new();
        let exception = exception(&pulled.event, EXCEPTION);

        let (joined, other) = record(
            &pulled.store,
            TransactionOrigin::EDITED,
            0,
            |journal_transaction| {
                Ok((
                    journal_transaction.create("dentist", &exception)?,
                    journal_transaction.create("other", &exception)?,
                ))
            },
        )
        .unwrap()
        .value;

        let object = |id| pulled.store.server_object_of_event(id).unwrap();
        assert_eq!(object(joined), Some(dentist_object()));
        assert_eq!(object(other), None);
    }

    /// A CalDAV Server Object stands for one resource: the Local Store
    /// refuses a second one at the address of another in its Calendar.
    #[test]
    fn a_second_server_object_at_one_address_fails() {
        let pulled = Pulled::new();

        let second = pulled.mirror(pulled.event.calendar_id, &dentist_object().href, "other");

        assert!(
            matches!(
                second,
                Err(crate::CoreError::Store(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error {
                        code: rusqlite::ErrorCode::ConstraintViolation,
                        ..
                    },
                    _
                )))
            ),
            "the unique index refuses it"
        );
        assert_eq!(pulled.corresponding_server_object(), Some(dentist_object()));
        assert_eq!(
            pulled.server_object(pulled.event.calendar_id, "other"),
            None
        );
    }

    /// ADR 0015: a CalDAV Server Object is its Calendar and UID: mirrored
    /// at another address, it moves there, and the Local Store refuses it
    /// at the address of another. UIDs are compared exactly, and one UID in
    /// another Calendar is another Event's.
    #[test]
    fn a_server_object_is_its_calendar_and_uid() {
        let pulled = Pulled::new();
        let calendar_id = pulled.event.calendar_id;
        let other_calendar = pulled.store.list_calendars().unwrap()[1].id;
        let at = |href: &str| ServerObject {
            href: href.to_owned(),
            ..dentist_object()
        };

        pulled
            .mirror(calendar_id, "/user/work/moved.ics", "dentist")
            .unwrap();
        assert_eq!(
            pulled.corresponding_server_object(),
            Some(at("/user/work/moved.ics"))
        );
        pulled
            .mirror(calendar_id, "/user/work/other.ics", "other")
            .unwrap();
        let over = pulled.mirror(calendar_id, "/user/work/other.ics", "dentist");
        assert!(over.is_err(), "the unique index refuses it");

        pulled
            .mirror(calendar_id, "/user/work/upper.ics", "DENTIST")
            .unwrap();
        pulled
            .mirror(other_calendar, "/user/home/dentist.ics", "dentist")
            .unwrap();
        assert_eq!(
            pulled.corresponding_server_object(),
            Some(at("/user/work/moved.ics"))
        );
        assert_eq!(
            pulled.server_object(calendar_id, "other"),
            Some(at("/user/work/other.ics"))
        );
    }

    /// A Local Store with a writable server Calendar holding [`dentist`],
    /// pulled by an Incoming Sync into its Server Object, and a Local Calendar.
    struct OnServer {
        _directory: tempfile::TempDir,
        store: Store,
        server: CalendarId,
        local: CalendarId,
        id: EventId,
        event: StoredEvent,
    }

    impl OnServer {
        fn new() -> Self {
            let directory = tempfile::TempDir::new().unwrap();
            let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
            let local = store.list_calendars().unwrap()[0].id;
            let server = store.writable_server_calendar();
            let mut event = dentist();
            event.calendar_id = server;
            let id = record(
                &store,
                TransactionOrigin::IncomingSync,
                0,
                |journal_transaction| {
                    sync::caldav::testing::mirror(
                        journal_transaction,
                        server,
                        &dentist_object(),
                        "dentist",
                    )?;
                    journal_transaction.create("dentist", &event)
                },
            )
            .unwrap()
            .value;
            Self {
                _directory: directory,
                store,
                server,
                local,
                id,
                event,
            }
        }

        /// Records `change` as a user's change made at `made_at`.
        fn change<T>(
            &self,
            made_at: i64,
            change: impl FnOnce(&mut JournalTransaction) -> Result<T>,
        ) -> T {
            record(&self.store, TransactionOrigin::EDITED, made_at, change)
                .unwrap()
                .value
        }

        fn unsent(&self) -> Vec<UnsentChangeRow> {
            self.store.unsent_changes().unwrap()
        }

        /// An Unsent Change in the server Calendar.
        fn unsent_change(
            &self,
            uid: &str,
            recurrence_id: Option<&str>,
            since: i64,
        ) -> UnsentChangeRow {
            UnsentChangeRow {
                calendar_id: self.server,
                uid: uid.to_owned(),
                recurrence_id: recurrence_id.map(str::to_owned),
                since,
            }
        }
    }

    #[test]
    fn an_incoming_sync_leaves_nothing_unsent() {
        let on_server = OnServer::new();

        assert_eq!(on_server.unsent(), []);
    }

    #[test]
    fn a_create_leaves_its_combined_event_key_unsent() {
        let on_server = OnServer::new();
        let exception = exception(&on_server.event, EXCEPTION);

        on_server.change(7, |journal_transaction| {
            journal_transaction.create("dentist", &exception)
        });

        assert_eq!(
            on_server.unsent(),
            [on_server.unsent_change("dentist", Some(EXCEPTION), 7)]
        );
    }

    /// An existing Unsent Change keeps its `since`.
    #[test]
    fn an_edit_leaves_its_previous_and_new_combined_event_key_unsent_once() {
        let on_server = OnServer::new();
        let renamed = renamed(&on_server.event);
        let id = on_server.change(7, |journal_transaction| {
            journal_transaction.replace(on_server.id, &renamed)
        });
        let exception = exception(&renamed, EXCEPTION);

        on_server.change(9, |journal_transaction| {
            journal_transaction.replace(id, &exception)
        });

        assert_eq!(
            on_server.unsent(),
            [
                on_server.unsent_change("dentist", None, 7),
                on_server.unsent_change("dentist", Some(EXCEPTION), 9)
            ]
        );
    }

    #[test]
    fn a_move_to_a_local_calendar_leaves_only_the_previous_combined_event_key_unsent() {
        let on_server = OnServer::new();
        let mut moved = on_server.event.clone();
        moved.calendar_id = on_server.local;

        on_server.change(7, |journal_transaction| {
            journal_transaction.replace(on_server.id, &moved)
        });

        assert_eq!(
            on_server.unsent(),
            [on_server.unsent_change("dentist", None, 7)]
        );
    }

    #[test]
    fn a_delete_and_its_undo_leave_the_combined_event_key_unsent() {
        let on_server = OnServer::new();

        let journal_transaction = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            7,
            |journal_transaction| journal_transaction.delete(on_server.id),
        )
        .unwrap()
        .journal_transaction
        .unwrap();
        assert_eq!(
            on_server.unsent(),
            [on_server.unsent_change("dentist", None, 7)]
        );
        undo_whole(&on_server.store, journal_transaction, 9).unwrap();

        assert_eq!(
            on_server.unsent(),
            [on_server.unsent_change("dentist", None, 7)]
        );
    }

    #[test]
    fn a_change_in_a_local_calendar_leaves_nothing_unsent() {
        let on_server = OnServer::new();
        let mut local = on_server.event.clone();
        local.calendar_id = on_server.local;

        on_server.change(7, |journal_transaction| {
            let id = journal_transaction.create("local", &local)?;
            local.fields.title = "Renamed".to_owned();
            let id = journal_transaction.replace(id, &local)?;
            journal_transaction.delete(id)
        });

        assert_eq!(on_server.unsent(), []);
    }

    /// The Server Object holding the Event Row changes; the Event doesn't,
    /// and the server already holds it.
    #[test]
    fn an_incoming_sync_that_moves_an_event_row_to_another_server_object_leaves_nothing_unsent() {
        let on_server = OnServer::new();
        let renamed = renamed(&on_server.event);

        record(
            &on_server.store,
            TransactionOrigin::IncomingSync,
            7,
            |journal_transaction| {
                sync::caldav::testing::remove_object(
                    journal_transaction,
                    on_server.server,
                    "dentist",
                )?;
                let moved = ServerObject {
                    href: "/user/work/moved.ics".to_owned(),
                    ..dentist_object()
                };
                sync::caldav::testing::mirror(
                    journal_transaction,
                    on_server.server,
                    &moved,
                    "dentist",
                )?;
                journal_transaction.replace(on_server.id, &renamed)
            },
        )
        .unwrap();

        assert_eq!(on_server.unsent(), []);
    }

    /// The IDs of the Event Rows of the server Calendar with the UID
    /// `dentist`.
    fn dentist_ids(on_server: &OnServer) -> Vec<EventId> {
        let event_rows = on_server
            .store
            .events_with_uid(Uid::In(on_server.server, "dentist"))
            .unwrap();
        event_rows.iter().map(|event_row| event_row.id).collect()
    }

    /// Ticket 104: a Calendar has at most one Event Row per UID that isn't
    /// an Exception, and the Local Store refuses a second, created or moved
    /// in. Exceptions with the UID, and the UID in another Calendar, are
    /// other Event Rows.
    #[test]
    fn a_second_event_row_with_one_uid_that_isnt_an_exception_fails() {
        let on_server = OnServer::new();
        let mut elsewhere = on_server.event.clone();
        elsewhere.calendar_id = on_server.local;

        let second = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            7,
            |journal_transaction| journal_transaction.create("dentist", &on_server.event),
        );
        let other = on_server.change(8, |journal_transaction| {
            journal_transaction.create("dentist", &elsewhere)
        });
        let moved_in = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            9,
            |journal_transaction| journal_transaction.replace(other, &on_server.event),
        );
        let exception = on_server.change(10, |journal_transaction| {
            journal_transaction.create("dentist", &exception(&on_server.event, EXCEPTION))
        });

        assert!(
            matches!(
                second,
                Err(CoreError::Store(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error {
                        code: rusqlite::ErrorCode::ConstraintViolation,
                        ..
                    },
                    _
                )))
            ),
            "the unique index refuses it"
        );
        assert!(moved_in.is_err(), "moved in, it is refused too");
        assert_eq!(dentist_ids(&on_server), [on_server.id, exception]);
    }

    /// Undoing a delete puts the Event Version back under its ID. While an
    /// Incoming Sync has since added an Event Row with the UID that isn't an
    /// Exception, that would be a second, so the undo is refused as for an
    /// Event changed since.
    #[test]
    fn undoing_a_delete_after_an_incoming_sync_added_the_uid_is_refused() {
        let on_server = OnServer::new();
        let deleted = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            7,
            |journal_transaction| journal_transaction.delete(on_server.id),
        )
        .unwrap()
        .journal_transaction
        .unwrap();
        let added = record(
            &on_server.store,
            TransactionOrigin::IncomingSync,
            8,
            |journal_transaction| journal_transaction.create("dentist", &on_server.event),
        )
        .unwrap()
        .value;

        let undone = undo_whole(&on_server.store, deleted, 9);

        assert!(
            matches!(undone, Err(CoreError::ChangedSinceJournalTransaction(id)) if id == deleted),
            "{:?}",
            undone.map(|_| ())
        );
        assert_eq!(dentist_ids(&on_server), [added]);
    }

    /// So is undoing a move out of a Calendar that an Incoming Sync has
    /// since added an Event Row with the UID to.
    #[test]
    fn undoing_a_move_after_an_incoming_sync_added_the_uid_is_refused() {
        let on_server = OnServer::new();
        let mut moved = on_server.event.clone();
        moved.calendar_id = on_server.local;
        let move_out = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            7,
            |journal_transaction| journal_transaction.replace(on_server.id, &moved),
        )
        .unwrap()
        .journal_transaction
        .unwrap();
        let added = record(
            &on_server.store,
            TransactionOrigin::IncomingSync,
            8,
            |journal_transaction| journal_transaction.create("dentist", &on_server.event),
        )
        .unwrap()
        .value;

        let undone = undo_whole(&on_server.store, move_out, 9);

        assert!(
            matches!(undone, Err(CoreError::ChangedSinceJournalTransaction(id)) if id == move_out),
            "{:?}",
            undone.map(|_| ())
        );
        assert_eq!(dentist_ids(&on_server), [added]);
    }

    /// An undo that deletes the added Event Row first puts the earlier one
    /// back, as the Calendar then has no other.
    #[test]
    fn undoing_a_delete_and_a_create_with_one_uid_together_puts_the_earlier_back() {
        let on_server = OnServer::new();
        let both = record(
            &on_server.store,
            TransactionOrigin::EDITED,
            7,
            |journal_transaction| {
                journal_transaction.delete(on_server.id)?;
                journal_transaction.create("dentist", &renamed(&on_server.event))
            },
        )
        .unwrap()
        .journal_transaction
        .unwrap();

        undo_whole(&on_server.store, both, 9).unwrap();

        let event_rows = on_server
            .store
            .events_with_uid(Uid::In(on_server.server, "dentist"))
            .unwrap();
        let titles = event_rows.iter().map(|event_row| &event_row.fields.title);
        assert!(titles.eq([&on_server.event.fields.title]));
    }
}
