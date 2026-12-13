//! The SQL of the tables `event`, `event_version` and `snapshot`, which only the
//! [`SnapshotWriter`](super::SnapshotWriter) and [`super::recompute_instants`]
//! call (ADR 0018, "Who may write").

use rusqlite::{Transaction, params};

use super::{SnapshotId, SnapshotOrigin, UndoOf};
use crate::event::{EventTimesText, RecurrenceId, RepeatRule, rule};
use crate::store::{EventId, EventVersionId, StoredEvent};
use crate::{CalendarId, CoreError, Result};

/// Inserts a Snapshot of `origin` made at `made_at`, the next in the line,
/// the Undo `undo` where there is one.
pub(super) fn insert_snapshot(
    sql: &Transaction,
    origin: SnapshotOrigin,
    made_at: i64,
    undo: Option<&UndoOf>,
) -> Result<SnapshotId> {
    let (origin, user_action) = origin.stored_as();
    sql.execute(
        "INSERT INTO snapshot (made_at, origin, user_action, undoes, \
         undo_over_later_change) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            made_at,
            origin,
            user_action,
            undo.map(|undo| undo.undoes.0),
            undo.is_some_and(|undo| undo.over_later_change),
        ],
    )?;
    Ok(SnapshotId(sql.last_insert_rowid()))
}

/// What an Event Version stores of an Event, the columns its fields fill,
/// one list for writing them and for comparing them: a change that changes
/// none of them writes nothing.
#[derive(PartialEq)]
pub(super) struct EventVersionColumns<'a> {
    calendar_id: CalendarId,
    title: &'a str,
    times: EventTimesText,
    location: &'a str,
    description: &'a str,
    description_html: bool,
    zone_pinned: bool,
    rrule: Option<&'a str>,
    exdates: String,
    recurrence_id: Option<String>,
}

impl<'a> EventVersionColumns<'a> {
    pub(super) fn of(event: &'a StoredEvent) -> Self {
        let fields = &event.fields;
        Self {
            calendar_id: event.calendar_id,
            title: &fields.title,
            times: fields.times().columns(),
            location: &fields.location,
            description: &fields.description,
            description_html: fields.description_html,
            zone_pinned: fields.zone_pinned,
            rrule: fields.rule().map(RepeatRule::text),
            exdates: fields.schedule.excluded_text(),
            recurrence_id: fields.recurrence_id.as_ref().map(RecurrenceId::to_text),
        }
    }
}

/// Adds the Event of the Calendar `calendar` with the UID `uid` and the
/// recurrence ID `recurrence_id`, with a new ID.
pub(super) fn insert_event(
    sql: &Transaction,
    calendar: CalendarId,
    uid: &str,
    recurrence_id: Option<&str>,
) -> Result<EventId> {
    sql.execute(
        "INSERT INTO event (calendar_id, uid, recurrence_id) VALUES (?1, ?2, ?3)",
        params![calendar.0, uid, recurrence_id],
    )?;
    Ok(EventId(sql.last_insert_rowid()))
}

/// Puts the Event `id`'s recurrence ID into the form `recurrence_id`
/// (ADR 0022).
pub(super) fn reform_event(
    sql: &Transaction,
    id: EventId,
    recurrence_id: Option<&str>,
) -> Result<()> {
    sql.execute(
        "UPDATE event SET recurrence_id = ?2 WHERE id = ?1",
        params![id.0, recurrence_id],
    )?;
    Ok(())
}

/// Inserts `event`, and its derived UTC instants, as an Event Version of
/// the Event `of` beginning in `snapshot`. `event`'s Calendar and
/// recurrence ID are its Event's.
pub(super) fn insert(
    sql: &Transaction,
    snapshot: SnapshotId,
    of: EventId,
    event: &StoredEvent,
) -> Result<()> {
    let (start_utc, end_utc) = rule::span(&event.fields);
    let EventVersionColumns {
        calendar_id: _,
        title,
        times,
        location,
        description,
        description_html,
        zone_pinned,
        rrule,
        exdates,
        recurrence_id: _,
    } = EventVersionColumns::of(event);
    sql.execute(
        "INSERT INTO event_version (event, title, all_day, \
         start_at, end_at, start_zone, end_zone, start_utc, end_utc, location, description, \
         description_html, zone_pinned, rrule, exdates, \"begin\") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            of.0,
            title,
            times.all_day,
            times.start,
            times.end,
            times.start_zone,
            times.end_zone,
            start_utc,
            end_utc,
            location,
            description,
            description_html,
            zone_pinned,
            rrule,
            exdates,
            snapshot.0,
        ],
    )?;
    Ok(())
}

/// Ends the current Event Version `id` in `snapshot`. One that began in
/// `snapshot` is refused by the Local Store (a zero-length Event Version
/// only in an Incoming Sync Snapshot): a step writes each Event once.
pub(super) fn end(sql: &Transaction, id: EventVersionId, snapshot: SnapshotId) -> Result<()> {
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
    id: EventVersionId,
    (start_utc, end_utc): (i64, i64),
) -> Result<()> {
    sql.execute(
        "UPDATE event_version SET start_utc = ?2, end_utc = ?3 \
         WHERE id = ?1 AND \"end\" IS NULL",
        params![id.0, start_utc, end_utc],
    )?;
    Ok(())
}

/// Deletes the Events of the Calendar `calendar` with their Event
/// Versions, and the Snapshots left without Event Versions. As every other
/// Snapshot has one (the Store Check's `snapshot_has_event_version`), those
/// are the ones it emptied.
pub(super) fn remove_calendar(sql: &Transaction, calendar: CalendarId) -> Result<()> {
    sql.execute("DELETE FROM event WHERE calendar_id = ?1", [calendar.0])?;
    sql.execute(
        "DELETE FROM snapshot \
         WHERE NOT EXISTS (SELECT 1 FROM event_version WHERE \"begin\" = snapshot.id) \
           AND NOT EXISTS (SELECT 1 FROM event_version WHERE \"end\" = snapshot.id)",
        [],
    )?;
    Ok(())
}
