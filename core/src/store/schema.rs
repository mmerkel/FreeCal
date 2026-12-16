//! The Local Store's schema: its migrations, and the rows a new Local Store
//! starts with.

use rusqlite::{Connection, params};

use crate::{CoreError, Result};

/// Schema migrations, applied in order. `PRAGMA user_version` records how many
/// have run.
const MIGRATIONS: &[&str] = &[
    // The baseline: the schema as it was when the migrations of development
    // were last squashed (ticket 178, ADR 0008). The Local Account is the one row
    // a new Local Store starts with; `app_state` has exactly one row.
    //
    // A Calendar's `read_only` is the user's mark, `server_read_only` whether
    // its server doesn't allow changing it. A server Account's Calendar has
    // the `url` it lives at, which names its Available Calendar; whether its
    // First Sync finished; and the sync token (RFC 6578) its server gave for
    // the last Incoming Sync, if it gives them. A CalDAV Account's password lives in
    // the keyring under `keyring_key`.
    //
    // A Snapshot is one Database Transaction's changes to the user's side
    // (ADR 0018, "Snapshots"): `id` is its place in the line, never given
    // out again, `made_at` when it was made, in Unix seconds, and `origin`
    // where its changes came from (`SnapshotOrigin`), with the kind of
    // a user action in `user_action`, which only a user action has.
    //
    // An Event Entry is a row of `event_entry` (ADR 0023, "Event Entries,
    // Entry Versions and Version Spans"): its Calendar and UID and whether it
    // is an Exception, none of which ever changes, with an ID that stays for
    // its whole life and, by AUTOINCREMENT, is never given out again. An
    // Exception has the UID of its Recurring Event. The recurrence ID of the
    // Occurrence it changed is each Entry Version's own, as it changes form
    // with the Recurring Event's start (ADR 0022).
    //
    // An Entry Version is a row of one Event Entry whose content never changes
    // (ADR 0023, as above; the triggers below, each naming its rule),
    // with the Snapshot it `begin`s in and the one it `end`s in, none while
    // it is current, the user's Current-Version Mark. Dropping a Snapshot
    // keeps the Entry Versions that began in it and takes those that ended in
    // it (the foreign keys of `begin` and `end`, ADR 0018, "Keeping and
    // dropping"). It keeps wall times with an Event Time Zone each for start
    // and end, with the UTC instants derived (ADR 0007); its flags are 0 or 1
    // (their `CHECK`s, `CODING_STANDARDS.md`, "Conformance"). AUTOINCREMENT
    // keeps a row ID from being given out again. The three tables are
    // `STRICT`, so a value of the wrong type is refused when written
    // (`CODING_STANDARDS.md`, "Conformance"); the Store Check holds what
    // SQL can't check.
    //
    // A Calendar has at most one Event Entry per UID that isn't an
    // Exception, so that Exceptions pair with one Recurring Event (ticket
    // 104): the partial unique index `event_entry_not_exception`. It has any
    // number of Exceptions per UID, also of one Occurrence, of which one is
    // current: a trigger of `entry_version`, as the Calendar and UID are on
    // another table than the recurrence ID. The index `event_entry_uid`
    // finds them all. An Event Entry has at most one current Entry Version:
    // the partial unique index `entry_version_current` (ADR 0023, "Who may
    // write").
    // Reading a window's Occurrences reads the current ones by start: the
    // partial index `entry_version_current_start` (how the grid finds them is
    // ticket 223's). Dropping a Snapshot, removing a Calendar and the Store
    // Check find Entry Versions by the Snapshot they begin or end in: the
    // indexes on `begin` and `end`. An Undo reads every Entry Version of a
    // UID, ended ones too: the index `entry_version_event_entry`.
    // Deleting a Snapshot looks for an Undo naming it: the index on `undoes`.
    // `current_entry_version` shows the user's current Entry Versions.
    //
    // Each Provider has Mirror tables of its own (ADR 0015). A CalDAV
    // Server Object mirrors one resource, the only one at its href in its
    // Calendar, with its iCalendar text as received. It holds one UID, the
    // only one holding it in its Calendar, as a resource holding several,
    // or a UID another already holds, isn't mirrored (ADR 0015): a
    // Calendar's Events with one UID find their Corresponding Server
    // Object by it. An Ignored Resource is a CalDAV resource the Sync
    // Engine fetched and doesn't mirror, with the ETag it had, so that it
    // isn't fetched again until it changes, and the UID that a mirrored
    // resource already holds; none for one holding several UIDs or not
    // read (ADR 0015). It isn't part of the Mirror, and an href is never
    // both mirrored and ignored, which the triggers enforce. A Server
    // Object or Ignored Resource without an ETag is fetched on every
    // Incoming Sync: FreeCal couldn't read the server's version, so that a
    // Server Object holds the last one it could, or the server gave none.
    // Recurrence IDs
    // are stored in their one form, given when they come in, and compared
    // as text, in SQL as in Rust (ADR 0022).
    //
    // An Unsent Change is an Event in a server Calendar that FreeCal
    // changed since, to be sent, and `since` when it was first changed
    // (Unix seconds). Every change but an Incoming Sync adds the Event it
    // changed, both Events of a move; each is there once (ADR 0015).
    //
    // Ticket 15: a server Account's or Calendar's Sync Record, so that a
    // relaunch shows how its last sync ended until it syncs again: when its
    // last sync finished (Unix seconds) and its Sync Outcome as JSON, and
    // when its last successful sync finished. All untrusted when read.
    //
    // Ticket 121: who counts as a Guest (see `guests.rs`). A server
    // Account's Own Addresses, as a JSON array of addresses in the form
    // they are compared in; none for the Local Account. A CalDAV Server
    // Object's attendees, derived from its text and written with it, in the
    // same form. Both untrusted when read.
    //
    // Ticket 124: an Unsent Change's Send Failure, why the Sender's last
    // try didn't send it, as the JSON of `SendFailure`; none before a try,
    // or when a try failed for a reason its Account or Calendar shows.
    // Untrusted when read.
    //
    // Ticket 13: whether closing the window keeps FreeCal running in the
    // background where a tray exists, and whether it starts at login. Both
    // untrusted when read.
    "
    CREATE TABLE account (
        id INTEGER PRIMARY KEY,
        provider TEXT NOT NULL,
        url TEXT,
        username TEXT,
        keyring_key TEXT,
        last_sync_at INTEGER,
        last_sync_outcome TEXT,
        last_synced_at INTEGER,
        own_addresses TEXT
    );
    CREATE UNIQUE INDEX one_local_account ON account (provider) WHERE provider = 'local';
    INSERT INTO account (provider) VALUES ('local');
    CREATE TABLE calendar (
        id INTEGER PRIMARY KEY,
        account_id INTEGER NOT NULL REFERENCES account (id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        colour TEXT NOT NULL,
        shown INTEGER NOT NULL DEFAULT 1,
        read_only INTEGER NOT NULL DEFAULT 0,
        url TEXT,
        synced INTEGER NOT NULL DEFAULT 0,
        sync_token TEXT,
        server_read_only INTEGER NOT NULL DEFAULT 0,
        last_sync_at INTEGER,
        last_sync_outcome TEXT,
        last_synced_at INTEGER
    );
    CREATE INDEX calendar_account ON calendar (account_id);
    CREATE UNIQUE INDEX calendar_account_url ON calendar (account_id, url) WHERE url IS NOT NULL;
    CREATE TABLE caldav_server_object (
        id INTEGER PRIMARY KEY,
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        href TEXT NOT NULL,
        etag TEXT,
        data TEXT NOT NULL,
        uid TEXT NOT NULL,
        attendees TEXT NOT NULL DEFAULT '[]'
    );
    CREATE UNIQUE INDEX caldav_server_object_calendar_href ON caldav_server_object (calendar_id, href);
    CREATE UNIQUE INDEX caldav_server_object_calendar_uid ON caldav_server_object (calendar_id, uid);
    CREATE TABLE caldav_ignored_resource (
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        href TEXT NOT NULL,
        etag TEXT,
        uid TEXT
    );
    CREATE UNIQUE INDEX caldav_ignored_resource_calendar_href
        ON caldav_ignored_resource (calendar_id, href);
    CREATE TRIGGER caldav_ignored_resource_not_mirrored
        BEFORE INSERT ON caldav_ignored_resource
        WHEN EXISTS (SELECT 1 FROM caldav_server_object
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is mirrored and ignored'); END;
    CREATE TRIGGER caldav_server_object_not_ignored
        BEFORE INSERT ON caldav_server_object
        WHEN EXISTS (SELECT 1 FROM caldav_ignored_resource
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is mirrored and ignored'); END;
    CREATE TRIGGER caldav_server_object_moved_not_ignored
        BEFORE UPDATE OF href ON caldav_server_object
        WHEN EXISTS (SELECT 1 FROM caldav_ignored_resource
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is mirrored and ignored'); END;
    CREATE TABLE unsent_change (
        event_entry INTEGER NOT NULL UNIQUE REFERENCES event_entry (id) ON DELETE CASCADE,
        since INTEGER NOT NULL,
        send_failure TEXT
    );
    CREATE TABLE snapshot (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        made_at INTEGER NOT NULL,
        origin TEXT NOT NULL CHECK (origin IN ('user', 'import', 'undo', 'incoming_sync')),
        user_action TEXT CHECK (user_action IN
            ('created', 'edited', 'rescheduled', 'moved_between_calendars', 'deleted')),
        -- ADR 0020, \"An Undo\": an Undo names the Snapshot it takes back,
        -- an older one (the Store Check's `undo_takes_back_an_older_snapshot`),
        -- and only an Undo names one.
        undoes INTEGER REFERENCES snapshot (id) DEFERRABLE INITIALLY DEFERRED,
        -- ADR 0020, \"Asking first\": an Undo made \"… all over the later
        -- changes\", with the state before the Snapshot it takes back
        -- winning where a later change made a Conflict.
        undo_over_later_change INTEGER NOT NULL DEFAULT 0
            CHECK (undo_over_later_change IN (0, 1)),
        CHECK ((origin = 'user') = (user_action IS NOT NULL)),
        CHECK ((origin = 'undo') = (undoes IS NOT NULL)),
        CHECK (undo_over_later_change = 0 OR origin = 'undo')
    ) STRICT;
    CREATE INDEX snapshot_undoes ON snapshot (undoes) WHERE undoes IS NOT NULL;
    CREATE TABLE event_entry (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        uid TEXT NOT NULL,
        is_exception INTEGER NOT NULL CHECK (is_exception IN (0, 1))
    ) STRICT;
    -- ADR 0023, \"Where the invariants are recorded\": one Event Entry per
    -- Calendar and UID that isn't an Exception, a deleted one included, so
    -- that Exceptions pair with one Recurring Event.
    CREATE UNIQUE INDEX event_entry_not_exception ON event_entry (calendar_id, uid)
        WHERE NOT is_exception;
    CREATE INDEX event_entry_uid ON event_entry (calendar_id, uid);
    -- ADR 0023, \"Event Entries, Entry Versions and Version Spans\": nothing
    -- of an Event Entry ever changes.
    CREATE TRIGGER event_entry_never_changes
        BEFORE UPDATE ON event_entry
    BEGIN
        SELECT RAISE(ABORT, 'an Event Entry never changes');
    END;
    CREATE TABLE entry_version (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        event_entry INTEGER NOT NULL REFERENCES event_entry (id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        all_day INTEGER NOT NULL CHECK (all_day IN (0, 1)),
        start_at TEXT NOT NULL,
        end_at TEXT NOT NULL,
        start_zone TEXT,
        end_zone TEXT,
        start_utc INTEGER NOT NULL,
        end_utc INTEGER NOT NULL,
        location TEXT NOT NULL,
        description TEXT NOT NULL,
        description_html INTEGER NOT NULL DEFAULT 0 CHECK (description_html IN (0, 1)),
        zone_pinned INTEGER NOT NULL DEFAULT 0 CHECK (zone_pinned IN (0, 1)),
        rrule TEXT,
        exdates TEXT NOT NULL DEFAULT '',
        recurrence_id TEXT,
        \"begin\" INTEGER REFERENCES snapshot (id) ON DELETE SET NULL,
        \"end\" INTEGER REFERENCES snapshot (id) ON DELETE CASCADE,
        CHECK (CASE WHEN all_day
            THEN start_zone IS NULL AND end_zone IS NULL
            ELSE start_zone IS NOT NULL AND end_zone IS NOT NULL END)
    ) STRICT;
    CREATE UNIQUE INDEX entry_version_current
        ON entry_version (event_entry) WHERE \"end\" IS NULL;
    CREATE INDEX entry_version_event_entry ON entry_version (event_entry);
    CREATE INDEX entry_version_current_start
        ON entry_version (start_utc) WHERE \"end\" IS NULL;
    CREATE INDEX entry_version_begin ON entry_version (\"begin\")
        WHERE \"begin\" IS NOT NULL;
    CREATE INDEX entry_version_end ON entry_version (\"end\")
        WHERE \"end\" IS NOT NULL;
    -- ADR 0018, \"Who may write\": an Entry Version's content never changes.
    CREATE TRIGGER entry_version_content_never_changes
        BEFORE UPDATE ON entry_version
        WHEN NEW.id IS NOT OLD.id OR NEW.event_entry IS NOT OLD.event_entry OR NEW.title IS NOT OLD.title OR NEW.all_day IS NOT OLD.all_day
            OR NEW.start_at IS NOT OLD.start_at OR NEW.end_at IS NOT OLD.end_at OR NEW.start_zone IS NOT OLD.start_zone
            OR NEW.end_zone IS NOT OLD.end_zone OR NEW.location IS NOT OLD.location OR NEW.description IS NOT OLD.description
            OR NEW.description_html IS NOT OLD.description_html OR NEW.zone_pinned IS NOT OLD.zone_pinned OR NEW.rrule IS NOT OLD.rrule
            OR NEW.exdates IS NOT OLD.exdates OR NEW.recurrence_id IS NOT OLD.recurrence_id
    BEGIN
        SELECT RAISE(ABORT, 'an Entry Version''s content never changes');
    END;
    -- ADR 0018, \"Who may write\": `end` changes only from empty to a Snapshot.
    CREATE TRIGGER entry_version_end_only_from_empty
        BEFORE UPDATE OF \"end\" ON entry_version
        WHEN OLD.\"end\" IS NOT NEW.\"end\" AND (OLD.\"end\" IS NOT NULL OR NEW.\"end\" IS NULL)
    BEGIN
        SELECT RAISE(ABORT, 'an Entry Version''s end changes only from empty to a Snapshot');
    END;
    -- ADR 0018, \"Who may write\" and \"Keeping and dropping\": `begin`
    -- changes only to empty, as the Snapshot it began in is dropped.
    CREATE TRIGGER entry_version_begin_only_to_empty
        BEFORE UPDATE OF \"begin\" ON entry_version
        WHEN OLD.\"begin\" IS NOT NEW.\"begin\" AND NEW.\"begin\" IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'an Entry Version''s begin changes only to empty');
    END;
    -- Decided 2026-11-29 (ticket 178's review): the derived UTC instants are
    -- recomputed in place when the time zone rules change, on current
    -- Entry Versions only; no Snapshot records them (ADR 0018, ADR 0007).
    CREATE TRIGGER entry_version_instants_only_while_current
        BEFORE UPDATE OF start_utc, end_utc ON entry_version
        WHEN (NEW.start_utc IS NOT OLD.start_utc OR NEW.end_utc IS NOT OLD.end_utc)
            AND (OLD.\"end\" IS NOT NULL OR NEW.\"end\" IS NOT NULL)
    BEGIN
        SELECT RAISE(ABORT, 'only a current Entry Version''s UTC instants change');
    END;
    -- Ticket 179, until ticket 272: an Entry Version begins and ends with
    -- the same Snapshot only in an Incoming Sync Snapshot, whether ended so
    -- or inserted so.
    CREATE TRIGGER entry_version_zero_length_ended
        BEFORE UPDATE OF \"end\" ON entry_version
        WHEN NEW.\"end\" = NEW.\"begin\"
            AND (SELECT origin FROM snapshot WHERE id = NEW.\"end\") IS NOT 'incoming_sync'
    BEGIN
        SELECT RAISE(ABORT, 'a zero-length Entry Version only in an Incoming Sync Snapshot');
    END;
    -- Ticket 179, until ticket 272: the same, for an Entry Version
    -- inserted ending in the Snapshot it begins in.
    CREATE TRIGGER entry_version_zero_length_inserted
        BEFORE INSERT ON entry_version
        WHEN NEW.\"end\" = NEW.\"begin\"
            AND (SELECT origin FROM snapshot WHERE id = NEW.\"end\") IS NOT 'incoming_sync'
    BEGIN
        SELECT RAISE(ABORT, 'a zero-length Entry Version only in an Incoming Sync Snapshot');
    END;
    -- ADR 0023, \"Where the invariants are recorded\" (ticket 277): an Entry
    -- Version, an ended one too, has a recurrence ID exactly when its Event
    -- Entry is an Exception.
    CREATE TRIGGER entry_version_recurrence_id_of_an_exception
        BEFORE INSERT ON entry_version
        WHEN (NEW.recurrence_id IS NOT NULL)
            <> (SELECT is_exception FROM event_entry WHERE id = NEW.event_entry)
    BEGIN
        SELECT RAISE(ABORT, 'an Entry Version has a recurrence ID exactly when its Event Entry is an Exception');
    END;
    -- ADR 0023, as above, until ticket 272: one current Exception per
    -- Calendar, UID and recurrence ID. It is checked at each insert, so a
    -- write ends Entry Versions before it begins others. No update makes an
    -- Entry Version current (`entry_version_end_only_from_empty`).
    CREATE TRIGGER entry_version_one_current_exception
        BEFORE INSERT ON entry_version
        WHEN NEW.\"end\" IS NULL AND NEW.recurrence_id IS NOT NULL AND EXISTS (
            SELECT 1 FROM event_entry AS own
            JOIN event_entry AS other ON other.calendar_id = own.calendar_id AND other.uid = own.uid
            JOIN entry_version ON entry_version.event_entry = other.id AND entry_version.\"end\" IS NULL
            WHERE own.id = NEW.event_entry AND entry_version.recurrence_id = NEW.recurrence_id)
    BEGIN
        SELECT RAISE(ABORT, 'one current Exception per Occurrence');
    END;
    CREATE VIEW current_entry_version AS
        SELECT entry_version.id, event_entry, calendar_id, uid, title,
            all_day, start_at, end_at, start_zone, end_zone, start_utc, end_utc, location,
            description, description_html, zone_pinned, rrule, exdates, recurrence_id
        FROM entry_version JOIN event_entry ON event_entry.id = entry_version.event_entry
        WHERE \"end\" IS NULL;
    CREATE TABLE app_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        view TEXT NOT NULL DEFAULT 'month',
        appearance TEXT NOT NULL DEFAULT 'system',
        time_zone_rules TEXT NOT NULL DEFAULT '',
        sidebar_shown INTEGER NOT NULL DEFAULT 1,
        sidebar_width REAL,
        run_in_background INTEGER NOT NULL DEFAULT 1,
        start_at_login INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO app_state (id) VALUES (1);
    ",
];

/// The Local Calendars a new Local Store starts with: name, colour and whether
/// it is shown. The colours are the first two of the frontend's
/// `NEW_CALENDAR_ORDER`. The names are English because v1 ships English only.
const STARTING_CALENDARS: &[(&str, &str, bool)] =
    &[("Work", "#3f51b5", true), ("Home", "#ad1457", false)];

/// Puts the starting Calendars into the Local Account of a Local Store that
/// was just created. An existing Local Store never gets them, so deleted
/// ones never come back.
fn add_starting_calendars(conn: &Connection) -> Result<()> {
    for (name, colour, shown) in STARTING_CALENDARS {
        conn.execute(
            "INSERT INTO calendar (account_id, name, colour, shown) \
             SELECT id, ?1, ?2, ?3 FROM account WHERE provider = 'local'",
            params![name, colour, shown],
        )?;
    }
    Ok(())
}

/// Brings the schema to this build's, inside the transaction opening the
/// Local Store began. A new Local Store gets the starting Calendars.
pub(super) fn migrate(conn: &Connection) -> Result<()> {
    let applied: i64 =
        conn.pragma_query_value(None, "user_version", |row| super::sql::computed(row, 0))?;
    let known = MIGRATIONS.len() as i64;
    if applied > known {
        return Err(CoreError::NewerLocalStore {
            found: applied,
            known,
        });
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(applied as usize) {
        conn.execute_batch(migration)?;
        conn.pragma_update(None, "user_version", index as i64 + 1)?;
    }
    if applied == 0 {
        add_starting_calendars(conn)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADR 0015: the Local Store refuses an href both mirrored and ignored,
    /// whether the Ignored Resource or the Server Object comes second, or
    /// a Server Object moves to it.
    #[test]
    fn an_href_is_never_both_mirrored_and_ignored() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO caldav_server_object (calendar_id, href, data, uid) \
             VALUES (1, '/mirrored.ics', '', 'mirrored');
             INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (1, '/ignored.ics');",
        )
        .unwrap();

        for refused in [
            "INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (1, '/mirrored.ics')",
            "INSERT INTO caldav_server_object (calendar_id, href, data, uid) \
             VALUES (1, '/ignored.ics', '', 'ignored')",
            "UPDATE caldav_server_object SET href = '/ignored.ics'",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
        conn.execute(
            "INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (2, '/mirrored.ics')",
            [],
        )
        .unwrap();
    }

    /// The SQL that inserts an Entry Version of Calendar 1 beginning in
    /// Snapshot 1, with each column of `set` set to its value, with a new
    /// Event Entry for an Exception, one with a `recurrence_id`, and
    /// otherwise the Event Entry of `uid`, added where there is none.
    fn entry_version(set: &[(&str, &str)]) -> String {
        let mut values = vec![
            ("uid", "'u'"),
            ("title", "'Dentist'"),
            ("recurrence_id", "NULL"),
            ("all_day", "1"),
            ("start_at", "'2026-10-05'"),
            ("end_at", "'2026-10-06'"),
            ("start_utc", "0"),
            ("end_utc", "86400"),
            ("location", "''"),
            ("description", "''"),
            ("description_html", "0"),
            ("zone_pinned", "0"),
            ("\"begin\"", "1"),
        ];
        for &(column, value) in set {
            match values.iter_mut().find(|(name, _)| *name == column) {
                Some((_, kept)) => *kept = value,
                None => values.push((column, value)),
            }
        }
        let uid = values.remove(0).1;
        let recurrence_id = values[1].1;
        let (names, values): (Vec<&str>, Vec<&str>) = values.into_iter().unzip();
        format!(
            "INSERT INTO event_entry (calendar_id, uid, is_exception) \
               VALUES (1, {uid}, {recurrence_id} IS NOT NULL) ON CONFLICT DO NOTHING; \
             INSERT INTO entry_version (event_entry, {}) VALUES ((SELECT max(id) FROM event_entry \
               WHERE calendar_id = 1 AND uid = {uid} \
                 AND is_exception = ({recurrence_id} IS NOT NULL)), {})",
            names.join(", "),
            values.join(", ")
        )
    }

    /// A Local Store with the Snapshots 1 (a user's edit) and 2 (an
    /// Incoming Sync).
    fn with_two_snapshots() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'user', 'edited');
             INSERT INTO snapshot (made_at, origin) VALUES (1, 'incoming_sync');",
        )
        .unwrap();
        conn
    }

    /// Ticket 178 (`CODING_STANDARDS.md`, "Conformance"): the Calendar
    /// History's tables are `STRICT`, so a value of the wrong type is
    /// refused when written, and an Entry Version's flags are 0 or 1.
    /// Ticket 179: a Snapshot's origin is one FreeCal writes, and it has
    /// the kind of a user action exactly when it is one.
    #[test]
    fn entry_versions_and_snapshots_refuse_a_wrong_type_and_a_flag_of_two() {
        let conn = with_two_snapshots();
        conn.execute_batch(&entry_version(&[("uid", "'kept'")]))
            .unwrap();

        for refused in [
            "INSERT INTO snapshot (made_at, origin) VALUES ('yesterday', 'import')".to_owned(),
            "INSERT INTO snapshot (made_at, origin) VALUES (0, 'backup')".to_owned(),
            "INSERT INTO snapshot (made_at, origin) VALUES (0, 'user')".to_owned(),
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'user', 'shouted')"
                .to_owned(),
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'import', 'edited')"
                .to_owned(),
            entry_version(&[("start_utc", "'soon'")]),
            entry_version(&[("title", "x'00'")]),
            entry_version(&[("all_day", "2")]),
            entry_version(&[("description_html", "2")]),
            entry_version(&[("zone_pinned", "2")]),
        ] {
            assert!(conn.execute_batch(&refused).is_err(), "{refused}");
        }
    }

    /// Tickets 256 and 277 (ADR 0022, ADR 0023): a recurrence ID has one
    /// stored form, so a trigger refuses a second current Exception of one
    /// Occurrence, another Event Entry, and allows one beside a deleted one,
    /// one of another Occurrence and one of another Calendar.
    #[test]
    fn a_second_current_exception_of_one_occurrence_is_refused() {
        let conn = with_two_snapshots();
        let exception = |recurrence_id: &str, end: &str| {
            entry_version(&[
                ("all_day", "0"),
                ("start_at", "'2026-10-05T09:00:00'"),
                ("end_at", "'2026-10-05T10:00:00'"),
                ("start_zone", "'Europe/Berlin'"),
                ("end_zone", "'Europe/Berlin'"),
                ("recurrence_id", recurrence_id),
                ("\"end\"", end),
            ])
        };
        let berlin = "'2026-10-05T09:00:00[Europe/Berlin]'";
        conn.execute_batch(&exception(berlin, "2")).unwrap();
        conn.execute_batch(&exception(berlin, "NULL")).unwrap();
        conn.execute_batch(&exception("'2026-10-06T09:00:00[Europe/Berlin]'", "NULL"))
            .unwrap();

        let refused = conn.execute_batch(&exception(berlin, "NULL")).unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("one current Exception per Occurrence"),
            "{refused}"
        );
        conn.execute_batch(&format!(
            "INSERT INTO event_entry (id, calendar_id, uid, is_exception) VALUES (90, 2, 'u', 1);
             INSERT INTO entry_version (event_entry, title, all_day, start_at, end_at, start_utc, \
               end_utc, location, description, recurrence_id, \"begin\") \
             VALUES (90, '', 1, '2026-10-05', '2026-10-06', 0, 86400, '', '', {berlin}, 1)"
        ))
        .unwrap();
    }

    /// Ticket 277 (ADR 0023): an Entry Version, current or ended, has a
    /// recurrence ID exactly when its Event Entry is an Exception.
    #[test]
    fn a_recurrence_id_that_disagrees_with_its_event_entry_is_refused() {
        let conn = with_two_snapshots();
        conn.execute_batch(
            "INSERT INTO event_entry (id, calendar_id, uid, is_exception) VALUES (1, 1, 'u', 0);
             INSERT INTO event_entry (id, calendar_id, uid, is_exception) VALUES (2, 1, 'u', 1);",
        )
        .unwrap();
        let insert = |event_entry: i64, recurrence_id: &str, end: &str| {
            conn.execute_batch(&format!(
                "INSERT INTO entry_version (event_entry, title, all_day, start_at, end_at, \
                   start_utc, end_utc, location, description, recurrence_id, \"begin\", \"end\") \
                 VALUES ({event_entry}, '', 1, '2026-10-05', '2026-10-06', 0, 86400, '', '', \
                   {recurrence_id}, 1, {end})"
            ))
        };

        for end in ["NULL", "2"] {
            for (event_entry, recurrence_id) in [(1, "'2026-10-05'"), (2, "NULL")] {
                let refused = insert(event_entry, recurrence_id, end).unwrap_err();
                assert!(
                    refused.to_string().contains("a recurrence ID exactly when"),
                    "{refused}"
                );
            }
        }
        insert(1, "NULL", "NULL").unwrap();
        insert(2, "'2026-10-05'", "NULL").unwrap();
    }

    /// Ticket 179, ADR 0018 ("Who may write"): the triggers refuse every
    /// update of an Entry Version but `end` from empty to a Snapshot,
    /// `begin` to empty and, on a current one, its derived UTC instants.
    #[test]
    fn an_entry_version_refuses_every_update_but_the_allowed_ones() {
        let conn = with_two_snapshots();
        conn.execute_batch(&entry_version(&[("uid", "'u'")]))
            .unwrap();

        let refused_columns = [
            ("id", "7"),
            ("event_entry", "2"),
            ("title", "'Other'"),
            ("all_day", "0"),
            ("start_at", "'2026-10-06'"),
            ("end_at", "'2026-10-07'"),
            ("start_zone", "'Europe/Berlin'"),
            ("end_zone", "'Europe/Berlin'"),
            ("location", "'Elsewhere'"),
            ("description", "'More'"),
            ("description_html", "1"),
            ("zone_pinned", "1"),
            ("rrule", "'FREQ=DAILY'"),
            ("exdates", "'20261006'"),
            ("recurrence_id", "'2026-10-06'"),
            ("\"begin\"", "2"),
        ];
        // A column added to `entry_version` is refused here, or allowed
        // below, by name.
        let mut tested: Vec<String> = refused_columns
            .iter()
            .map(|(column, _)| column.trim_matches('"').to_owned())
            .chain(["start_utc", "end_utc", "end"].map(str::to_owned))
            .collect();
        let mut columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('entry_version')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        tested.sort();
        columns.sort();
        assert_eq!(tested, columns);

        for (column, value) in refused_columns {
            let update = format!("UPDATE entry_version SET {column} = {value}");
            assert!(conn.execute(&update, []).is_err(), "{update}");
        }

        for allowed in [
            "UPDATE entry_version SET start_utc = 3600, end_utc = 90000",
            "UPDATE entry_version SET \"end\" = 2",
            "UPDATE entry_version SET \"begin\" = NULL",
        ] {
            conn.execute(allowed, []).expect(allowed);
        }

        for refused in [
            "UPDATE entry_version SET \"end\" = 1",
            "UPDATE entry_version SET \"end\" = NULL",
            "UPDATE entry_version SET \"begin\" = 1",
            "UPDATE entry_version SET start_utc = 0",
            "UPDATE entry_version SET end_utc = 0",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
    }

    /// Ticket 179, until ticket 272: an Entry Version begins and ends with the
    /// same Snapshot only in an Incoming Sync Snapshot, ended or inserted so.
    #[test]
    fn a_zero_length_entry_version_only_in_an_incoming_sync_snapshot() {
        let conn = with_two_snapshots();
        conn.execute_batch(&format!(
            "{}; {};",
            entry_version(&[("uid", "'user'")]),
            entry_version(&[("uid", "'synced'"), ("\"begin\"", "2")])
        ))
        .unwrap();

        for refused in [
            "UPDATE entry_version SET \"end\" = 1 \
             WHERE event_entry = (SELECT id FROM event_entry WHERE uid = 'user')"
                .to_owned(),
            entry_version(&[("uid", "'inserted'"), ("\"end\"", "1")]),
        ] {
            assert!(conn.execute_batch(&refused).is_err(), "{refused}");
        }
        conn.execute(
            "UPDATE entry_version SET \"end\" = 2 WHERE \"begin\" = 2",
            [],
        )
        .unwrap();
        conn.execute_batch(&entry_version(&[
            ("uid", "'merged'"),
            ("\"begin\"", "2"),
            ("\"end\"", "2"),
        ]))
        .unwrap();
    }

    /// The ID of an Event Entry whose row went is never given out again, so
    /// nothing that still names it names another one (ADR 0023).
    #[test]
    fn a_dropped_event_entrys_id_is_never_given_out_again() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let insert = || {
            conn.execute(
                "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'u', 0)",
                [],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let dropped = insert();
        conn.execute("DELETE FROM event_entry", []).unwrap();

        assert!(insert() > dropped);
    }

    /// Tickets 270 and 277 (ADR 0023, "Event Entries, Entry Versions and
    /// Version Spans"): a Calendar has one Event Entry per UID that isn't an
    /// Exception and any number that are, and an Event Entry never changes.
    #[test]
    fn an_event_entry_that_isnt_an_exception_is_unique_and_none_ever_changes() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'u', 0);
             INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'u', 1);
             INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'u', 1);
             INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (2, 'u', 0);",
        )
        .unwrap();

        for refused in [
            "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'u', 0)",
            "INSERT INTO event_entry (calendar_id, uid, is_exception) VALUES (1, 'other', 2)",
            "INSERT INTO event_entry (calendar_id, uid) VALUES (1, 'other')",
            "UPDATE event_entry SET id = 7 WHERE id = 1",
            "UPDATE event_entry SET calendar_id = 3 WHERE id = 1",
            "UPDATE event_entry SET uid = 'other' WHERE id = 1",
            "UPDATE event_entry SET is_exception = 1 WHERE id = 1",
            "UPDATE event_entry SET is_exception = 0 WHERE id = 2",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
    }
}
