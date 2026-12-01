//! The SQL of the tables `event_version` and `snapshot`, which only the
//! [`SnapshotWriter`](super::SnapshotWriter) and [`super::recompute_instants`]
//! call (ADR 0018, "Who may write").

use rusqlite::{Transaction, params};

use super::{SnapshotId, TransactionOrigin, UndoOf};
use crate::event::{RecurrenceId, RepeatRule};
use crate::journal::JournalEventId;
use crate::store::StoredEvent;
use crate::{CalendarId, CoreError, EventId, Result};

/// Inserts a Snapshot of `origin` made at `made_at`, the next in the line,
/// the Undo `undo` where there is one.
pub(super) fn insert_snapshot(
    sql: &Transaction,
    origin: TransactionOrigin,
    made_at: i64,
    undo: Option<&UndoOf>,
) -> Result<SnapshotId> {
    let (origin, user_action) = origin.stored_as();
    sql.execute(
        "INSERT INTO snapshot (made_at, origin, user_action, undoes, undo_uid, \
         undo_over_later_change) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            made_at,
            origin,
            user_action,
            undo.map(|undo| undo.undoes.0),
            undo.and_then(|undo| undo.uid.as_deref()),
            undo.is_some_and(|undo| undo.over_later_change),
        ],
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

/// Ends the current Event Version `id` in `snapshot`. One that began in
/// `snapshot` is refused by the Local Store (a zero-length Event Version
/// only in an Incoming Sync Snapshot): a step writes each Event once.
pub(super) fn end(sql: &Transaction, id: EventId, snapshot: SnapshotId) -> Result<()> {
    match sql.execute(
        "UPDATE event_version SET \"end\" = ?2 WHERE id = ?1 AND \"end\" IS NULL",
        params![id.0, snapshot.0],
    )? {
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
/// left without Event Versions. As every other Snapshot has one (the Store
/// Check's `snapshot_has_event_version`), those are the ones it emptied.
pub(super) fn remove_calendar(sql: &Transaction, calendar: CalendarId) -> Result<()> {
    sql.execute(
        "DELETE FROM event_version WHERE calendar_id = ?1",
        [calendar.0],
    )?;
    sql.execute(
        "DELETE FROM snapshot \
         WHERE NOT EXISTS (SELECT 1 FROM event_version WHERE \"begin\" = snapshot.id) \
           AND NOT EXISTS (SELECT 1 FROM event_version WHERE \"end\" = snapshot.id)",
        [],
    )?;
    Ok(())
}
