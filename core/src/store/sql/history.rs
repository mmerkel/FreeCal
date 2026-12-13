//! The writes, beside the Event Versions and Snapshots ([`crate::history`]),
//! that the Calendar History's Write Permission covers: adding Unsent
//! Changes (until ticket 192) and deleting Calendars and accounts. Each
//! takes a [`HistoryWritePermission`], which only [`crate::history`] can
//! make, and is a method of a [`DatabaseTransaction`].

use rusqlite::params;

use crate::history::HistoryWritePermission;
use crate::store::{DatabaseTransaction, EventId};
use crate::{AccountId, CalendarId, CoreError, Result};

impl DatabaseTransaction<'_> {
    /// Adds the Event `event` to the Unsent Changes, as changed at
    /// `since`, if its Calendar is a server Calendar; one already there
    /// keeps its `since`.
    pub(crate) fn add_unsent_change(
        &self,
        _: &HistoryWritePermission,
        event: EventId,
        since: i64,
    ) -> Result<()> {
        self.tx.execute(
            "INSERT INTO unsent_change (event, since) \
             SELECT event.id, ?2 FROM event JOIN calendar ON calendar.id = event.calendar_id \
             WHERE event.id = ?1 AND calendar.url IS NOT NULL \
             ON CONFLICT DO NOTHING",
            params![event.0, since],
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
