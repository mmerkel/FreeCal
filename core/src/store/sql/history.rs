//! The writes, beside the Entry Versions and Snapshots ([`crate::history`]),
//! that the Calendar History's Write Permission covers: removing Send
//! Failures and deleting Calendars and accounts. Each takes a
//! [`HistoryWritePermission`], which only [`crate::history`] can make, and is
//! a method of a [`DatabaseTransaction`].

use rusqlite::params;

use crate::history::HistoryWritePermission;
use crate::store::DatabaseTransaction;
use crate::{AccountId, CalendarId, CoreError, Result};

impl DatabaseTransaction<'_> {
    /// (new term, code only) Deletes the Send Failure of each UID that differs
    /// no more between the two Current-Version Marks, so that the UID's next
    /// change doesn't show why an earlier one wasn't sent.
    pub(crate) fn delete_settled_send_failures(&self, _: &HistoryWritePermission) -> Result<()> {
        self.tx.execute(
            "DELETE FROM send_failure WHERE NOT EXISTS \
               (SELECT 1 FROM differing_event_entry AS differing \
                WHERE differing.calendar_id = send_failure.calendar_id \
                  AND differing.uid = send_failure.uid)",
            [],
        )?;
        Ok(())
    }

    /// (new term, code only) Deletes the Send Failure of the UID `uid` in a
    /// Calendar, if any, once the server took it.
    pub(crate) fn delete_send_failure(
        &self,
        _: &HistoryWritePermission,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<()> {
        self.tx.execute(
            "DELETE FROM send_failure WHERE calendar_id = ?1 AND uid = ?2",
            params![calendar_id.0, uid],
        )?;
        Ok(())
    }

    /// Deletes the Calendar row `id`, once the Calendar History has
    /// deleted its Entry Versions (`history::remove_calendar`). Its Server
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
