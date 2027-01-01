//! The CalDAV table, `caldav_server_object` (ADR 0019): where each CalDAV
//! Server Object is and its ETag, with the one UID it holds, which no other
//! in its Calendar holds; and the Ignored Resources,
//! `caldav_ignored_resource`. The Sync Engine alone writes and reads them,
//! but for [`Store::has_guests`]: each write takes a
//! [`SyncEngineWritePermission`], which only [`crate::sync`] can make, and is
//! a method of a [`DatabaseTransaction`], and the reads are methods of
//! [`Store`]. The CalDAV Sender's writes of the Unsent Changes sit here too
//! until ticket 192.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use super::{StoredRow, computed, row_id, stored};
use crate::store::{DatabaseTransaction, Store};
use crate::sync::SyncEngineWritePermission;
use crate::sync::caldav::{KnownServerResource, ResourceVersion};
use crate::{CalendarId, Result};

impl Store {
    /// The Known Server Resources of a CalDAV Calendar, by their address as
    /// the server gave it: its Server Objects, each with the UID it keeps,
    /// and its Ignored Resources, each with the UID it holds that a Server
    /// Object keeps, none for one holding several or not read.
    pub fn known_server_resources(
        &self,
        calendar_id: CalendarId,
    ) -> Result<HashMap<String, KnownServerResource>> {
        let mut stmt = self.conn.prepare(
            "SELECT href, etag, uid, FALSE, rowid FROM caldav_server_object \
             WHERE calendar_id = ?1 \
             UNION ALL SELECT href, etag, uid, TRUE, rowid FROM caldav_ignored_resource \
             WHERE calendar_id = ?1",
        )?;
        let known = stmt
            .query_map([calendar_id.0], |row| {
                let ignored = computed(row, 3)?;
                let table = if ignored {
                    "caldav_ignored_resource"
                } else {
                    "caldav_server_object"
                };
                let at = StoredRow::in_calendar(table, row_id(row, 4)?, calendar_id.0);
                Ok((
                    stored(row, 0, at),
                    KnownServerResource {
                        etag: stored(row, 1, at),
                        uid: stored(row, 2, at),
                        ignored,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(known)
    }

    /// The UID that the CalDAV Server Object at `href` in a Calendar keeps,
    /// if one is there.
    pub fn uid_at(&self, calendar_id: CalendarId, href: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT uid, id FROM caldav_server_object WHERE calendar_id = ?1 AND href = ?2",
            )?
            .query_row(params![calendar_id.0, href], |row| {
                let at =
                    StoredRow::in_calendar("caldav_server_object", row_id(row, 1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })
            .optional()?)
    }
}

impl Store {
    /// Where the Corresponding Server Object of the UID `uid` in a Calendar
    /// is, and its ETag: the one CalDAV Server Object holding it, as the
    /// Local Store keeps a UID to one (ADR 0019); none when none holds it.
    pub fn server_object(
        &self,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<Option<ResourceVersion>> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT href, etag, id FROM caldav_server_object \
                 WHERE calendar_id = ?1 AND uid = ?2",
            )?
            .query_row(params![calendar_id.0, uid], |row| {
                let at =
                    StoredRow::in_calendar("caldav_server_object", row_id(row, 2)?, calendar_id.0);
                Ok(ResourceVersion {
                    href: stored(row, 0, at),
                    etag: stored(row, 1, at),
                })
            })
            .optional()?)
    }
}

impl DatabaseTransaction<'_> {
    /// Removes the Unsent Changes of the UID `uid` in a Calendar, whatever
    /// their recurrence IDs, as they were sent.
    pub(crate) fn delete_unsent_changes(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<()> {
        self.tx.execute(
            "DELETE FROM unsent_change \
             WHERE event_entry IN (SELECT id FROM event_entry WHERE calendar_id = ?1 AND uid = ?2)",
            params![calendar_id.0, uid],
        )?;
        Ok(())
    }

    /// Keeps `send_failure`, a Send Failure as the Local Store keeps it,
    /// with the Unsent Changes of the UID `uid` in a Calendar, whatever
    /// their recurrence IDs, in place of any they had.
    pub(crate) fn set_send_failure(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
        send_failure: &str,
    ) -> Result<()> {
        self.tx.execute(
            "UPDATE unsent_change SET send_failure = ?3 \
             WHERE event_entry IN (SELECT id FROM event_entry WHERE calendar_id = ?1 AND uid = ?2)",
            params![calendar_id.0, uid, send_failure],
        )?;
        Ok(())
    }

    /// Writes that the CalDAV Server Object of a Calendar and the UID `uid`
    /// is at `object`'s address with its ETag, over the one there is (ADR
    /// 0019). It fails if another Server Object of the Calendar is at its
    /// address. An Ignored Resource at its address leaves
    /// `caldav_ignored_resource`, as an href is never both kept and ignored.
    pub(crate) fn write_object(
        &self,
        permission: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        object: &ResourceVersion,
        uid: &str,
    ) -> Result<()> {
        self.forget_ignored_resource(permission, calendar_id, &object.href)?;
        self.tx
            .prepare_cached(
                "INSERT INTO caldav_server_object (calendar_id, uid, href, etag) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (calendar_id, uid) DO UPDATE \
                 SET href = excluded.href, etag = excluded.etag",
            )?
            .execute(params![calendar_id.0, uid, object.href, object.etag])?;
        Ok(())
    }

    /// The ETag kept at `href` in a Calendar in `table`, a CalDAV Server
    /// Object's or an Ignored Resource's: none when it holds nothing there,
    /// `Some(None)` when it holds no ETag.
    fn etag_at(
        &self,
        table: &'static str,
        calendar_id: CalendarId,
        href: &str,
    ) -> Result<Option<Option<String>>> {
        Ok(self
            .tx
            .prepare_cached(&format!(
                "SELECT etag, rowid FROM {table} WHERE calendar_id = ?1 AND href = ?2"
            ))?
            .query_row(params![calendar_id.0, href], |row| {
                Ok(stored(
                    row,
                    0,
                    StoredRow::in_calendar(table, row_id(row, 1)?, calendar_id.0),
                ))
            })
            .optional()?)
    }

    /// Forgets the ETag of the Known Server Resource at `href` in a
    /// Calendar, as FreeCal can't read what the server holds there, so that
    /// it is fetched on every Incoming Sync until it reads (ADR 0015). A
    /// CalDAV Server Object keeps its UID, and an Ignored Resource
    /// its UID; a resource FreeCal doesn't know yet becomes an Ignored
    /// Resource with neither ETag nor UID. Returns whether it became
    /// unreadable: it is new, or its ETag was known.
    pub(crate) fn forget_etag(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        href: &str,
    ) -> Result<bool> {
        let at = params![calendar_id.0, href];
        if let Some(etag) = self.etag_at("caldav_server_object", calendar_id, href)? {
            self.tx
                .prepare_cached(
                    "UPDATE caldav_server_object SET etag = NULL \
                     WHERE calendar_id = ?1 AND href = ?2",
                )?
                .execute(at)?;
            return Ok(etag.is_some());
        }
        let ignored = self.etag_at("caldav_ignored_resource", calendar_id, href)?;
        self.tx
            .prepare_cached(
                "INSERT INTO caldav_ignored_resource (calendar_id, href, etag, uid) \
                 VALUES (?1, ?2, NULL, NULL) \
                 ON CONFLICT (calendar_id, href) DO UPDATE SET etag = NULL",
            )?
            .execute(at)?;
        Ok(ignored.is_none_or(|etag| etag.is_some()))
    }

    /// Forgets the ETags of the Ignored Resources of a Calendar holding the
    /// UID `uid`, so that the next Incoming Sync fetches them, as one fetches
    /// every Known Server Resource without an ETag (ADR 0015).
    pub(crate) fn forget_etags_holding(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<()> {
        self.tx
            .prepare_cached(
                "UPDATE caldav_ignored_resource SET etag = NULL \
                 WHERE calendar_id = ?1 AND uid = ?2",
            )?
            .execute(params![calendar_id.0, uid])?;
        Ok(())
    }

    /// Deletes the CalDAV Server Object of a Calendar and the UID `uid`;
    /// Events aren't written.
    pub(crate) fn delete_object(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<()> {
        self.tx
            .prepare_cached("DELETE FROM caldav_server_object WHERE calendar_id = ?1 AND uid = ?2")?
            .execute(params![calendar_id.0, uid])?;
        Ok(())
    }

    /// Remembers the CalDAV resource `object` of a Calendar as an Ignored
    /// Resource with its ETag and `uid`, the UID it holds that a Server
    /// Object keeps, none if it holds several, or updates both of the one
    /// at its address. No Server Object may be at its address. Returns
    /// whether it changed: it is new, or was remembered with another ETag
    /// or none.
    pub(crate) fn ignore_resource(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        object: &ResourceVersion,
        uid: Option<&str>,
    ) -> Result<bool> {
        let remembered = self.etag_at("caldav_ignored_resource", calendar_id, &object.href)?;
        self.tx
            .prepare_cached(
                "INSERT INTO caldav_ignored_resource (calendar_id, href, etag, uid) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (calendar_id, href) DO UPDATE \
                 SET etag = excluded.etag, uid = excluded.uid",
            )?
            .execute(params![calendar_id.0, object.href, object.etag, uid])?;
        let unchanged = remembered
            .flatten()
            .is_some_and(|etag| object.etag == Some(etag));
        Ok(!unchanged)
    }

    /// Forgets the Ignored Resource at `href` in a Calendar, if there is
    /// one.
    pub(crate) fn forget_ignored_resource(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        href: &str,
    ) -> Result<()> {
        self.tx
            .prepare_cached(
                "DELETE FROM caldav_ignored_resource WHERE calendar_id = ?1 AND href = ?2",
            )?
            .execute(params![calendar_id.0, href])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::StoredRow;
    use super::super::malfunction_line;
    use super::super::tests::{damaged, stop_of};

    /// The ETag reader stops FreeCal on an ETag that doesn't read.
    #[test]
    fn a_stored_etag_that_doesnt_read_stops_freecal() {
        let d = damaged("UPDATE caldav_server_object SET etag = CAST(X'FF' AS TEXT)");
        let id = d
            .store
            .connection()
            .query_row("SELECT id FROM caldav_server_object", [], |row| row.get(0))
            .unwrap();
        let database_transaction = d.store.begin().unwrap();
        let stop = stop_of(|| {
            drop(database_transaction.etag_at("caldav_server_object", d.calendar, "/cal/u.ics"))
        });
        assert_eq!(
            stop,
            malfunction_line(
                StoredRow::in_calendar("caldav_server_object", id, d.calendar.0),
                "etag"
            )
        );
    }
}
