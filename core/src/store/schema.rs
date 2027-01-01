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
    // the `url` it lives at, which names its Available Calendar, and the
    // sync token (RFC 6578) its server gave for the last Incoming Sync, if
    // it gives them. A CalDAV Account's password lives in the keyring under
    // `keyring_key`.
    //
    // A Snapshot is one Database Transaction's changes to the user's side
    // (ADR 0023, "Snapshots"): `id` is its place in the line, never given
    // out again, `made_at` when it was made, in Unix seconds, and `origin`
    // where its changes came from (`SnapshotOrigin`), with the kind of
    // a user action in `user_action`, which only a user action has.
    //
    // An Event Entry is a row of `event_entry` (ADR 0023, "Event Entries,
    // Entry Versions and Version Spans"): its Calendar and UID and whether it
    // is an Exception, none of which ever changes, with an ID that stays for
    // its whole life and, by AUTOINCREMENT, is never given out again, and
    // the server's Current-Version Mark, `server_version`: the Entry Version
    // the server holds as far as FreeCal knows, empty where it holds none,
    // as in a Local Calendar. An
    // Exception has the UID of its Recurring Event. The recurrence ID of the
    // Occurrence it changed is each Entry Version's own, as it changes form
    // with the Recurring Event's start (ADR 0022).
    //
    // An Entry Version is a row of one Event Entry that never changes
    // (ADR 0023, as above; the triggers below, each naming its rule). Where
    // in the line it was the user's version is recorded apart, as its
    // Version Spans: each with the Snapshot it `begin`s with and the one it
    // `end`s with, none while it is open, the user's Current-Version Mark.
    // Dropping a Snapshot keeps the Version Spans that began with it and
    // takes those that ended with it (the foreign keys of `begin` and `end`,
    // ADR 0023, "Keeping and dropping"). An Incoming Sync Snapshot names each
    // Entry Version it took in, in `incoming_entry_version` (ADR 0023, "What
    // an Incoming Sync took in"). An Entry Version keeps wall times with an
    // Event Time Zone each for start and
    // end, the current one's UTC instants derived in `derived_utc_instants`
    // (ADR 0007). AUTOINCREMENT keeps a row ID from being given out again.
    //
    // Every table is `STRICT`, so a value of the wrong type is refused when
    // written.
    // The flags of `calendar`, `event_entry`, `entry_version`,
    // `derived_utc_instants` and `app_state` are 0 or 1 and an Account's
    // `provider` is one FreeCal has (`Provider`), by their `CHECK`s (all
    // `CODING_STANDARDS.md`, "Conformance"). A value of the right type in a
    // form its reader doesn't read, such as a colour or a Sync Outcome,
    // stops FreeCal when read (ADR 0021, case 1); the Store Check holds what
    // SQL can't check of the Calendar History.
    //
    // A Calendar has at most one Event Entry per UID that isn't an
    // Exception, so that Exceptions pair with one Recurring Event (ticket
    // 104): the partial unique index `event_entry_not_exception`. It has any
    // number of Exceptions per UID, also of one Occurrence, of which one is
    // current: a trigger of `entry_version_span`, as the Calendar and UID are
    // on another table than the recurrence ID. The index `event_entry_uid`
    // finds them all. An Event Entry has at most one open Version Span: the
    // partial unique index `entry_version_span_open` (ADR 0023, "Two
    // Current-Version Marks").
    // Reading a window's Occurrences reads each open Version Span's Entry
    // Version (how the grid finds them is ticket 223's). Dropping a
    // Snapshot, removing a Calendar and the Store Check find Version Spans
    // by the Snapshot they begin or end with: the indexes on `begin` and
    // `end`. Removing a Calendar deletes its Event Entries, and the foreign
    // key from an Entry Version to its Event Entry then finds their Entry
    // Versions, as does the Store Check: the index
    // `entry_version_event_entry`. The readers of
    // the past (Undo, redo, An Event's History) read the Version Spans of an
    // Event Entry, as do the foreign key from a Version Span to its Entry
    // Version and the Store Check: the index `entry_version_span_event_entry`.
    // Deleting a Snapshot looks for the Undo or redo naming it: the index
    // that `UNIQUE` gives `undoes`.
    // `current_entry_version` shows the user's current Entry Versions, those
    // of the open Version Spans.
    //
    // The CalDAV table, `caldav_server_object`, holds where a CalDAV
    // Calendar's Server Objects are (ADR 0019): one resource each, the only
    // one at its href in its Calendar, and nothing of its text. It holds one
    // UID, the only one holding it in its Calendar, as a resource holding
    // several, or a UID another already holds, isn't kept: a Calendar's
    // Events with one UID find their Corresponding Server Object by it. An
    // Ignored Resource is a CalDAV resource the Sync Engine fetched and
    // doesn't keep, with the ETag it had, so that only a Full Fetch fetches
    // it again before it changes, and the UID that a kept resource already holds;
    // none for one holding several UIDs or not read. An href is never both
    // kept and ignored, which the triggers enforce. A Server Object or
    // Ignored Resource without an ETag is fetched on every Incoming Sync:
    // FreeCal couldn't read the server's version, so that the Server
    // Object's Events are those of the last one it could, or the server gave
    // none. `round_trip_loss` is the mark of a Round-Trip Loss in the version
    // whose Events FreeCal has, written with the ETag. It changes what the
    // details show and what goes to the Log, not what is done. Recurrence
    // IDs are stored in their one form, given when they come in, and compared
    // as text, in SQL as in Rust (ADR 0022).
    //
    // No table holds the Unsent Changes: one is a row of the view
    // `unsent_event_entry`, an Event Entry of a server Calendar whose two
    // Current-Version Marks differ, a row of the view `differing_event_entry`
    // (ADR 0019, "What to send"), or whose user's version differs from the one
    // its Unconfirmed Sent Change names.
    //
    // Ticket 15: a server Account's or Calendar's Sync Record, so that a
    // relaunch shows how its last sync ended until it syncs again: when its
    // last sync finished (Unix seconds) and its Sync Outcome as JSON, and
    // when its last successful sync finished. All untrusted when read.
    //
    // Ticket 121: who counts as a Guest (see `guests.rs`). A server
    // Account's Own Addresses, as a JSON array of addresses in the form
    // they are compared in; none for the Local Account. Untrusted when
    // read.
    //
    // A row of `send_failure` is the Send Failure of a Calendar and UID with
    // Unsent Changes: why the Sender's last try didn't send them, as the
    // JSON of `SendFailure`; none before a try; a try that fails for a
    // reason its Account or Calendar shows leaves it as it is. Untrusted
    // when read. That its UID still differs is the Store Check's
    // (`send_failure_is_of_what_differs`).
    //
    // A row of `unconfirmed_sent_change` is an Event Entry an Outgoing Sync
    // is about to send, or sent without learning what became of it, with the
    // Entry Version sent, none where the server is to hold none of it any more
    // (ADR 0019, "An Outgoing Sync"). The Outgoing Sync's closing Database
    // Transaction removes those of which it knows whether the server took
    // them, and the next Incoming Sync the rest, so the table is empty but
    // between the two.
    //
    // Ticket 13: whether closing the window keeps FreeCal running in the
    // background where a tray exists, and whether it starts at login. Both
    // untrusted when read.
    "
    CREATE TABLE account (
        id INTEGER PRIMARY KEY,
        provider TEXT NOT NULL CHECK (provider IN ('local', 'caldav')),
        url TEXT,
        username TEXT,
        keyring_key TEXT,
        last_sync_at INTEGER,
        last_sync_outcome TEXT,
        last_synced_at INTEGER,
        own_addresses TEXT
    ) STRICT;
    CREATE UNIQUE INDEX one_local_account ON account (provider) WHERE provider = 'local';
    INSERT INTO account (provider) VALUES ('local');
    CREATE TABLE calendar (
        id INTEGER PRIMARY KEY,
        account_id INTEGER NOT NULL REFERENCES account (id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        colour TEXT NOT NULL,
        shown INTEGER NOT NULL DEFAULT 1 CHECK (shown IN (0, 1)),
        read_only INTEGER NOT NULL DEFAULT 0 CHECK (read_only IN (0, 1)),
        url TEXT,
        sync_token TEXT,
        server_read_only INTEGER NOT NULL DEFAULT 0 CHECK (server_read_only IN (0, 1)),
        last_sync_at INTEGER,
        last_sync_outcome TEXT,
        last_synced_at INTEGER
    ) STRICT;
    CREATE INDEX calendar_account ON calendar (account_id);
    CREATE UNIQUE INDEX calendar_account_url ON calendar (account_id, url) WHERE url IS NOT NULL;
    CREATE TABLE caldav_server_object (
        id INTEGER PRIMARY KEY,
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        href TEXT NOT NULL,
        etag TEXT,
        uid TEXT NOT NULL,
        round_trip_loss INTEGER NOT NULL CHECK (round_trip_loss IN (0, 1))
    ) STRICT;
    -- ADR 0019, \"One CalDAV resource per href and per UID\": a Calendar
    -- holds each href once, and each UID.
    CREATE UNIQUE INDEX caldav_server_object_calendar_href ON caldav_server_object (calendar_id, href);
    CREATE UNIQUE INDEX caldav_server_object_calendar_uid ON caldav_server_object (calendar_id, uid);
    CREATE TABLE caldav_ignored_resource (
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        href TEXT NOT NULL,
        etag TEXT,
        uid TEXT
    ) STRICT;
    -- ADR 0019: one Ignored Resource per href.
    CREATE UNIQUE INDEX caldav_ignored_resource_calendar_href
        ON caldav_ignored_resource (calendar_id, href);
    -- ADR 0019: an href is never both kept and ignored, whichever comes
    -- second.
    CREATE TRIGGER caldav_ignored_resource_not_kept
        BEFORE INSERT ON caldav_ignored_resource
        WHEN EXISTS (SELECT 1 FROM caldav_server_object
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is kept and ignored'); END;
    CREATE TRIGGER caldav_server_object_not_ignored
        BEFORE INSERT ON caldav_server_object
        WHEN EXISTS (SELECT 1 FROM caldav_ignored_resource
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is kept and ignored'); END;
    CREATE TRIGGER caldav_server_object_moved_not_ignored
        BEFORE UPDATE OF href ON caldav_server_object
        WHEN EXISTS (SELECT 1 FROM caldav_ignored_resource
            WHERE calendar_id = NEW.calendar_id AND href = NEW.href)
        BEGIN SELECT RAISE(ABORT, 'an href is kept and ignored'); END;
    -- The one thing about an Unsent Change the marks don't say: why its
    -- last send failed, one per Calendar and UID, as CalDAV sends one
    -- resource per UID.
    CREATE TABLE send_failure (
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        uid TEXT NOT NULL,
        send_failure TEXT NOT NULL,
        PRIMARY KEY (calendar_id, uid)
    ) STRICT;
    CREATE TABLE unconfirmed_sent_change (
        event_entry INTEGER PRIMARY KEY REFERENCES event_entry (id) ON DELETE CASCADE,
        entry_version INTEGER,
        -- ADR 0023, \"Where the invariants are recorded\": the version sent
        -- is one of its own Event Entry, and stays while it is named.
        -- Deferred, as the server's Current-Version Mark's.
        FOREIGN KEY (event_entry, entry_version) REFERENCES entry_version (event_entry, id)
            DEFERRABLE INITIALLY DEFERRED
    ) STRICT;
    CREATE TABLE snapshot (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        made_at INTEGER NOT NULL,
        origin TEXT NOT NULL CHECK (origin IN ('user', 'import', 'undo', 'redo', 'incoming_sync')),
        user_action TEXT CHECK (user_action IN
            ('created', 'edited', 'rescheduled', 'moved_between_calendars', 'deleted')),
        -- ADR 0020, \"What is taken back is recorded by `undoes`\": the
        -- Snapshot an Undo or a redo takes back; no other Snapshot names
        -- one, and each is named at most once. Which Snapshot may be named
        -- is the Store Check's (`undo_takes_back_an_older_snapshot`,
        -- `undo_names_an_action_or_a_redo`, `redo_names_an_undo`). It
        -- empties itself when the Snapshot named goes.
        undoes INTEGER UNIQUE REFERENCES snapshot (id) ON DELETE SET NULL
            DEFERRABLE INITIALLY DEFERRED,
        CHECK ((origin = 'user') = (user_action IS NOT NULL)),
        CHECK (undoes IS NULL OR origin IN ('undo', 'redo'))
    ) STRICT;
    -- ADR 0020, \"What is taken back is recorded by `undoes`\": an Undo or a
    -- redo is made naming the Snapshot it takes back. The `CHECK` can't ask
    -- it, as `undoes` empties itself later, and nothing here can tell that
    -- from code emptying it.
    CREATE TRIGGER undo_names_a_snapshot_when_made
        BEFORE INSERT ON snapshot
        WHEN NEW.origin IN ('undo', 'redo') AND NEW.undoes IS NULL
    BEGIN
        SELECT RAISE(ABORT, 'an Undo or a redo names the Snapshot it takes back');
    END;
    -- ADR 0023, \"Keeping and dropping\": the History Horizon, the newest
    -- Snapshot the drop has taken, no row before the first drop (ticket
    -- 185). A read older than it can't be told: Version Spans that ended
    -- after the read are gone. No foreign key, as it names a dropped
    -- Snapshot. It is older than every kept Snapshot and no newer than the
    -- newest made: the two triggers below refuse a write of it that breaks
    -- that, so the drop writes it after its deletes, and
    -- `snapshot_id_never_given_out_again` refuses a Snapshot at or before
    -- it.
    CREATE TABLE history_horizon (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        snapshot INTEGER NOT NULL CHECK (snapshot >= 1)
    ) STRICT;
    CREATE TRIGGER history_horizon_after_every_kept_snapshot
        BEFORE INSERT ON history_horizon
        WHEN EXISTS (SELECT 1 FROM snapshot WHERE id <= NEW.snapshot)
            OR NEW.snapshot > coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)
    BEGIN
        SELECT RAISE(ABORT, 'the History Horizon is older than every kept Snapshot and no newer than the newest made');
    END;
    CREATE TRIGGER history_horizon_moved_after_every_kept_snapshot
        BEFORE UPDATE ON history_horizon
        WHEN EXISTS (SELECT 1 FROM snapshot WHERE id <= NEW.snapshot)
            OR NEW.snapshot > coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)
    BEGIN
        SELECT RAISE(ABORT, 'the History Horizon is older than every kept Snapshot and no newer than the newest made');
    END;
    -- ADR 0023, \"Who may write\": a Snapshot never changes, but for
    -- `undoes`, from a Snapshot to empty alone, which its `ON DELETE SET
    -- NULL` does (SQLite runs it as an update).
    CREATE TRIGGER snapshot_never_changes
        BEFORE UPDATE ON snapshot
        WHEN NOT (OLD.undoes IS NOT NULL AND NEW.undoes IS NULL
            AND NEW.id IS OLD.id AND NEW.made_at IS OLD.made_at
            AND NEW.origin IS OLD.origin AND NEW.user_action IS OLD.user_action)
    BEGIN
        SELECT RAISE(ABORT, 'a Snapshot never changes, but for losing the Snapshot it undoes');
    END;
    -- ADR 0023, \"Keeping and dropping\": a new Snapshot is newer than the
    -- newest made, so newer than the History Horizon, and a read naming an
    -- ID tells what was made after it. `AUTOINCREMENT` does so for an ID
    -- it gives; this refuses an ID written that is not newer. `AFTER`, as
    -- SQLite writes `sqlite_sequence` at the end of the statement, so it
    -- still holds the newest made before this insert
    -- (`a_snapshot_id_is_never_given_out_again`).
    CREATE TRIGGER snapshot_id_never_given_out_again
        AFTER INSERT ON snapshot
        WHEN NEW.id <= coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)
    BEGIN
        SELECT RAISE(ABORT, 'a Snapshot ID is never given out again');
    END;
    CREATE TABLE event_entry (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        calendar_id INTEGER NOT NULL REFERENCES calendar (id) ON DELETE CASCADE,
        uid TEXT NOT NULL,
        is_exception INTEGER NOT NULL CHECK (is_exception IN (0, 1)),
        server_version INTEGER,
        -- ADR 0023, \"Where the invariants are recorded\": the server's
        -- Current-Version Mark names an Entry Version of its own Event
        -- Entry, which stays while it does. Deferred, as the two rows refer
        -- to each other, and go together with their Calendar.
        FOREIGN KEY (id, server_version) REFERENCES entry_version (event_entry, id)
            DEFERRABLE INITIALLY DEFERRED
    ) STRICT;
    -- ADR 0023, \"Where the invariants are recorded\": one Event Entry per
    -- Calendar and UID that isn't an Exception, a deleted one included, so
    -- that Exceptions pair with one Recurring Event.
    CREATE UNIQUE INDEX event_entry_not_exception ON event_entry (calendar_id, uid)
        WHERE NOT is_exception;
    CREATE INDEX event_entry_uid ON event_entry (calendar_id, uid);
    -- ADR 0023, \"Event Entries, Entry Versions and Version Spans\": nothing
    -- of an Event Entry changes but the server's Current-Version Mark.
    CREATE TRIGGER event_entry_never_changes
        BEFORE UPDATE ON event_entry
        WHEN NEW.id IS NOT OLD.id OR NEW.calendar_id IS NOT OLD.calendar_id
            OR NEW.uid IS NOT OLD.uid OR NEW.is_exception IS NOT OLD.is_exception
    BEGIN
        SELECT RAISE(ABORT, 'an Event Entry changes only in its server''s mark');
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
        location TEXT NOT NULL,
        description TEXT NOT NULL,
        description_html INTEGER NOT NULL DEFAULT 0 CHECK (description_html IN (0, 1)),
        zone_pinned INTEGER NOT NULL DEFAULT 0 CHECK (zone_pinned IN (0, 1)),
        rrule TEXT,
        exdates TEXT NOT NULL DEFAULT '',
        recurrence_id TEXT,
        -- ADR 0017, \"Part of the version\": the Unimplemented Fields in
        -- their canonical form, `[]` for none.
        unimplemented TEXT NOT NULL,
        CHECK (CASE WHEN all_day
            THEN start_zone IS NULL AND end_zone IS NULL
            ELSE start_zone IS NOT NULL AND end_zone IS NOT NULL END)
    ) STRICT;
    -- ADR 0023, \"Event Entries, Entry Versions and Version Spans\": a
    -- Version Span names an Entry Version of its own Event Entry, and so
    -- does the server's Current-Version Mark, by the composite foreign keys
    -- to this index.
    CREATE UNIQUE INDEX entry_version_of_event_entry ON entry_version (id, event_entry);
    CREATE INDEX entry_version_event_entry ON entry_version (event_entry);
    -- ADR 0023, \"Who may write\": an Entry Version never changes.
    CREATE TRIGGER entry_version_never_changes
        BEFORE UPDATE ON entry_version
    BEGIN
        SELECT RAISE(ABORT, 'an Entry Version never changes');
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
    -- A Version Span (ADR 0023, \"Event Entries, Entry Versions and Version
    -- Spans\"): a stretch of the line during which its Entry Version was the
    -- user's version, from the Snapshot `begin` (empty once that Snapshot is
    -- dropped) to the Snapshot `end` (empty while it is open). Its Event
    -- Entry is its Entry Version's, held equal by the composite foreign key,
    -- so that the open one can have a unique index per Event Entry. The
    -- Store Check holds that the Version Spans of one Event Entry don't
    -- overlap.
    CREATE TABLE entry_version_span (
        entry_version INTEGER NOT NULL,
        event_entry INTEGER NOT NULL,
        \"begin\" INTEGER REFERENCES snapshot (id) ON DELETE SET NULL
            DEFERRABLE INITIALLY DEFERRED,
        \"end\" INTEGER REFERENCES snapshot (id) ON DELETE CASCADE
            DEFERRABLE INITIALLY DEFERRED,
        FOREIGN KEY (entry_version, event_entry) REFERENCES entry_version (id, event_entry)
            DEFERRABLE INITIALLY DEFERRED,
        -- ADR 0023, as above: it ends after it begins.
        CHECK (\"end\" > \"begin\")
    ) STRICT;
    -- ADR 0023, \"Two Current-Version Marks\": one open Version Span per
    -- Event Entry, the user's Current-Version Mark. It is checked at once,
    -- so a write ends the old Version Span before it opens the new one.
    CREATE UNIQUE INDEX entry_version_span_open
        ON entry_version_span (event_entry) WHERE \"end\" IS NULL;
    CREATE INDEX entry_version_span_event_entry
        ON entry_version_span (event_entry, entry_version);
    CREATE INDEX entry_version_span_begin ON entry_version_span (\"begin\")
        WHERE \"begin\" IS NOT NULL;
    CREATE INDEX entry_version_span_end ON entry_version_span (\"end\")
        WHERE \"end\" IS NOT NULL;
    -- ADR 0023, \"Who may write\": one current Exception per Calendar, UID
    -- and recurrence ID. Opening a Version Span is the only way an Entry
    -- Version becomes current, so it is checked there, at each insert: a
    -- write ends Version Spans before it opens others.
    CREATE TRIGGER entry_version_span_one_current_exception
        BEFORE INSERT ON entry_version_span
        WHEN NEW.\"end\" IS NULL AND EXISTS (
            SELECT 1 FROM entry_version AS new_version
            JOIN event_entry AS own ON own.id = new_version.event_entry
            JOIN event_entry AS other ON other.calendar_id = own.calendar_id AND other.uid = own.uid
            JOIN entry_version_span AS open ON open.event_entry = other.id AND open.\"end\" IS NULL
            JOIN entry_version ON entry_version.id = open.entry_version
            WHERE new_version.id = NEW.entry_version AND new_version.recurrence_id IS NOT NULL
                AND entry_version.recurrence_id = new_version.recurrence_id)
    BEGIN
        SELECT RAISE(ABORT, 'one current Exception per Occurrence');
    END;
    -- ADR 0023, \"Who may write\": a Version Span changes only in `end`,
    -- from empty to a Snapshot, and in `begin`, to empty (the drop's
    -- `ON DELETE SET NULL`).
    CREATE TRIGGER entry_version_span_only_ends
        BEFORE UPDATE ON entry_version_span
        WHEN NEW.rowid IS NOT OLD.rowid
            OR NEW.entry_version IS NOT OLD.entry_version OR NEW.event_entry IS NOT OLD.event_entry
            OR (NEW.\"begin\" IS NOT OLD.\"begin\" AND NEW.\"begin\" IS NOT NULL)
            OR (NEW.\"end\" IS NOT OLD.\"end\" AND OLD.\"end\" IS NOT NULL)
    BEGIN
        SELECT RAISE(ABORT, 'a Version Span changes only by ending, or by losing its begin to the drop');
    END;
    -- The derived UTC instants (ADR 0007) of each Event Entry's current
    -- Entry Version, that of its open Version Span: opening a Version Span
    -- writes them from the Entry Version's fields, ending it deletes them,
    -- and opening the Local Store under other time zone rules recomputes
    -- them. As every `derived_` table (ADR 0023, \"Where the invariants are
    -- recorded\"), it holds no content and no Snapshot records it. The
    -- Store Check holds that a row exists exactly for each open Version
    -- Span, with its Entry Version and that version's `all_day`. The copy
    -- of `all_day` lets the range query's condition on the times read this
    -- table alone: an all-day Event's instants are compared with the
    -- range's dates, a timed one's with the range's instants.
    CREATE TABLE derived_utc_instants (
        event_entry INTEGER PRIMARY KEY REFERENCES event_entry (id),
        entry_version INTEGER NOT NULL,
        all_day INTEGER NOT NULL CHECK (all_day IN (0, 1)),
        start_utc INTEGER NOT NULL,
        end_utc INTEGER NOT NULL,
        FOREIGN KEY (entry_version, event_entry) REFERENCES entry_version (id, event_entry)
    ) STRICT;
    -- ADR 0023, \"What an Incoming Sync took in\": each Entry Version an
    -- Incoming Sync took in, once, with its Incoming Sync Snapshot.
    CREATE TABLE incoming_entry_version (
        snapshot INTEGER NOT NULL REFERENCES snapshot (id) ON DELETE CASCADE
            DEFERRABLE INITIALLY DEFERRED,
        entry_version INTEGER NOT NULL UNIQUE REFERENCES entry_version (id)
            DEFERRABLE INITIALLY DEFERRED
    ) STRICT;
    CREATE INDEX incoming_entry_version_snapshot ON incoming_entry_version (snapshot);
    -- ADR 0023, \"Who may write\": only an Incoming Sync Snapshot takes in.
    CREATE TRIGGER incoming_entry_version_only_incoming_sync
        BEFORE INSERT ON incoming_entry_version
        WHEN (SELECT origin FROM snapshot WHERE id = NEW.snapshot) IS NOT 'incoming_sync'
    BEGIN
        SELECT RAISE(ABORT, 'only an Incoming Sync Snapshot takes in an Entry Version');
    END;
    -- ADR 0023, \"Who may write\": what an Incoming Sync took in never
    -- changes.
    CREATE TRIGGER incoming_entry_version_never_changes
        BEFORE UPDATE ON incoming_entry_version
    BEGIN
        SELECT RAISE(ABORT, 'what an Incoming Sync took in never changes');
    END;
    -- Its `event_entry` is the open Version Span's, so that a read of one
    -- Event Entry's finds it through `entry_version_span_open`. It holds
    -- no instants: their readers join `derived_utc_instants` themselves.
    CREATE VIEW current_entry_version AS
        SELECT entry_version.id, open.event_entry, calendar_id, uid, title,
            all_day, start_at, end_at, start_zone, end_zone, location, description,
            description_html, zone_pinned, rrule, exdates, recurrence_id, unimplemented
        FROM entry_version_span AS open
        JOIN entry_version ON entry_version.id = open.entry_version
        JOIN event_entry ON event_entry.id = open.event_entry
        WHERE open.\"end\" IS NULL;
    -- The pairs of Entry Versions that hold the same, each column in the one
    -- form FreeCal writes (ADR 0023): the one comparison of the two views
    -- below, which name both. A column added to `entry_version` joins it.
    CREATE VIEW equal_entry_version AS
        SELECT ours.id AS ours, theirs.id AS theirs
        FROM entry_version AS ours JOIN entry_version AS theirs
        WHERE (ours.title, ours.all_day, ours.start_at, ours.end_at,
                ours.start_zone, ours.end_zone, ours.location, ours.description,
                ours.description_html, ours.zone_pinned, ours.rrule, ours.exdates,
                ours.recurrence_id, ours.unimplemented)
            IS (theirs.title, theirs.all_day, theirs.start_at, theirs.end_at,
                theirs.start_zone, theirs.end_zone, theirs.location, theirs.description,
                theirs.description_html, theirs.zone_pinned, theirs.rrule, theirs.exdates,
                theirs.recurrence_id, theirs.unimplemented);
    -- ADR 0019, \"What to send\": the Event Entries of server Calendars whose
    -- user's Current-Version Mark, `entry_version`, differs from the
    -- server's, or is there on one side only; `entry_version` and `begin`,
    -- of the open Version Span, are empty for a deleted Event. The same row
    -- is equal; different rows are compared by `equal_entry_version`.
    CREATE VIEW differing_event_entry AS
        SELECT event_entry.id, event_entry.calendar_id, event_entry.uid,
            open.entry_version, open.\"begin\"
        FROM event_entry
        JOIN calendar ON calendar.id = event_entry.calendar_id AND calendar.url IS NOT NULL
        LEFT JOIN entry_version_span AS open
            ON open.event_entry = event_entry.id AND open.\"end\" IS NULL
        WHERE event_entry.server_version IS NOT open.entry_version
            AND NOT EXISTS (SELECT 1 FROM equal_entry_version
                WHERE ours = open.entry_version AND theirs = event_entry.server_version);
    -- ADR 0019, \"What to send\": the Unsent Changes as the user sees them,
    -- each Event Entry once: what differs between the marks, and what differs
    -- from the version its Unconfirmed Sent Change names, which the server may
    -- hold. What to send is `differing_event_entry` alone. The `CROSS JOIN`
    -- has SQLite begin with the records, as there are hardly ever any.
    CREATE VIEW unsent_event_entry AS
        SELECT id, calendar_id, uid, entry_version, \"begin\" FROM differing_event_entry
        UNION
        SELECT event_entry.id, event_entry.calendar_id, event_entry.uid,
            open.entry_version, open.\"begin\"
        FROM unconfirmed_sent_change AS sent
        CROSS JOIN event_entry ON event_entry.id = sent.event_entry
        LEFT JOIN entry_version_span AS open
            ON open.event_entry = event_entry.id AND open.\"end\" IS NULL
        WHERE sent.entry_version IS NOT open.entry_version
            AND NOT EXISTS (SELECT 1 FROM equal_entry_version
                WHERE ours = open.entry_version AND theirs = sent.entry_version);
    CREATE TABLE app_state (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        view TEXT NOT NULL DEFAULT 'month',
        appearance TEXT NOT NULL DEFAULT 'system',
        time_zone_rules TEXT NOT NULL DEFAULT '',
        sidebar_shown INTEGER NOT NULL DEFAULT 1 CHECK (sidebar_shown IN (0, 1)),
        sidebar_width REAL,
        run_in_background INTEGER NOT NULL DEFAULT 1 CHECK (run_in_background IN (0, 1)),
        start_at_login INTEGER NOT NULL DEFAULT 0 CHECK (start_at_login IN (0, 1))
    ) STRICT;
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
    use crate::account::Provider;

    /// ADR 0019: the Local Store refuses an href both kept and ignored,
    /// whether the Ignored Resource or the Server Object comes second, or
    /// a Server Object moves to it.
    #[test]
    fn an_href_is_never_both_kept_and_ignored() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO caldav_server_object (calendar_id, href, uid, round_trip_loss) \
             VALUES (1, '/kept.ics', 'kept', 0);
             INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (1, '/ignored.ics');",
        )
        .unwrap();

        for refused in [
            "INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (1, '/kept.ics')",
            "INSERT INTO caldav_server_object (calendar_id, href, uid, round_trip_loss) \
             VALUES (1, '/ignored.ics', 'ignored', 0)",
            "UPDATE caldav_server_object SET href = '/ignored.ics'",
        ] {
            assert!(conn.execute(refused, []).is_err(), "{refused}");
        }
        conn.execute(
            "INSERT INTO caldav_ignored_resource (calendar_id, href) VALUES (2, '/kept.ics')",
            [],
        )
        .unwrap();
    }

    /// The SQL that inserts an Entry Version of Calendar 1 with a Version
    /// Span beginning with Snapshot 1, with each column of `set` set to its
    /// value (`begin` and `end` the Version Span's), with a new Event Entry
    /// for an Exception, one with a `recurrence_id`, and otherwise the Event
    /// Entry of `uid`, added where there is none.
    fn entry_version(set: &[(&str, &str)]) -> String {
        let mut values = vec![
            ("uid", "'u'"),
            ("title", "'Dentist'"),
            ("recurrence_id", "NULL"),
            ("all_day", "1"),
            ("start_at", "'2026-10-05'"),
            ("end_at", "'2026-10-06'"),
            ("location", "''"),
            ("description", "''"),
            ("description_html", "0"),
            ("zone_pinned", "0"),
            ("unimplemented", "'[]'"),
        ];
        let (mut begin, mut end) = ("1", "NULL");
        for &(column, value) in set {
            match column {
                "\"begin\"" => begin = value,
                "\"end\"" => end = value,
                _ => match values.iter_mut().find(|(name, _)| *name == column) {
                    Some((_, kept)) => *kept = value,
                    None => values.push((column, value)),
                },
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
                 AND is_exception = ({recurrence_id} IS NOT NULL)), {}); \
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\", \"end\") \
               SELECT id, event_entry, {begin}, {end} FROM entry_version \
               WHERE id = last_insert_rowid()",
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
            "INSERT INTO derived_utc_instants (event_entry, entry_version, all_day, start_utc, \
             end_utc) VALUES (1, 1, 0, 'soon', 0)"
                .to_owned(),
            entry_version(&[("title", "x'00'")]),
            entry_version(&[("all_day", "2")]),
            entry_version(&[("description_html", "2")]),
            entry_version(&[("zone_pinned", "2")]),
        ] {
            assert!(conn.execute_batch(&refused).is_err(), "{refused}");
        }
    }

    /// Ticket 243 (`CODING_STANDARDS.md`, "Conformance"): the tables of
    /// Accounts, Calendars and settings are `STRICT` too, their flags are 0
    /// or 1, and an Account's Provider is one FreeCal has.
    #[test]
    fn accounts_calendars_and_settings_refuse_a_wrong_type_a_flag_of_two_and_an_unknown_provider() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let refused = |sql: &str, why: &str| {
            let refusal = conn.execute(sql, []).unwrap_err().to_string();
            assert!(refusal.contains(why), "{sql}: {refusal}");
        };

        for (table, column, value) in [
            ("account", "url", "x'00'"),
            ("account", "last_sync_at", "1e30"),
            ("calendar", "account_id", "'one'"),
            ("calendar", "url", "x'00'"),
            ("calendar", "shown", "'yes'"),
            ("app_state", "sidebar_width", "'wide'"),
            ("app_state", "sidebar_shown", "2.5"),
        ] {
            let sql = format!("UPDATE {table} SET {column} = {value}");
            refused(&sql, "cannot store");
        }
        for (table, flag) in [
            ("calendar", "shown"),
            ("calendar", "read_only"),
            ("calendar", "server_read_only"),
            ("app_state", "sidebar_shown"),
            ("app_state", "run_in_background"),
            ("app_state", "start_at_login"),
        ] {
            let sql = format!("UPDATE {table} SET {flag} = 2");
            refused(&sql, "CHECK constraint failed");
        }
        refused(
            "INSERT INTO account (provider) VALUES ('exchange')",
            "CHECK constraint failed",
        );
    }

    /// The `CHECK` on `account.provider` lists the Providers a second time,
    /// as SQL can't read them from `Provider`: this keeps the two equal.
    #[test]
    fn the_providers_an_account_may_have_are_those_of_freecal() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let account: String = conn
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name = 'account'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        let providers = Provider::ALL.map(|provider| format!("'{}'", provider.as_str()));
        let check = format!("CHECK (provider IN ({}))", providers.join(", "));

        assert!(account.contains(&check), "{check}: {account}");
    }

    /// Ticket 303 (ADR 0023, "Keeping and dropping"): the History Horizon
    /// is a Snapshot, so its ID is at least 1.
    #[test]
    fn the_history_horizon_refuses_an_id_below_the_first_snapshot() {
        let conn = with_two_snapshots();
        conn.execute_batch("DELETE FROM snapshot WHERE id = 1")
            .unwrap();
        for refused in [0, -1] {
            let insert =
                format!("INSERT INTO history_horizon (id, snapshot) VALUES (1, {refused})");
            assert!(conn.execute_batch(&insert).is_err(), "{insert}");
        }
        conn.execute_batch("INSERT INTO history_horizon (id, snapshot) VALUES (1, 1)")
            .unwrap();
    }

    /// Review of ticket 303 (ADR 0023, "Keeping and dropping"): the History
    /// Horizon is older than every kept Snapshot and no newer than the
    /// newest made, written so or moved so; the drop writes it after its
    /// deletes.
    #[test]
    fn the_history_horizon_is_older_than_every_kept_snapshot() {
        let conn = with_two_snapshots();
        let horizon = |snapshot: i64| {
            format!(
                "INSERT INTO history_horizon (id, snapshot) VALUES (1, {snapshot}) \
                 ON CONFLICT (id) DO UPDATE SET snapshot = excluded.snapshot"
            )
        };
        for refused in [1, 2, 3] {
            assert!(conn.execute_batch(&horizon(refused)).is_err(), "{refused}");
        }

        conn.execute_batch("DELETE FROM snapshot WHERE id = 1")
            .unwrap();
        conn.execute_batch(&horizon(1)).unwrap();
        for refused in [2, 3] {
            assert!(conn.execute_batch(&horizon(refused)).is_err(), "{refused}");
        }

        conn.execute_batch("DELETE FROM snapshot WHERE id = 2")
            .unwrap();
        conn.execute_batch(&horizon(2)).unwrap();
        assert!(conn.execute_batch(&horizon(3)).is_err());
    }

    /// Review of ticket 303 (ADR 0023, "Keeping and dropping"): a Snapshot
    /// written with an ID not newer than the newest made is refused, one
    /// dropped or at the History Horizon too; one given by `AUTOINCREMENT`
    /// or written newer goes through. This pins that the trigger, run after
    /// the insert, still reads the newest made before it.
    #[test]
    fn a_snapshot_id_is_never_given_out_again() {
        let conn = with_two_snapshots();
        let insert = |id: &str| {
            format!("INSERT INTO snapshot (id, made_at, origin) VALUES ({id}, 2, 'incoming_sync')")
        };
        conn.execute_batch(
            "DELETE FROM snapshot WHERE id = 1; \
             INSERT INTO history_horizon (id, snapshot) VALUES (1, 1)",
        )
        .unwrap();

        for refused in ["0", "1", "2"] {
            assert!(conn.execute_batch(&insert(refused)).is_err(), "{refused}");
        }
        conn.execute_batch(&insert("NULL")).unwrap();
        conn.execute_batch(&insert("5")).unwrap();
        conn.execute_batch("DELETE FROM snapshot WHERE id = 5")
            .unwrap();
        assert!(conn.execute_batch(&insert("5")).is_err());
        conn.execute_batch(
            "INSERT INTO snapshot (made_at, origin) VALUES (3, 'incoming_sync'), \
             (4, 'incoming_sync')",
        )
        .unwrap();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM snapshot ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(ids, [2, 3, 6, 7]);
    }

    /// Tickets 256, 277 and 272 (ADR 0022, ADR 0023): a recurrence ID has
    /// one stored form, so a trigger refuses to open a Version Span of a
    /// second current Exception of one Occurrence, another Event Entry, and
    /// allows one beside a deleted one,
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
             INSERT INTO entry_version (id, event_entry, title, all_day, start_at, end_at, \
               location, description, unimplemented, recurrence_id) \
             VALUES (90, 90, '', 1, '2026-10-05', '2026-10-06', '', '', '[]', {berlin});
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\") \
             VALUES (90, 90, 1)"
        ))
        .unwrap();
    }

    /// Ticket 277 (ADR 0023): an Entry Version, current or not, has a
    /// recurrence ID exactly when its Event Entry is an Exception.
    #[test]
    fn a_recurrence_id_that_disagrees_with_its_event_entry_is_refused() {
        let conn = with_two_snapshots();
        conn.execute_batch(
            "INSERT INTO event_entry (id, calendar_id, uid, is_exception) VALUES (1, 1, 'u', 0);
             INSERT INTO event_entry (id, calendar_id, uid, is_exception) VALUES (2, 1, 'u', 1);",
        )
        .unwrap();
        let insert = |event_entry: i64, recurrence_id: &str| {
            conn.execute_batch(&format!(
                "INSERT INTO entry_version (event_entry, title, all_day, start_at, end_at, \
                   location, description, unimplemented, recurrence_id) \
                 VALUES ({event_entry}, '', 1, '2026-10-05', '2026-10-06', '', '', '[]', \
                   {recurrence_id})"
            ))
        };

        for (event_entry, recurrence_id) in [(1, "'2026-10-05'"), (2, "NULL")] {
            let refused = insert(event_entry, recurrence_id).unwrap_err();
            assert!(
                refused.to_string().contains("a recurrence ID exactly when"),
                "{refused}"
            );
        }
        insert(1, "NULL").unwrap();
        insert(2, "'2026-10-05'").unwrap();
    }

    /// Tickets 179, 272 and 285, ADR 0023 ("Who may write"): an Entry
    /// Version refuses every update, of each of its columns, current or
    /// not.
    #[test]
    fn an_entry_version_refuses_every_update() {
        let conn = with_two_snapshots();
        conn.execute_batch(&entry_version(&[("uid", "'u'")]))
            .unwrap();

        for column in columns_of(&conn, "entry_version") {
            let update = format!("UPDATE entry_version SET {column} = {column}");
            let refused = conn.execute(&update, []).unwrap_err();
            assert!(
                refused
                    .to_string()
                    .contains("an Entry Version never changes"),
                "{update}: {refused}"
            );
        }
    }

    /// The names of `table`'s columns.
    fn columns_of(conn: &Connection, table: &str) -> Vec<String> {
        conn.prepare("SELECT name FROM pragma_table_info(?1)")
            .unwrap()
            .query_map([table], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Ticket 286, ADR 0023 ("Who may write"): a Snapshot refuses every
    /// update, of each of its columns, but that of `undoes` from a Snapshot
    /// to empty alone, which is what its `ON DELETE SET NULL` does.
    #[test]
    fn a_snapshot_refuses_every_update_but_losing_what_it_undoes() {
        let conn = with_two_snapshots();
        conn.execute_batch("INSERT INTO snapshot (made_at, origin, undoes) VALUES (2, 'undo', 1)")
            .unwrap();
        let assert_refused = |update: &str| {
            let refused = conn.execute(update, []).unwrap_err();
            assert!(
                refused.to_string().contains("a Snapshot never changes"),
                "{update}: {refused}"
            );
        };

        for column in columns_of(&conn, "snapshot") {
            assert_refused(&format!("UPDATE snapshot SET {column} = {column}"));
            if column != "undoes" {
                assert_refused(&format!(
                    "UPDATE snapshot SET undoes = NULL, {column} = coalesce({column} + 1, 'other') \
                     WHERE id = 3"
                ));
            }
        }
        assert_refused("UPDATE snapshot SET undoes = 2 WHERE id = 3");
        assert_refused("UPDATE snapshot SET undoes = 2 WHERE id = 1");
        assert_refused("UPDATE snapshot SET undoes = NULL WHERE id = 1");
        conn.execute("UPDATE snapshot SET undoes = NULL WHERE id = 3", [])
            .unwrap();
    }

    /// ADR 0020, "What is taken back is recorded by `undoes`": an Undo and a
    /// redo are made naming a Snapshot, which no other names; no other
    /// Snapshot names one; and the name goes with the Snapshot named.
    #[test]
    fn a_snapshot_is_taken_back_at_most_once_by_an_undo_or_a_redo() {
        let conn = with_two_snapshots();
        let made = |values: &str| {
            conn.execute(
                &format!(
                    "INSERT INTO snapshot (id, made_at, origin, user_action, undoes) \
                     VALUES ({values})"
                ),
                [],
            )
        };
        made("3, 2, 'undo', NULL, 1").unwrap();
        made("4, 2, 'redo', NULL, 3").unwrap();
        for refused in [
            "5, 3, 'undo', NULL, 1",
            "5, 3, 'redo', NULL, 3",
            "5, 3, 'undo', NULL, NULL",
            "5, 3, 'redo', NULL, NULL",
            "5, 3, 'user', 'edited', 4",
            "5, 3, 'import', NULL, 4",
            "5, 3, 'incoming_sync', NULL, 4",
        ] {
            assert!(made(refused).is_err(), "{refused}");
        }

        conn.execute("DELETE FROM snapshot WHERE id = 1", [])
            .unwrap();
        let undoes: Vec<Option<i64>> = conn
            .prepare("SELECT undoes FROM snapshot ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(undoes, [None, None, Some(3)]);
    }

    /// Ticket 286, ADR 0023 ("Who may write"): what an Incoming Sync took
    /// in refuses every update, of each of its columns.
    #[test]
    fn what_an_incoming_sync_took_in_refuses_every_update() {
        let conn = with_two_snapshots();
        conn.execute_batch(&format!(
            "{}; INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (2, 1);",
            entry_version(&[("uid", "'u'")])
        ))
        .unwrap();

        for column in columns_of(&conn, "incoming_entry_version") {
            let update = format!("UPDATE incoming_entry_version SET {column} = {column}");
            let refused = conn.execute(&update, []).unwrap_err();
            assert!(
                refused
                    .to_string()
                    .contains("what an Incoming Sync took in never changes"),
                "{update}: {refused}"
            );
        }
    }

    /// Ticket 286: deleting a Snapshot, as the drop will (ticket 185),
    /// deletes what it took in.
    #[test]
    fn what_a_snapshot_took_in_goes_with_it() {
        let conn = with_two_snapshots();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.execute_batch(&format!(
            "{}; INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (2, 1);",
            entry_version(&[("uid", "'u'")])
        ))
        .unwrap();

        conn.execute("DELETE FROM snapshot WHERE id = 2", [])
            .unwrap();

        let left: i64 = conn
            .query_row("SELECT count(*) FROM incoming_entry_version", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(left, 0);
    }

    /// Ticket 285 (ADR 0023): the derived UTC instants name an Entry
    /// Version of their own Event Entry, and an Event Entry has one row of
    /// them.
    #[test]
    fn derived_utc_instants_of_another_event_entry_s_version_are_refused() {
        let conn = with_two_snapshots();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.execute_batch(&format!(
            "{}; {};",
            entry_version(&[("uid", "'one'")]),
            entry_version(&[("uid", "'other'")])
        ))
        .unwrap();
        let insert = |event_entry: i64, entry_version: i64, all_day: i64| {
            conn.execute(
                "INSERT INTO derived_utc_instants (event_entry, entry_version, all_day, \
                 start_utc, end_utc) VALUES (?1, ?2, ?3, 0, 86400)",
                [event_entry, entry_version, all_day],
            )
        };

        assert!(insert(1, 2, 1).is_err(), "another Event Entry's version");
        insert(1, 1, 1).unwrap();
        assert!(insert(1, 1, 1).is_err(), "a second row of one Event Entry");
    }

    /// Ticket 272 (ADR 0023, "Two Current-Version Marks"): an Event Entry
    /// has one open Version Span, and a Version Span ends after it begins,
    /// with an Entry Version of its own Event Entry.
    #[test]
    fn a_second_open_version_span_of_one_event_entry_is_refused() {
        let conn = with_two_snapshots();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        conn.execute_batch(&format!(
            "{}; {};",
            entry_version(&[("uid", "'u'")]),
            entry_version(&[("uid", "'other'")])
        ))
        .unwrap();
        let open = |entry_version: &str, uid: &str, begin: &str, end: &str| {
            conn.execute_batch(&format!(
                "INSERT INTO entry_version_span (entry_version, event_entry, \"begin\", \"end\") \
                 SELECT {entry_version}, id, {begin}, {end} FROM event_entry WHERE uid = '{uid}'"
            ))
        };

        let refused = open("1", "u", "2", "NULL").unwrap_err();
        assert!(refused.to_string().contains("UNIQUE"), "{refused}");
        for (begin, end) in [("1", "1"), ("2", "1")] {
            let refused = open("1", "u", begin, end).unwrap_err();
            assert!(refused.to_string().contains("CHECK"), "{refused}");
        }
        let refused = open("1", "other", "1", "2").unwrap_err();
        assert!(refused.to_string().contains("FOREIGN KEY"), "{refused}");
        open("1", "u", "1", "2").unwrap();
        open("1", "u", "NULL", "2").unwrap();
    }

    /// Ticket 272's review (ADR 0023, "Who may write"): a Version Span
    /// changes only in `end`, from empty to a Snapshot, and in `begin`, to
    /// empty, as the drop of its Snapshot does.
    #[test]
    fn a_version_span_changes_only_by_ending_or_losing_its_begin() {
        let conn = with_two_snapshots();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        // Version Span 1 of 'u' ends with Snapshot 2, which opens its
        // Version Span 2; Version Span 3, of 'other', is open from 1.
        conn.execute_batch(&format!(
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (2, 'user', 'edited');
             {}; UPDATE entry_version_span SET \"end\" = 2; {}; {};",
            entry_version(&[("uid", "'u'")]),
            entry_version(&[("uid", "'u'"), ("title", "'Later'"), ("\"begin\"", "2")]),
            entry_version(&[("uid", "'other'")])
        ))
        .unwrap();

        for refused in [
            "UPDATE entry_version_span SET rowid = 9 WHERE rowid = 1",
            "UPDATE entry_version_span SET entry_version = 2 WHERE rowid = 1",
            "UPDATE entry_version_span SET event_entry = 2 WHERE rowid = 1",
            "UPDATE entry_version_span SET \"begin\" = 2 WHERE rowid = 1",
            "UPDATE entry_version_span SET \"begin\" = 1 WHERE rowid = 2",
            "UPDATE entry_version_span SET \"end\" = 3 WHERE rowid = 1",
            "UPDATE entry_version_span SET \"end\" = NULL WHERE rowid = 1",
        ] {
            let error = conn.execute(refused, []).unwrap_err();
            assert!(
                error.to_string().contains("changes only by ending"),
                "{refused}: {error}"
            );
        }

        conn.execute(
            "UPDATE entry_version_span SET \"end\" = 3 WHERE rowid = 2",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM snapshot WHERE id = 1", [])
            .unwrap();
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM entry_version_span WHERE \"begin\" IS NULL",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            2,
            "the drop empties the begin of Version Spans 1 and 3"
        );
    }

    /// Ticket 272 (ADR 0023, "Who may write"): only an Incoming Sync
    /// Snapshot takes in an Entry Version, and only once.
    #[test]
    fn only_an_incoming_sync_snapshot_takes_in_an_entry_version() {
        let conn = with_two_snapshots();
        conn.execute_batch(&entry_version(&[("\"begin\"", "2")]))
            .unwrap();
        let take_in = |snapshot: i64| {
            conn.execute(
                "INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (?1, 1)",
                [snapshot],
            )
        };

        let refused = take_in(1).unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("only an Incoming Sync Snapshot"),
            "{refused}"
        );
        take_in(2).unwrap();
        assert!(take_in(2).is_err());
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
    /// Exception and any number that are, and nothing of an Event Entry
    /// changes but the server's mark (ticket 188).
    #[test]
    fn an_event_entry_that_isnt_an_exception_is_unique_and_only_its_mark_changes() {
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

    /// Ticket 188 (ADR 0023, "Where the invariants are recorded"): the
    /// server's Current-Version Mark moves between the Entry Versions of its
    /// own Event Entry and to empty. It keeps the one it names: a delete of
    /// it is refused at commit, and so is a mark naming another's or none.
    /// Ticket 349: so does an Unconfirmed Sent Change, which goes with its Event
    /// Entry.
    #[test]
    fn the_servers_mark_and_an_unconfirmed_sent_change_name_a_kept_version_of_their_event_entry() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        migrate(&conn).unwrap();
        let calendar: i64 = conn
            .query_row("SELECT min(id) FROM calendar", [], |row| row.get(0))
            .unwrap();
        let version = |id: i64, event_entry: i64| {
            format!(
                "INSERT INTO entry_version (id, event_entry, title, all_day, start_at, end_at, \
                 start_zone, end_zone, location, description, unimplemented) \
                 VALUES ({id}, {event_entry}, '', 0, '2026-10-05T10:00:00', \
                 '2026-10-05T11:00:00', 'Europe/Berlin', 'Europe/Berlin', '', '', '[]');"
            )
        };
        conn.execute_batch(&format!(
            "INSERT INTO event_entry (id, calendar_id, uid, is_exception) \
             VALUES (1, {calendar}, 'u', 0), (2, {calendar}, 'v', 0); {} {} {}",
            version(11, 1),
            version(12, 1),
            version(21, 2),
        ))
        .unwrap();
        let commit = |sql: &str| {
            let transaction = conn.unchecked_transaction().unwrap();
            transaction.execute_batch(sql).unwrap();
            transaction.commit()
        };

        commit("UPDATE event_entry SET server_version = 11 WHERE id = 1").unwrap();
        commit("UPDATE event_entry SET server_version = 12 WHERE id = 1").unwrap();
        for refused in [
            "DELETE FROM entry_version WHERE id = 12",
            "UPDATE event_entry SET server_version = 21 WHERE id = 1",
            "UPDATE event_entry SET server_version = 99 WHERE id = 1",
        ] {
            assert!(commit(refused).is_err(), "{refused}");
        }
        commit("DELETE FROM entry_version WHERE id = 11").unwrap();
        commit("UPDATE event_entry SET server_version = NULL WHERE id = 1").unwrap();
        commit("DELETE FROM entry_version WHERE id = 12").unwrap();
        commit("UPDATE event_entry SET server_version = 21 WHERE id = 2").unwrap();

        commit(&version(13, 1)).unwrap();
        commit("INSERT INTO unconfirmed_sent_change VALUES (1, 13), (2, NULL)").unwrap();
        for refused in [
            "DELETE FROM entry_version WHERE id = 13",
            "UPDATE unconfirmed_sent_change SET entry_version = 21 WHERE event_entry = 1",
            "UPDATE unconfirmed_sent_change SET entry_version = 99 WHERE event_entry = 1",
        ] {
            assert!(commit(refused).is_err(), "{refused}");
        }

        commit("DELETE FROM event_entry").unwrap();
        let left: i64 = conn
            .query_row("SELECT COUNT(*) FROM unconfirmed_sent_change", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(left, 0);
    }
}
