//! The writes, beside the Entry Versions and Snapshots ([`crate::history`]),
//! that the Calendar History's Write Permission covers: adding and resetting
//! Unsent Changes (until ticket 192) and deleting Calendars and accounts. Each
//! takes a [`HistoryWritePermission`], which only [`crate::history`] can
//! make, and is a method of a [`DatabaseTransaction`].

use rusqlite::params;

use crate::history::HistoryWritePermission;
use crate::store::{DatabaseTransaction, EventEntryId};
use crate::{AccountId, CalendarId, CoreError, Result};

impl DatabaseTransaction<'_> {
    /// Adds the Event Entry `event_entry` to the Unsent Changes, as changed at
    /// `since`, if its Calendar is a server Calendar; one already there
    /// keeps its `since`.
    pub(crate) fn add_unsent_change(
        &self,
        _: &HistoryWritePermission,
        event_entry: EventEntryId,
        since: i64,
    ) -> Result<()> {
        self.tx.execute(
            "INSERT INTO unsent_change (event_entry, since) \
             SELECT event_entry.id, ?2 \
             FROM event_entry JOIN calendar ON calendar.id = event_entry.calendar_id \
             WHERE event_entry.id = ?1 AND calendar.url IS NOT NULL \
             ON CONFLICT DO NOTHING",
            params![event_entry.0, since],
        )?;
        Ok(())
    }

    /// (new term, code only) Deletes the Unsent Changes of the server Calendar
    /// `calendar_id` whose Event Entry has the server's Current-Version Mark on
    /// its current Entry Version, or neither, and adds the Event Entries of
    /// the UID `uids` where the two differ, as changed at `since`; the others
    /// keep their time and Send Failure. So after an Incoming Sync that moved
    /// the marks of `uids`, exactly what differs is an Unsent Change, as the
    /// Store Check's `what_differs_is_unsent` held before it. Returns whether
    /// it changed any. Until ticket 192 reads what differs from the marks.
    pub(crate) fn reset_unsent_changes<'u>(
        &self,
        _: &HistoryWritePermission,
        calendar_id: CalendarId,
        uids: impl IntoIterator<Item = &'u str>,
        since: i64,
    ) -> Result<bool> {
        let deleted = self.tx.execute(
            "DELETE FROM unsent_change WHERE event_entry IN \
               (SELECT event_entry.id FROM unsent_change \
                JOIN event_entry ON event_entry.id = unsent_change.event_entry \
                LEFT JOIN current_entry_version AS current \
                  ON current.event_entry = event_entry.id \
                WHERE event_entry.calendar_id = ?1 AND event_entry.server_version IS current.id)",
            [calendar_id.0],
        )?;
        let mut add = self.tx.prepare_cached(
            "INSERT INTO unsent_change (event_entry, since) \
             SELECT event_entry.id, ?3 FROM event_entry \
             JOIN calendar ON calendar.id = event_entry.calendar_id \
             LEFT JOIN current_entry_version AS current ON current.event_entry = event_entry.id \
             WHERE event_entry.calendar_id = ?1 AND event_entry.uid = ?2 \
               AND calendar.url IS NOT NULL AND event_entry.server_version IS NOT current.id \
             ON CONFLICT DO NOTHING",
        )?;
        let mut added = 0;
        for uid in uids {
            added += add.execute(params![calendar_id.0, uid, since])?;
        }
        Ok(deleted + added > 0)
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
