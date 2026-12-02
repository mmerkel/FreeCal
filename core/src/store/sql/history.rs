//! The writes, beside the Event Versions and Snapshots ([`crate::history`]),
//! that the Calendar History's Write Permission covers: adding Unsent
//! Changes (until ticket 192) and deleting Calendars and accounts. Each
//! takes a [`HistoryWritePermission`], which only [`crate::history`] can
//! make, and is a method of a [`DatabaseTransaction`].

use rusqlite::params;

use crate::event::RecurrenceId;
use crate::history::HistoryWritePermission;
use crate::store::{CombinedEventKey, DatabaseTransaction};
use crate::{AccountId, CalendarId, CoreError, Result};

impl DatabaseTransaction<'_> {
    /// Adds the Combined Event Key `combined_event_key` of an Event to the
    /// Unsent Changes, as changed at `since`, if its Calendar is a server
    /// Calendar; one already there keeps its `since`.
    pub(crate) fn add_unsent_change(
        &self,
        _: &HistoryWritePermission,
        combined_event_key: &CombinedEventKey,
        since: i64,
    ) -> Result<()> {
        let CombinedEventKey {
            calendar_id,
            uid,
            recurrence_id,
        } = combined_event_key;
        self.tx.execute(
            "INSERT INTO unsent_change (calendar_id, uid, recurrence_id, since) \
             SELECT id, ?2, ?3, ?4 FROM calendar WHERE id = ?1 AND url IS NOT NULL \
             ON CONFLICT DO NOTHING",
            params![
                calendar_id.0,
                uid,
                recurrence_id.as_ref().map(RecurrenceId::as_obtained),
                since
            ],
        )?;
        Ok(())
    }

    /// Deletes the Calendar row `id`, once the Calendar History has
    /// deleted its Event Versions (`history::remove_calendar`). Its Server
    /// Objects go with it, by the schema's cascade.
    pub(crate) fn delete_calendar_row(
        &self,
        _: &HistoryWritePermission,
        id: CalendarId,
    ) -> Result<()> {
        match self
            .tx
            .execute("DELETE FROM calendar WHERE id = ?1", [id.0])?
        {
            0 => Err(CoreError::CalendarNotFound(id)),
            _ => Ok(()),
        }
    }

    /// Deletes the Account row `id`, once its Calendars are deleted.
    pub(crate) fn delete_account_row(
        &self,
        _: &HistoryWritePermission,
        id: AccountId,
    ) -> Result<()> {
        self.tx
            .execute("DELETE FROM account WHERE id = ?1", [id.0])?;
        Ok(())
    }
}
