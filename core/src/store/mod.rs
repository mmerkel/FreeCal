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
use std::hash::{DefaultHasher, Hasher};
use std::ops::Deref;
use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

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
/// and an Undo brings back an earlier one (ADR 0020), so its ID is named
/// only inside the Local Store and the Calendar History, as Clippy's
/// `disallowed-types` holds (`core/clippy.toml`): the rest of the core names
/// an Event by its [`EventEntryId`]. It leaves them only inside an
/// [`OccurrenceVersion`], whose private fields the rest of the core and the
/// window can only compare and hand back, and hashed in an
/// [`EventFingerprint`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct EntryVersionId(pub i64);

/// The ID of an Event Entry, a row of `event_entry`: it stays for its whole
/// life, through edits and its recurrence ID changing form, and is never given
/// out again, by `AUTOINCREMENT` (ADR 0023, "Event Entries, Entry Versions
/// and Version Spans").
/// The core interface and the window name an Event by it, as the core reads
/// its "made by", Server Object and History by it, and its details by the
/// Occurrence Identity that holds it; the window gets
/// it as a number, branded in TypeScript, and hands it back, and one that
/// names no current Event is [`crate::CoreError::EventNotFound`], but for
/// its History, and for a change to an Event Entry whose Event was deleted,
/// which is refused as deleted meanwhile ([`crate::Meanwhile::Deleted`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "number & { readonly __brand: \"EventEntryId\" }")
)]
#[serde(transparent)]
pub struct EventEntryId(pub(crate) i64);

/// Which Entry Versions of a Calendar's UID are current, by row ID, each
/// with its Event Entry, for telling whether they changed between two
/// reads: an Entry Version never changes, so other content gives other
/// rows, and an Undo may give back the rows of an earlier read with their
/// content. An Occurrence's [`OccurrenceVersion`] is taken from them.
#[derive(Default, PartialEq, Eq)]
pub(crate) struct CurrentVersions(Vec<(EventEntryId, EntryVersionId)>);

/// An Occurrence Version: the Entry Versions an Occurrence was read at, by
/// row ID, that of the Event Entry without a recurrence ID in its Calendar
/// and UID and that of the Exception at the Occurrence's recurrence ID,
/// each or none. A write handed one other than the current is refused
/// ([`crate::CoreError::ChangedSinceRead`]), but for a Stale Edit of an
/// Event as it is alone, which is compared with the Entry Versions it names
/// as the base (ticket 302); an Undo that brings back the
/// Entry Versions read makes it current again (ADR 0020). Plain on the wire
/// and opaque to the window, which hands it back as it got it; its fields
/// are private to the Local Store, so the rest of the core only compares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "{ readonly __brand: \"OccurrenceVersion\" }")
)]
#[serde(deny_unknown_fields)]
pub struct OccurrenceVersion {
    event: Option<EntryVersionId>,
    exception: Option<EntryVersionId>,
}

/// An Event Fingerprint: a hash of the current Entry Version IDs of all of
/// an Event's Event Entries in its Calendar and UID, the Recurring Event's
/// and every Exception's, from one read. A change that writes Event Entries
/// its [`crate::OccurrenceReference`] doesn't cover, in a wider scope or to
/// a Recurring Event opened whole, hands it back, and is refused
/// ([`crate::CoreError::ChangedSinceRead`]) when the current one differs;
/// an Undo that brings back the Entry Versions read makes it equal again.
/// A 64-bit SipHash (Rust's `DefaultHasher`), as hex: two sets of Entry
/// Versions give one by chance about once in 2^64 comparisons. Rust doesn't
/// promise the same hash across its versions, so a fingerprint compares
/// equal only within one run of the app, and nothing stores one.
/// Plain on the wire and opaque to the window, which hands it back as it
/// got it; its field is private to the Local Store, so the rest of the core
/// only compares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "string & { readonly __brand: \"EventFingerprint\" }")
)]
#[serde(transparent)]
pub struct EventFingerprint(String);

/// When an Entry Version was first written, beside others: a later new
/// Entry Version comes after, and one an Undo brings back keeps its place
/// (ADR 0020). It is the Entry Version's row ID, so outside the Local Store,
/// where its field is private, it only compares and can't name an Event
/// (see [`EntryVersionId`]); inside, it gives a [`RangeEvent`]'s
/// [`OccurrenceVersion`].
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

/// The Entry Versions an [`OccurrenceVersion`] was read at, as
/// [`Store::versions_read`] reads them: that of the Event Entry without a
/// recurrence ID, and that of the Exception, each or none.
pub(crate) struct VersionsRead {
    pub event: Option<UidEvent>,
    pub exception: Option<UidEvent>,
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
        Self(
            events
                .iter()
                .map(|event| (event.event_entry, event.id))
                .collect(),
        )
    }

    /// Their Event Fingerprint, the same whatever order they were read in.
    pub(crate) fn fingerprint(&self) -> EventFingerprint {
        let mut sorted = self.0.clone();
        sorted.sort_unstable();
        let mut hasher = DefaultHasher::new();
        for (event_entry, version) in sorted {
            hasher.write_i64(event_entry.0);
            hasher.write_i64(version.0);
        }
        // A string on the wire, as a JSON number would lose precision in the
        // window past 2^53.
        EventFingerprint(format!("{:016x}", hasher.finish()))
    }

    /// The Occurrence Version of an Occurrence whose Event Entry without a
    /// recurrence ID is `event` and whose Exception is `exception`, each
    /// one of these or none.
    pub(crate) fn occurrence_version(
        &self,
        event: Option<EventEntryId>,
        exception: Option<EventEntryId>,
    ) -> OccurrenceVersion {
        let version_of = |entry: EventEntryId| {
            let found = self.0.iter().find(|(current, _)| *current == entry);
            found.expect("an Event Entry of the UID read").1
        };
        OccurrenceVersion {
            event: event.map(version_of),
            exception: exception.map(version_of),
        }
    }
}

impl OccurrenceVersion {
    /// One at the Entry Versions with the row IDs `event` and `exception`,
    /// for the generated TypeScript samples.
    #[cfg(test)]
    pub(crate) fn sample(event: Option<i64>, exception: Option<i64>) -> Self {
        Self {
            event: event.map(EntryVersionId),
            exception: exception.map(EntryVersionId),
        }
    }
}

impl EventFingerprint {
    /// The fingerprint of Entry Versions with the row ID `version` alone,
    /// for the generated TypeScript samples.
    #[cfg(test)]
    pub(crate) fn sample(version: i64) -> Self {
        CurrentVersions(vec![(EventEntryId(1), EntryVersionId(version))]).fingerprint()
    }
}

impl RangeEvent {
    /// The Occurrence Version of the Occurrences of this Event, which isn't
    /// an Exception: its own Entry Version, and no Exception's, as an
    /// Exception stands in for the Occurrence it changed.
    pub(crate) fn own_occurrence_version(&self) -> OccurrenceVersion {
        OccurrenceVersion {
            event: Some(self.write_order.0),
            exception: None,
        }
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
    /// The window's recurrence ID is untrusted: one that doesn't read, or
    /// isn't in the text FreeCal writes, is refused when deserialized, alone
    /// (ticket 221) and in an Occurrence Identity, as a malformed identity
    /// is (ticket 215).
    #[test]
    fn a_recurrence_id_that_does_not_read_is_refused_alone_and_in_an_identity() {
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
            let identity = serde_json::json!({ "event": 2, "recurrenceId": recurrence_id });
            assert!(
                serde_json::from_value::<crate::OccurrenceIdentity>(identity).is_err(),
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

    /// From the review of ticket 271: an Occurrence Identity of another
    /// shape, as one with a field of its own or without its Event, is
    /// refused when deserialized, never read with the field left out
    /// (ticket 292).
    #[test]
    fn an_identity_of_another_shape_is_refused() {
        let recurrence_id = "2026-10-05T09:00:00[Europe/Berlin]";
        for identity in [
            serde_json::json!({ "event": 2, "recurringEvent": 2 }),
            serde_json::json!({ "event": 2, "extra": true }),
            serde_json::json!({ "recurringEvent": 2 }),
            serde_json::json!({ "recurrenceId": recurrence_id }),
            serde_json::json!({ "event": "2" }),
            serde_json::json!({}),
        ] {
            assert!(
                serde_json::from_value::<crate::OccurrenceIdentity>(identity.clone()).is_err(),
                "{identity}"
            );
        }
        let whole = serde_json::json!({ "event": 2 });
        assert!(serde_json::from_value::<crate::OccurrenceIdentity>(whole).is_ok());
        let of_rule = serde_json::json!({ "event": 2, "recurrenceId": recurrence_id });
        assert!(serde_json::from_value::<crate::OccurrenceIdentity>(of_rule).is_ok());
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
