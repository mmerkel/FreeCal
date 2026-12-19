//! The Local Store: one SQLite database (ADR 0004).
//!
//! Code changes an Event only through a
//! [`SnapshotWriter`](crate::history::SnapshotWriter) (ADR 0023, "Who may
//! write"). The Local Store's SQL lives in this module: [`schema`] holds the schema and
//! its migrations, [`sql`] every query and write, but the Calendar
//! History's writes, which [`crate::history`] holds (ADR 0023, "Who may
//! write"). Every write runs in a [`DatabaseTransaction`], so none runs
//! outside one. The Guards that
//! alone write a set of tables, the Calendar History ([`crate::history`])
//! and the Sync Engine ([`crate::sync`]), hold no SQL; their writes take their
//! Write Permission too.

mod check;
mod schema;
mod sql;

pub use check::{StoreCheckViolation, check_local_store};
pub(crate) use sql::{
    CalendarToSync, ServerCalendarState, StoredSnapshot, StoredVersionSpan,
    second_version_of_an_occurrence,
};

use std::cell::Cell;
use std::ops::Deref;
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::event::{EventFields, RecurrenceId};
use crate::history::HistoryWritePermission;
use crate::sync::SendFailure;
use crate::{CalendarId, Result};

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone)]
pub struct StoredEvent {
    pub calendar_id: CalendarId,
    pub fields: EventFields,
}

/// An Entry Version's row ID. Every write but an Undo makes a new Entry
/// Version (ADR 0023, "Event Entries, Entry Versions and Version Spans"),
/// and an Undo brings back an earlier one (ADR 0020), so its ID stays
/// inside the Local Store and the Calendar History, as Clippy's
/// `disallowed-types` holds (`core/clippy.toml`): the rest of the core names
/// an Event by its [`EventEntryId`], or until tickets 290 and 271 by its
/// [`CombinedEventKey`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Hash)]
pub(crate) struct EntryVersionId(pub i64);

/// The ID of an Event Entry, a row of `event_entry`: it stays for its whole
/// life, through edits and its recurrence ID changing form, and is never given
/// out again (ADR 0023, "Event Entries, Entry Versions and Version Spans").
/// The core reads an Event's details, "made by", Server Object and History
/// by it. Until ticket 290 the Snapshot Writer finds the Event it replaces or
/// deletes by its [`CombinedEventKey`], and until ticket 271 the core
/// interface names an Event by its key, as `pub(crate)` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EventEntryId(pub i64);

/// Which Entry Versions of a Calendar's UID are current, by row ID, for
/// telling whether they changed between two reads: an Entry Version never
/// changes, so other content gives other rows, and an Undo may give back
/// the rows of an earlier read with their content. Goes with the Unsent Changes in
/// ticket 192.
#[derive(PartialEq, Eq)]
pub(crate) struct CurrentVersions(Vec<EntryVersionId>);

/// When an Entry Version was first written, beside others: a later new
/// Entry Version comes after, and one an Undo brings back keeps its place
/// (ADR 0020). It only compares, so it can't name an Event (see [`EntryVersionId`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WriteOrder(EntryVersionId);

/// An Event in a date range.
pub struct RangeEvent {
    /// Orders Occurrences that start at the same time.
    pub write_order: WriteOrder,
    /// The Event Entry it is the current Event of.
    pub event_entry: EventEntryId,
    pub calendar_id: CalendarId,
    pub uid: String,
    pub fields: EventFields,
    pub start_utc: i64,
    /// Whether the Events of its UID have guests (see [`crate::guests`]).
    pub has_guests: bool,
}

/// An Unsent Change as the Local Store keeps it, read untrusted: the
/// recurrence ID of the Event it is about, from its current Entry Version,
/// since when it waits, and its Send Failure as kept, JSON not read yet.
pub struct KeptUnsentChange {
    pub recurrence_id: Option<RecurrenceId>,
    pub since: DateTime<Utc>,
    pub send_failure: Option<SendFailure>,
}

/// A Combined Event Key: a Calendar, a UID and a recurrence ID in its
/// one form (ADR 0015, ADR 0022), the first two from the Event Entry's row and
/// the last from its Entry Version's, and how the core interface names an
/// Event until ticket 271.
/// The window gets it as one opaque string, branded in TypeScript, and only
/// compares it whole; the core reads it back untrusted, its UID being server
/// data, and finds its Event by its text ([`crate::event::Opened::load`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "string & { readonly __brand: \"CombinedEventKey\" }")
)]
pub struct CombinedEventKey {
    pub(crate) calendar_id: CalendarId,
    pub(crate) uid: String,
    /// In its one form (ADR 0022), so two keys name the same Event when
    /// they are equal.
    pub(crate) recurrence_id: Option<RecurrenceId>,
}

impl CombinedEventKey {
    /// The key of the Event with `uid` and `fields` in `calendar_id`.
    pub(crate) fn of(calendar_id: CalendarId, uid: &str, fields: &EventFields) -> Self {
        Self {
            calendar_id,
            uid: uid.to_owned(),
            recurrence_id: fields.recurrence_id.clone(),
        }
    }

    /// The key of the Event with `uid` in `calendar_id` that isn't an
    /// Exception, whether or not such an Event is there.
    pub(crate) fn without_recurrence_id(calendar_id: CalendarId, uid: &str) -> Self {
        Self {
            calendar_id,
            uid: uid.to_owned(),
            recurrence_id: None,
        }
    }

    /// Its parts as the window's string holds them.
    fn parts(&self) -> (i64, &str, &Option<RecurrenceId>) {
        (self.calendar_id.0, &self.uid, &self.recurrence_id)
    }
}

impl Serialize for CombinedEventKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let text = serde_json::to_string(&self.parts()).map_err(serde::ser::Error::custom)?;
        serializer.serialize_str(&text)
    }
}

/// The window's key, untrusted: one whose recurrence ID doesn't read is
/// refused, as a malformed key is (ticket 215), by [`RecurrenceId`]'s own
/// reading.
impl<'de> Deserialize<'de> for CombinedEventKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let (calendar_id, uid, recurrence_id): (i64, String, Option<RecurrenceId>) =
            serde_json::from_str(&text).map_err(serde::de::Error::custom)?;
        Ok(Self {
            calendar_id: CalendarId(calendar_id),
            uid,
            recurrence_id,
        })
    }
}

/// An Event with its Calendar and UID, as one of its Entry Versions holds
/// it, the one `id` names.
#[derive(Clone)]
pub struct UidEvent {
    pub id: EntryVersionId,
    pub event_entry: EventEntryId,
    pub calendar_id: CalendarId,
    pub uid: String,
    pub fields: EventFields,
}

impl CurrentVersions {
    /// Those of `events`, the current Entry Versions of one UID.
    pub(crate) fn of(events: &[UidEvent]) -> Self {
        Self(events.iter().map(|event| event.id).collect())
    }
}

/// The name of the Local Store's file in FreeCal's data directory.
pub(crate) const FILE_NAME: &str = "freecal.sqlite3";

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let store = Self { conn };
        // IMMEDIATE takes the write lock before `user_version` is read, so two
        // FreeCal processes opening a fresh Local Store at once can't both see
        // version 0 and both try to create the schema.
        let database_transaction = store.begin_with(TransactionBehavior::Immediate)?;
        schema::migrate(&database_transaction.tx)?;
        crate::history::recompute_instants(&database_transaction)?;
        database_transaction.commit()?;
        Ok(store)
    }

    /// The connection, for tests that set rows up or look at them directly.
    #[cfg(test)]
    pub(crate) fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Adds a CalDAV Account with one server Calendar that isn't Read-only,
    /// and returns the Calendar.
    #[cfg(test)]
    pub(crate) fn writable_server_calendar(&self) -> CalendarId {
        use crate::{AvailableCalendar, Provider, ServerLogin};
        let login = ServerLogin {
            url: "https://dav.example/".to_owned(),
            username: "anna".to_owned(),
        };
        let available = AvailableCalendar {
            url: "/user/work/".to_owned(),
            name: "Work".to_owned(),
            colour: None,
            read_only: false,
        };
        self.write(|database_transaction| {
            let account = database_transaction.insert_server_account(
                Provider::CalDav,
                &login,
                "key",
                &["anna@dav.example".to_owned()],
            )?;
            let calendar = database_transaction.insert_server_calendar(account.id, &available)?;
            // A new server Calendar starts marked read-only.
            database_transaction.set_calendar_read_only(calendar.id, false)?;
            Ok(calendar.id)
        })
        .unwrap()
    }

    /// Runs `write` in a Database Transaction of its own, and commits it
    /// once `write` succeeds: if it fails, nothing it wrote is kept. How
    /// code writes, but where something must hold the Database Transaction,
    /// as a [`SnapshotWriter`](crate::history::SnapshotWriter) holds its own
    /// ([`Store::begin`]).
    pub fn write<T>(&self, write: impl FnOnce(&DatabaseTransaction) -> Result<T>) -> Result<T> {
        let database_transaction = self.begin()?;
        let written = write(&database_transaction)?;
        database_transaction.commit()?;
        Ok(written)
    }

    /// Begins a Database Transaction, which writes nothing unless it is
    /// committed, for what must hold it; everything else writes through
    /// [`Store::write`].
    pub fn begin(&self) -> Result<DatabaseTransaction<'_>> {
        self.begin_with(TransactionBehavior::Deferred)
    }

    fn begin_with(&self, behavior: TransactionBehavior) -> Result<DatabaseTransaction<'_>> {
        Ok(DatabaseTransaction {
            store: self,
            tx: Transaction::new_unchecked(&self.conn, behavior)?,
            wrote_history: Cell::new(false),
        })
    }
}

/// A Database Transaction (ADR 0015): every write to the Local Store is one
/// of its methods, in [`sql`], so a write outside one doesn't compile. It
/// writes nothing until [`DatabaseTransaction::commit`], and dropped without
/// it, nothing it wrote is kept. It reads as the Local Store it is on.
#[must_use = "a Database Transaction dropped without `commit` keeps nothing it wrote"]
pub struct DatabaseTransaction<'a> {
    store: &'a Store,
    tx: Transaction<'a>,
    /// Whether it handed out its SQL for the Calendar History's writes,
    /// after which debug builds run the Store Check before it commits.
    wrote_history: Cell<bool>,
}

impl<'a> DatabaseTransaction<'a> {
    /// Keeps everything written in it, all or nothing. In a debug build,
    /// one that wrote the Calendar History runs the Store Check first and
    /// panics on a violation (ADR 0023, "Where the invariants are
    /// recorded").
    pub fn commit(self) -> Result<()> {
        if cfg!(debug_assertions) && self.wrote_history.get() {
            let violations = check::check(&self.tx)?;
            assert!(
                violations.is_empty(),
                "the Store Check found violations: {violations:#?}"
            );
        }
        self.tx.commit()?;
        Ok(())
    }

    /// Its SQL, for the Calendar History's writes, which only
    /// [`crate::history`] makes (ADR 0023, "Who may write").
    pub(crate) fn history_sql(&self, _: &HistoryWritePermission) -> &Transaction<'a> {
        self.wrote_history.set(true);
        &self.tx
    }
}

impl Deref for DatabaseTransaction<'_> {
    type Target = Store;

    fn deref(&self) -> &Store {
        self.store
    }
}

#[cfg(test)]
mod tests {
    /// The UID is server data: the key's string carries any text whole and
    /// reads back as it was.
    #[test]
    fn a_combined_event_key_reads_back_from_its_string_whatever_its_uid() {
        let key = super::CombinedEventKey {
            calendar_id: crate::CalendarId(2),
            uid: "a\"],[1,\"b\u{0}\n<script>".to_owned(),
            recurrence_id: Some(crate::event::RecurrenceId::read("2026-10-05T09:00:00").unwrap()),
        };

        let text = serde_json::to_string(&key).unwrap();
        let back: super::CombinedEventKey = serde_json::from_str(&text).unwrap();

        assert_eq!(back, key);
        assert!(serde_json::from_str::<super::CombinedEventKey>("\"[2,\\\"a\\\"]\"").is_err());
    }

    /// The window's recurrence ID is untrusted: one that doesn't read, or
    /// isn't in the text FreeCal writes, is refused when deserialized, alone
    /// as an Occurrence's (ticket 221) and in a key, as a malformed key is
    /// (ticket 215).
    #[test]
    fn a_recurrence_id_that_does_not_read_is_refused_alone_and_in_a_key() {
        for recurrence_id in [
            "not a time",
            "2026-10-05T09:00:00[Nowhere/Else]",
            "2026-10-05T09:00:00Z",
            "<script>",
        ] {
            let alone = serde_json::to_string(recurrence_id).unwrap();
            assert!(
                serde_json::from_str::<crate::RecurrenceId>(&alone).is_err(),
                "{recurrence_id}"
            );
            let text = serde_json::to_string(&(2, "a", recurrence_id)).unwrap();
            let key = serde_json::to_string(&text).unwrap();
            assert!(
                serde_json::from_str::<super::CombinedEventKey>(&key).is_err(),
                "{recurrence_id}"
            );
        }
        let read: crate::RecurrenceId =
            serde_json::from_str("\"2026-10-05T09:00:00[Europe/Berlin]\"").unwrap();
        assert_eq!(
            serde_json::to_string(&read).unwrap(),
            "\"2026-10-05T09:00:00[Europe/Berlin]\""
        );
    }

    use std::fs;
    use std::path::{Path, PathBuf};

    /// Every Rust file under `directory`.
    fn rust_files(directory: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(rust_files(&path));
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
        files
    }

    /// What a compile-fail doctest can't show here, as the crate's modules
    /// are private to it: a Write Permission's field stays private, so the
    /// compiler lets only its Guard's module make one (ADR 0015). The Guard
    /// mustn't hand one out either: no derive, and its one value, the
    /// `WRITE_PERMISSION` constant, stays private. This reads the source, so
    /// it catches the usual ways, not every way, such as a function the
    /// Guard adds that returns one.
    #[test]
    fn only_its_guard_makes_a_write_permission() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for (permission, guard) in [
            ("HistoryWritePermission", "history"),
            ("SyncEngineWritePermission", "sync"),
        ] {
            let made = [format!("{permission}(())"), format!("{permission} {{")];
            let makers: Vec<PathBuf> = rust_files(&source)
                .into_iter()
                .filter(|file| {
                    let text = fs::read_to_string(file).unwrap();
                    made.iter().any(|made| text.contains(made.as_str()))
                })
                .collect();
            assert_eq!(makers, [source.join(guard).join("mod.rs")], "{permission}");
            let guard_source = fs::read_to_string(&makers[0]).unwrap();
            let definition = format!("\npub(crate) struct {permission}(());");
            let at = guard_source
                .find(&definition)
                .unwrap_or_else(|| panic!("{permission} keeps its field private"));
            let before = guard_source[..at].lines().next_back().unwrap_or_default();
            assert!(!before.starts_with("#["), "{permission} derives nothing");
            assert!(
                guard_source.contains(&format!(
                    "\nconst WRITE_PERMISSION: &{permission} = &{permission}(());"
                )),
                "{permission}'s constant stays private"
            );
        }
    }
}
