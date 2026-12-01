//! Every query and write of the Local Store, but its schema: the SQL lives
//! here and nowhere else. This file holds the readers, methods of
//! [`Store`], but those of a Provider's own Mirror tables, which sit in
//! [`mirror`] beside its writes. Every write is a method of a
//! [`DatabaseTransaction`](super::DatabaseTransaction), and sits in the file
//! of the Guard whose Write Permission it takes (ADR 0015): [`journal`] for
//! the Change Journal's, [`mirror`] for the Sync Engine's, and [`unguarded`]
//! for the Unguarded Writes.
//!
//! Writing the tables a Guard holds, `event`, `caldav_server_object`,
//! `caldav_ignored_resource`, `unsent_change`, `journal_transaction` and
//! `journal_event_modification`, takes that Guard's Write Permission
//! ([`JournalWritePermission`], [`SyncEngineWritePermission`]), which only
//! its module can make: so the compiler keeps everything else from writing
//! them. A new write to one of those tables takes one too.
//!
//! [`JournalWritePermission`]: crate::journal::JournalWritePermission
//! [`SyncEngineWritePermission`]: crate::sync::SyncEngineWritePermission

mod journal;
/// The Sync Engine's writes of the Mirror, one file per Provider (ADR 0015),
/// with the reads of the Provider's own Mirror tables.
mod mirror {
    mod caldav;
}
mod unguarded;

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Utc};
use chrono_tz::Tz;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, Value, ValueRef};
use rusqlite::{OptionalExtension, Row, ToSql, params, params_from_iter};

use super::{KeptUnsentChange, RangeEvent, Store, StoredEvent, Uid, UidEvent};
use crate::event::{
    EventFields, EventTimes, EventTimesText, ExcludedDates, RecurrenceId, RepeatRule, ServerObject,
    StoredRange,
};
use crate::guests;
use crate::history::{SnapshotId, TransactionOrigin};
use crate::journal::{JournalEventId, JournalEventModification, JournalTransactionId};
use crate::read_only::ReadOnly;
use crate::remote::SyncPoint;
use crate::sync::SendFailure;
use crate::sync_status::{SyncOutcome, SyncRecord};
use crate::{
    Account, AccountId, Appearance, Calendar, CalendarId, Colour, CoreError, EventId, Provider,
    Result, ServerLogin, Settings, SidebarState, View,
};

/// A Journal Transaction as [`Store::journal_transactions`] reads
/// it: its fields, and the Calendar and title before and after each of its
/// Journal Event Modifications, in the order they were made.
pub(crate) struct StoredJournalTransaction {
    pub id: JournalTransactionId,
    pub origin: TransactionOrigin,
    pub made_at: i64,
    pub undoes: Option<JournalTransactionId>,
    /// Whether undoing it whole changed nothing.
    pub undo_changed_nothing: bool,
    pub modifications: Vec<StoredModificationOutline>,
}

/// What the Change Journal list shows of a Journal Event Modification:
/// whether it is undone, and the Calendar and title of the Event Version
/// before and after it, none where it created or deleted the Event.
pub(crate) struct StoredModificationOutline {
    pub undone: bool,
    pub previous: Option<(CalendarId, Option<String>)>,
    pub made: Option<(CalendarId, Option<String>)>,
}

/// A Recurring Event's stored excluded dates, untrusted: a text with one
/// that doesn't read, or a value that isn't text, doesn't read, a Local
/// Store Malfunction ([`event_fields`]).
impl FromSql for ExcludedDates {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, ExcludedDates::read)
    }
}

/// Excluded dates are stored as one text, sorted, each once.
impl ToSql for ExcludedDates {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Owned(Value::Text(self.to_text())))
    }
}

/// A stored recurrence ID, untrusted: one that doesn't read, or isn't text,
/// doesn't read, a Local Store Malfunction ([`event_fields`]).
impl FromSql for RecurrenceId {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, |text| RecurrenceId::read(text))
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

/// The columns [`event_fields`] reads, in its order, which the Change
/// Journal's Journal Event Modifications share with the `event` table.
const EVENT_FIELDS: &str = "title, all_day, start_at, end_at, start_zone, end_zone, location, \
     description, description_html, zone_pinned, rrule, exdates, recurrence_id";

/// What tells whether a UID's Events have guests ([`guests::has_guests`]):
/// the attendees of its Corresponding Server Object and the Own Addresses
/// of its Account, each after its row ID, in a query joining both.
const GUESTS_COLUMNS: &str = "caldav_server_object.id, caldav_server_object.attendees, \
     account.id, account.own_addresses";

/// Addresses as the Local Store keeps them ([`guests::stored`]).
struct Addresses(Vec<String>);

impl FromSql for Addresses {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        read_text(value, guests::read_stored).map(Addresses)
    }
}

/// Whether the UID's Events in the Calendar `calendar_id` have guests, from
/// [`GUESTS_COLUMNS`] at `first` in `row`: none for a UID without a Server
/// Object, whose row ID is NULL as the join found none. A Server Object is
/// a CalDAV Account's, which always has Own Addresses: one stored without
/// doesn't read.
fn has_guests(row: &Row, first: usize, calendar_id: i64) -> rusqlite::Result<bool> {
    let Some(object) = row.get(first)? else {
        return Ok(false);
    };
    let at = StoredRow::in_calendar("caldav_server_object", object, calendar_id);
    let Addresses(attendees) = stored(row, first + 1, at);
    let Addresses(own) = stored(
        row,
        first + 3,
        StoredRow::of("account", row.get(first + 2)?),
    );
    Ok(guests::has_guests(&attendees, &own))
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
    fn event(id: i64, calendar_id: i64) -> Self {
        Self::in_calendar("event", id, calendar_id)
    }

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

/// The value in column `index` of the Stored Row `at`, untrusted like every
/// stored field: one that doesn't read as `T`, as its type or as FreeCal
/// stores it, is a Local Store Malfunction, and FreeCal stops
/// ([`malfunction`]), naming the column. Every stored value but a row ID,
/// which SQLite keeps an integer, is read through it.
fn stored<T: FromSql>(row: &Row, index: usize, at: StoredRow) -> T {
    read_column(row, index).unwrap_or_else(|column| malfunction(at, &column))
}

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

/// Reads [`EVENT_FIELDS`] starting at column `first` of the Event `at`
/// ([`read_event_fields`]). A value that doesn't read is a Local Store
/// Malfunction: FreeCal stops ([`malfunction`]).
fn event_fields(row: &Row, first: usize, at: StoredRow) -> EventFields {
    read_event_fields(row, first).unwrap_or_else(|field| malfunction(at, &field))
}

/// Reads [`EVENT_FIELDS`] starting at column `first` of `row`, parsing its
/// times once ([`EventTimes::read`]) and building its rule at them
/// ([`RepeatRule::build`]); the first field that doesn't read, as its
/// column's type or as FreeCal stores it, if one doesn't. The one reader
/// of an Event Row's fields: the Local Store's readers stop FreeCal on
/// that field ([`event_fields`]), the Store Check reports it
/// ([`event_versions`]).
fn read_event_fields(row: &Row, first: usize) -> std::result::Result<EventFields, String> {
    let times_text = EventTimesText {
        all_day: read_column(row, first + 1)?,
        start: read_column(row, first + 2)?,
        end: read_column(row, first + 3)?,
        start_zone: read_column(row, first + 4)?,
        end_zone: read_column(row, first + 5)?,
    };
    let times = EventTimes::read(&times_text).map_err(str::to_owned)?;
    let rule: Option<String> = read_column(row, first + 10)?;
    Ok(EventFields {
        title: read_column(row, first)?,
        times,
        location: read_column(row, first + 6)?,
        description: read_column(row, first + 7)?,
        description_html: read_column(row, first + 8)?,
        zone_pinned: read_column(row, first + 9)?,
        rule: rule
            .map(|text| RepeatRule::build(text, &times).map_err(|_| "rrule".to_owned()))
            .transpose()?,
        exdates: read_column(row, first + 11)?,
        recurrence_id: read_column(row, first + 12)?,
    })
}

/// The value in column `index` of `row`, or the column's name if it
/// doesn't read as `T`.
fn read_column<T: FromSql>(row: &Row, index: usize) -> std::result::Result<T, String> {
    row.get(index)
        .map_err(|_| column_name(row, index).to_owned())
}

/// Every Event Version, current or not, read as every Event Row is
/// ([`read_event_fields`]), for the Store Check: its row ID, and its
/// fields or the first that doesn't read.
pub(in crate::store) fn event_versions(
    sql: &rusqlite::Connection,
) -> Result<Vec<(i64, std::result::Result<EventFields, String>)>> {
    let mut statement = sql.prepare(&format!("SELECT id, {EVENT_FIELDS} FROM event_version"))?;
    let versions = statement
        .query_map([], |row| Ok((row.get(0)?, read_event_fields(row, 1))))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(versions)
}

/// An Event Version's row ID and its fields.
type RowFields = (i64, EventFields);

/// A current Event Version as [`current_instants`] reads it: its row ID,
/// its derived instants (`start_utc`, `end_utc`), and its fields or the
/// first that doesn't read.
type VersionInstants = (i64, (i64, i64), std::result::Result<EventFields, String>);

/// A current Event Version's ID, its fields and its derived instants
/// (`start_utc`, `end_utc`), for the open's recompute.
pub(crate) type EventInstants = (EventId, EventFields, (i64, i64));

/// Every current Event Version with its derived instants, read as every
/// Event Row is ([`read_event_fields`]): the one reader of the instants
/// beside the fields. The Store Check skips one whose fields don't read, as
/// [`event_versions`] reports it; the open's recompute stops FreeCal on it
/// ([`Store::current_event_instants`]).
pub(in crate::store) fn current_instants(
    sql: &rusqlite::Connection,
) -> Result<Vec<VersionInstants>> {
    let mut statement = sql.prepare(&format!(
        "SELECT id, start_utc, end_utc, {EVENT_FIELDS} FROM event_version \
         WHERE \"end\" IS NULL ORDER BY id"
    ))?;
    let versions = statement
        .query_map([], |row| {
            let id = row.get(0)?;
            let at = StoredRow::of("event_version", id);
            let instants = (stored(row, 1, at), stored(row, 2, at));
            Ok((id, instants, read_event_fields(row, 3)))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(versions)
}

/// The current Event Versions that read, by Calendar and UID in their
/// order: each with its row ID and fields. One that doesn't read is left
/// out, as [`event_versions`] gives it to the Store Check.
pub(in crate::store) fn current_event_versions_by_uid(
    sql: &rusqlite::Connection,
) -> Result<Vec<(String, Vec<RowFields>)>> {
    let mut statement = sql.prepare(&format!(
        "SELECT calendar_id, uid, id, {EVENT_FIELDS} FROM event_version \
         WHERE \"end\" IS NULL ORDER BY calendar_id, uid, id"
    ))?;
    let rows = statement.query_map([], |row| {
        Ok((
            (row.get::<_, i64>(0)?, row.get::<_, String>(1)?),
            row.get::<_, i64>(2)?,
            read_event_fields(row, 3),
        ))
    })?;
    let mut by_uid: Vec<((i64, String), Vec<RowFields>)> = Vec::new();
    for row in rows {
        let (key, id, fields) = row?;
        // Not a failure: the Store Check reports it through `event_versions`.
        let Ok(fields) = fields else { continue };
        match by_uid.last_mut() {
            Some((last, versions)) if *last == key => versions.push((id, fields)),
            _ => by_uid.push((key, vec![(id, fields)])),
        }
    }
    Ok(by_uid
        .into_iter()
        .map(|((_, uid), versions)| (uid, versions))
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

/// The Event Version `version`, a second one for its Occurrence among the
/// Event Versions of its UID current at one time: a Local Store
/// Malfunction at its recurrence ID.
pub(crate) fn second_version_of_an_occurrence(version: &UidEvent) -> ! {
    let at = StoredRow::in_calendar("event_version", version.id.0, version.calendar_id.0);
    malfunction(at, "recurrence_id")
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

/// The columns every query of Event Rows starts with, read by
/// [`event_row`].
const EVENT_ROW: &str = "id, calendar_id, uid";

/// An Event read as [`EVENT_ROW`], with [`EVENT_FIELDS`] from column
/// `fields`: the one reader of an Event Row's ID, Calendar and UID.
fn event_row(row: &Row, fields: usize) -> rusqlite::Result<UidEvent> {
    let id = row.get(0)?;
    let calendar_id = stored(row, 1, StoredRow::of("event", id));
    let at = StoredRow::event(id, calendar_id);
    Ok(UidEvent {
        id: EventId(id),
        calendar_id: CalendarId(calendar_id),
        uid: stored(row, 2, at),
        fields: event_fields(row, fields, at),
    })
}

/// An Event read as [`EVENT_ROW`], then [`EVENT_FIELDS`].
fn uid_event(row: &Row) -> rusqlite::Result<UidEvent> {
    event_row(row, 3)
}

/// A Snapshot as an Undo and the choice of Ctrl+Z and redo read it (ADR
/// 0020): its place in the line, when it was made, its origin and, for an
/// Undo, the Snapshot it takes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StoredSnapshot {
    pub id: SnapshotId,
    pub made_at: i64,
    pub origin: TransactionOrigin,
    pub undoes: Option<SnapshotId>,
}

impl Store {
    /// Every Snapshot, in the line's order. One whose origin doesn't read
    /// as FreeCal stores it is a Local Store Malfunction ([`malfunction`]).
    pub(crate) fn snapshots(&self) -> Result<Vec<StoredSnapshot>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, made_at, origin, user_action, undoes FROM snapshot ORDER BY id")?;
        let snapshots = stmt
            .query_map([], |row| {
                let id = row.get(0)?;
                let at = StoredRow::of("snapshot", id);
                let origin: String = stored(row, 2, at);
                let action: Option<String> = stored(row, 3, at);
                let undoes: Option<i64> = stored(row, 4, at);
                Ok(StoredSnapshot {
                    id: SnapshotId(id),
                    made_at: stored(row, 1, at),
                    origin: TransactionOrigin::read_stored(&origin, action.as_deref())
                        .unwrap_or_else(|| malfunction(at, "origin")),
                    undoes: undoes.map(SnapshotId),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(snapshots)
    }

    /// The Calendars and UIDs of the Events the Snapshot `snapshot`
    /// changed: those of the Event Versions it ended or began, without the
    /// zero-length ones an Incoming Sync Snapshot may hold (ADR 0018,
    /// "Zero-length Event Versions").
    pub(crate) fn snapshot_uids(&self, snapshot: SnapshotId) -> Result<Vec<(CalendarId, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT calendar_id, uid, min(id) FROM event_version \
             WHERE (\"begin\" = ?1 OR \"end\" = ?1) AND \"begin\" IS NOT \"end\" \
             GROUP BY calendar_id, uid ORDER BY calendar_id, uid",
        )?;
        let uids = stmt
            .query_map([snapshot.0], |row| {
                let at = StoredRow::of("event_version", row.get(2)?);
                Ok((CalendarId(stored(row, 0, at)), stored(row, 1, at)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Calendars and UIDs each Undo naming the Snapshot it takes back
    /// changed, as [`Store::snapshot_uids`] reads them for one Snapshot.
    pub(crate) fn undo_uids(&self) -> Result<HashMap<SnapshotId, HashSet<(CalendarId, String)>>> {
        let mut stmt = self.conn.prepare(
            "SELECT snapshot.id, calendar_id, uid, min(event_version.id) \
             FROM snapshot JOIN event_version \
               ON (\"begin\" = snapshot.id OR \"end\" = snapshot.id) AND \"begin\" IS NOT \"end\" \
             WHERE snapshot.undoes IS NOT NULL \
             GROUP BY snapshot.id, calendar_id, uid",
        )?;
        let mut uids: HashMap<SnapshotId, HashSet<(CalendarId, String)>> = HashMap::new();
        let rows = stmt.query_map([], |row| {
            let at = StoredRow::of("event_version", row.get(3)?);
            Ok((
                SnapshotId(row.get(0)?),
                CalendarId(stored(row, 1, at)),
                stored::<String>(row, 2, at),
            ))
        })?;
        for row in rows {
            let (undo, calendar_id, uid) = row?;
            uids.entry(undo).or_default().insert((calendar_id, uid));
        }
        Ok(uids)
    }

    /// The Snapshots after `snapshot` that changed the Events of the UID
    /// `uid` in the Calendar `calendar_id`, in the line's order.
    pub(crate) fn uid_snapshots_after(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Vec<SnapshotId>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, \"begin\", \"end\" FROM event_version \
             WHERE calendar_id = ?1 AND uid = ?2 AND \"begin\" IS NOT \"end\" \
               AND (\"begin\" > ?3 OR \"end\" > ?3)",
        )?;
        let mut snapshots = BTreeSet::new();
        let rows = stmt.query_map(rusqlite::params![calendar_id.0, uid, snapshot.0], |row| {
            let at = StoredRow::of("event_version", row.get(0)?);
            Ok([stored::<Option<i64>>(row, 1, at), stored(row, 2, at)])
        })?;
        for row in rows {
            snapshots.extend(row?.into_iter().flatten().filter(|id| *id > snapshot.0));
        }
        Ok(snapshots.into_iter().map(SnapshotId).collect())
    }

    /// The Event Versions of the UID `uid` in the Calendar `calendar_id`
    /// that were current just before the Snapshot `snapshot`, and those
    /// current just after it. Snapshots are numbered in the line's order;
    /// an Event Version whose Snapshot was dropped, `begin` empty, began
    /// before every Snapshot kept (ADR 0018, "Keeping and dropping").
    pub(crate) fn uid_around_snapshot(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<(Vec<UidEvent>, Vec<UidEvent>)> {
        let current = |condition: &str| -> Result<Vec<UidEvent>> {
            let mut stmt = self.conn.prepare(&format!(
                "SELECT {EVENT_ROW}, {EVENT_FIELDS} FROM event_version \
                 WHERE calendar_id = ?1 AND uid = ?2 AND {condition} ORDER BY id"
            ))?;
            let versions = stmt
                .query_map(rusqlite::params![calendar_id.0, uid, snapshot.0], uid_event)?
                .collect::<rusqlite::Result<_>>()?;
            Ok(versions)
        };
        Ok((
            current(
                "(\"begin\" IS NULL OR \"begin\" < ?3) AND (\"end\" IS NULL OR \"end\" >= ?3)",
            )?,
            current(
                "(\"begin\" IS NULL OR \"begin\" <= ?3) AND (\"end\" IS NULL OR \"end\" > ?3)",
            )?,
        ))
    }

    pub fn list_accounts(&self) -> Result<Vec<Account>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, provider, url, username FROM account ORDER BY id")?;
        let accounts = stmt
            .query_map([], |row| {
                let id = row.get(0)?;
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
                let id = row.get(0)?;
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
                Ok(stored(row, 1, StoredRow::calendar(row.get(0)?)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(urls)
    }

    /// Each Calendar of a server Account with its address on the server and
    /// how far it is synced: none until its first sync finished.
    pub fn server_calendars(&self, account_id: AccountId) -> Result<Vec<CalendarToSync>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, synced, sync_token FROM calendar \
             WHERE account_id = ?1 AND url IS NOT NULL ORDER BY id",
        )?;
        let calendars = stmt
            .query_map([account_id.0], |row| {
                let id = row.get(0)?;
                let at = StoredRow::calendar(id);
                let synced: bool = stored(row, 2, at);
                Ok((
                    CalendarId(id),
                    stored(row, 1, at),
                    synced.then(|| SyncPoint {
                        token: stored(row, 3, at),
                    }),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(calendars)
    }

    /// The Server Calendar State of each server Account's Calendar, in the
    /// order they were added.
    pub fn server_calendar_states(&self) -> Result<Vec<ServerCalendarState>> {
        let mut stmt = self.conn.prepare(
            "SELECT calendar.id, calendar.last_sync_at, calendar.last_sync_outcome, \
                 calendar.last_synced_at, calendar.account_id, \
                 (SELECT COUNT(*) FROM unsent_change WHERE calendar_id = calendar.id), \
                 calendar.synced \
             FROM calendar JOIN account ON account.id = calendar.account_id \
             WHERE account.provider != 'local' ORDER BY calendar.id",
        )?;
        let states = stmt
            .query_map([], |row| {
                let id = row.get(0)?;
                let at = StoredRow::calendar(id);
                // Read as `server_calendars` reads it, so that the Sync Status
                // and the next sync agree.
                let synced: bool = stored(row, 6, at);
                Ok(ServerCalendarState {
                    calendar_id: CalendarId(id),
                    account_id: AccountId(stored(row, 4, at)),
                    record: sync_record(row, at),
                    unsent_changes: stored(row, 5, at),
                    first_sync_unfinished: !synced,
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
                let id = row.get(0)?;
                Ok((
                    AccountId(id),
                    sync_record(row, StoredRow::of("account", id)),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(records)
    }

    /// The Corresponding Server Object of the UID `uid` in a Calendar, the
    /// one the Calendar's Event Rows with the UID belong to, as the server
    /// last gave it: the one CalDAV Server Object holding it, as the Local
    /// Store keeps a UID to one (ADR 0015); none when none holds it.
    pub fn server_object(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Option<ServerObject>> {
        Ok(self
            .conn
            .query_row(
                "SELECT href, etag, data, id FROM caldav_server_object \
                 WHERE calendar_id = ?1 AND uid = ?2",
                params![calendar_id.0, uid],
                |row| {
                    let at =
                        StoredRow::in_calendar("caldav_server_object", row.get(3)?, calendar_id.0);
                    Ok(ServerObject {
                        href: stored(row, 0, at),
                        etag: stored(row, 1, at),
                        data: stored(row, 2, at),
                    })
                },
            )
            .optional()?)
    }

    /// Whether the Events of the UID `uid` in a Calendar have guests: their
    /// Corresponding Server Object names an attendee other than the user
    /// (see [`guests`]).
    pub fn has_guests(&self, calendar_id: CalendarId, uid: &str) -> Result<bool> {
        let has: Option<bool> = self
            .conn
            .query_row(
                &format!(
                    "SELECT {GUESTS_COLUMNS} FROM caldav_server_object \
                     JOIN calendar ON calendar.id = caldav_server_object.calendar_id \
                     JOIN account ON account.id = calendar.account_id \
                     WHERE caldav_server_object.calendar_id = ?1 \
                     AND caldav_server_object.uid = ?2"
                ),
                params![calendar_id.0, uid],
                |row| has_guests(row, 0, calendar_id.0),
            )
            .optional()?;
        Ok(has.unwrap_or(false))
    }

    /// The Server Object the Event `id` belongs to, as the server last gave
    /// it: the Corresponding Server Object of its UID in its Calendar. None
    /// for an Event no Server Object holds, such as one not on a server yet.
    pub fn server_object_of_event(&self, id: EventId) -> Result<Option<ServerObject>> {
        match self.event_and_uid(id)? {
            Some((uid, event)) => self.server_object(event.calendar_id, &uid),
            None => Err(CoreError::EventNotFound),
        }
    }

    /// What decides whether the Calendar `id`'s Events may be edited, from
    /// its stored user mark and Server read-only.
    pub fn read_only(&self, id: CalendarId) -> Result<ReadOnly> {
        self.conn
            .query_row(
                "SELECT read_only, server_read_only FROM calendar WHERE id = ?1",
                [id.0],
                |row| {
                    let at = StoredRow::calendar(id.0);
                    Ok(ReadOnly::calendar(stored(row, 0, at), stored(row, 1, at)))
                },
            )
            .optional()?
            .ok_or(CoreError::CalendarNotFound(id))
    }

    pub fn find_calendar(&self, id: CalendarId) -> Result<Calendar> {
        self.list_calendars()?
            .into_iter()
            .find(|calendar| calendar.id == id)
            .ok_or(CoreError::CalendarNotFound(id))
    }

    pub fn find_event(&self, id: EventId) -> Result<StoredEvent> {
        self.conn
            .query_row(
                &format!("SELECT {EVENT_ROW}, {EVENT_FIELDS} FROM event WHERE id = ?1"),
                [id.0],
                |row| Ok(uid_event(row)?.stored()),
            )
            .optional()?
            .ok_or(CoreError::EventNotFound)
    }

    /// Every Event of a Calendar with a UID, Exceptions too, in the order
    /// they were added: those of `uid`, or those sharing an Event's.
    pub fn events_with_uid(&self, uid: Uid) -> Result<Vec<UidEvent>> {
        let (condition, key) = match uid {
            Uid::Of(id) => (
                "(calendar_id, uid) = (SELECT calendar_id, uid FROM event WHERE id = ?1)",
                vec![Value::Integer(id.0)],
            ),
            Uid::In(calendar_id, uid) => (
                "calendar_id = ?1 AND uid = ?2",
                vec![Value::Integer(calendar_id.0), Value::Text(uid.to_owned())],
            ),
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {EVENT_ROW}, {EVENT_FIELDS} FROM event WHERE {condition} ORDER BY id"
        ))?;
        let events = stmt
            .query_map(params_from_iter(key), uid_event)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(events)
    }

    /// The UIDs of a Calendar's Events.
    pub fn event_uids(&self, calendar_id: CalendarId) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT uid, id FROM event WHERE calendar_id = ?1")?;
        let uids = stmt
            .query_map([calendar_id.0], |row| {
                Ok(stored(row, 0, StoredRow::event(row.get(1)?, calendar_id.0)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Pinned Zone of each UID of a Calendar whose Events have one: of
    /// the Event that isn't an Exception if it is pinned, otherwise of the
    /// first pinned Exception by ID, the order of [`Loaded::pinned_zone`].
    /// Each pinned Event's Pinned Zone is [`EventFields::pinned_zone`] of
    /// its fields, read as every Event's are ([`event_fields`]); the flag
    /// alone picks the rows, since the table's check keeps it readable.
    ///
    /// [`Loaded::pinned_zone`]: crate::event::Loaded::pinned_zone
    pub fn pinned_zones(&self, calendar_id: CalendarId) -> Result<HashMap<String, Tz>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT uid, id, {EVENT_FIELDS} FROM event WHERE calendar_id = ?1 AND zone_pinned \
             ORDER BY recurrence_id IS NOT NULL, id"
        ))?;
        let mut rows = stmt.query([calendar_id.0])?;
        let mut zones = HashMap::new();
        while let Some(row) = rows.next()? {
            let at = StoredRow::event(row.get(1)?, calendar_id.0);
            let uid: String = stored(row, 0, at);
            if let Some(zone) = event_fields(row, 2, at).pinned_zone() {
                zones.entry(uid).or_insert(zone);
            }
        }
        Ok(zones)
    }

    /// The Events of shown Calendars that overlap `range`, found by their
    /// derived UTC instants alone, which for a Recurring Event span all its
    /// Occurrences, with whether they have guests. An Event of no length
    /// counts when it starts inside the range (see
    /// [`StoredRange::overlaps`]).
    pub fn shown_events_in(&self, range: &StoredRange) -> Result<Vec<RangeEvent>> {
        let mut stmt = self.conn.prepare(&shown_events_sql())?;
        let events = stmt
            .query_map(
                params![
                    range.from_day_seconds,
                    range.to_day_seconds,
                    range.from_instant,
                    range.to_instant
                ],
                |row| {
                    let event = event_row(row, 8)?;
                    let at = StoredRow::event(event.id.0, event.calendar_id.0);
                    Ok(RangeEvent {
                        start_utc: stored(row, 3, at),
                        has_guests: has_guests(row, 4, event.calendar_id.0)?,
                        id: event.id,
                        calendar_id: event.calendar_id,
                        uid: event.uid,
                        fields: event.fields,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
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

    /// The Event `id` with its UID.
    pub(crate) fn event_and_uid(&self, id: EventId) -> Result<Option<(String, StoredEvent)>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {EVENT_ROW}, {EVENT_FIELDS} FROM event WHERE id = ?1"),
                [id.0],
                |row| {
                    let event = uid_event(row)?;
                    Ok((event.uid.clone(), event.stored()))
                },
            )
            .optional()?)
    }

    /// The current Event Version of the Event the Change Journal names
    /// `id`, with its row ID, if it still has the UID `uid`.
    pub(crate) fn current_event(
        &self,
        id: JournalEventId,
        uid: &str,
    ) -> Result<Option<(EventId, StoredEvent)>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {EVENT_ROW}, {EVENT_FIELDS} FROM event \
                     WHERE journal_event_id = ?1 AND uid = ?2"
                ),
                params![id.0, uid],
                |row| {
                    let event = uid_event(row)?;
                    Ok((event.id, event.stored()))
                },
            )
            .optional()?)
    }

    /// The ID by which the Change Journal names the Event of the current
    /// Event Version `id`. Glue until ticket 182.
    pub(crate) fn journal_event_id(&self, id: EventId) -> Result<JournalEventId> {
        self.conn
            .query_row(
                "SELECT journal_event_id FROM event WHERE id = ?1",
                [id.0],
                |row| Ok(JournalEventId(stored(row, 0, StoredRow::of("event", id.0)))),
            )
            .optional()?
            .ok_or(CoreError::EventNotFound)
    }

    /// The UIDs the Unsent Changes of a Calendar are about, each once, in
    /// the order their first Unsent Change was added.
    pub(crate) fn unsent_uids(&self, calendar_id: CalendarId) -> Result<Vec<String>> {
        let uids = self
            .conn
            .prepare(
                "SELECT uid, MIN(rowid) FROM unsent_change WHERE calendar_id = ?1 \
                 GROUP BY uid ORDER BY MIN(rowid)",
            )?
            .query_map([calendar_id.0], |row| {
                let at = StoredRow::in_calendar("unsent_change", row.get(1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Unsent Changes of the UID `uid` in a Calendar, whatever their
    /// recurrence IDs, as the Local Store keeps them, untrusted, in the
    /// order they were added.
    pub(crate) fn unsent_changes_of(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Vec<KeptUnsentChange>> {
        let kept = self
            .conn
            .prepare_cached(
                "SELECT recurrence_id, since, send_failure, rowid FROM unsent_change \
                 WHERE calendar_id = ?1 AND uid = ?2 ORDER BY rowid",
            )?
            .query_map(params![calendar_id.0, uid], |row| {
                let at = StoredRow::in_calendar("unsent_change", row.get(3)?, calendar_id.0);
                Ok(KeptUnsentChange {
                    recurrence_id: stored(row, 0, at),
                    since: stored_instant(row, 1, at)
                        .unwrap_or_else(|| malfunction(at, column_name(row, 1))),
                    send_failure: stored(row, 2, at),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(kept)
    }

    /// The Send Failure of each Unsent Change of a Calendar, as the Local
    /// Store keeps it, untrusted, with its UID, in the order they were
    /// added.
    #[cfg(test)]
    pub fn send_failures(&self, calendar_id: CalendarId) -> Result<Vec<(String, Option<String>)>> {
        let failures = self
            .conn
            .prepare(
                "SELECT uid, send_failure FROM unsent_change WHERE calendar_id = ?1 \
                 ORDER BY rowid",
            )?
            .query_map([calendar_id.0], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(failures)
    }

    /// Every Unsent Change, in the order they were added.
    #[cfg(test)]
    pub fn unsent_changes(&self) -> Result<Vec<UnsentChangeRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT calendar_id, uid, recurrence_id, since FROM unsent_change ORDER BY rowid",
        )?;
        let unsent = stmt
            .query_map([], |row| {
                Ok(UnsentChangeRow {
                    calendar_id: CalendarId(row.get(0)?),
                    uid: row.get(1)?,
                    recurrence_id: row.get(2)?,
                    since: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(unsent)
    }

    /// The Journal Event Modifications of the Journal Transaction `id`, in the
    /// order they were made.
    pub(crate) fn journal_event_modifications(
        &self,
        id: JournalTransactionId,
    ) -> Result<Vec<JournalEventModification>> {
        let modifications =
            self.read_journal_event_modifications("journal_transaction_id = ?1", params![id.0])?;
        if modifications.is_empty() {
            return Err(CoreError::JournalTransactionNotFound(id));
        }
        Ok(modifications)
    }

    /// The Journal Event Modifications of the Event `id` while it had the
    /// UID `uid`, in the order they were made.
    pub(crate) fn event_journal_event_modifications(
        &self,
        id: JournalEventId,
        uid: &str,
    ) -> Result<Vec<JournalEventModification>> {
        self.read_journal_event_modifications("event_id = ?1 AND uid = ?2", params![id.0, uid])
    }

    /// The Journal Event Modifications of the Events with the UID `uid`, in
    /// the order they were made.
    pub(crate) fn uid_journal_event_modifications(
        &self,
        uid: &str,
    ) -> Result<Vec<JournalEventModification>> {
        self.read_journal_event_modifications("uid = ?1", params![uid])
    }

    /// The Journal Event Modifications made at `since` (Unix seconds) or
    /// later that changed an Event in the Calendar `id` or put one into it,
    /// in the order they were made.
    pub(crate) fn calendar_journal_event_modifications(
        &self,
        id: CalendarId,
        since: i64,
    ) -> Result<Vec<JournalEventModification>> {
        self.read_journal_event_modifications(
            "journal_transaction.made_at >= ?1 AND (calendar_id = ?2 OR made_calendar_id = ?2)",
            params![since, id.0],
        )
    }

    /// Every Journal Transaction, newest first, each with what the Change
    /// Journal list shows of its Journal Event Modifications.
    pub(crate) fn journal_transactions(&self) -> Result<Vec<StoredJournalTransaction>> {
        let mut stmt = self.conn.prepare(
            "SELECT journal_transaction.id, origin, made_at, undoes, undone, \
               calendar_id, title, made_calendar_id, made_title, user_action, \
               undo_changed_nothing, journal_event_modification.id \
             FROM journal_transaction JOIN journal_event_modification \
               ON journal_transaction.id = journal_event_modification.journal_transaction_id \
             ORDER BY journal_transaction.id DESC, journal_event_modification.id",
        )?;
        let mut rows = stmt.query([])?;
        let mut transactions: Vec<StoredJournalTransaction> = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            let transaction = StoredRow::of("journal_transaction", id);
            let at = StoredRow::of("journal_event_modification", row.get(11)?);
            if transactions.last().is_none_or(|last| last.id.0 != id) {
                transactions.push(StoredJournalTransaction {
                    id: JournalTransactionId(id),
                    origin: TransactionOrigin::recorded(
                        &stored::<String>(row, 1, transaction),
                        stored::<Option<String>>(row, 9, transaction).as_deref(),
                    ),
                    made_at: stored(row, 2, transaction),
                    undoes: stored::<Option<i64>>(row, 3, transaction).map(JournalTransactionId),
                    undo_changed_nothing: stored(row, 10, transaction),
                    modifications: Vec::new(),
                });
            }
            let version = |calendar, title| {
                stored::<Option<i64>>(row, calendar, at)
                    .map(|calendar| (CalendarId(calendar), stored(row, title, at)))
            };
            let outline = StoredModificationOutline {
                undone: stored(row, 4, at),
                previous: version(5, 6),
                made: version(7, 8),
            };
            if let Some(last) = transactions.last_mut() {
                last.modifications.push(outline);
            }
        }
        Ok(transactions)
    }

    /// The Journal Event Modifications that match `condition`, in the order
    /// they were made, each with its Journal Transaction's origin and time.
    fn read_journal_event_modifications(
        &self,
        condition: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<JournalEventModification>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT journal_event_modification.id, journal_transaction.id, \
               journal_transaction.origin, journal_transaction.made_at, \
               journal_transaction.user_action, \
               event_id, uid, hash, undone, made_calendar_id, made_title, \
               calendar_id, {EVENT_FIELDS} \
             FROM journal_event_modification JOIN journal_transaction \
               ON journal_transaction.id = journal_event_modification.journal_transaction_id \
             WHERE {condition} ORDER BY journal_event_modification.id"
        ))?;
        let modifications = stmt
            .query_map(params, |row| {
                let id = row.get(0)?;
                let at = StoredRow::of("journal_event_modification", id);
                let transaction_id = row.get(1)?;
                let transaction = StoredRow::of("journal_transaction", transaction_id);
                let made_calendar: Option<i64> = stored(row, 9, at);
                let previous_calendar: Option<i64> = stored(row, 11, at);
                Ok(JournalEventModification {
                    id,
                    journal_transaction: JournalTransactionId(transaction_id),
                    origin: TransactionOrigin::recorded(
                        &stored::<String>(row, 2, transaction),
                        stored::<Option<String>>(row, 4, transaction).as_deref(),
                    ),
                    made_at: stored(row, 3, transaction),
                    event_id: JournalEventId(stored(row, 5, at)),
                    uid: stored(row, 6, at),
                    hash: stored(row, 7, at),
                    undone: stored(row, 8, at),
                    made: made_calendar.map(|calendar| (CalendarId(calendar), stored(row, 10, at))),
                    // None where the Journal Event Modification created the
                    // Event.
                    previous: previous_calendar.map(|calendar_id| {
                        let at =
                            StoredRow::in_calendar("journal_event_modification", id, calendar_id);
                        StoredEvent {
                            calendar_id: CalendarId(calendar_id),
                            fields: event_fields(row, 12, at),
                        }
                    }),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(modifications)
    }

    /// How many Event Rows the Calendar `id` has.
    pub(crate) fn calendar_event_row_count(&self, id: CalendarId) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM event WHERE calendar_id = ?1",
            [id.0],
            |row| row.get(0),
        )?;
        Ok(count.try_into().expect("a count is never negative"))
    }

    /// The Calendars of an Account.
    pub(crate) fn account_calendars(&self, id: AccountId) -> Result<Vec<CalendarId>> {
        let calendars = self
            .conn
            .prepare("SELECT id FROM calendar WHERE account_id = ?1")?
            .query_map([id.0], |row| row.get(0).map(CalendarId))?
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

    /// Every current Event Version's fields and derived instants
    /// ([`current_instants`]); one whose fields don't read is a Local Store
    /// Malfunction, and FreeCal stops ([`malfunction`]).
    pub(crate) fn current_event_instants(&self) -> Result<Vec<EventInstants>> {
        Ok(current_instants(&self.conn)?
            .into_iter()
            .map(|(id, instants, fields)| {
                let fields = fields.unwrap_or_else(|field| {
                    malfunction(StoredRow::of("event_version", id), &field)
                });
                (EventId(id), fields, instants)
            })
            .collect())
    }
}

/// A server Calendar to sync: its address on the server, and how far it is
/// synced, none while its First Sync is unfinished.
pub type CalendarToSync = (CalendarId, String, Option<SyncPoint>);

/// What the Local Store holds toward a server Account's Calendar's Sync
/// Status (new term: Server Calendar State): its Sync Record, how many
/// Unsent Changes it has, and whether its First Sync is unfinished.
#[derive(Debug, Clone)]
pub struct ServerCalendarState {
    pub calendar_id: CalendarId,
    pub account_id: AccountId,
    pub record: SyncRecord,
    pub unsent_changes: u32,
    pub first_sync_unfinished: bool,
}

/// A row of `unsent_change` as stored, its recurrence ID as text, for tests
/// to compare.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub struct UnsentChangeRow {
    pub calendar_id: CalendarId,
    pub uid: String,
    pub recurrence_id: Option<String>,
    pub since: i64,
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

/// The query of [`Store::shown_events_in`], given the range's day seconds
/// `?1` and `?2` and instants `?3` and `?4`.
/// It reads every current Event Version of the shown Calendars, as a start
/// can't be bounded from below; ticket 223 holds the options.
fn shown_events_sql() -> String {
    format!(
        "SELECT event.id, event.calendar_id, event.uid, event.start_utc, \
         {GUESTS_COLUMNS}, {} \
         FROM event JOIN calendar ON calendar.id = event.calendar_id \
         JOIN account ON account.id = calendar.account_id \
         LEFT JOIN caldav_server_object \
           ON caldav_server_object.calendar_id = event.calendar_id \
           AND caldav_server_object.uid = event.uid \
         WHERE calendar.shown AND CASE event.all_day \
           WHEN 1 THEN event.start_utc < ?2 AND event.end_utc > ?1 \
           ELSE event.start_utc < ?4 AND (event.end_utc > ?3 \
             OR (event.end_utc = event.start_utc AND event.start_utc >= ?3)) \
         END",
        EVENT_FIELDS
            .split(", ")
            .map(|column| format!("event.{}", column.trim()))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::{StoredRow, malfunction_line, shown_events_sql};
    use crate::journal::JournalTransactionId;
    use crate::store::Store;
    use crate::store::schema::migrate;
    use crate::sync_status::SyncOutcome;
    use crate::{AccountId, CalendarId};

    /// The panic's message names the row and the field, and nothing of the
    /// value that didn't read.
    #[test]
    fn a_malfunction_names_the_row_and_the_field() {
        let at = StoredRow {
            table: "event",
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
            "Local Store Malfunction: the field rrule of event 12 in Calendar 3 doesn't read"
        );
        assert_eq!(
            malfunction_line(account, "provider"),
            "Local Store Malfunction: the field provider of account 2 doesn't read"
        );
    }

    /// Ticket 178: reading a window's Occurrences reads the current Event
    /// Versions through their partial index on Calendar and start, so that
    /// the Event Versions the Calendar History keeps cost it nothing.
    #[test]
    fn a_window_reads_the_current_event_versions_through_their_index() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", shown_events_sql()))
            .unwrap();
        let plan = stmt
            .query_map([0, 0, 0, 0], |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();

        assert!(
            plan.iter()
                .any(|step| step.contains("event_version USING INDEX event_version_current_start")),
            "{plan:#?}"
        );
    }
    /// A Local Store with a server Calendar, its Account, a Server Object of
    /// the UID "u" and a Journal Transaction of one Journal Event
    /// Modification, then damaged by `damage`.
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
            "INSERT INTO caldav_server_object (calendar_id, href, etag, data, uid) \
             VALUES (?1, '/cal/u.ics', '\"1\"', '', 'u')",
            [calendar.0],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO journal_transaction (id, origin, made_at) VALUES (1, 'edited', 0); \
             INSERT INTO journal_event_modification (id, journal_transaction_id, event_id, uid) \
               VALUES (1, 1, 1, 'u');",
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

    /// Each reader of a loose table stops FreeCal on a value that doesn't
    /// read, naming it, where it skipped the row or took a default. (An
    /// Event's UID is in a `STRICT` table and always reads.)
    #[test]
    fn every_reader_of_a_loose_table_stops_on_a_value_that_doesnt_read() {
        let at = |damaged: &Damaged| StoredRow::calendar(damaged.calendar.0);
        let object = |damaged: &Damaged| {
            let id = damaged
                .store
                .connection()
                .query_row("SELECT id FROM caldav_server_object", [], |row| row.get(0))
                .unwrap();
            StoredRow::in_calendar("caldav_server_object", id, damaged.calendar.0)
        };
        let modification = StoredRow::of("journal_event_modification", 1);

        let d =
            damaged("UPDATE calendar SET url = X'00' WHERE id = (SELECT MAX(id) FROM calendar)");
        let stop = stop_of(|| drop(d.store.calendar_urls(AccountId(d.account))));
        assert_eq!(stop, malfunction_line(at(&d), "url"));

        let d = damaged("UPDATE calendar SET synced = 'yes'");
        let stop = stop_of(|| drop(d.store.server_calendars(AccountId(d.account))));
        assert_eq!(stop, malfunction_line(at(&d), "synced"));
        let stop = stop_of(|| drop(d.store.server_calendar_states()));
        assert_eq!(stop, malfunction_line(at(&d), "synced"));

        let d = damaged("UPDATE caldav_server_object SET etag = X'00'");
        let stop = stop_of(|| drop(d.store.known_server_resources(d.calendar)));
        assert_eq!(stop, malfunction_line(object(&d), "etag"));

        let d = damaged("UPDATE caldav_server_object SET uid = X'00'");
        let stop = stop_of(|| drop(d.store.uid_at(d.calendar, "/cal/u.ics")));
        assert_eq!(stop, malfunction_line(object(&d), "uid"));

        let d = damaged("UPDATE caldav_server_object SET attendees = 'not a list'");
        let stop = stop_of(|| drop(d.store.has_guests(d.calendar, "u")));
        assert_eq!(stop, malfunction_line(object(&d), "attendees"));

        let d = damaged("UPDATE journal_event_modification SET undone = 'maybe'");
        let stop = stop_of(|| drop(d.store.journal_transactions()));
        assert_eq!(stop, malfunction_line(modification, "undone"));
        let stop = stop_of(|| drop(d.store.journal_event_modifications(JournalTransactionId(1))));
        assert_eq!(stop, malfunction_line(modification, "undone"));
    }

    /// The Server Object of a UID is a CalDAV Account's, which always has
    /// Own Addresses: one stored without stops FreeCal, where it was read
    /// as the Local Account's none, so every attendee counted as a guest.
    #[test]
    fn a_caldav_account_without_own_addresses_stops_freecal() {
        let d = damaged("UPDATE account SET own_addresses = NULL WHERE provider != 'local'");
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
