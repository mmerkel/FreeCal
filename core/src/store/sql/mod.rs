//! Every query and write of the Local Store, but its schema: the SQL lives
//! here and nowhere else. This file holds the readers, methods of
//! [`Store`], but those of a Provider's own tables, which sit in
//! [`caldav`] beside its writes. Every write is a method of a
//! [`DatabaseTransaction`](super::DatabaseTransaction), and sits in the file
//! of the Guard whose Write Permission it takes (ADR 0015): [`history`] for
//! the Calendar History's beside its Entry Versions, [`caldav`] for the
//! Sync Engine's, and [`unguarded`] for the Unguarded Writes.
//!
//! Writing the tables a Guard holds, `event_entry`, `entry_version`,
//! `entry_version_span`, `incoming_entry_version`, `snapshot`,
//! `caldav_server_object`, `caldav_ignored_resource`, `send_failure` and
//! `unconfirmed_sent_change`, takes that Guard's Write Permission
//! ([`HistoryWritePermission`], [`SyncEngineWritePermission`]), which only its
//! module can make: so the compiler keeps everything else from writing them. A
//! new write to one of those tables takes one too.
//!
//! [`HistoryWritePermission`]: crate::history::HistoryWritePermission
//! [`SyncEngineWritePermission`]: crate::sync::SyncEngineWritePermission

mod caldav;
mod history;
mod unguarded;

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Utc};
use chrono_tz::Tz;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{OptionalExtension, Row, params};

use super::{EntryVersionId, EventEntryId, RangeEvent, Store, UidEvent, WriteOrder};
use crate::comparison::EntryVersionContent;
use crate::event::{
    EventFields, EventSchedule, EventTimes, EventTimesText, RecurrenceId, StoredRange, UnsentChange,
};
use crate::guests;
use crate::history::{SnapshotId, SnapshotOrigin};
use crate::mass_change_guard::ServerChanges;
use crate::read_only::ReadOnly;
use crate::sync::SendFailure;
use crate::sync_status::{SyncOutcome, SyncRecord};
use crate::unimplemented::UnimplementedFields;
use crate::{
    Account, AccountId, Appearance, Calendar, CalendarId, Colour, CoreError, Provider, Result,
    ServerLogin, Settings, SidebarState, View,
};

/// A stored recurrence ID, untrusted: one that doesn't read, or isn't text,
/// doesn't read, a Local Store Malfunction ([`event_fields`]).
impl FromSql for RecurrenceId {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, RecurrenceId::read)
    }
}

/// A stored value read by its own reader, untrusted: one the reader gives
/// none for, or that isn't text, doesn't read, a Local Store Malfunction
/// ([`stored`]).
fn read_text<T>(value: ValueRef<'_>, read: impl FnOnce(&str) -> Option<T>) -> FromSqlResult<T> {
    read(value.as_str()?).ok_or(FromSqlError::InvalidType)
}

impl FromSql for Provider {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, Provider::parse)
    }
}

impl FromSql for Colour {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, |text| Colour::parse(text).ok())
    }
}

impl FromSql for View {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, View::parse)
    }
}

impl FromSql for Appearance {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, Appearance::parse)
    }
}

impl FromSql for SyncOutcome {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, SyncOutcome::from_stored)
    }
}

impl FromSql for SendFailure {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, SendFailure::from_stored)
    }
}

/// A stored on/off switch, untrusted: anything but 0 or 1 doesn't read.
struct Switch(bool);

impl FromSql for Switch {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_i64()? {
            0 => Ok(Switch(false)),
            1 => Ok(Switch(true)),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

/// The Sync Record in columns 1 to 3 of the Stored Row `at`: the last
/// sync's time and outcome, kept both or neither, and the last successful
/// one's time.
fn sync_record(row: &Row, at: StoredRow) -> SyncRecord {
    let last = match (stored_instant(row, 1, at), stored(row, 2, at)) {
        (Some(last_at), Some(outcome)) => Some((last_at.fixed_offset(), outcome)),
        (None, None) => None,
        // The half stored without the other is named.
        (Some(_), None) => malfunction(at, column_name(row, 2)),
        (None, Some(_)) => malfunction(at, column_name(row, 1)),
    };
    SyncRecord {
        last,
        last_synced: stored_instant(row, 3, at).map(|at| at.fixed_offset()),
    }
}

/// The columns [`event_fields`] reads, in its order.
const EVENT_FIELDS: &str = "title, all_day, start_at, end_at, start_zone, end_zone, location, \
     description, description_html, zone_pinned, rrule, exdates, recurrence_id";

/// How many columns [`EVENT_FIELDS`] names.
const EVENT_FIELDS_COUNT: usize = 13;

/// Addresses as the Local Store keeps them ([`guests::stored`]).
struct Addresses(Vec<String>);

impl FromSql for Addresses {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, guests::read_stored).map(Addresses)
    }
}

/// A Stored Row, named when one of its values doesn't read: its table, its
/// row ID there, and its Calendar's ID where it belongs to one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StoredRow {
    pub table: &'static str,
    pub id: i64,
    pub calendar_id: Option<i64>,
}

impl StoredRow {
    fn in_calendar(table: &'static str, id: i64, calendar_id: i64) -> Self {
        Self {
            table,
            id,
            calendar_id: Some(calendar_id),
        }
    }

    /// A row of `table` that belongs to no Calendar, as an Account's.
    const fn of(table: &'static str, id: i64) -> Self {
        Self {
            table,
            id,
            calendar_id: None,
        }
    }

    /// A Calendar's own row.
    fn calendar(id: i64) -> Self {
        Self::in_calendar("calendar", id, id)
    }
}

/// The two Stored Rows an Event is read from: one Entry Version's, which
/// holds its fields, and the Event Entry's, which holds its Calendar and UID.
/// Each value that doesn't read is named at the row that holds it.
#[derive(Clone, Copy)]
struct EventRows {
    version: StoredRow,
    event_entry: StoredRow,
}

impl EventRows {
    /// The rows of the Entry Version whose ID is in column `first` of `row`
    /// and whose Event Entry is in the next (`entry_version.event_entry`), in a
    /// Calendar not read yet.
    fn read(row: &Row, first: usize) -> rusqlite::Result<Self> {
        let version = StoredRow::of("entry_version", row_id(row, first)?);
        let event_entry = StoredRow::of("event_entry", stored(row, first + 1, version));
        Ok(Self {
            version,
            event_entry,
        })
    }

    /// The same rows, named with their Calendar `calendar_id`.
    fn in_calendar(self, calendar_id: i64) -> Self {
        let named = |at: StoredRow| StoredRow::in_calendar(at.table, at.id, calendar_id);
        Self {
            version: named(self.version),
            event_entry: named(self.event_entry),
        }
    }
}

/// The value in column `index` of the Stored Row `at`, untrusted like every
/// stored field: one that doesn't read as `T`, as its type or as FreeCal
/// stores it, is a Local Store Malfunction, and FreeCal stops
/// ([`malfunction`]), naming the column. Every stored value is read through
/// it but a row's own ID ([`row_id`]), an Event's fields
/// ([`read_event_fields`]) and its whole Entry Version Content
/// ([`read_event_content`]).
fn stored<T: FromSql>(row: &Row, index: usize, at: StoredRow) -> T {
    read_field(row, index).unwrap_or_else(|column| malfunction(at, &column))
}

/// A Stored Row's own ID, its `INTEGER PRIMARY KEY` (or `rowid`), in
/// column `index`: what a reader returns as the row's ID, and what names
/// the row [`stored`] reports. SQLite keeps it an integer, so it doesn't
/// fail to read; none where a `LEFT JOIN` found no row. Nothing else is
/// read through it: a debug build refuses a column not named `id` or
/// `rowid`, such as a foreign key, which [`stored`] reads.
pub(in crate::store) fn row_id<T: RowId>(row: &Row, index: usize) -> rusqlite::Result<T> {
    let column = column_name(row, index);
    debug_assert!(
        matches!(column, "id" | "rowid"),
        "the column {column} isn't a row's own ID: read it through `stored`"
    );
    read_column(row, index)
}

/// What [`row_id`] reads: a row ID, or none for a `LEFT JOIN`'s missing row.
pub(in crate::store) trait RowId: FromSql {}

impl RowId for i64 {}

impl RowId for Option<i64> {}

/// The value SQL computes in column `index`, not one it stores: an
/// aggregate such as `count(*)` or `min(id)`, a literal, a text the query
/// builds, or a `PRAGMA`'s. A column read straight from a table is never
/// read through it, but through [`stored`] or [`row_id`].
pub(in crate::store) fn computed<T: FromSql>(row: &Row, index: usize) -> rusqlite::Result<T> {
    read_column(row, index)
}

/// The condition for the Version Spans open just after the
/// Snapshot `?3`: begun with or before it, an empty `begin` before every
/// Snapshot kept, and not ended by it.
const OPEN_AT: &str =
    "(\"begin\" IS NULL OR \"begin\" <= ?3) AND (\"end\" IS NULL OR \"end\" > ?3)";

/// The instant in Unix seconds in column `index` of the Stored Row `at`,
/// none for NULL; one outside the times FreeCal holds doesn't read either
/// ([`stored`]).
fn stored_instant(row: &Row, index: usize, at: StoredRow) -> Option<DateTime<Utc>> {
    let seconds: Option<i64> = stored(row, index, at);
    seconds.map(|seconds| {
        DateTime::from_timestamp(seconds, 0)
            .unwrap_or_else(|| malfunction(at, column_name(row, index)))
    })
}

/// The name of column `index` of `row`'s query, for [`malfunction`].
fn column_name<'row>(row: &'row Row, index: usize) -> &'row str {
    row.as_ref()
        .column_name(index)
        .unwrap_or("a column past the query")
}

/// Reads [`EVENT_FIELDS`] starting at column `first` of the Entry Version
/// `at` ([`read_event_fields`]). A value that doesn't read is a Local Store
/// Malfunction: FreeCal stops ([`malfunction`]).
fn event_fields(row: &Row, first: usize, at: StoredRow) -> EventFields {
    read_event_fields(row, first).unwrap_or_else(|field| malfunction(at, &field))
}

/// Reads [`EVENT_FIELDS`] starting at column `first` of `row`, parsing its
/// times once ([`EventTimes::read`]) and building its rule and excluded
/// dates at them ([`EventSchedule::read`]); the first field that doesn't
/// read, as its column's type or as FreeCal stores it, if one doesn't; all
/// are the Entry Version's own. The one reader of an Event's fields: the
/// Local Store's readers stop FreeCal on that field ([`event_fields`]), the
/// Store Check reports it ([`entry_versions`]).
fn read_event_fields(row: &Row, first: usize) -> std::result::Result<EventFields, String> {
    let times_text = EventTimesText {
        all_day: read_field(row, first + 1)?,
        start: read_field(row, first + 2)?,
        end: read_field(row, first + 3)?,
        start_zone: read_field(row, first + 4)?,
        end_zone: read_field(row, first + 5)?,
    };
    let times = EventTimes::read(&times_text).map_err(str::to_owned)?;
    let rule = read_field(row, first + 10)?;
    let excluded: String = read_field(row, first + 11)?;
    let schedule = EventSchedule::read(times, rule, &excluded).map_err(str::to_owned)?;
    Ok(EventFields {
        title: read_field(row, first)?,
        schedule,
        location: read_field(row, first + 6)?,
        description: read_field(row, first + 7)?,
        description_html: read_field(row, first + 8)?,
        zone_pinned: read_field(row, first + 9)?,
        recurrence_id: read_field(row, first + 12)?,
    })
}

/// Reads the whole Entry Version Content from [`EVENT_FIELDS`] and
/// `unimplemented` after them, starting at column `first` of the Entry
/// Version `at` ([`read_event_content`]). A value that doesn't read is a
/// Local Store Malfunction: FreeCal stops ([`malfunction`]).
fn event_content(row: &Row, first: usize, at: StoredRow) -> EntryVersionContent {
    read_event_content(row, first).unwrap_or_else(|field| malfunction(at, &field))
}

/// Reads the whole Entry Version Content from [`EVENT_FIELDS`] and
/// `unimplemented` after them, starting at column `first` of `row`; the
/// first field that doesn't read, if one doesn't ([`read_event_fields`]).
/// The queries of many Events that need no Unimplemented Fields, such as the
/// grid's, read [`EVENT_FIELDS`] alone, so that they parse no tree.
fn read_event_content(row: &Row, first: usize) -> std::result::Result<EntryVersionContent, String> {
    Ok(EntryVersionContent {
        fields: read_event_fields(row, first)?,
        unimplemented: read_field(row, first + EVENT_FIELDS_COUNT)?,
    })
}

/// A tree of Unimplemented Fields reads in its canonical form, as every
/// Entry Version is stored with it.
impl FromSql for UnimplementedFields {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, |text| {
            let tree: Self = serde_json::from_str(text).ok()?;
            (tree.canonical() == text).then_some(tree)
        })
    }
}

/// The value in column `index` of `row`, or the column's name if it
/// doesn't read as `T`.
fn read_field<T: FromSql>(row: &Row, index: usize) -> std::result::Result<T, String> {
    read_column(row, index).map_err(|_| column_name(row, index).to_owned())
}

/// The value in column `index` of `row`: the one direct read of a column,
/// which `core/clippy.toml` refuses everywhere else. A stored value is read
/// through [`stored`] (or [`read_event_content`]), a row's own ID through
/// [`row_id`], a value SQL computes through [`computed`].
fn read_column<T: FromSql>(row: &Row, index: usize) -> rusqlite::Result<T> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one direct read, which every reader goes through"
    )]
    row.get(index)
}

/// Every Entry Version, current or not, read as every Event is
/// ([`read_event_content`]), for the Store Check: its row ID, and its
/// content or the first field that doesn't read.
pub(in crate::store) fn entry_versions(
    sql: &rusqlite::Connection,
) -> Result<Vec<(i64, std::result::Result<EntryVersionContent, String>)>> {
    let mut statement = sql.prepare(&format!(
        "SELECT id, {EVENT_FIELDS}, unimplemented FROM entry_version"
    ))?;
    let versions = statement
        .query_map([], |row| Ok((row_id(row, 0)?, read_event_content(row, 1))))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(versions)
}

/// (new term) `derived_utc_instants` as `instants`, joined to the
/// current Entry Version they were derived from as `version`, by an inner
/// join: the readers of the instants start from them.
const INSTANTS_OF_THE_CURRENT_VERSION: &str = "derived_utc_instants AS instants \
     JOIN current_entry_version AS version \
       ON version.event_entry = instants.event_entry AND version.id = instants.entry_version";

/// An Entry Version's row ID and its content.
type RowContent = (i64, EntryVersionContent);

/// (new term) An Event Entry's derived UTC instants as
/// [`current_instants`] reads them, beside the current Entry Version they
/// were derived from.
pub(in crate::store) struct CurrentInstants {
    pub(in crate::store) event_entry: EventEntryId,
    /// `start_utc` and `end_utc`.
    pub(in crate::store) instants: (i64, i64),
    pub(in crate::store) version: EntryVersionId,
    /// The version's fields, or the first that doesn't read.
    pub(in crate::store) fields: std::result::Result<EventFields, String>,
}

/// An Event Entry's ID, its current Entry Version's fields and its derived
/// instants (`start_utc`, `end_utc`), for the open's recompute.
pub(crate) type EventInstants = (EventEntryId, EventFields, (i64, i64));

/// Every Event Entry's derived instants with its current Entry Version's
/// fields, read as every Event is ([`read_event_fields`]): the one reader
/// of the instants beside the fields. It leaves out an open Version Span
/// without them, and instants of another Entry Version, which the Store
/// Check's `instants_of_the_open_version_span` reports. The Store Check
/// skips one whose fields don't read, as [`entry_versions`] reports it;
/// the open's recompute stops FreeCal on it
/// ([`Store::current_event_instants`]).
pub(in crate::store) fn current_instants(
    sql: &rusqlite::Connection,
) -> Result<Vec<CurrentInstants>> {
    let mut statement = sql.prepare(&format!(
        "SELECT version.id, version.event_entry, instants.start_utc, instants.end_utc, {} \
         FROM {INSTANTS_OF_THE_CURRENT_VERSION} \
         ORDER BY instants.event_entry",
        event_fields_of("version")
    ))?;
    let versions = statement
        .query_map([], |row| {
            let version = StoredRow::of("entry_version", row_id(row, 0)?);
            let event_entry: i64 = stored(row, 1, version);
            let at = StoredRow::of("derived_utc_instants", event_entry);
            let instants = (stored(row, 2, at), stored(row, 3, at));
            Ok(CurrentInstants {
                event_entry: EventEntryId(event_entry),
                instants,
                version: EntryVersionId(version.id),
                fields: read_event_fields(row, 4),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(versions)
}

/// The current Entry Versions by Calendar and UID in their order: each
/// with its row ID and content. A UID one of whose versions has a field that
/// doesn't read is left out whole, as [`entry_versions`] gives that one to the
/// Store Check and the others read alone in another form (ADR 0022); a
/// Calendar or UID that doesn't read stops FreeCal ([`stored`]).
pub(in crate::store) fn current_entry_versions_by_uid(
    sql: &rusqlite::Connection,
) -> Result<Vec<(String, Vec<RowContent>)>> {
    let mut statement = sql.prepare(&format!(
        "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM current_entry_version \
         ORDER BY calendar_id, uid, id"
    ))?;
    let rows = statement.query_map([], |row| {
        let at = EventRows::read(row, 0)?;
        let key = calendar_and_uid(row, 2, at.event_entry.id);
        Ok((key, at.version.id, read_event_content(row, 4)))
    })?;
    // Each UID with its versions, and whether all of them read.
    let mut by_uid: Vec<((CalendarId, String), Vec<RowContent>, bool)> = Vec::new();
    for row in rows {
        let (key, id, content) = row?;
        if by_uid.last().is_none_or(|(last, _, _)| *last != key) {
            by_uid.push((key, Vec::new(), true));
        }
        let (_, versions, all_read) = by_uid.last_mut().expect("pushed above");
        match content {
            Ok(content) => versions.push((id, content)),
            // No failure here: the Store Check reports it through
            // `entry_versions`.
            Err(_) => *all_read = false,
        }
    }
    Ok(by_uid
        .into_iter()
        .filter(|(_, _, all_read)| *all_read)
        .map(|((_, uid), versions, _)| (uid, versions))
        .collect())
}

/// The one `app_state` row.
const APP_STATE: StoredRow = StoredRow::of("app_state", 1);

/// Stops FreeCal on the stored value `field` of the row `at` that doesn't
/// read: a Local Store Malfunction, a bug or a hand-made change, from which
/// FreeCal sends and writes nothing more (ADR 0021, case 1). The shell's
/// panic hook writes the Log line and ends the process; the open Database
/// Transaction is rolled back.
pub(crate) fn malfunction(at: StoredRow, field: &str) -> ! {
    panic!("{}", malfunction_line(at, field))
}

/// The panic's message for [`malfunction`]: the IDs and the field, no Event
/// content. The panic hook passes it through `logged()` (`panic_line`).
fn malfunction_line(at: StoredRow, field: &str) -> String {
    let calendar = at
        .calendar_id
        .map(|id| format!(" in Calendar {id}"))
        .unwrap_or_default();
    format!(
        "Local Store Malfunction: the field {} of {} {}{} doesn't read",
        field, at.table, at.id, calendar,
    )
}

/// The columns every query of Events starts with, read by [`uid_event`].
const UID_EVENT: &str = "id, event_entry, calendar_id, uid";

/// (new term, code only) The Entry Versions the Unconfirmed Sent Changes
/// name, with their Event Entries' columns, as a query to read from.
const SENT_ENTRY_VERSIONS: &str = "(SELECT entry_version.*, calendar_id, uid \
     FROM unconfirmed_sent_change \
     JOIN event_entry ON event_entry.id = unconfirmed_sent_change.event_entry \
     JOIN entry_version ON entry_version.id = unconfirmed_sent_change.entry_version)";

/// (new term, code only) The Entry Versions with the server's Current-Version
/// Mark, with their Event Entries' columns, as a query to read from.
const SERVER_ENTRY_VERSIONS: &str = "(SELECT entry_version.*, calendar_id, uid FROM event_entry \
     JOIN entry_version ON entry_version.id = event_entry.server_version)";

/// Every Version Span, open and ended, with its own row ID as `rowid`, its
/// `begin` and `end`, and its Entry Version's columns and Event Entry's
/// Calendar and UID as if they were its own (ADR 0023, "Event Entries, Entry
/// Versions and Version Spans"): the one shape the readers of the past
/// (Undo, redo, An Event's History) read. An Entry Version an Incoming Sync
/// took in without making it the user's has no Version Span, so they don't
/// see it.
const VERSION_SPANS: &str = "(SELECT entry_version.*, calendar_id, uid, \
       span.rowid AS rowid, span.\"begin\", span.\"end\" \
     FROM entry_version_span AS span \
     JOIN entry_version ON entry_version.id = span.entry_version \
       AND entry_version.event_entry = span.event_entry \
     JOIN event_entry ON event_entry.id = span.event_entry)";

/// An Event read as [`UID_EVENT`], then [`EVENT_FIELDS`] and
/// `unimplemented`: the one reader of an Event's whole Entry Version
/// Content with its IDs, Calendar and UID.
fn uid_event(row: &Row) -> rusqlite::Result<UidEvent> {
    let at = EventRows::read(row, 0)?;
    let (calendar_id, uid) = calendar_and_uid(row, 2, at.event_entry.id);
    Ok(UidEvent {
        id: EntryVersionId(at.version.id),
        event_entry: EventEntryId(at.event_entry.id),
        calendar_id,
        uid,
        content: event_content(row, 4, at.in_calendar(calendar_id.0).version),
    })
}

/// The Calendar in column `first` and the UID in the next, of the Event
/// Entry `event_entry`: the Calendar first, so that a UID that doesn't read is
/// reported with it ([`stored`]).
fn calendar_and_uid(row: &Row, first: usize, event_entry: i64) -> (CalendarId, String) {
    let calendar_id = stored(row, first, StoredRow::of("event_entry", event_entry));
    let at = StoredRow::in_calendar("event_entry", event_entry, calendar_id);
    (CalendarId(calendar_id), stored(row, first + 1, at))
}

/// A Snapshot as Ctrl+Z and redo read it when they scan the line (ADR 0020,
/// "Ctrl+Z and redo scan the line"): its place in the line, when it was
/// made, its origin and, for an Undo or a redo, the Snapshot it takes back,
/// none once that one is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoredSnapshot {
    pub id: SnapshotId,
    pub made_at: DateTime<Utc>,
    pub origin: SnapshotOrigin,
    pub undoes: Option<SnapshotId>,
}

/// The Snapshots a Version Span read from [`VERSION_SPANS`] begins and
/// ends with, `[begin, end]`, from its `rowid` in column `column` and its
/// `begin` and `end` in the next two, in the Calendar `calendar_id`.
fn span_snapshots(
    row: &Row,
    column: usize,
    calendar_id: CalendarId,
) -> rusqlite::Result<[Option<SnapshotId>; 2]> {
    let at = StoredRow::in_calendar("entry_version_span", row_id(row, column)?, calendar_id.0);
    Ok([column + 1, column + 2]
        .map(|at_column| stored::<Option<i64>>(row, at_column, at).map(SnapshotId)))
}

/// The columns of a Snapshot, read by [`stored_snapshot`].
const SNAPSHOT: &str = "id, made_at, origin, user_action, undoes";

/// A Snapshot read as [`SNAPSHOT`]. One whose origin doesn't read as
/// FreeCal stores it is a Local Store Malfunction ([`malfunction`]).
fn stored_snapshot(row: &Row) -> rusqlite::Result<StoredSnapshot> {
    let id = row_id(row, 0)?;
    let at = StoredRow::of("snapshot", id);
    let origin: String = stored(row, 2, at);
    let action: Option<String> = stored(row, 3, at);
    let undoes: Option<i64> = stored(row, 4, at);
    Ok(StoredSnapshot {
        id: SnapshotId(id),
        made_at: stored_instant(row, 1, at).unwrap_or_else(|| malfunction(at, "made_at")),
        origin: SnapshotOrigin::read_stored(&origin, action.as_deref())
            .unwrap_or_else(|| malfunction(at, "origin")),
        undoes: undoes.map(SnapshotId),
    })
}

/// (new term) A Version Span as the readers of the past read it: its Entry
/// Version with the Snapshots it began and ended with; none for `begin`
/// where its Snapshot was dropped, none for `end` while it is open.
pub(crate) struct StoredVersionSpan {
    pub begin: Option<StoredSnapshot>,
    pub end: Option<StoredSnapshot>,
    pub version: UidEvent,
}

impl Store {
    /// Every Snapshot, in the line's order. One whose origin doesn't read
    /// as FreeCal stores it is a Local Store Malfunction ([`malfunction`]).
    pub(crate) fn snapshots(&self) -> Result<Vec<StoredSnapshot>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {SNAPSHOT} FROM snapshot ORDER BY id"))?;
        let snapshots = stmt
            .query_map([], stored_snapshot)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(snapshots)
    }

    /// The Version Spans of the Event Entry `id`, in the order of their
    /// `begin`, as an Event's History reads them. A Snapshot that was
    /// dropped leaves `begin` empty (ADR 0023, "Keeping and dropping"); that
    /// Version Span comes first, as it began before every Snapshot kept.
    pub(crate) fn version_spans_of(&self, id: EventEntryId) -> Result<Vec<StoredVersionSpan>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {SNAPSHOT} FROM snapshot WHERE id IN \
             (SELECT \"begin\" FROM entry_version_span WHERE event_entry = ?1 \
              UNION SELECT \"end\" FROM entry_version_span WHERE event_entry = ?1)"
        ))?;
        let snapshots: HashMap<SnapshotId, StoredSnapshot> = stmt
            .query_map([id.0], |row| {
                stored_snapshot(row).map(|snapshot| (snapshot.id, snapshot))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented, rowid, \"begin\", \"end\" \
             FROM {VERSION_SPANS} \
             WHERE event_entry = ?1 ORDER BY \"begin\""
        ))?;
        let spans = stmt
            .query_map([id.0], |row| {
                let version = uid_event(row)?;
                let rowid = row.as_ref().column_index("rowid")?;
                let [begin, end] = span_snapshots(row, rowid, version.calendar_id)?;
                // No failure: the query read each Snapshot `begin` and `end`
                // name, and their foreign keys keep them.
                let snapshot = |id: Option<SnapshotId>| id.map(|id| snapshots[&id]);
                Ok(StoredVersionSpan {
                    begin: snapshot(begin),
                    end: snapshot(end),
                    version,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(spans)
    }

    /// The Calendars and UIDs of the Events the Snapshot `snapshot`
    /// changed: those of the Version Spans it ended or began.
    pub(crate) fn snapshot_uids(&self, snapshot: SnapshotId) -> Result<Vec<(CalendarId, String)>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT calendar_id, uid, min(event_entry) FROM {VERSION_SPANS} \
             WHERE \"begin\" = ?1 OR \"end\" = ?1 \
             GROUP BY calendar_id, uid ORDER BY calendar_id, uid"
        ))?;
        let uids = stmt
            .query_map([snapshot.0], |row| {
                let event_entry = computed(row, 2)?;
                Ok(calendar_and_uid(row, 0, event_entry))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Snapshots after `snapshot` that began or ended a Version Span of
    /// the UID `uid` in the Calendar `calendar_id`, in the line's order.
    pub(crate) fn uid_snapshots_after(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Vec<SnapshotId>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT rowid, \"begin\", \"end\" FROM {VERSION_SPANS} \
             WHERE calendar_id = ?1 AND uid = ?2 \
               AND (\"begin\" > ?3 OR \"end\" > ?3)"
        ))?;
        let mut snapshots = BTreeSet::new();
        let rows = stmt.query_map(rusqlite::params![calendar_id.0, uid, snapshot.0], |row| {
            span_snapshots(row, 0, calendar_id)
        })?;
        for row in rows {
            snapshots.extend(row?.into_iter().flatten().filter(|id| *id > snapshot));
        }
        Ok(snapshots.into_iter().collect())
    }

    /// The Entry Versions of the UID `uid` in the Calendar `calendar_id`
    /// that were current just before the Snapshot `snapshot`, and those
    /// current just after it: those of the Version Spans open then.
    /// Snapshots are numbered in the line's order; a Version Span whose
    /// Snapshot was dropped, `begin` empty, began before every Snapshot kept
    /// (ADR 0023, "Keeping and dropping").
    pub(crate) fn uid_around_snapshot(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<(Vec<UidEvent>, Vec<UidEvent>)> {
        const OPEN_BEFORE: &str =
            "(\"begin\" IS NULL OR \"begin\" < ?3) AND (\"end\" IS NULL OR \"end\" >= ?3)";
        Ok((
            self.uid_versions_where(calendar_id, uid, snapshot, OPEN_BEFORE)?,
            self.uid_versions_where(calendar_id, uid, snapshot, OPEN_AT)?,
        ))
    }

    /// The Entry Versions of the UID `uid` in the Calendar
    /// `calendar_id`, in the order they were written, whose Version Spans
    /// meet `condition`, SQL that names the Snapshot `snapshot` as `?3`.
    fn uid_versions_where(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
        condition: &str,
    ) -> Result<Vec<UidEvent>> {
        // Prepared once, as every change handed a read runs it.
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM {VERSION_SPANS} \
             WHERE calendar_id = ?1 AND uid = ?2 AND {condition} ORDER BY id"
        ))?;
        let versions = stmt
            .query_map(params![calendar_id.0, uid, snapshot.0], uid_event)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(versions)
    }

    pub fn list_accounts(&self) -> Result<Vec<Account>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, provider, url, username FROM account ORDER BY id")?;
        let accounts = stmt
            .query_map([], |row| {
                let id = row_id(row, 0)?;
                let at = StoredRow::of("account", id);
                let provider = stored(row, 1, at);
                // A server Account always has its server; one stored
                // without doesn't read.
                let server = match provider {
                    Provider::Local => None,
                    Provider::CalDav => Some(ServerLogin {
                        url: stored(row, 2, at),
                        username: stored(row, 3, at),
                    }),
                };
                Ok(Account {
                    id: AccountId(id),
                    provider,
                    server,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(accounts)
    }

    /// The key of the server Account `id`'s password in the keyring; none
    /// for the Local Account. A server Account always has one, so one
    /// stored without stops FreeCal.
    pub fn account_keyring_key(&self, id: AccountId) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT provider, keyring_key FROM account WHERE id = ?1",
                [id.0],
                |row| {
                    let at = StoredRow::of("account", id.0);
                    Ok(match stored(row, 0, at) {
                        Provider::Local => None,
                        Provider::CalDav => Some(stored::<String>(row, 1, at)),
                    })
                },
            )
            .optional()?
            .ok_or(CoreError::AccountNotFound(id))
    }

    pub fn find_account(&self, id: AccountId) -> Result<Option<Account>> {
        Ok(self
            .list_accounts()?
            .into_iter()
            .find(|account| account.id == id))
    }

    pub fn list_calendars(&self) -> Result<Vec<Calendar>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, name, colour, shown, read_only, server_read_only \
             FROM calendar ORDER BY id",
        )?;
        let calendars = stmt
            .query_map([], |row| {
                let id = row_id(row, 0)?;
                let at = StoredRow::calendar(id);
                let server_read_only = stored(row, 6, at);
                Ok(Calendar {
                    id: CalendarId(id),
                    account_id: AccountId(stored(row, 1, at)),
                    name: stored(row, 2, at),
                    colour: stored(row, 3, at),
                    shown: stored(row, 4, at),
                    read_only: ReadOnly::calendar(stored(row, 5, at), server_read_only)
                        .calendar_read_only(),
                    server_read_only,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(calendars)
    }

    /// Where an Account's Calendars live on its server; none for the Local
    /// Account.
    pub fn calendar_urls(&self, account_id: AccountId) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, url FROM calendar WHERE account_id = ?1 AND url IS NOT NULL")?;
        let urls = stmt
            .query_map([account_id.0], |row| {
                Ok(stored(row, 1, StoredRow::calendar(row_id(row, 0)?)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(urls)
    }

    /// Each Calendar of a server Account.
    pub fn server_calendars(&self, account_id: AccountId) -> Result<Vec<CalendarId>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM calendar \
             WHERE account_id = ?1 AND url IS NOT NULL ORDER BY id",
        )?;
        let calendars = stmt
            .query_map([account_id.0], |row| Ok(CalendarId(row_id(row, 0)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(calendars)
    }

    /// (new term, code only) The server Calendar `id` with its address on the
    /// server, its sync token and whether it has finished a sync. None where
    /// it was removed.
    pub(crate) fn calendar_to_sync(&self, id: CalendarId) -> Result<Option<CalendarToSync>> {
        let calendar = (self.conn)
            .prepare_cached(
                "SELECT id, url, sync_token, last_synced_at IS NOT NULL FROM calendar \
                 WHERE id = ?1 AND url IS NOT NULL",
            )?
            .query_row([id.0], |row| {
                let id = row_id(row, 0)?;
                let at = StoredRow::calendar(id);
                Ok(CalendarToSync {
                    id: CalendarId(id),
                    url: stored(row, 1, at),
                    sync_token: stored(row, 2, at),
                    has_synced: computed(row, 3)?,
                })
            })
            .optional()?;
        Ok(calendar)
    }

    /// The Server Calendar State of each server Account's Calendar, in the
    /// order they were added.
    pub fn server_calendar_states(&self) -> Result<Vec<ServerCalendarState>> {
        let mut stmt = self.conn.prepare(
            "SELECT calendar.id, calendar.last_sync_at, calendar.last_sync_outcome, \
                 calendar.last_synced_at, calendar.account_id, \
                 coalesce(unsent.changes, 0) \
             FROM calendar JOIN account ON account.id = calendar.account_id \
             LEFT JOIN (SELECT calendar_id, COUNT(*) AS changes FROM unsent_event_entry \
                 GROUP BY calendar_id) AS unsent ON unsent.calendar_id = calendar.id \
             WHERE account.provider != 'local' ORDER BY calendar.id",
        )?;
        let states = stmt
            .query_map([], |row| {
                let id = row_id(row, 0)?;
                let at = StoredRow::calendar(id);
                Ok(ServerCalendarState {
                    calendar_id: CalendarId(id),
                    account_id: AccountId(stored(row, 4, at)),
                    record: sync_record(row, at),
                    unsent_changes: computed(row, 5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(states)
    }

    /// Each server Account with its Sync Record, in the order they were
    /// added.
    pub fn account_sync_records(&self) -> Result<Vec<(AccountId, SyncRecord)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, last_sync_at, last_sync_outcome, last_synced_at FROM account \
             WHERE provider != 'local' ORDER BY id",
        )?;
        let records = stmt
            .query_map([], |row| {
                let id = row_id(row, 0)?;
                Ok((
                    AccountId(id),
                    sync_record(row, StoredRow::of("account", id)),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(records)
    }

    /// Whether the Events of the UID `uid` in a Calendar have guests: a
    /// CalDAV Server Object holds them, and the Unimplemented Fields of one
    /// name an attendee other than the user (see [`guests`]). Its Account
    /// is a CalDAV Account, which always has Own Addresses: one stored
    /// without doesn't read.
    pub fn has_guests(&self, calendar_id: CalendarId, uid: &str) -> Result<bool> {
        // Prepared once, as the grid asks for every UID it shows.
        let mut stmt = self.conn.prepare_cached(HAS_GUESTS_SQL)?;
        let mut rows = stmt.query(params![calendar_id.0, uid])?;
        while let Some(row) = rows.next()? {
            let account = StoredRow::of("account", row_id(row, 0)?);
            let Addresses(own) = stored(row, 1, account);
            let at = StoredRow::in_calendar("entry_version", row_id(row, 2)?, calendar_id.0);
            let unimplemented: UnimplementedFields = stored(row, 3, at);
            if guests::has_guests(&unimplemented, &own) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What decides whether the Calendar `id`'s Events may be edited, from
    /// its stored user mark and Server read-only.
    pub fn read_only(&self, id: CalendarId) -> Result<ReadOnly> {
        self.conn
            .prepare_cached("SELECT read_only, server_read_only FROM calendar WHERE id = ?1")?
            .query_row([id.0], |row| {
                let at = StoredRow::calendar(id.0);
                Ok(ReadOnly::calendar(stored(row, 0, at), stored(row, 1, at)))
            })
            .optional()?
            .ok_or(CoreError::CalendarNotFound(id))
    }

    pub fn find_calendar(&self, id: CalendarId) -> Result<Calendar> {
        self.list_calendars()?
            .into_iter()
            .find(|calendar| calendar.id == id)
            .ok_or(CoreError::CalendarNotFound(id))
    }

    /// The Provider of the Account the Calendar `id` belongs to.
    pub(crate) fn provider_of(&self, id: CalendarId) -> Result<Provider> {
        // Prepared once, as every Event added to a Calendar asks for it.
        self.conn
            .prepare_cached(
                "SELECT account.id, provider FROM calendar \
                 JOIN account ON account.id = calendar.account_id WHERE calendar.id = ?1",
            )?
            .query_row([id.0], |row| {
                Ok(stored(row, 1, StoredRow::of("account", row_id(row, 0)?)))
            })
            .optional()?
            .ok_or(CoreError::CalendarNotFound(id))
    }

    /// Every Event of the Calendar `calendar_id` with the UID `uid`,
    /// Exceptions too, in the order they were added.
    pub fn events_with_uid(&self, calendar_id: CalendarId, uid: &str) -> Result<Vec<UidEvent>> {
        // Prepared once, as an Undo reads each UID it changes.
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM current_entry_version \
             WHERE calendar_id = ?1 AND uid = ?2 ORDER BY id"
        ))?;
        let events = stmt
            .query_map(params![calendar_id.0, uid], uid_event)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(events)
    }

    /// (new term, code only) The Entry Versions of the UID `uid` in the
    /// Calendar `calendar_id` with the server's Current-Version Mark:
    /// what the server held when FreeCal last read from it or wrote to it, as
    /// the version read, the one sent, or the user's with the same content.
    /// Also of an Event the user deleted or changed since. In the order of
    /// their Event Entries.
    pub(crate) fn versions_with_server_mark(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Vec<UidEvent>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM {SERVER_ENTRY_VERSIONS} \
             WHERE calendar_id = ?1 AND uid = ?2 ORDER BY event_entry"
        ))?;
        let versions = stmt
            .query_map(params![calendar_id.0, uid], uid_event)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(versions)
    }

    /// The Unconfirmed Sent Change of the UID `uid` in the Calendar
    /// `calendar_id`: the Entry Versions sent, in the order of their Event
    /// Entries, an empty list where its deletion was; none where the UID has
    /// no such record.
    pub(crate) fn unconfirmed_sent_change(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Option<Vec<UidEvent>>> {
        let sent: bool = (self.conn)
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM unconfirmed_sent_change \
                   JOIN event_entry ON event_entry.id = unconfirmed_sent_change.event_entry \
                 WHERE calendar_id = ?1 AND uid = ?2)",
            )?
            .query_row(params![calendar_id.0, uid], |row| computed(row, 0))?;
        if !sent {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM {SENT_ENTRY_VERSIONS} \
             WHERE calendar_id = ?1 AND uid = ?2 ORDER BY event_entry"
        ))?;
        let versions = stmt
            .query_map(params![calendar_id.0, uid], uid_event)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(versions))
    }

    /// Whether a Calendar has an Unconfirmed Sent Change.
    pub(crate) fn has_unconfirmed_sent_changes(&self, calendar_id: CalendarId) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM unconfirmed_sent_change \
               JOIN event_entry ON event_entry.id = unconfirmed_sent_change.event_entry \
             WHERE calendar_id = ?1)",
            [calendar_id.0],
            |row| computed(row, 0),
        )?)
    }

    /// The UIDs of a Calendar's Events.
    pub fn event_uids(&self, calendar_id: CalendarId) -> Result<HashSet<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, event_entry, uid FROM current_entry_version WHERE calendar_id = ?1",
        )?;
        let uids = stmt
            .query_map([calendar_id.0], |row| {
                let at = EventRows::read(row, 0)?.in_calendar(calendar_id.0);
                Ok(stored(row, 2, at.event_entry))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Pinned Zone of each UID of a Calendar whose Events have one: of
    /// the Event that isn't an Exception if it is pinned, otherwise of the
    /// first pinned Exception by ID.
    pub fn pinned_zones(&self, calendar_id: CalendarId) -> Result<HashMap<String, Tz>> {
        self.pinned_zones_in(calendar_id, "current_entry_version")
    }

    /// (new term, code only) As [`Store::pinned_zones`], of the Entry Versions
    /// the Calendar's Unconfirmed Sent Changes name: the zone the floating
    /// times the server may have taken were pinned to, also where the user has
    /// deleted the Event since or given it times with a zone.
    pub(crate) fn sent_pinned_zones(&self, calendar_id: CalendarId) -> Result<HashMap<String, Tz>> {
        self.pinned_zones_in(calendar_id, SENT_ENTRY_VERSIONS)
    }

    /// (new term, code only) As [`Store::pinned_zones`], of the Entry Versions
    /// with the server's mark: the zone the floating times the server had last
    /// were pinned to, also where the user has deleted the Event since or given
    /// it times with a zone.
    pub(crate) fn server_pinned_zones(
        &self,
        calendar_id: CalendarId,
    ) -> Result<HashMap<String, Tz>> {
        self.pinned_zones_in(calendar_id, SERVER_ENTRY_VERSIONS)
    }

    /// The Pinned Zone of each UID of a Calendar that has one in the Entry
    /// Versions `versions`, a view or a query in parentheses.
    /// Each pinned Event's Pinned Zone is [`EventFields::pinned_zone`] of
    /// its fields, read as every Event's are ([`event_fields`]); the flag
    /// alone picks the rows, since the table's check keeps it readable.
    fn pinned_zones_in(
        &self,
        calendar_id: CalendarId,
        versions: &str,
    ) -> Result<HashMap<String, Tz>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, event_entry, uid, {EVENT_FIELDS} FROM {versions} \
             WHERE calendar_id = ?1 AND zone_pinned \
             ORDER BY recurrence_id IS NOT NULL, id"
        ))?;
        let mut rows = stmt.query([calendar_id.0])?;
        let mut zones = HashMap::new();
        while let Some(row) = rows.next()? {
            let at = EventRows::read(row, 0)?.in_calendar(calendar_id.0);
            let uid: String = stored(row, 2, at.event_entry);
            if let Some(zone) = event_fields(row, 3, at.version).pinned_zone() {
                zones.entry(uid).or_insert(zone);
            }
        }
        Ok(zones)
    }

    /// The Events of shown Calendars that overlap `range`, found by their
    /// derived UTC instants alone, which for a Recurring Event span all its
    /// Occurrences, with whether they have guests. An Event of no length
    /// counts when it starts inside the range (see
    /// [`StoredRange::overlaps`]). In no order: each one's `write_order`
    /// gives the order their Entry Versions were written.
    pub fn shown_events_in(&self, range: &StoredRange) -> Result<Vec<RangeEvent>> {
        let mut stmt = self.conn.prepare(&shown_events_sql())?;
        let mut events = stmt
            .query_map(
                params![
                    range.from_day_seconds,
                    range.to_day_seconds,
                    range.from_instant,
                    range.to_instant
                ],
                |row| {
                    let rows = EventRows::read(row, 0)?;
                    let event_entry = rows.event_entry.id;
                    let (calendar_id, uid) = calendar_and_uid(row, 2, event_entry);
                    let at =
                        StoredRow::in_calendar("derived_utc_instants", event_entry, calendar_id.0);
                    Ok(RangeEvent {
                        write_order: WriteOrder(EntryVersionId(rows.version.id)),
                        event_entry: EventEntryId(event_entry),
                        start_utc: stored(row, 4, at),
                        // Read below, by UID.
                        has_guests: false,
                        calendar_id,
                        uid,
                        fields: event_fields(row, 5, rows.in_calendar(calendar_id.0).version),
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Once per UID, which a Recurring Event shares with its Exceptions.
        let mut asked: HashMap<(CalendarId, String), bool> = HashMap::new();
        for event in &mut events {
            event.has_guests = match asked.entry((event.calendar_id, event.uid.clone())) {
                Entry::Occupied(asked) => *asked.get(),
                Entry::Vacant(ask) => *ask.insert(self.has_guests(event.calendar_id, &event.uid)?),
            };
        }
        Ok(events)
    }

    pub fn last_used_view(&self) -> Result<View> {
        Ok(self
            .conn
            .query_row("SELECT view FROM app_state", [], |row| {
                Ok(stored(row, 0, APP_STATE))
            })?)
    }

    pub fn sidebar(&self) -> Result<SidebarState> {
        let (shown, width) = self.conn.query_row(
            "SELECT sidebar_shown, sidebar_width FROM app_state",
            [],
            |row| Ok((stored(row, 0, APP_STATE), stored(row, 1, APP_STATE))),
        )?;
        Ok(sidebar_state(shown, width))
    }

    pub fn settings(&self) -> Result<Settings> {
        Ok(self.conn.query_row(
            "SELECT appearance, run_in_background, start_at_login FROM app_state",
            [],
            |row| {
                let (Switch(run_in_background), Switch(start_at_login)) =
                    (stored(row, 1, APP_STATE), stored(row, 2, APP_STATE));
                Ok(Settings {
                    appearance: stored(row, 0, APP_STATE),
                    run_in_background,
                    start_at_login,
                })
            },
        )?)
    }

    /// The Event Entry that isn't an Exception of the UID `uid` in a
    /// Calendar, with a current Entry Version or deleted; none when there is
    /// none.
    pub(crate) fn event_entry_not_exception(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Option<EventEntryId>> {
        // Prepared once, as each write of the Snapshot Writer reads it.
        Ok(self
            .conn
            .prepare_cached(
                "SELECT id FROM event_entry \
                 WHERE calendar_id = ?1 AND uid = ?2 AND NOT is_exception",
            )?
            .query_row(params![calendar_id.0, uid], |row| {
                Ok(EventEntryId(row_id(row, 0)?))
            })
            .optional()?)
    }

    /// The Snapshot that made the current Event of the Event Entry `id` as
    /// it is now: the `begin` of its open Version Span, none where that
    /// Snapshot was dropped (ADR 0023, "Keeping and dropping"). An Event
    /// Entry without a current Event is an error, as its caller read the
    /// Event first.
    pub(crate) fn made_by(&self, id: EventEntryId) -> Result<Option<SnapshotId>> {
        Ok(self
            .conn
            .prepare_cached(&format!(
                "SELECT rowid, \"begin\", \"end\", calendar_id FROM {VERSION_SPANS} \
                 WHERE event_entry = ?1 AND \"end\" IS NULL"
            ))?
            .query_row([id.0], |row| {
                let calendar_id = CalendarId(stored(row, 3, StoredRow::of("event_entry", id.0)));
                let [begin, _] = span_snapshots(row, 0, calendar_id)?;
                Ok(begin)
            })?)
    }

    /// The current Entry Version of the Event Entry `id`; none for one
    /// deleted, or when there is no Event Entry `id`.
    pub(crate) fn current_version_of(&self, id: EventEntryId) -> Result<Option<UidEvent>> {
        Ok(self
            .conn
            .prepare_cached(&current_version_of_sql())?
            .query_row([id.0], uid_event)
            .optional()?)
    }

    /// The Snapshot a read is made at (`GLOSSARY.md`, "Snapshot"): the
    /// newest ever made, which in a Database Transaction stays so while it
    /// lasts, kept or dropped since, as the newest kept may have gone with
    /// the drop or with a removed Calendar; 0 before the first
    /// ([`SnapshotId`]). SQLite's record of the last ID `AUTOINCREMENT` gave
    /// out tells it, which no delete lowers.
    pub(crate) fn read_snapshot(&self) -> Result<SnapshotId> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)",
            )?
            .query_row([], |row| computed(row, 0).map(SnapshotId))?)
    }

    /// The History Horizon (`GLOSSARY.md`), 0 before the first drop: the
    /// place before the first Snapshot, the oldest a read can name.
    fn history_horizon(&self) -> Result<SnapshotId> {
        const ROW: StoredRow = StoredRow::of("history_horizon", 1);
        let horizon = self
            .conn
            .prepare_cached("SELECT snapshot FROM history_horizon")?
            .query_row([], |row| Ok(SnapshotId(stored(row, 0, ROW))))
            .optional()?;
        Ok(horizon.unwrap_or(SnapshotId(0)))
    }

    /// Every Event of the Calendar `calendar_id` with the UID `uid` as it
    /// was at the Snapshot `snapshot`, Exceptions too, in the order their
    /// Entry Versions were written: the Entry Version of each Event Entry
    /// whose Version Span began at or before it, an empty `begin` before
    /// the oldest Snapshot kept, and hadn't ended by it. None for a
    /// Snapshot they can't be told at: newer than the newest ever made, as
    /// `snapshot` comes from the window, untrusted, or older than the
    /// History Horizon, since the Version Spans that ended with a dropped
    /// Snapshot are gone (ADR 0023, "Keeping and dropping"). One at or after
    /// it is told even where its own Snapshot is dropped: what the drop took
    /// had ended by then.
    pub(crate) fn events_with_uid_at(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Option<Vec<UidEvent>>> {
        if snapshot > self.read_snapshot()? || snapshot < self.history_horizon()? {
            return Ok(None);
        }
        self.uid_versions_where(calendar_id, uid, snapshot, OPEN_AT)
            .map(Some)
    }

    /// The Calendar and UID of the Event Entry `id`, with a current Entry
    /// Version or deleted; none when there is none.
    pub(crate) fn calendar_and_uid_of(
        &self,
        id: EventEntryId,
    ) -> Result<Option<(CalendarId, String)>> {
        Ok(self
            .conn
            .prepare_cached("SELECT calendar_id, uid FROM event_entry WHERE id = ?1")?
            .query_row([id.0], |row| Ok(calendar_and_uid(row, 0, id.0)))
            .optional()?)
    }

    /// (new term, code only) The UIDs of a Calendar with something to send,
    /// each once, in the order of their first differing Event Entries: the
    /// Event Entries whose two Current-Version Marks differ (ADR 0019).
    pub(crate) fn uids_to_send(&self, calendar_id: CalendarId) -> Result<Vec<String>> {
        let uids = self
            .conn
            .prepare(
                "SELECT uid, MIN(id) FROM differing_event_entry \
                 WHERE calendar_id = ?1 GROUP BY uid ORDER BY MIN(id)",
            )?
            .query_map([calendar_id.0], |row| {
                let at = StoredRow::in_calendar("event_entry", computed(row, 1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// (new term, code only) Whether a Calendar has something to send: an
    /// Event Entry that differs between the two Current-Version Marks.
    pub(crate) fn has_something_to_send(&self, calendar_id: CalendarId) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM differing_event_entry WHERE calendar_id = ?1)",
            [calendar_id.0],
            |row| computed(row, 0),
        )?)
    }

    /// (new term, code only) How many Event Entries the server holds of a
    /// Calendar that an Outgoing Sync would change and delete there, but those
    /// whose last change on the user's side a Snapshot of the origin `approved`
    /// made, and how many the server holds in all. That Snapshot is the one
    /// the current Entry Version became current with, or for a deleted Event
    /// the one its last Version Span ended with; where it was dropped, the
    /// Event Entry counts.
    pub(crate) fn server_changes(
        &self,
        calendar_id: CalendarId,
        approved: SnapshotOrigin,
    ) -> Result<(ServerChanges, u32)> {
        let (origin, _) = approved.stored_as();
        let changes = self.conn.query_row(
            "SELECT COUNT(differing.entry_version), COUNT(*) - COUNT(differing.entry_version), \
                 (SELECT COUNT(*) FROM event_entry \
                   WHERE calendar_id = ?1 AND server_version IS NOT NULL) \
             FROM differing_event_entry AS differing \
             JOIN event_entry ON event_entry.id = differing.id \
             LEFT JOIN snapshot ON snapshot.id = CASE \
                 WHEN differing.entry_version IS NULL \
                 THEN (SELECT MAX(\"end\") FROM entry_version_span \
                       WHERE event_entry = differing.id) \
                 ELSE differing.\"begin\" END \
             WHERE differing.calendar_id = ?1 AND event_entry.server_version IS NOT NULL \
               AND snapshot.origin IS NOT ?2",
            params![calendar_id.0, origin],
            |row| {
                let changes = ServerChanges {
                    to_change: computed(row, 0)?,
                    to_delete: computed(row, 1)?,
                };
                Ok((changes, computed(row, 2)?))
            },
        )?;
        Ok(changes)
    }

    /// (new term, code only) The Event Entries of the UID `uid` in a Calendar
    /// that differ between the two Current-Version Marks, deleted ones too.
    pub(crate) fn differing_event_entries(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Vec<EventEntryId>> {
        let differing = self
            .conn
            .prepare_cached(
                "SELECT id FROM differing_event_entry \
                 WHERE calendar_id = ?1 AND uid = ?2 ORDER BY id",
            )?
            .query_map(params![calendar_id.0, uid], |row| {
                row_id(row, 0).map(EventEntryId)
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(differing)
    }

    /// The Unsent Changes of the current Events of the UID `uid` in a Calendar,
    /// those taken back after a send whose answer was lost too (the view
    /// `unsent_event_entry`), in the order of their Event Entries, each since
    /// the Snapshot its current Entry Version became current with, and with the
    /// UID's Send Failure, if any. One whose Snapshot was dropped counts since
    /// the oldest kept, which is later than the truth (until ticket 185
    /// decides). One of a deleted Event isn't among them, as no Event shows it.
    pub(crate) fn unsent_changes_of(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Vec<(EventEntryId, UnsentChange)>> {
        let waiting: Vec<(EventEntryId, DateTime<Utc>)> = self
            .conn
            .prepare_cached(
                "SELECT unsent.id, snapshot.id, snapshot.made_at \
                 FROM unsent_event_entry AS unsent LEFT JOIN snapshot \
                   ON snapshot.id = coalesce(unsent.\"begin\", (SELECT MIN(id) FROM snapshot)) \
                 WHERE unsent.calendar_id = ?1 AND unsent.uid = ?2 \
                   AND unsent.entry_version IS NOT NULL \
                 ORDER BY unsent.id",
            )?
            .query_map(params![calendar_id.0, uid], |row| {
                let at = StoredRow::of("snapshot", row_id(row, 1)?);
                let since =
                    stored_instant(row, 2, at).unwrap_or_else(|| malfunction(at, "made_at"));
                Ok((EventEntryId(row_id(row, 0)?), since))
            })?
            .collect::<rusqlite::Result<_>>()?;
        if waiting.is_empty() {
            return Ok(Vec::new());
        }
        let send_failure = self.send_failure(calendar_id, uid)?;
        Ok((waiting.into_iter())
            .map(|(event_entry, since)| {
                let unsent_change = UnsentChange {
                    since,
                    send_failure: send_failure.clone(),
                };
                (event_entry, unsent_change)
            })
            .collect())
    }

    /// (new term, code only) The Send Failure of the UID `uid` in a Calendar,
    /// none when no try failed for a reason of its own since the UID was last
    /// sent or last equalled what the server has.
    pub(crate) fn send_failure(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Option<SendFailure>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT send_failure, rowid FROM send_failure WHERE calendar_id = ?1 AND uid = ?2",
            )?
            .query_row(params![calendar_id.0, uid], |row| {
                let at = StoredRow::in_calendar("send_failure", row_id(row, 1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })
            .optional()?)
    }

    /// The Calendars of an Account.
    pub(crate) fn account_calendars(&self, id: AccountId) -> Result<Vec<CalendarId>> {
        let calendars = self
            .conn
            .prepare("SELECT id FROM calendar WHERE account_id = ?1")?
            .query_map([id.0], |row| row_id(row, 0).map(CalendarId))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(calendars)
    }

    /// The time zone rules the derived UTC instants were computed with.
    pub(crate) fn time_zone_rules(&self) -> Result<String> {
        Ok(self
            .conn
            .query_row("SELECT time_zone_rules FROM app_state", [], |row| {
                Ok(stored(row, 0, APP_STATE))
            })?)
    }

    /// Every Event Entry's derived instants with its current Entry
    /// Version's fields ([`current_instants`]); fields that don't read are
    /// a Local Store Malfunction, and FreeCal stops ([`malfunction`]).
    pub(crate) fn current_event_instants(&self) -> Result<Vec<EventInstants>> {
        Ok(current_instants(&self.conn)?
            .into_iter()
            .map(|current| {
                let at = StoredRow::of("entry_version", current.version.0);
                let fields = current
                    .fields
                    .unwrap_or_else(|field| malfunction(at, &field));
                (current.event_entry, fields, current.instants)
            })
            .collect())
    }
}

/// A server Calendar to sync.
#[derive(Debug, Clone)]
pub struct CalendarToSync {
    pub id: CalendarId,
    /// Its address on the server.
    pub url: String,
    /// What its server gave at its last Incoming Sync to ask for the changes
    /// since; with none, its next Incoming Sync compares the ETags of all the
    /// Calendar holds, which in its First Sync is a Full Fetch.
    pub sync_token: Option<String>,
    /// (new term, code only) Whether a sync of it has succeeded, by its Sync
    /// Record: until then, its sync is its First Sync.
    pub has_synced: bool,
}

/// What the Local Store holds toward a server Account's Calendar's Sync
/// Status (new term: Server Calendar State): its Sync Record and how many
/// Unsent Changes it has.
#[derive(Debug, Clone)]
pub struct ServerCalendarState {
    pub calendar_id: CalendarId,
    pub account_id: AccountId,
    pub record: SyncRecord,
    pub unsent_changes: u32,
}

/// The sidebar's stored columns: whether it is shown, and its width, none
/// for the default.
fn sidebar_state(Switch(shown): Switch, width: Option<SidebarWidth>) -> SidebarState {
    SidebarState {
        shown,
        width: width.map(|SidebarWidth(width)| width),
    }
}

/// A sidebar width, a positive number: stored, untrusted, anything else
/// doesn't read ([`stored`]), and `set_sidebar` stores no other.
pub(super) struct SidebarWidth(f64);

impl SidebarWidth {
    pub(super) fn new(width: f64) -> Option<Self> {
        (width.is_finite() && width > 0.0).then_some(SidebarWidth(width))
    }
}

impl FromSql for SidebarWidth {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        SidebarWidth::new(f64::column_result(value)?).ok_or(FromSqlError::InvalidType)
    }
}

/// The query of [`Store::current_version_of`], which every write of
/// an Event Entry runs (`SnapshotWriter::write_contents`), for an Undo and an
/// Incoming Sync several times each.
fn current_version_of_sql() -> String {
    format!(
        "SELECT {UID_EVENT}, {EVENT_FIELDS}, unimplemented FROM current_entry_version \
         WHERE event_entry = ?1"
    )
}

/// [`EVENT_FIELDS`] as the columns of the table or view named `table` in a
/// query that joins another with the same column names.
fn event_fields_of(table: &str) -> String {
    EVENT_FIELDS
        .split(", ")
        .map(|column| format!("{table}.{}", column.trim()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The query of [`Store::has_guests`], given the Calendar `?1` and the UID
/// `?2`: nothing for a UID that no Server Object holds.
const HAS_GUESTS_SQL: &str = "SELECT account.id, account.own_addresses, version.id, \
     version.unimplemented \
     FROM caldav_server_object AS object \
     JOIN calendar ON calendar.id = object.calendar_id \
     JOIN account ON account.id = calendar.account_id \
     JOIN current_entry_version AS version \
       ON version.calendar_id = object.calendar_id AND version.uid = object.uid \
     WHERE object.calendar_id = ?1 AND object.uid = ?2";

/// The query of [`Store::shown_events_in`], given the range's day seconds
/// `?1` and `?2` and instants `?3` and `?4`. Its condition on the times
/// reads only `derived_utc_instants`, which holds `all_day` for it.
/// It reads every current Event Entry's instants, as a start can't be
/// bounded from below; ticket 223 holds the options.
fn shown_events_sql() -> String {
    format!(
        "SELECT version.id, version.event_entry, version.calendar_id, version.uid, \
         instants.start_utc, {} \
         FROM {INSTANTS_OF_THE_CURRENT_VERSION} \
         JOIN calendar ON calendar.id = version.calendar_id \
         WHERE calendar.shown AND CASE instants.all_day \
           WHEN 1 THEN instants.start_utc < ?2 AND instants.end_utc > ?1 \
           ELSE instants.start_utc < ?4 AND (instants.end_utc > ?3 \
             OR (instants.end_utc = instants.start_utc AND instants.start_utc >= ?3)) \
         END",
        event_fields_of("version")
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rusqlite::Connection;

    use super::{
        HAS_GUESTS_SQL, StoredRow, current_entry_versions_by_uid, current_version_of_sql,
        malfunction_line, shown_events_sql,
    };
    use crate::store::EventEntryId;
    use crate::store::Store;
    use crate::store::schema::migrate;
    use crate::sync_status::SyncOutcome;
    use crate::{AccountId, CalendarId, SnapshotId};

    /// The panic's message names the row and the field, and nothing of the
    /// value that didn't read.
    #[test]
    fn a_malfunction_names_the_row_and_the_field() {
        let at = StoredRow {
            table: "event_entry",
            id: 12,
            calendar_id: Some(3),
        };
        let account = StoredRow {
            table: "account",
            id: 2,
            calendar_id: None,
        };

        assert_eq!(
            malfunction_line(at, "rrule"),
            "Local Store Malfunction: the field rrule of event_entry 12 in Calendar 3 doesn't read"
        );
        assert_eq!(
            malfunction_line(account, "provider"),
            "Local Store Malfunction: the field provider of account 2 doesn't read"
        );
    }

    /// The steps SQLite plans for the query `sql` with `params`.
    fn query_plan(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Vec<String> {
        conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map(params, |row| row.get(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Tickets 178 and 272: reading a window's Occurrences reads the open
    /// Version Spans through their partial index and each one's Entry
    /// Version by its row ID, so that the Entry Versions and Version Spans
    /// the Calendar History keeps cost it nothing (how the grid finds a
    /// window's Events is ticket 223's).
    #[test]
    fn a_window_reads_the_open_version_spans_through_their_index() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let plan = query_plan(&conn, &shown_events_sql(), [0, 0, 0, 0]);

        for expected in [
            "open USING INDEX entry_version_span_open",
            "entry_version USING INTEGER PRIMARY KEY",
        ] {
            assert!(
                plan.iter().any(|step| step.contains(expected)),
                "{expected}: {plan:#?}"
            );
        }
    }

    /// Ticket 275's benchmark: a write reads the current Entry Version of
    /// each Event it changes through the open Version Spans' index, one
    /// lookup, not a scan of every open Version Span, which made a Ctrl+Z
    /// of a large import grow with the square of its Events.
    #[test]
    fn a_write_finds_an_events_current_version_through_the_index() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let plan = query_plan(&conn, &current_version_of_sql(), [0]);

        assert!(
            plan.iter().any(|step| step
                .contains("SEARCH open USING INDEX entry_version_span_open (event_entry=?)")),
            "{plan:#?}"
        );
        assert!(
            !plan.iter().any(|step| step.starts_with("SCAN")),
            "{plan:#?}"
        );
    }

    /// The grid asks for every UID it shows whether it has guests, so the
    /// answer costs a few lookups, not a scan.
    #[test]
    fn whether_a_uid_has_guests_is_read_through_the_indexes() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let plan = query_plan(&conn, HAS_GUESTS_SQL, rusqlite::params![0, ""]);

        assert!(
            !plan.iter().any(|step| step.starts_with("SCAN")),
            "{plan:#?}"
        );
    }

    /// The readers of the past (An Event's History, the details' `made_by`)
    /// find an Event Entry's Version Spans through its index, not a scan of
    /// every Version Span: the join names the Event Entry on both sides, as
    /// the foreign key of `entry_version_span` keeps them equal.
    #[test]
    fn an_events_version_spans_are_read_through_the_index() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        for condition in ["", " AND \"end\" IS NULL"] {
            let sql = format!(
                "SELECT rowid FROM {} WHERE event_entry = ?1{condition}",
                super::VERSION_SPANS
            );
            let plan = query_plan(&conn, &sql, [0]);

            assert!(
                !plan.iter().any(|step| step.starts_with("SCAN")),
                "{condition}: {plan:#?}"
            );
        }
    }

    /// A Local Store with a server Calendar, its Account, a Server Object of
    /// the UID "u", then damaged by `damage`.
    pub(super) struct Damaged {
        _directory: tempfile::TempDir,
        pub store: Store,
        pub calendar: CalendarId,
        pub account: i64,
    }

    pub(super) fn damaged(damage: &str) -> Damaged {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let calendar = store.writable_server_calendar();
        let conn = store.connection();
        conn.execute(
            "INSERT INTO caldav_server_object (calendar_id, href, etag, uid, round_trip_loss) \
             VALUES (?1, '/cal/u.ics', '\"1\"', 'u', 0)",
            [calendar.0],
        )
        .unwrap();
        conn.execute_batch(damage).unwrap();
        let account = conn
            .query_row(
                "SELECT account_id FROM calendar WHERE id = ?1",
                [calendar.0],
                |row| row.get(0),
            )
            .unwrap();
        Damaged {
            _directory: directory,
            store,
            calendar,
            account,
        }
    }

    /// The message of the panic `read` stops FreeCal with.
    pub(super) fn stop_of(read: impl FnOnce()) -> String {
        let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_err();
        crate::logged::panic_text(&*payload).unwrap().to_owned()
    }

    /// A server Calendar's address or a value of its Server Objects that
    /// doesn't read stops FreeCal, naming it, where the readers called here
    /// skipped the row or took a default. `STRICT` keeps the address text,
    /// not UTF-8.
    #[test]
    fn a_server_calendars_address_and_server_objects_that_dont_read_stop_freecal() {
        let at = |damaged: &Damaged| StoredRow::calendar(damaged.calendar.0);
        let object = |damaged: &Damaged| {
            let id = damaged
                .store
                .connection()
                .query_row("SELECT id FROM caldav_server_object", [], |row| row.get(0))
                .unwrap();
            StoredRow::in_calendar("caldav_server_object", id, damaged.calendar.0)
        };

        let d = damaged(
            "UPDATE calendar SET url = CAST(X'FF' AS TEXT) \
             WHERE id = (SELECT MAX(id) FROM calendar)",
        );
        let stop = stop_of(|| drop(d.store.calendar_urls(AccountId(d.account))));
        assert_eq!(stop, malfunction_line(at(&d), "url"));
        let stop = stop_of(|| drop(d.store.calendar_to_sync(d.calendar)));
        assert_eq!(stop, malfunction_line(at(&d), "url"));

        let d = damaged("UPDATE caldav_server_object SET etag = CAST(X'FF' AS TEXT)");
        let stop = stop_of(|| drop(d.store.known_server_resources(d.calendar)));
        assert_eq!(stop, malfunction_line(object(&d), "etag"));

        let d = damaged("UPDATE caldav_server_object SET uid = CAST(X'FF' AS TEXT)");
        let stop = stop_of(|| drop(d.store.uid_at(d.calendar, "/cal/u.ics")));
        assert_eq!(stop, malfunction_line(object(&d), "uid"));
    }

    /// `STRICT` keeps a UID text, not UTF-8: one that isn't UTF-8 stops each
    /// reader of an Event's UID at its row in `event_entry`, which holds it,
    /// naming the Calendar too (ADR 0021, case 1).
    #[test]
    fn every_reader_of_an_events_uid_names_its_row_and_calendar() {
        let (d, expected) = with_a_uid_that_doesnt_read();

        let stop = stop_of(|| drop(d.store.event_uids(d.calendar)));
        assert_eq!(stop, expected);
        let stop = stop_of(|| drop(d.store.uids_to_send(d.calendar)));
        assert_eq!(stop, expected);
        let stop = stop_of(|| drop(current_entry_versions_by_uid(d.store.connection())));
        assert_eq!(stop, expected);
    }

    /// As above, for the readers of the past.
    #[test]
    fn every_reader_of_the_past_of_an_events_uid_names_its_row_and_calendar() {
        let (d, expected) = with_a_uid_that_doesnt_read();

        let stop = stop_of(|| drop(d.store.snapshot_uids(SnapshotId(2))));
        assert_eq!(stop, expected);
    }

    /// A Local Store with a current Event whose UID isn't UTF-8, an Unsent
    /// Change, written by the Undo Snapshot 2; and the line its readers stop
    /// FreeCal with.
    fn with_a_uid_that_doesnt_read() -> (Damaged, String) {
        let d = damaged(
            "INSERT INTO snapshot (id, made_at, origin) VALUES (1, 0, 'incoming_sync'); \
             INSERT INTO snapshot (id, made_at, origin, undoes) VALUES (2, 0, 'undo', 1); \
             INSERT INTO event_entry (id, calendar_id, uid, is_exception) \
             SELECT 3, MAX(id), CAST(X'FF' AS TEXT), 0 FROM calendar; \
             INSERT INTO entry_version (id, event_entry, title, all_day, start_at, end_at, \
                 location, description, unimplemented) \
             VALUES (7, 3, '', 1, '2026-01-01', '2026-01-02', '', '', '[]'); \
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
             VALUES (7, 3, 2)",
        );
        let at = StoredRow::in_calendar("event_entry", 3, d.calendar.0);
        let expected = malfunction_line(at, "uid");
        (d, expected)
    }

    /// A recurrence ID that doesn't read stops each reader at the Entry
    /// Version's row, which holds it, not at the Event Entry read with it
    /// (tickets 270, decision 5, and 277).
    #[test]
    fn every_reader_of_a_recurrence_id_names_the_entry_versions_row() {
        let (d, expected) = with_a_recurrence_id_that_doesnt_read();

        let stop = stop_of(|| drop(d.store.events_with_uid(d.calendar, "u")));
        assert_eq!(stop, expected);
    }

    /// Ticket 192: two Entry Versions differ when any column of what they
    /// hold does, so the view `equal_entry_version` compares them all.
    #[test]
    fn what_differs_is_told_by_every_column_of_an_entry_version() {
        let d = damaged("");
        let connection = d.store.connection();
        let columns: Vec<String> = connection
            .prepare("SELECT name FROM pragma_table_info('entry_version')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let view: String = connection
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name = 'equal_entry_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let (_, compared) = view.split_once("WHERE").unwrap();
        let compared_of = |side: &str| -> Vec<String> {
            (compared.split(|c: char| !(c.is_alphanumeric() || "._".contains(c))))
                .filter_map(|word| word.strip_prefix(side))
                .filter(|column| *column != "id")
                .map(str::to_owned)
                .collect()
        };

        let held: BTreeSet<String> = (columns.into_iter())
            .filter(|column| !["id", "event_entry"].contains(&column.as_str()))
            .collect();
        assert_eq!(compared_of("ours."), compared_of("theirs."));
        assert_eq!(BTreeSet::from_iter(compared_of("ours.")), held);
    }

    /// As above, for the readers of the past.
    #[test]
    fn every_reader_of_the_past_of_a_recurrence_id_names_the_entry_versions_row() {
        let (d, expected) = with_a_recurrence_id_that_doesnt_read();

        let stop = stop_of(|| drop(d.store.uid_around_snapshot(d.calendar, "u", SnapshotId(1))));
        assert_eq!(stop, expected);
    }

    /// A Local Store with a current Exception whose recurrence ID doesn't
    /// read; and the line its readers stop FreeCal with.
    fn with_a_recurrence_id_that_doesnt_read() -> (Damaged, String) {
        let d = damaged(
            "INSERT INTO snapshot (id, made_at, origin) VALUES (1, 0, 'incoming_sync'); \
             INSERT INTO event_entry (id, calendar_id, uid, is_exception) \
             SELECT 3, MAX(id), 'u', 1 FROM calendar; \
             INSERT INTO entry_version (id, event_entry, title, all_day, start_at, end_at, \
                 location, description, unimplemented, recurrence_id) \
             VALUES (7, 3, '', 1, '2026-01-01', '2026-01-02', '', '', '[]', 'not a time'); \
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
             VALUES (7, 3, 1)",
        );
        let at = StoredRow::in_calendar("entry_version", 7, d.calendar.0);
        (d, malfunction_line(at, "recurrence_id"))
    }

    /// Ticket 257: excluded dates are wall times of their start's kind
    /// beside a repeat rule (ADR 0022). A stored date beside a timed start
    /// would read as midnight and cancel nothing; it, a time beside an
    /// all-day start and excluded dates without a rule stop FreeCal.
    #[test]
    fn excluded_dates_not_of_their_starts_kind_stop_freecal() {
        let timed = "0, '2026-10-12T09:00:00', '2026-10-12T10:00:00', 'Europe/Berlin', \
                     'Europe/Berlin'";
        let all_day = "1, '2026-10-12', '2026-10-13', NULL, NULL";
        for (times, rrule, exdates) in [
            (timed, "'FREQ=DAILY'", "'2026-10-13'"),
            (all_day, "'FREQ=DAILY'", "'2026-10-13T00:00:00'"),
            (timed, "NULL", "'2026-10-13T09:00:00'"),
        ] {
            let d = damaged(&format!(
                "INSERT INTO snapshot (id, made_at, origin) VALUES (1, 0, 'incoming_sync'); \
                 INSERT INTO event_entry (id, calendar_id, uid, is_exception) \
                 SELECT 3, MAX(id), 'u', 0 FROM calendar; \
                 INSERT INTO entry_version (id, event_entry, title, all_day, start_at, \
                     end_at, start_zone, end_zone, location, description, unimplemented, \
                     rrule, exdates) \
                 VALUES (7, 3, '', {times}, '', '', '[]', {rrule}, {exdates}); \
                 INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
                 VALUES (7, 3, 1)"
            ));
            let at = StoredRow::in_calendar("entry_version", 7, d.calendar.0);

            let stop = stop_of(|| drop(d.store.current_version_of(EventEntryId(3))));
            assert_eq!(stop, malfunction_line(at, "exdates"), "{times} {exdates}");
        }
    }

    /// The Server Object of a UID is a CalDAV Account's, which always has
    /// Own Addresses: one stored without stops FreeCal, where it was read
    /// as the Local Account's none, so every attendee counted as a guest.
    #[test]
    fn a_caldav_account_without_own_addresses_stops_freecal() {
        let d = damaged(
            "UPDATE account SET own_addresses = NULL WHERE provider != 'local'; \
             INSERT INTO snapshot (id, made_at, origin) VALUES (1, 0, 'incoming_sync'); \
             INSERT INTO event_entry (id, calendar_id, uid, is_exception) \
             SELECT 3, MAX(id), 'u', 0 FROM calendar; \
             INSERT INTO entry_version (id, event_entry, title, all_day, start_at, end_at, \
                 location, description, unimplemented) \
             VALUES (7, 3, '', 1, '2026-01-01', '2026-01-02', '', '', '[]'); \
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
             VALUES (7, 3, 1)",
        );
        let stop = stop_of(|| drop(d.store.has_guests(d.calendar, "u")));
        assert_eq!(
            stop,
            malfunction_line(StoredRow::of("account", d.account), "own_addresses")
        );
    }

    /// A CalDAV Account always has its server's address, login and keyring
    /// key: one stored without stops FreeCal, where it was read as the
    /// Local Account's none, so its sync did nothing unseen.
    #[test]
    fn a_caldav_account_without_its_server_stops_freecal() {
        for field in ["url", "username"] {
            let d = damaged(&format!(
                "UPDATE account SET {field} = NULL WHERE provider != 'local'"
            ));
            let stop = stop_of(|| drop(d.store.list_accounts()));
            assert_eq!(
                stop,
                malfunction_line(StoredRow::of("account", d.account), field)
            );
        }
        let d = damaged("");
        assert!(matches!(
            d.store.account_keyring_key(AccountId(d.account + 1)),
            Err(crate::CoreError::AccountNotFound(_))
        ));
    }

    /// A Sync Record keeps its last sync's time and outcome both or
    /// neither: the one stored without the other is named.
    #[test]
    fn a_sync_record_with_half_its_last_sync_names_the_missing_half() {
        let at = |d: &Damaged| StoredRow::calendar(d.calendar.0);
        let d = damaged("UPDATE calendar SET last_sync_at = 0, last_sync_outcome = NULL");
        let stop = stop_of(|| drop(d.store.server_calendar_states()));
        assert_eq!(stop, malfunction_line(at(&d), "last_sync_outcome"));

        let d = damaged("UPDATE calendar SET last_sync_at = NULL");
        d.store
            .connection()
            .execute(
                "UPDATE calendar SET last_sync_outcome = ?1",
                [SyncOutcome::Synced.stored()],
            )
            .unwrap();
        let stop = stop_of(|| drop(d.store.server_calendar_states()));
        assert_eq!(stop, malfunction_line(at(&d), "last_sync_at"));
    }
}
