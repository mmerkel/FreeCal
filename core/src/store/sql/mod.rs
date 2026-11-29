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

use std::collections::HashSet;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, Value, ValueRef};
use rusqlite::{OptionalExtension, Row, ToSql, params, params_from_iter};

use super::{KeptUnsentChange, RangeEvent, Store, StoredEvent, Uid, UidEvent};
use crate::event::{
    EventFields, ExcludedDates, RecurrenceId, ServerObject, StoredRange, StoredWhen,
};
use crate::guests;
use crate::journal::{
    JournalEventId, JournalEventModification, JournalTransactionId, TransactionOrigin,
};
use crate::read_only::ReadOnly;
use crate::remote::SyncPoint;
use crate::sync_status::SyncRecord;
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

/// The integer in column `index` of `row`, untrusted: none for a value of
/// another type, as one that can't be read.
fn integer(row: &Row, index: usize) -> rusqlite::Result<Option<i64>> {
    Ok(match row.get(index)? {
        Value::Integer(value) => Some(value),
        _ => None,
    })
}

/// The text in column `index` of `row`, untrusted: none for a value of
/// another type, as one that can't be read.
fn text(row: &Row, index: usize) -> rusqlite::Result<Option<String>> {
    Ok(match row.get(index)? {
        Value::Text(value) => Some(value),
        _ => None,
    })
}

/// A Recurring Event's stored excluded dates, untrusted: a text with one
/// that doesn't read, or a value that isn't text, doesn't read, a Local
/// Store malfunction ([`event_fields`]).
impl FromSql for ExcludedDates {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        ExcludedDates::read(value.as_str()?).ok_or(FromSqlError::InvalidType)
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
        RecurrenceId::read(value.as_str()?).ok_or(FromSqlError::InvalidType)
    }
}

/// The Sync Record in columns 1 to 3 of `row`; a part with a value of
/// another type is left out, as one that can't be read.
fn sync_record(row: &Row) -> rusqlite::Result<SyncRecord> {
    Ok(SyncRecord::from_stored(
        integer(row, 1)?,
        text(row, 2)?.as_deref(),
        integer(row, 3)?,
    ))
}

/// The rows whose values have the types asked for. A row with a value of
/// another type is skipped rather than keeping the Local Store from opening;
/// it reads as unreadable later, like any value FreeCal didn't write.
fn readable<T>(rows: impl Iterator<Item = rusqlite::Result<T>>) -> Result<Vec<T>> {
    let mut readable = Vec::new();
    for row in rows {
        match row {
            Ok(row) => readable.push(row),
            Err(
                rusqlite::Error::InvalidColumnType(..)
                | rusqlite::Error::FromSqlConversionFailure(..)
                | rusqlite::Error::IntegralValueOutOfRange(..),
            ) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(readable)
}

/// The columns [`event_fields`] reads, in its order, which the Change
/// Journal's Journal Event Modifications share with the `event` table.
const EVENT_FIELDS: &str = "title, all_day, start_at, end_at, start_zone, end_zone, location, \
     description, description_html, zone_pinned, rrule, exdates, recurrence_id";

/// What tells whether a UID's Events have guests ([`guests::has_guests`]):
/// the attendees of its Corresponding Server Object and the Own Addresses
/// of its Account, in a query joining both.
const GUESTS_COLUMNS: &str = "caldav_server_object.attendees, account.own_addresses";

/// Whether the UID's Events have guests, from [`GUESTS_COLUMNS`] at
/// `first` in `row`: none for a UID without a Server Object, whose
/// attendees are NULL as the join found none. Untrusted, so a value of
/// another type than text is taken as one FreeCal can't read.
fn has_guests(row: &Row, first: usize) -> rusqlite::Result<bool> {
    let attendees = match row.get(first)? {
        Value::Null => None,
        Value::Text(text) => Some(text),
        _ => Some(String::new()),
    };
    let own_addresses = text(row, first + 1)?;
    Ok(guests::has_guests(
        attendees.as_deref(),
        own_addresses.as_deref(),
    ))
}

/// A Stored Event Row: a row holding an Event's stored values, named when
/// one of them doesn't read: its table, its ID there (an Event's ID; in
/// `journal_event_modification`, the Journal Event ID; in `unsent_change`,
/// its row ID) and its Calendar's ID.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StoredEventRow {
    pub table: &'static str,
    pub id: i64,
    pub calendar_id: i64,
}

impl StoredEventRow {
    fn event(id: i64, calendar_id: i64) -> Self {
        Self {
            table: "event",
            id,
            calendar_id,
        }
    }
}

/// Reads [`EVENT_FIELDS`] starting at column `first` of the Event `at`. A
/// value that doesn't read, as its column's type or as FreeCal stores it
/// ([`EventFields::unreadable_field`]), is a Local Store Malfunction:
/// FreeCal stops ([`malfunction`]).
fn event_fields(row: &Row, first: usize, at: StoredEventRow) -> EventFields {
    let fields = EventFields {
        title: column(row, first, 0, at),
        when: StoredWhen {
            all_day: column(row, first, 1, at),
            start: column(row, first, 2, at),
            end: column(row, first, 3, at),
            start_zone: column(row, first, 4, at),
            end_zone: column(row, first, 5, at),
        },
        location: column(row, first, 6, at),
        description: column(row, first, 7, at),
        description_html: column(row, first, 8, at),
        zone_pinned: column(row, first, 9, at),
        rule: column(row, first, 10, at),
        exdates: column(row, first, 11, at),
        recurrence_id: column(row, first, 12, at),
    };
    if let Some(field) = fields.unreadable_field() {
        malfunction(at, field);
    }
    fields
}

/// The value of the `index`th of [`EVENT_FIELDS`], read from column `first
/// + index` of the Event `at`; FreeCal stops when it doesn't read.
fn column<T: FromSql>(row: &Row, first: usize, index: usize, at: StoredEventRow) -> T {
    row.get(first + index).unwrap_or_else(|_| {
        let name = EVENT_FIELDS.split(", ").nth(index);
        malfunction(at, name.unwrap_or("a column past EVENT_FIELDS"))
    })
}

/// Stops FreeCal on the stored value `field` of the row `at` that doesn't
/// read: a Local Store Malfunction, a bug or a hand-made change, from which
/// FreeCal sends and writes nothing more (ADR 0021, case 1). The shell's
/// panic hook writes the Log line and ends the process; the open Database
/// Transaction is rolled back.
pub(crate) fn malfunction(at: StoredEventRow, field: &str) -> ! {
    panic!("{}", malfunction_line(at, field))
}

/// The panic's message for [`malfunction`]: the IDs and the field, no Event
/// content. The panic hook passes it through `logged()` (`panic_line`).
fn malfunction_line(at: StoredEventRow, field: &str) -> String {
    format!(
        "Local Store Malfunction: the field {} of {} {} in Calendar {} doesn't read",
        field, at.table, at.id, at.calendar_id,
    )
}

/// Reads `calendar_id` at column `first` and [`EVENT_FIELDS`] after it, of
/// the Event `event_id`.
fn stored_event(row: &Row, first: usize, event_id: i64) -> rusqlite::Result<StoredEvent> {
    let calendar_id = row.get(first)?;
    Ok(StoredEvent {
        calendar_id: CalendarId(calendar_id),
        fields: event_fields(row, first + 1, StoredEventRow::event(event_id, calendar_id)),
    })
}

/// An Event read as `id, calendar_id, uid,` then [`EVENT_FIELDS`].
fn uid_event(row: &Row) -> rusqlite::Result<UidEvent> {
    let (id, calendar_id) = (row.get(0)?, row.get(1)?);
    Ok(UidEvent {
        id: EventId(id),
        calendar_id: CalendarId(calendar_id),
        uid: row.get(2)?,
        fields: event_fields(row, 3, StoredEventRow::event(id, calendar_id)),
    })
}

impl Store {
    pub fn list_accounts(&self) -> Result<Vec<Account>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, provider, url, username FROM account ORDER BY id")?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, provider, url, username)| {
                Ok(Account {
                    id: AccountId(id),
                    provider: Provider::parse(&provider)
                        .ok_or(CoreError::UnknownProvider(provider))?,
                    server: url
                        .zip(username)
                        .map(|(url, username)| ServerLogin { url, username }),
                })
            })
            .collect()
    }

    /// Where the keyring keeps the Account's secret; none for the Local
    /// Account.
    pub fn account_keyring_key(&self, id: AccountId) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT keyring_key FROM account WHERE id = ?1",
                [id.0],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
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
                Ok(Calendar {
                    id: CalendarId(row.get(0)?),
                    account_id: AccountId(row.get(1)?),
                    name: row.get(2)?,
                    // A stored colour is untrusted like every stored field.
                    colour: Colour::parse(&row.get::<_, String>(3)?).unwrap_or_default(),
                    shown: row.get(4)?,
                    read_only: ReadOnly::calendar(row.get(5)?, row.get(6)?).calendar_read_only(),
                    server_read_only: row.get(6)?,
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
            .prepare("SELECT url FROM calendar WHERE account_id = ?1 AND url IS NOT NULL")?;
        let urls = readable(stmt.query_map([account_id.0], |row| row.get(0))?)?;
        Ok(urls.into_iter().collect())
    }

    /// Each Calendar of a server Account with its address on the server and
    /// how far it is synced: none until its first sync finished.
    pub fn server_calendars(&self, account_id: AccountId) -> Result<Vec<CalendarToSync>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, synced, sync_token FROM calendar \
             WHERE account_id = ?1 AND url IS NOT NULL ORDER BY id",
        )?;
        readable(stmt.query_map([account_id.0], |row| {
            let synced: bool = row.get(2)?;
            Ok((
                CalendarId(row.get(0)?),
                row.get(1)?,
                synced
                    .then(|| row.get(3).map(|token| SyncPoint { token }))
                    .transpose()?,
            ))
        })?)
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
        readable(stmt.query_map([], |row| {
            // Read as `server_calendars` reads it, so that the Sync Status
            // and the next sync agree.
            let synced: bool = row.get(6)?;
            Ok(ServerCalendarState {
                calendar_id: CalendarId(row.get(0)?),
                account_id: AccountId(row.get(4)?),
                record: sync_record(row)?,
                unsent_changes: row.get(5)?,
                first_sync_unfinished: !synced,
            })
        })?)
    }

    /// Each server Account with its Sync Record, in the order they were
    /// added.
    pub fn account_sync_records(&self) -> Result<Vec<(AccountId, SyncRecord)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, last_sync_at, last_sync_outcome, last_synced_at FROM account \
             WHERE provider != 'local' ORDER BY id",
        )?;
        readable(stmt.query_map([], |row| Ok((AccountId(row.get(0)?), sync_record(row)?)))?)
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
                "SELECT href, etag, data FROM caldav_server_object \
                 WHERE calendar_id = ?1 AND uid = ?2",
                params![calendar_id.0, uid],
                |row| {
                    Ok(ServerObject {
                        href: row.get(0)?,
                        etag: row.get(1)?,
                        data: row.get(2)?,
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
                |row| has_guests(row, 0),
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
                |row| Ok(ReadOnly::calendar(row.get(0)?, row.get(1)?)),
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
                &format!("SELECT calendar_id, {EVENT_FIELDS} FROM event WHERE id = ?1"),
                [id.0],
                |row| stored_event(row, 0, id.0),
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
            "SELECT id, calendar_id, uid, {EVENT_FIELDS} FROM event WHERE {condition} ORDER BY id"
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
            .prepare("SELECT uid FROM event WHERE calendar_id = ?1")?;
        let uids = readable(stmt.query_map([calendar_id.0], |row| row.get(0))?)?;
        Ok(uids.into_iter().collect())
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
                    let (id, calendar_id) = (row.get(0)?, row.get(1)?);
                    Ok(RangeEvent {
                        id: EventId(id),
                        calendar_id: CalendarId(calendar_id),
                        uid: row.get(2)?,
                        start_utc: row.get(3)?,
                        has_guests: has_guests(row, 4)?,
                        fields: event_fields(row, 6, StoredEventRow::event(id, calendar_id)),
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(events)
    }

    pub fn last_used_view(&self) -> Result<View> {
        let stored: String = self
            .conn
            .query_row("SELECT view FROM app_state", [], |row| row.get(0))?;
        Ok(View::parse(&stored))
    }

    pub fn sidebar(&self) -> Result<SidebarState> {
        let (shown, width) = self.conn.query_row(
            "SELECT sidebar_shown, sidebar_width FROM app_state",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok(sidebar_state(shown, width))
    }

    pub fn settings(&self) -> Result<Settings> {
        let (appearance, run_in_background, start_at_login): (String, Value, Value) =
            self.conn.query_row(
                "SELECT appearance, run_in_background, start_at_login FROM app_state",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
        let defaults = Settings::default();
        Ok(Settings {
            appearance: Appearance::parse(&appearance),
            run_in_background: stored_switch(run_in_background, defaults.run_in_background),
            start_at_login: stored_switch(start_at_login, defaults.start_at_login),
        })
    }

    /// The Event `id` with its UID.
    pub(crate) fn event_and_uid(&self, id: EventId) -> Result<Option<(String, StoredEvent)>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT uid, calendar_id, {EVENT_FIELDS} FROM event WHERE id = ?1"),
                [id.0],
                |row| Ok((row.get(0)?, stored_event(row, 1, id.0)?)),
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
                    "SELECT id, calendar_id, {EVENT_FIELDS} FROM event \
                     WHERE journal_event_id = ?1 AND uid = ?2"
                ),
                params![id.0, uid],
                |row| {
                    let id = row.get(0)?;
                    Ok((EventId(id), stored_event(row, 1, id)?))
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
                |row| Ok(JournalEventId(row.get(0)?)),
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
                "SELECT uid FROM unsent_change WHERE calendar_id = ?1 \
                 GROUP BY uid ORDER BY MIN(rowid)",
            )?
            .query_map([calendar_id.0], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }

    /// The Unsent Changes of the UID `uid` in a Calendar, whatever their
    /// recurrence IDs, as the Local Store keeps them, untrusted, in the
    /// order they were added. A Send Failure that isn't text counts as none;
    /// a recurrence ID that doesn't read stops FreeCal ([`malfunction`]).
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
                let at = StoredEventRow {
                    table: "unsent_change",
                    id: row.get(3)?,
                    calendar_id: calendar_id.0,
                };
                Ok(KeptUnsentChange {
                    recurrence_id: row
                        .get(0)
                        .unwrap_or_else(|_| malfunction(at, "recurrence_id")),
                    since: integer(row, 1)?,
                    send_failure: text(row, 2)?,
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
               undo_changed_nothing \
             FROM journal_transaction JOIN journal_event_modification \
               ON journal_transaction.id = journal_event_modification.journal_transaction_id \
             ORDER BY journal_transaction.id DESC, journal_event_modification.id",
        )?;
        let mut rows = stmt.query([])?;
        let mut stored: Vec<StoredJournalTransaction> = Vec::new();
        while let Some(row) = rows.next()? {
            let id = JournalTransactionId(row.get(0)?);
            if stored.last().is_none_or(|last| last.id != id) {
                stored.push(StoredJournalTransaction {
                    id,
                    origin: TransactionOrigin::recorded(
                        &text(row, 1)?.unwrap_or_default(),
                        text(row, 9)?.as_deref(),
                    ),
                    made_at: integer(row, 2)?.unwrap_or_default(),
                    undoes: integer(row, 3)?.map(JournalTransactionId),
                    undo_changed_nothing: integer(row, 10)?.unwrap_or_default() != 0,
                    modifications: Vec::new(),
                });
            }
            let version = |calendar, title| -> rusqlite::Result<_> {
                let title = text(row, title)?;
                Ok(integer(row, calendar)?.map(|calendar| (CalendarId(calendar), title)))
            };
            let previous = version(5, 6)?;
            let made = version(7, 8)?;
            if let Some(last) = stored.last_mut() {
                last.modifications.push(StoredModificationOutline {
                    undone: integer(row, 4)?.unwrap_or_default() != 0,
                    previous,
                    made,
                });
            }
        }
        Ok(stored)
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
                let created = row.get::<_, Option<i64>>(11)?.is_none();
                let made_calendar = integer(row, 9)?;
                let made_title = text(row, 10)?;
                Ok(JournalEventModification {
                    id: row.get(0)?,
                    journal_transaction: JournalTransactionId(row.get(1)?),
                    origin: TransactionOrigin::recorded(
                        &row.get::<_, String>(2)?,
                        text(row, 4)?.as_deref(),
                    ),
                    made_at: row.get(3)?,
                    event_id: JournalEventId(row.get(5)?),
                    uid: row.get(6)?,
                    hash: row.get(7)?,
                    undone: row.get(8)?,
                    made: made_calendar
                        .map(|calendar| (CalendarId(calendar), made_title.unwrap_or_default())),
                    previous: if created {
                        None
                    } else {
                        let calendar_id = row.get(11)?;
                        let at = StoredEventRow {
                            table: "journal_event_modification",
                            id: row.get(5)?,
                            calendar_id,
                        };
                        Some(StoredEvent {
                            calendar_id: CalendarId(calendar_id),
                            fields: event_fields(row, 12, at),
                        })
                    },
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
        Ok(count.try_into().unwrap_or_default())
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
                row.get(0)
            })?)
    }

    /// Every Event's fields.
    pub(crate) fn all_event_fields(&self) -> Result<Vec<(EventId, EventFields)>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, calendar_id, {EVENT_FIELDS} FROM event"
        ))?;
        let events = stmt
            .query_map([], |row| {
                let (id, calendar_id) = (row.get(0)?, row.get(1)?);
                Ok((
                    EventId(id),
                    event_fields(row, 2, StoredEventRow::event(id, calendar_id)),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(events)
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

/// A stored on/off setting is untrusted like every stored field; anything
/// but 0 or 1 is its default.
fn stored_switch(stored: Value, default: bool) -> bool {
    match stored {
        Value::Integer(0) => false,
        Value::Integer(1) => true,
        _ => default,
    }
}

/// Reads the sidebar's stored columns, which are untrusted like every stored
/// field: anything but 0 shows the sidebar, and anything but a positive number
/// is the default width.
fn sidebar_state(shown: Value, width: Value) -> SidebarState {
    let width = match width {
        Value::Real(width) if width.is_finite() && width > 0.0 => Some(width),
        Value::Integer(width) if width > 0 => Some(width as f64),
        _ => None,
    };
    SidebarState {
        shown: !matches!(shown, Value::Integer(0)),
        width,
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

    use super::{StoredEventRow, malfunction_line, shown_events_sql};
    use crate::store::schema::migrate;

    /// The panic's message names the row and the field, and nothing of the
    /// value that didn't read.
    #[test]
    fn a_malfunction_names_the_row_and_the_field() {
        let at = StoredEventRow {
            table: "event",
            id: 12,
            calendar_id: 3,
        };

        assert_eq!(
            malfunction_line(at, "rrule"),
            "Local Store Malfunction: the field rrule of event 12 in Calendar 3 doesn't read"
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
}
