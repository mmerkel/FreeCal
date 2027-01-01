//! The SQL of the tables `event_entry`, `entry_version`, `entry_version_span`,
//! `incoming_entry_version`, `snapshot` and `derived_utc_instants`, which only the
//! [`SnapshotWriter`](super::SnapshotWriter),
//! [`super::recompute_instants`], [`super::server_took`] and
//! [`super::remove_calendar`] call (ADR 0023, "Who may write").

use rusqlite::{Transaction, params};

use super::{SnapshotId, SnapshotOrigin};
use crate::comparison::EntryVersionContent;
use crate::event::{EventFields, EventTimesText, RecurrenceId, RepeatRule, rule};
use crate::store::{EntryVersionId, EventEntryId};
use crate::{CalendarId, CoreError, Result};

/// Inserts a Snapshot of `origin` made at `made_at`, the next in the line,
/// the Undo or the redo that takes back `undoes`, where there is one.
pub(super) fn insert_snapshot(
    sql: &Transaction,
    origin: SnapshotOrigin,
    made_at: i64,
    undoes: Option<SnapshotId>,
) -> Result<SnapshotId> {
    let (origin, user_action) = origin.stored_as();
    sql.prepare_cached(
        "INSERT INTO snapshot (made_at, origin, user_action, undoes) \
         VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute(params![
        made_at,
        origin,
        user_action,
        undoes.map(|undone| undone.0),
    ])?;
    Ok(SnapshotId(sql.last_insert_rowid()))
}

/// What an Entry Version stores of an Event, the columns its fields fill,
/// one list for writing them and for comparing them: a change that changes
/// none of them, nor the Event's Calendar, writes nothing.
#[derive(PartialEq)]
pub(super) struct EntryVersionColumns<'a> {
    title: &'a str,
    times: EventTimesText,
    location: &'a str,
    description: &'a str,
    description_html: bool,
    zone_pinned: bool,
    rrule: Option<&'a str>,
    exdates: String,
    recurrence_id: Option<String>,
    unimplemented: String,
}

impl<'a> EntryVersionColumns<'a> {
    pub(super) fn of(content: &'a EntryVersionContent) -> Self {
        let EntryVersionContent {
            fields,
            unimplemented,
        } = content;
        Self {
            title: &fields.title,
            times: fields.times().columns(),
            location: &fields.location,
            description: &fields.description,
            description_html: fields.description_html,
            zone_pinned: fields.zone_pinned,
            rrule: fields.rule().map(RepeatRule::text),
            exdates: fields.schedule.excluded_text(),
            recurrence_id: fields.recurrence_id.as_ref().map(RecurrenceId::to_text),
            unimplemented: unimplemented.canonical(),
        }
    }
}

/// Adds an Event Entry of the UID `uid` in the Calendar `calendar_id`,
/// with a new ID: an Exception where `is_exception`, whose Entry Versions
/// each hold a recurrence ID ([`insert`]).
pub(super) fn insert_event_entry(
    sql: &Transaction,
    calendar_id: CalendarId,
    uid: &str,
    is_exception: bool,
) -> Result<EventEntryId> {
    sql.prepare_cached(
        "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (?1, ?2, ?3)",
    )?
    .execute(params![calendar_id.0, uid, is_exception])?;
    Ok(EventEntryId(sql.last_insert_rowid()))
}

/// Inserts `content` as an Entry Version of the Event Entry `event_entry`,
/// with no Version Span yet. The Local Store
/// refuses a recurrence ID for one that isn't an Exception, and none for one
/// that is.
pub(super) fn insert(
    sql: &Transaction,
    event_entry: EventEntryId,
    content: &EntryVersionContent,
) -> Result<EntryVersionId> {
    let EntryVersionColumns {
        title,
        times,
        location,
        description,
        description_html,
        zone_pinned,
        rrule,
        exdates,
        recurrence_id,
        unimplemented,
    } = EntryVersionColumns::of(content);
    sql.prepare_cached(
        "INSERT INTO entry_version (event_entry, title, all_day, \
         start_at, end_at, start_zone, end_zone, location, description, \
         description_html, zone_pinned, rrule, exdates, recurrence_id, \
         unimplemented) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?
    .execute(params![
        event_entry.0,
        title,
        times.all_day,
        times.start,
        times.end,
        times.start_zone,
        times.end_zone,
        location,
        description,
        description_html,
        zone_pinned,
        rrule,
        exdates,
        recurrence_id,
        unimplemented,
    ])?;
    Ok(EntryVersionId(sql.last_insert_rowid()))
}

/// Opens a Version Span of the Entry Version `id` of the Event Entry
/// `event_entry` with `snapshot`, making it the user's version, and writes
/// the derived UTC instants of its fields `fields` under this build's time
/// zone rules, for every write alike. The Local Store refuses it while the
/// Event Entry has an open Version Span, and for an Exception whose
/// recurrence ID another current Exception of the UID has.
pub(super) fn open(
    sql: &Transaction,
    id: EntryVersionId,
    event_entry: EventEntryId,
    fields: &EventFields,
    snapshot: SnapshotId,
) -> Result<()> {
    sql.prepare_cached(
        "INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
         VALUES (?1, ?2, ?3)",
    )?
    .execute(params![id.0, event_entry.0, snapshot.0])?;
    let (start_utc, end_utc) = rule::span(fields);
    sql.prepare_cached(
        "INSERT INTO derived_utc_instants (event_entry, entry_version, all_day, start_utc, \
         end_utc) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?
    .execute(params![
        event_entry.0,
        id.0,
        fields.times().is_all_day(),
        start_utc,
        end_utc
    ])?;
    Ok(())
}

/// Records that the Incoming Sync Snapshot `snapshot` took in the Entry
/// Version `id`; the Local Store refuses it for any other Snapshot.
pub(super) fn take_in(sql: &Transaction, snapshot: SnapshotId, id: EntryVersionId) -> Result<()> {
    sql.prepare_cached(
        "INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (?1, ?2)",
    )?
    .execute(params![snapshot.0, id.0])?;
    Ok(())
}

/// Ends the open Version Span of the Event Entry `event_entry` with
/// `snapshot`, and deletes its derived UTC instants; `EventNotFound` where
/// it has none. One that began with `snapshot` is refused by the Local
/// Store (`end` after `begin`): a step writes each Event once.
pub(super) fn end(
    sql: &Transaction,
    event_entry: EventEntryId,
    snapshot: SnapshotId,
) -> Result<()> {
    let ended = sql
        .prepare_cached(
            "UPDATE entry_version_span SET \"end\" = ?2 WHERE event_entry = ?1 AND \"end\" IS NULL",
        )?
        .execute(params![event_entry.0, snapshot.0])?;
    if ended == 0 {
        return Err(CoreError::EventNotFound);
    }
    sql.prepare_cached("DELETE FROM derived_utc_instants WHERE event_entry = ?1")?
        .execute([event_entry.0])?;
    Ok(())
}

/// Writes the derived UTC instants of the Event Entry `event_entry`'s
/// current Entry Version, recomputed under other time zone rules. The
/// recompute read them in the same Database Transaction, so FreeCal stops
/// where they are gone.
pub(super) fn write_instants(
    sql: &Transaction,
    event_entry: EventEntryId,
    (start_utc, end_utc): (i64, i64),
) -> Result<()> {
    let written = sql
        .prepare_cached(
            "UPDATE derived_utc_instants SET start_utc = ?2, end_utc = ?3 WHERE event_entry = ?1",
        )?
        .execute(params![event_entry.0, start_utc, end_utc])?;
    assert_eq!(
        written, 1,
        "the recompute writes only derived UTC instants it read"
    );
    Ok(())
}

/// (new term, code only) Moves the server's Current-Version Marks of the UID
/// `uid` in the Calendar `calendar_id` to `versions`, what the server holds of
/// it, each Event Entry with one of its Entry Versions: an Event Entry of the
/// UID not among them has none after.
pub(super) fn move_server_marks(
    sql: &Transaction,
    calendar_id: CalendarId,
    uid: &str,
    versions: impl IntoIterator<Item = (EventEntryId, EntryVersionId)>,
) -> Result<()> {
    sql.prepare_cached(
        "UPDATE event_entry SET server_version = NULL \
         WHERE calendar_id = ?1 AND uid = ?2 AND server_version IS NOT NULL",
    )?
    .execute(params![calendar_id.0, uid])?;
    let mut mark =
        sql.prepare_cached("UPDATE event_entry SET server_version = ?2 WHERE id = ?1")?;
    for (event_entry, version) in versions {
        let marked = mark.execute(params![event_entry.0, version.0])?;
        assert_eq!(marked, 1, "the server's mark is for an Event Entry read");
    }
    Ok(())
}

/// Deletes the Event Entries of the Calendar `calendar` with their Entry
/// Versions, Version Spans, derived UTC instants and what Incoming Syncs
/// took in of them, and the
/// Snapshots left with none of these. As every other Snapshot has one (the
/// Store Check's `snapshot_has_version_span`), those are the ones it emptied.
/// The deletes are written out, not cascaded: a reference to an Entry
/// Version refuses its delete at commit (ADR 0023, "Keeping and dropping").
pub(super) fn remove_calendar(sql: &Transaction, calendar: CalendarId) -> Result<()> {
    let of_the_calendar = "(SELECT id FROM event_entry WHERE calendar_id = ?1)";
    sql.execute(
        &format!("DELETE FROM derived_utc_instants WHERE event_entry IN {of_the_calendar}"),
        [calendar.0],
    )?;
    sql.execute(
        &format!("DELETE FROM entry_version_span WHERE event_entry IN {of_the_calendar}"),
        [calendar.0],
    )?;
    sql.execute(
        &format!(
            "DELETE FROM incoming_entry_version WHERE entry_version IN \
             (SELECT id FROM entry_version WHERE event_entry IN {of_the_calendar})"
        ),
        [calendar.0],
    )?;
    sql.execute(
        "DELETE FROM event_entry WHERE calendar_id = ?1",
        [calendar.0],
    )?;
    sql.execute(
        "DELETE FROM snapshot \
         WHERE NOT EXISTS (SELECT 1 FROM entry_version_span WHERE \"begin\" = snapshot.id) \
           AND NOT EXISTS (SELECT 1 FROM entry_version_span WHERE \"end\" = snapshot.id) \
           AND NOT EXISTS (SELECT 1 FROM incoming_entry_version WHERE snapshot = snapshot.id)",
        [],
    )?;
    Ok(())
}
