//! The SQL of the tables `event_version` and `snapshot`, which only the
//! [`SnapshotWriter`](super::SnapshotWriter) and [`super::write_instants`]
//! call (ADR 0018, "Who may write").

use rusqlite::{Transaction, params};

use super::{SnapshotId, TransactionOrigin};
use crate::event::{RecurrenceId, RepeatRule};
use crate::journal::JournalEventId;
use crate::store::StoredEvent;
use crate::{CalendarId, CoreError, EventId, Result};

/// Inserts a Snapshot of `origin` made at `made_at`, the next in the line.
pub(super) fn insert_snapshot(
    sql: &Transaction,
    origin: TransactionOrigin,
    made_at: i64,
) -> Result<SnapshotId> {
    let (origin, user_action) = origin.stored_as();
    sql.execute(
        "INSERT INTO snapshot (made_at, origin, user_action) VALUES (?1, ?2, ?3)",
        params![made_at, origin, user_action],
    )?;
    Ok(SnapshotId(sql.last_insert_rowid()))
}

/// Inserts `event` with the UID `uid` and the derived UTC instants
/// `(start_utc, end_utc)` as an Event Version beginning in `snapshot`,
/// carrying the Change Journal's `journal_event_id`, none for a new Event.
pub(super) fn insert(
    sql: &Transaction,
    snapshot: SnapshotId,
    journal_event_id: Option<JournalEventId>,
    uid: &str,
    event: &StoredEvent,
    (start_utc, end_utc): (i64, i64),
) -> Result<EventId> {
    let fields = &event.fields;
    let times_text = fields.times.columns();
    sql.execute(
        "INSERT INTO event_version (journal_event_id, uid, calendar_id, title, all_day, \
         start_at, end_at, start_zone, end_zone, start_utc, end_utc, location, description, \
         description_html, zone_pinned, rrule, exdates, recurrence_id, \"begin\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
           ?18, ?19)",
        params![
            journal_event_id.map(|id| id.0),
            uid,
            event.calendar_id.0,
            fields.title,
            times_text.all_day,
            times_text.start,
            times_text.end,
            times_text.start_zone,
            times_text.end_zone,
            start_utc,
            end_utc,
            fields.location,
            fields.description,
            fields.description_html,
            fields.zone_pinned,
            fields.rule.as_ref().map(RepeatRule::text),
            fields.exdates,
            fields.recurrence_id.as_ref().map(RecurrenceId::as_obtained),
            snapshot.0,
        ],
    )?;
    Ok(EventId(sql.last_insert_rowid()))
}

/// Ends the current Event Version `id` in `snapshot`, or deletes it if it
/// began in `snapshot`: no Snapshot's state held it.
pub(super) fn end(sql: &Transaction, id: EventId, snapshot: SnapshotId) -> Result<()> {
    let ended = sql.execute(
        "UPDATE event_version SET \"end\" = ?2 \
         WHERE id = ?1 AND \"end\" IS NULL AND \"begin\" IS NOT ?2",
        params![id.0, snapshot.0],
    )?;
    let deleted = sql.execute(
        "DELETE FROM event_version WHERE id = ?1 AND \"end\" IS NULL AND \"begin\" = ?2",
        params![id.0, snapshot.0],
    )?;
    match ended + deleted {
        0 => Err(CoreError::EventNotFound),
        _ => Ok(()),
    }
}

/// Writes the current Event Version `id`'s derived UTC instants.
pub(super) fn write_instants(
    sql: &Transaction,
    id: EventId,
    (start_utc, end_utc): (i64, i64),
) -> Result<()> {
    sql.execute(
        "UPDATE event_version SET start_utc = ?2, end_utc = ?3 \
         WHERE id = ?1 AND \"end\" IS NULL",
        params![id.0, start_utc, end_utc],
    )?;
    Ok(())
}

/// Deletes the Event Versions of the Calendar `calendar`, and the Snapshots
/// they began or ended in that are left without Event Versions.
pub(super) fn remove_calendar(sql: &Transaction, calendar: CalendarId) -> Result<()> {
    let snapshots = sql
        .prepare(
            "SELECT \"begin\" FROM event_version WHERE calendar_id = ?1 AND \"begin\" IS NOT NULL \
             UNION SELECT \"end\" FROM event_version WHERE calendar_id = ?1 AND \"end\" IS NOT NULL",
        )?
        .query_map([calendar.0], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    sql.execute(
        "DELETE FROM event_version WHERE calendar_id = ?1",
        [calendar.0],
    )?;
    for snapshot in snapshots {
        delete_snapshot_if_empty(sql, SnapshotId(snapshot))?;
    }
    Ok(())
}

/// Deletes the Snapshot `snapshot` if no Event Version begins or ends in
/// it.
pub(super) fn delete_snapshot_if_empty(sql: &Transaction, snapshot: SnapshotId) -> Result<()> {
    sql.prepare_cached(
        "DELETE FROM snapshot WHERE id = ?1 \
           AND NOT EXISTS (SELECT 1 FROM event_version WHERE \"begin\" = ?1) \
           AND NOT EXISTS (SELECT 1 FROM event_version WHERE \"end\" = ?1)",
    )?
    .execute([snapshot.0])?;
    Ok(())
}
