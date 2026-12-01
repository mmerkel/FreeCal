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
    // where its changes came from (`TransactionOrigin`), with the kind of
    // a user action in `user_action`, which only a user action has.
    //
    // An Event Version is a row whose content never changes (ADR 0018,
    // "Event Versions"; the triggers below, each naming its rule), with the
    // Snapshot it `begin`s in and the one it `end`s in, none while it is
    // current, the user's Current-Version Mark. Dropping a Snapshot keeps the Event Versions that began in it
    // and takes those that ended in it (the foreign keys of `begin` and
    // `end`, ADR 0018, "Keeping and dropping"). It keeps wall times with an Event
    // Time Zone each for start and end, with the UTC instants derived
    // (ADR 0007); its flags are 0 or 1 (their `CHECK`s,
    // `CODING_STANDARDS.md`, "Conformance"). AUTOINCREMENT keeps a row ID from
    // being given out again. An Exception has the UID of its Recurring
    // Event and the recurrence ID of the Occurrence it changed. Both tables
    // are `STRICT`, so a value of the wrong type is refused when written
    // (`CODING_STANDARDS.md`, "Conformance"); the Store Check holds what
    // SQL can't check.
    //
    // `journal_event_id` is glue until ticket 182: the Change Journal names
    // an Event by an ID that is never given out again (ticket 85), carried
    // from each Event Version to the one that replaces it; none means the
    // row's own ID, for the first Event Version of an Event.
    //
    // Among current Event Versions, a Calendar has one per UID and
    // recurrence ID, and at most one per UID that isn't an Exception, so
    // that Exceptions pair with one Recurring Event (ticket 104): the two
    // partial unique indexes (ADR 0018, "Event Versions" and "Who may
    // write"). Reading a window's Occurrences reads the current ones by
    // Calendar and start: the partial index `event_version_current_start`
    // (ADR 0018, "Event Versions"). Dropping a Snapshot, removing a
    // Calendar and the Store Check find Event Versions by the Snapshot they
    // begin or end in: the indexes on `begin` and `end`.
    // `event` shows the current Event Versions as Event Rows, with the
    // Change Journal's ID of each.
    //
    // Each Provider has Mirror tables of its own (ADR 0015). A CalDAV
    // Server Object mirrors one resource, the only one at its href in its
    // Calendar, with its iCalendar text as received. It holds one UID, the
    // only one holding it in its Calendar, as a resource holding several,
    // or a UID another already holds, isn't mirrored (ADR 0015): a
    // Calendar's Event Rows with one UID find their Corresponding Server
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
    // everywhere are stored as obtained, in the form of their Recurring
    // Event's start, and compared by Occurrence, never in SQL (ADR 0012).
    //
    // An Unsent Change is the Combined Event Key of an Event in a server
    // Calendar that FreeCal changed since, to be sent: its UID and
    // recurrence ID, as the Event Row holds them, and `since` when it was
    // first changed (Unix seconds). Every change but an Incoming Sync adds the Event's
    // previous and new Combined Event Key; each is there once, the two
    // indexes keeping it so with and without a recurrence ID (ADR 0015).
    //
    // A Journal Transaction records its Transaction Origin. A Journal Event
    // Modification holds the Event's previous Event Version with its Calendar,
    // none when the change created it, and the hash of its new Event Version,
    // none when the change deleted it (ADR 0009). Neither its `event_id` nor
    // its `calendar_id` has a foreign key, because what they name may be gone
    // since.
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
    //
    // Ticket 19: what the Change Journal list, an Event's History and the
    // Undo History show. An undo's Journal Transaction keeps the Journal
    // Transaction it was asked to undo, none for a Calendar since a given
    // time, so that the Undo History tells an undo from a redo; no foreign
    // key, as the 90-day removal may take that one first. A Journal Event
    // Modification keeps the Calendar and title of the Event Version it
    // made, none when it deleted the Event. Its History is read by UID. All
    // untrusted when read.
    //
    // Ticket 19: the Undo History outlasts a restart. A user action's
    // Journal Transaction keeps its kind (`UserAction`), which a toast
    // names; `undo_changed_nothing` marks one whose undo whole changed
    // nothing, every Event skipped, which the Undo History passes over.
    // Untrusted when read.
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
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        uid TEXT NOT NULL,
        recurrence_id TEXT,
        since INTEGER NOT NULL,
        send_failure TEXT
    );
    CREATE UNIQUE INDEX unsent_change_combined_event_key ON unsent_change (calendar_id, uid, recurrence_id);
    CREATE UNIQUE INDEX unsent_change_uid ON unsent_change (calendar_id, uid)
        WHERE recurrence_id IS NULL;
    CREATE TABLE snapshot (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        made_at INTEGER NOT NULL,
        origin TEXT NOT NULL CHECK (origin IN ('user', 'import', 'undo', 'incoming_sync')),
        user_action TEXT CHECK (user_action IN
            ('created', 'edited', 'rescheduled', 'moved_between_calendars', 'deleted')),
        -- ADR 0020, \"An Undo\": an Undo names the Snapshot it takes back,
        -- an older one (the Store Check's `undo_takes_back_an_older_snapshot`).
        -- The Change Journal's undo names none until ticket 182 removes it.
        undoes INTEGER REFERENCES snapshot (id) DEFERRABLE INITIALLY DEFERRED,
        -- ADR 0020, \"Limited to one Event\": the UID an Undo is limited to,
        -- one the Snapshot it takes back changed (the Store Check's
        -- `limited_undo_takes_back_a_changed_uid`).
        undo_uid TEXT,
        -- ADR 0020, \"Asking first\": an Undo made \"… all over the later
        -- changes\", with the state before the Snapshot it takes back
        -- winning where a later change made a Conflict.
        undo_over_later_change INTEGER NOT NULL DEFAULT 0
            CHECK (undo_over_later_change IN (0, 1)),
        CHECK ((origin = 'user') = (user_action IS NOT NULL)),
        CHECK (undoes IS NULL OR origin = 'undo'),
        CHECK (undo_uid IS NULL OR origin = 'undo'),
        CHECK (undo_over_later_change = 0 OR origin = 'undo')
    ) STRICT;
    CREATE TABLE event_version (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        journal_event_id INTEGER,
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        uid TEXT NOT NULL,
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
    CREATE UNIQUE INDEX event_version_current_key
        ON event_version (calendar_id, uid, recurrence_id) WHERE \"end\" IS NULL;
    CREATE UNIQUE INDEX event_version_current_not_exception ON event_version (calendar_id, uid)
        WHERE \"end\" IS NULL AND recurrence_id IS NULL;
    CREATE INDEX event_version_current_start
        ON event_version (calendar_id, start_utc) WHERE \"end\" IS NULL;
    CREATE INDEX event_version_begin ON event_version (\"begin\")
        WHERE \"begin\" IS NOT NULL;
    CREATE INDEX event_version_end ON event_version (\"end\")
        WHERE \"end\" IS NOT NULL;
    -- ADR 0018, \"Who may write\": an Event Version's content never changes.
    CREATE TRIGGER event_version_content_never_changes
        BEFORE UPDATE ON event_version
        WHEN NEW.id IS NOT OLD.id OR NEW.journal_event_id IS NOT OLD.journal_event_id OR NEW.calendar_id IS NOT OLD.calendar_id
            OR NEW.uid IS NOT OLD.uid OR NEW.title IS NOT OLD.title OR NEW.all_day IS NOT OLD.all_day
            OR NEW.start_at IS NOT OLD.start_at OR NEW.end_at IS NOT OLD.end_at OR NEW.start_zone IS NOT OLD.start_zone
            OR NEW.end_zone IS NOT OLD.end_zone OR NEW.location IS NOT OLD.location OR NEW.description IS NOT OLD.description
            OR NEW.description_html IS NOT OLD.description_html OR NEW.zone_pinned IS NOT OLD.zone_pinned OR NEW.rrule IS NOT OLD.rrule
            OR NEW.exdates IS NOT OLD.exdates OR NEW.recurrence_id IS NOT OLD.recurrence_id
    BEGIN
        SELECT RAISE(ABORT, 'an Event Version''s content never changes');
    END;
    -- ADR 0018, \"Who may write\": `end` changes only from empty to a Snapshot.
    CREATE TRIGGER event_version_end_only_from_empty
        BEFORE UPDATE OF \"end\" ON event_version
        WHEN OLD.\"end\" IS NOT NEW.\"end\" AND (OLD.\"end\" IS NOT NULL OR NEW.\"end\" IS NULL)
    BEGIN
        SELECT RAISE(ABORT, 'an Event Version''s end changes only from empty to a Snapshot');
    END;
    -- ADR 0018, \"Who may write\" and \"Keeping and dropping\": `begin`
    -- changes only to empty, as the Snapshot it began in is dropped.
    CREATE TRIGGER event_version_begin_only_to_empty
        BEFORE UPDATE OF \"begin\" ON event_version
        WHEN OLD.\"begin\" IS NOT NEW.\"begin\" AND NEW.\"begin\" IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'an Event Version''s begin changes only to empty');
    END;
    -- Decided 2026-11-29 (ticket 178's review): the derived UTC instants are
    -- recomputed in place when the time zone rules change, on current
    -- Event Versions only; no Snapshot records them (ADR 0018, ADR 0007).
    CREATE TRIGGER event_version_instants_only_while_current
        BEFORE UPDATE OF start_utc, end_utc ON event_version
        WHEN (NEW.start_utc IS NOT OLD.start_utc OR NEW.end_utc IS NOT OLD.end_utc)
            AND (OLD.\"end\" IS NOT NULL OR NEW.\"end\" IS NOT NULL)
    BEGIN
        SELECT RAISE(ABORT, 'only a current Event Version''s UTC instants change');
    END;
    -- ADR 0018, \"Zero-length Event Versions\": an Event Version begins and
    -- ends with the same Snapshot only in an Incoming Sync Snapshot, whether
    -- ended so or inserted so.
    CREATE TRIGGER event_version_zero_length_ended
        BEFORE UPDATE OF \"end\" ON event_version
        WHEN NEW.\"end\" = NEW.\"begin\"
            AND (SELECT origin FROM snapshot WHERE id = NEW.\"end\") IS NOT 'incoming_sync'
    BEGIN
        SELECT RAISE(ABORT, 'a zero-length Event Version only in an Incoming Sync Snapshot');
    END;
    -- ADR 0018, \"Zero-length Event Versions\": the same, for an Event
    -- Version inserted ending in the Snapshot it begins in.
    CREATE TRIGGER event_version_zero_length_inserted
        BEFORE INSERT ON event_version
        WHEN NEW.\"end\" = NEW.\"begin\"
            AND (SELECT origin FROM snapshot WHERE id = NEW.\"end\") IS NOT 'incoming_sync'
    BEGIN
        SELECT RAISE(ABORT, 'a zero-length Event Version only in an Incoming Sync Snapshot');
    END;
    CREATE VIEW event AS
        SELECT id, coalesce(journal_event_id, id) AS journal_event_id, calendar_id, uid, title,
            all_day, start_at, end_at, start_zone, end_zone, start_utc, end_utc, location,
            description, description_html, zone_pinned, rrule, exdates, recurrence_id
        FROM event_version WHERE \"end\" IS NULL;
    CREATE TABLE journal_transaction (
        id INTEGER PRIMARY KEY,
        origin TEXT NOT NULL,
        made_at INTEGER NOT NULL,
        undoes INTEGER,
        user_action TEXT,
        undo_changed_nothing INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE journal_event_modification (
        id INTEGER PRIMARY KEY,
        journal_transaction_id INTEGER NOT NULL REFERENCES journal_transaction (id) ON DELETE CASCADE,
        event_id INTEGER NOT NULL,
        uid TEXT NOT NULL,
        hash BLOB,
        undone INTEGER NOT NULL DEFAULT 0,
        calendar_id INTEGER,
        title TEXT,
        all_day INTEGER,
        start_at TEXT,
        end_at TEXT,
        start_zone TEXT,
        end_zone TEXT,
        location TEXT,
        description TEXT,
        description_html INTEGER,
        zone_pinned INTEGER,
        rrule TEXT,
        exdates TEXT,
        recurrence_id TEXT,
        made_calendar_id INTEGER,
        made_title TEXT
    );
    CREATE INDEX journal_event_modification_journal_transaction
        ON journal_event_modification (journal_transaction_id);
    CREATE INDEX journal_event_modification_event ON journal_event_modification (event_id, uid);
    CREATE INDEX journal_event_modification_uid ON journal_event_modification (uid);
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
    let applied: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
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

    /// The SQL that inserts an Event Version of Calendar 1 beginning in
    /// Snapshot 1, with each column of `set` set to its value.
    fn event_version(set: &[(&str, &str)]) -> String {
        let mut values = vec![
            ("calendar_id", "1"),
            ("uid", "'u'"),
            ("title", "'Dentist'"),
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
        let (names, values): (Vec<&str>, Vec<&str>) = values.into_iter().unzip();
        format!(
            "INSERT INTO event_version ({}) VALUES ({})",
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
    /// refused when written, and an Event Version's flags are 0 or 1.
    /// Ticket 179: a Snapshot's origin is one FreeCal writes, and it has
    /// the kind of a user action exactly when it is one.
    #[test]
    fn event_versions_and_snapshots_refuse_a_wrong_type_and_a_flag_of_two() {
        let conn = with_two_snapshots();
        conn.execute(&event_version(&[("uid", "'kept'")]), [])
            .unwrap();

        for refused in [
            "INSERT INTO snapshot (made_at, origin) VALUES ('yesterday', 'import')".to_owned(),
            "INSERT INTO snapshot (made_at, origin) VALUES (0, 'backup')".to_owned(),
            "INSERT INTO snapshot (made_at, origin) VALUES (0, 'user')".to_owned(),
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'user', 'shouted')"
                .to_owned(),
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'import', 'edited')"
                .to_owned(),
            event_version(&[("start_utc", "'soon'")]),
            event_version(&[("title", "x'00'")]),
            event_version(&[("all_day", "2")]),
            event_version(&[("description_html", "2")]),
            event_version(&[("zone_pinned", "2")]),
        ] {
            assert!(conn.execute(&refused, []).is_err(), "{refused}");
        }
    }

    /// Ticket 179, ADR 0018 ("Who may write"): the triggers refuse every
    /// update of an Event Version but `end` from empty to a Snapshot,
    /// `begin` to empty and, on a current one, its derived UTC instants.
    #[test]
    fn an_event_version_refuses_every_update_but_the_allowed_ones() {
        let conn = with_two_snapshots();
        conn.execute(&event_version(&[("uid", "'u'")]), []).unwrap();

        let refused_columns = [
            ("id", "7"),
            ("journal_event_id", "7"),
            ("calendar_id", "2"),
            ("uid", "'other'"),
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
            ("recurrence_id", "'20261005'"),
            ("\"begin\"", "2"),
        ];
        // A column added to `event_version` is refused here, or allowed
        // below, by name.
        let mut tested: Vec<String> = refused_columns
            .iter()
            .map(|(column, _)| column.trim_matches('"').to_owned())
            .chain(["start_utc", "end_utc", "end"].map(str::to_owned))
            .collect();
        let mut columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('event_version')")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        tested.sort();
        columns.sort();
        assert_eq!(tested, columns);

        for (column, value) in refused_columns {
            let update = format!("UPDATE event_version SET {column} = {value}");
            assert!(conn.execute(&update, []).is_err(), "{update}");
        }

        for allowed in [
            "UPDATE event_version SET start_utc = 3600, end_utc = 90000",
            "UPDATE event_version SET \"end\" = 2",
            "UPDATE event_version SET \"begin\" = NULL",
        ] {
            conn.execute(allowed, []).expect(allowed);
        }

        for refused in [
            "UPDATE event_version SET \"end\" = 1",
            "UPDATE event_version SET \"end\" = NULL",
            "UPDATE event_version SET \"begin\" = 1",
            "UPDATE event_version SET start_utc = 0",
            "UPDATE event_version SET end_utc = 0",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
    }

    /// Ticket 179, ADR 0018 ("Zero-length Event Versions"): an Event
    /// Version begins and ends with the same Snapshot only in an Incoming
    /// Sync Snapshot, ended or inserted so.
    #[test]
    fn a_zero_length_event_version_only_in_an_incoming_sync_snapshot() {
        let conn = with_two_snapshots();
        conn.execute_batch(&format!(
            "{}; {};",
            event_version(&[("uid", "'user'")]),
            event_version(&[("uid", "'synced'"), ("\"begin\"", "2")])
        ))
        .unwrap();

        for refused in [
            "UPDATE event_version SET \"end\" = 1 WHERE uid = 'user'".to_owned(),
            event_version(&[("uid", "'inserted'"), ("\"end\"", "1")]),
        ] {
            assert!(conn.execute(&refused, []).is_err(), "{refused}");
        }
        conn.execute(
            "UPDATE event_version SET \"end\" = 2 WHERE \"begin\" = 2",
            [],
        )
        .unwrap();
        conn.execute(
            &event_version(&[("uid", "'merged'"), ("\"begin\"", "2"), ("\"end\"", "2")]),
            [],
        )
        .unwrap();
    }
}
