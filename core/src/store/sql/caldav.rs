//! The CalDAV table, `caldav_server_object` (ADR 0019): where each CalDAV
//! Server Object is and its ETag, with the one UID it holds, which no other
//! in its Calendar holds, and the mark of its Round-Trip Loss; and the Ignored
//! Resources, `caldav_ignored_resource`. The Sync Engine alone writes and
//! reads them, but for [`Store::has_guests`] and [`Store::round_trip_loss`]:
//! each write takes a [`SyncEngineWritePermission`], which only
//! [`crate::sync`] can make, and is a method of a [`DatabaseTransaction`], and
//! the reads are methods of [`Store`]. The writes of a Send Failure and of the
//! Unconfirmed Sent Changes sit here too.

use std::collections::{BTreeSet, HashMap};

use rusqlite::{OptionalExtension, params};

use super::{StoredRow, computed, row_id, stored};
use crate::store::{CurrentVersions, DatabaseTransaction, Store};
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

    /// (new term, code only) Whether the CalDAV Server Object of the UID `uid`
    /// in a Calendar has the mark of a Round-Trip Loss; not without a Server
    /// Object.
    pub fn round_trip_loss(&self, calendar_id: CalendarId, uid: &str) -> Result<bool> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT round_trip_loss, id FROM caldav_server_object \
                 WHERE calendar_id = ?1 AND uid = ?2",
            )?
            .query_row(params![calendar_id.0, uid], |row| {
                let at =
                    StoredRow::in_calendar("caldav_server_object", row_id(row, 1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })
            .optional()?
            .unwrap_or(false))
    }

    /// (new term, code only) The UIDs of a Calendar whose CalDAV Server
    /// Object has the mark of a Round-Trip Loss.
    pub fn uids_with_round_trip_loss(&self, calendar_id: CalendarId) -> Result<BTreeSet<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT uid, id FROM caldav_server_object \
             WHERE calendar_id = ?1 AND round_trip_loss",
        )?;
        let uids = stmt
            .query_map([calendar_id.0], |row| {
                let at =
                    StoredRow::in_calendar("caldav_server_object", row_id(row, 1)?, calendar_id.0);
                Ok(stored(row, 0, at))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(uids)
    }
}

impl DatabaseTransaction<'_> {
    /// Keeps `send_failure`, why the last try to send the UID `uid` of a
    /// Calendar didn't, as the Local Store keeps it, in place of any it had;
    /// not for a UID that differs no more, as when the user took their change
    /// back while it was being sent. The Calendar History removes it once the
    /// UID is sent or differs no more.
    pub(crate) fn set_send_failure(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
        send_failure: &str,
    ) -> Result<()> {
        self.tx.execute(
            "INSERT INTO send_failure (calendar_id, uid, send_failure) \
             SELECT ?1, ?2, ?3 WHERE EXISTS \
               (SELECT 1 FROM differing_event_entry WHERE calendar_id = ?1 AND uid = ?2) \
             ON CONFLICT (calendar_id, uid) DO UPDATE SET send_failure = excluded.send_failure",
            params![calendar_id.0, uid, send_failure],
        )?;
        Ok(())
    }

    /// Records the Unconfirmed Sent Change of the UID `uid` in the
    /// Calendar `calendar_id`: `sent`, all its current Entry Versions, and
    /// as sent without one each Event Entry the server holds and the user has
    /// deleted. It fails where an Event Entry still has one, which an Incoming
    /// Sync has to compare with first, so none is overwritten.
    pub(crate) fn set_unconfirmed_sent_change(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
        sent: &CurrentVersions,
    ) -> Result<()> {
        let mut insert = (self.tx).prepare_cached(
            "INSERT INTO unconfirmed_sent_change (event_entry, entry_version) VALUES (?1, ?2)",
        )?;
        for (event_entry, version) in sent.iter() {
            insert.execute(params![event_entry.0, version.0])?;
        }
        self.tx
            .prepare_cached(
                "INSERT INTO unconfirmed_sent_change (event_entry) SELECT id FROM event_entry \
                 WHERE calendar_id = ?1 AND uid = ?2 AND server_version IS NOT NULL \
                   AND NOT EXISTS (SELECT 1 FROM entry_version_span \
                     WHERE entry_version_span.event_entry = event_entry.id \
                       AND entry_version_span.\"end\" IS NULL)",
            )?
            .execute(params![calendar_id.0, uid])?;
        Ok(())
    }

    /// Removes the Unconfirmed Sent Change of the UID `uid` in the
    /// Calendar `calendar_id`, if it has one.
    pub(crate) fn delete_unconfirmed_sent_change(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        uid: &str,
    ) -> Result<()> {
        self.tx
            .prepare_cached(
                "DELETE FROM unconfirmed_sent_change WHERE event_entry IN \
                 (SELECT id FROM event_entry WHERE calendar_id = ?1 AND uid = ?2)",
            )?
            .execute(params![calendar_id.0, uid])?;
        Ok(())
    }

    /// Removes every Unconfirmed Sent Change of the Calendar `calendar_id`.
    pub(crate) fn delete_unconfirmed_sent_changes(
        &self,
        _: &SyncEngineWritePermission,
        calendar_id: CalendarId,
    ) -> Result<()> {
        self.tx.execute(
            "DELETE FROM unconfirmed_sent_change WHERE event_entry IN \
             (SELECT event_entry.id FROM unconfirmed_sent_change \
              JOIN event_entry ON event_entry.id = unconfirmed_sent_change.event_entry \
              WHERE calendar_id = ?1)",
            [calendar_id.0],
        )?;
        Ok(())
    }

    /// Writes that the CalDAV Server Object of a Calendar and the UID `uid`
    /// is at `object`'s address with its ETag, and whether that version has a
    /// Round-Trip Loss, over the one there is (ADR 0019). It fails if another
    /// Server Object of the Calendar is at its address. An Ignored Resource at
    /// its address leaves `caldav_ignored_resource`, as an href is never both
    /// kept and ignored.
    pub(crate) fn write_object(
        &self,
        permission: &SyncEngineWritePermission,
        calendar_id: CalendarId,
        object: &ResourceVersion,
        uid: &str,
        round_trip_loss: bool,
    ) -> Result<()> {
        self.forget_ignored_resource(permission, calendar_id, &object.href)?;
        self.tx
            .prepare_cached(
                "INSERT INTO caldav_server_object (calendar_id, uid, href, etag, round_trip_loss) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (calendar_id, uid) DO UPDATE \
                 SET href = excluded.href, etag = excluded.etag, \
                   round_trip_loss = excluded.round_trip_loss",
            )?
            .execute(params![
                calendar_id.0,
                uid,
                object.href,
                object.etag,
                round_trip_loss
            ])?;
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
    /// CalDAV Server Object keeps its UID and its mark of a Round-Trip Loss,
    /// which tells of the version whose Events FreeCal has, and an Ignored
    /// Resource its UID; a resource FreeCal doesn't know yet becomes an
    /// Ignored Resource with neither ETag nor UID. Returns whether it became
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
    /// Object keeps, none if it holds several or no Events, or updates both
    /// of the one at its address. No Server Object may be at its address.
    /// Returns whether it changed: it is new, or was remembered with another
    /// ETag or none.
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
