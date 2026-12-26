//! The Store Check (ADR 0023, "Where the invariants are recorded"): the
//! invariants of the Local Store that a stored state can be asked for and
//! the schema can't enforce, each a named query with the rule it checks,
//! or, where SQL can't read a value, a check in Rust, which reads every Entry
//! Version through the reader FreeCal reads Events through
//! (`CODING_STANDARDS.md`, "Conformance"), reporting every violation it
//! finds, by row and rule, never by value. The tests run it after every
//! scenario (`core/tests/support/Harness`), and debug builds after every
//! Database Transaction that writes the Calendar History, panicking on a
//! violation ([`super::DatabaseTransaction::commit`]); FreeCal's release
//! builds never run it.
//!
//! It doesn't cover ADR 0019's invariant on the Incoming Sync: that is about
//! how a state was reached, which no query of the state can ask, and stays
//! a rule of the interface, stated in ADR 0019.

use std::collections::BTreeSet;
use std::path::Path;

use chrono::DateTime;
use rusqlite::{Connection, OpenFlags};

use crate::event::EventFields;
use crate::event::rule::span;
use crate::ical::managed_text;
use crate::ical::write::read_back_differences;
use crate::unimplemented::UnimplementedFields;
use crate::{RecurrenceId, Result};

/// An invariant: its name, the rule it states with its ADR, and the query
/// reading one line naming the rows for each violation.
struct Invariant {
    name: &'static str,
    rule: &'static str,
    query: &'static str,
}

const INVARIANTS: &[Invariant] = &[
    Invariant {
        name: "snapshot_has_version_span",
        rule: "Every Snapshot has a Version Span beginning or ending with it, or an Entry \
               Version it took in (ADR 0023, \"Snapshots\").",
        query: "SELECT 'snapshot ' || snapshot.id FROM snapshot \
                WHERE NOT EXISTS (SELECT 1 FROM entry_version_span WHERE \"begin\" = snapshot.id) \
                  AND NOT EXISTS (SELECT 1 FROM entry_version_span WHERE \"end\" = snapshot.id) \
                  AND NOT EXISTS \
                    (SELECT 1 FROM incoming_entry_version WHERE snapshot = snapshot.id)",
    },
    Invariant {
        name: "version_spans_dont_overlap",
        rule: "The Version Spans of one Event Entry don't overlap, an empty `begin` before \
               every Snapshot, an empty `end` after (ADR 0023, \"Event Entries, Entry \
               Versions and Version Spans\").",
        query: "SELECT 'entry_version_span ' || one.rowid || ', ' || other.rowid \
                FROM entry_version_span AS one JOIN entry_version_span AS other \
                  ON other.event_entry = one.event_entry AND other.rowid > one.rowid \
                WHERE (one.\"begin\" IS NULL OR other.\"end\" IS NULL \
                    OR one.\"begin\" < other.\"end\") \
                  AND (other.\"begin\" IS NULL OR one.\"end\" IS NULL \
                    OR other.\"begin\" < one.\"end\")",
    },
    Invariant {
        name: "taken_in_with_its_version_span",
        rule: "An Entry Version an Incoming Sync took in that has a Version Span became the \
               user's version with that Incoming Sync Snapshot (ADR 0023, \"What an \
               Incoming Sync took in\").",
        query: "SELECT 'entry_version ' || incoming.entry_version \
                FROM incoming_entry_version AS incoming \
                JOIN entry_version ON entry_version.id = incoming.entry_version \
                WHERE EXISTS (SELECT 1 FROM entry_version_span AS span \
                    WHERE span.event_entry = entry_version.event_entry \
                      AND span.entry_version = incoming.entry_version) \
                  AND NOT EXISTS (SELECT 1 FROM entry_version_span AS span \
                    WHERE span.event_entry = entry_version.event_entry \
                      AND span.entry_version = incoming.entry_version \
                      AND span.\"begin\" = incoming.snapshot)",
    },
    Invariant {
        name: "undo_takes_back_an_older_snapshot",
        rule: "An Undo takes back an older Snapshot, which is still kept \
               (ADR 0020, \"An Undo\").",
        query: "SELECT 'snapshot ' || undo.id FROM snapshot AS undo \
                WHERE undo.undoes IS NOT NULL \
                  AND (undo.undoes >= undo.id \
                    OR NOT EXISTS (SELECT 1 FROM snapshot WHERE id = undo.undoes))",
    },
    Invariant {
        name: "kept_after_the_history_horizon",
        rule: "Every kept Snapshot is newer than the History Horizon, and the History \
               Horizon is a Snapshot that was made (ADR 0023, \"Keeping and dropping\").",
        query: "SELECT 'snapshot ' || snapshot.id FROM snapshot JOIN history_horizon \
                WHERE snapshot.id <= history_horizon.snapshot \
                UNION ALL \
                SELECT 'history_horizon ' || history_horizon.snapshot FROM history_horizon \
                WHERE history_horizon.snapshot < 1 OR history_horizon.snapshot > coalesce( \
                    (SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)",
    },
    Invariant {
        name: "recurrence_id_of_an_exception",
        rule: "An Entry Version has a recurrence ID exactly when its Event Entry is an \
               Exception (ADR 0023, \"Where the invariants are recorded\").",
        query: "SELECT 'entry_version ' || entry_version.id FROM entry_version \
                JOIN event_entry ON event_entry.id = entry_version.event_entry \
                WHERE (recurrence_id IS NOT NULL) <> is_exception",
    },
    Invariant {
        name: "instants_of_the_open_version_span",
        rule: "An Event Entry has derived UTC instants exactly when it has an open Version \
               Span, of that span's Entry Version (ADR 0023, \"Where the invariants are \
               recorded\").",
        query: "SELECT 'event_entry ' || open.event_entry || ': missing' \
                FROM entry_version_span AS open \
                WHERE open.\"end\" IS NULL AND NOT EXISTS \
                  (SELECT 1 FROM derived_utc_instants WHERE event_entry = open.event_entry) \
                UNION ALL \
                SELECT 'event_entry ' || instants.event_entry || ': ' || \
                  CASE WHEN open.entry_version IS NULL THEN 'extra' \
                    ELSE 'entry_version ' || instants.entry_version END \
                FROM derived_utc_instants AS instants \
                LEFT JOIN entry_version_span AS open \
                  ON open.event_entry = instants.event_entry AND open.\"end\" IS NULL \
                WHERE open.entry_version IS NOT instants.entry_version",
    },
    Invariant {
        name: "instants_all_day_of_their_version",
        rule: "An Event Entry's derived UTC instants hold the `all_day` of their Entry \
               Version (ADR 0023, \"Where the invariants are recorded\").",
        query: "SELECT 'event_entry ' || instants.event_entry \
                FROM derived_utc_instants AS instants \
                JOIN entry_version ON entry_version.id = instants.entry_version \
                WHERE instants.all_day IS NOT entry_version.all_day",
    },
    Invariant {
        name: "one_current_exception",
        rule: "A Calendar has one current Exception per UID and recurrence ID \
               (ADR 0023, \"Where the invariants are recorded\").",
        query: "SELECT 'entry_version ' || group_concat(id, ', ') FROM current_entry_version \
                WHERE recurrence_id IS NOT NULL \
                GROUP BY calendar_id, uid, recurrence_id HAVING count(*) > 1",
    },
];

/// A violation the Store Check found: the invariant's name and rule, and
/// the rows that break it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreCheckViolation {
    pub invariant: &'static str,
    pub rule: &'static str,
    pub found: String,
}

/// That every Entry Version's fields read as FreeCal stores them: its
/// times and zones, its rule (one FreeCal expands, or none), its excluded
/// dates and its recurrence ID.
const ENTRY_VERSION_READS: (&str, &str) = (
    "entry_version_reads",
    "Every Entry Version's fields read as FreeCal stores them: its times and zones, its \
     rule, one FreeCal expands, its excluded dates and its recurrence ID \
     (CODING_STANDARDS.md, \"Conformance\").",
);

/// That an Entry Version's managed text holds no control character but a
/// tab and a line feed, as the reader and an edit leave it.
const MANAGED_TEXT_WITHOUT_CONTROLS: (&str, &str) = (
    "managed_text_without_controls",
    "An Entry Version's title, Location and description hold no control character but a \
     tab and a line feed (CODING_STANDARDS.md, \"Conformance\").",
);

/// That the current Entry Versions of each UID of a Calendar, written as a
/// CalDAV resource, read back exactly as they are held: every field is in
/// the form the reader makes of a text (ticket 238).
const ENTRY_VERSIONS_READ_BACK: (&str, &str) = (
    "entry_versions_read_back",
    "The current Entry Versions of a UID, written by FreeCal's iCalendar writer, read back \
     exactly as held, nothing left out: every field is in the reader's form \
     (CODING_STANDARDS.md, \"Conformance\").",
);

/// That each current Exception's recurrence ID is in its one form (ADR
/// 0022): the form its UID's Event that isn't an Exception asks for, or,
/// without one, a time with a zone in UTC. It spans two rows, which no
/// `CHECK` can hold.
const RECURRENCE_ID_FORM: (&str, &str) = (
    "recurrence_id_form",
    "A current Exception's recurrence ID is in the form its UID's Event that isn't an \
     Exception asks for: a date beside an all-day start, otherwise the wall time in that \
     start's zone; without that Event, a time with a zone is in UTC (ADR 0022).",
);

/// That a UID whose current Event that isn't an Exception doesn't repeat
/// has no current Exceptions (ADR 0022, RFC 5545).
const EXCEPTIONS_ONLY_OF_A_RECURRING_EVENT: (&str, &str) = (
    "exceptions_only_of_a_recurring_event",
    "A UID whose Event that isn't an Exception doesn't repeat has no Exceptions \
     (ADR 0022, RFC 5545).",
);

/// That an Event Entry's derived UTC instants are the span of its current
/// Entry Version's fields under the build's time zone rules, which opening
/// the Local Store recomputes them with (`history::recompute_instants`).
const INSTANTS_ARE_SPANS: (&str, &str) = (
    "instants_are_spans",
    "An Event Entry's derived start_utc and end_utc are the span of its current Entry \
     Version's fields under the build's time zone rules, so that the window's range query \
     finds its Occurrences (ADR 0007; CODING_STANDARDS.md, \"Conformance\").",
);

/// Runs every invariant's query on `sql`, then the checks of every Entry
/// Version's fields, and gives each violation found.
pub(super) fn check(sql: &Connection) -> Result<Vec<StoreCheckViolation>> {
    let mut violations = Vec::new();
    for invariant in INVARIANTS {
        let mut statement = sql.prepare_cached(invariant.query)?;
        let found = statement.query_map([], |row| super::sql::computed::<String>(row, 0))?;
        for found in found {
            violations.push(violation((invariant.name, invariant.rule), found?));
        }
    }
    for (id, fields) in super::sql::entry_versions(sql)? {
        let found = |field: &str| format!("entry_version {id}: {field}");
        match fields {
            Err(field) => violations.push(violation(ENTRY_VERSION_READS, found(&field))),
            Ok(fields) => violations.extend(
                with_controls(&fields)
                    .into_iter()
                    .map(|field| violation(MANAGED_TEXT_WITHOUT_CONTROLS, found(field))),
            ),
        }
    }
    for current in super::sql::current_instants(sql)? {
        let (start_utc, end_utc) = current.instants;
        // Not a failure: `entry_versions` gives it to the check above.
        let Ok(fields) = current.fields else { continue };
        let (start, end) = span(&fields);
        let columns: Vec<&str> = [
            ("start_utc", start_utc != start),
            ("end_utc", end_utc != end),
        ]
        .into_iter()
        .filter_map(|(column, differs)| differs.then_some(column))
        .collect();
        if !columns.is_empty() {
            violations.push(violation(
                INSTANTS_ARE_SPANS,
                format!(
                    "event_entry {}: {}",
                    current.event_entry.0,
                    columns.join(", ")
                ),
            ));
        }
    }
    for (uid, versions) in super::sql::current_entry_versions_by_uid(sql)? {
        violations.extend(recurrence_id_violations(&versions));
        // No failure: `recurrence_id_of_an_exception` or `one_current_exception`
        // reports two of one Occurrence, which the writer doesn't take.
        let occurrences: BTreeSet<_> = (versions.iter())
            .map(|(_, fields)| &fields.recurrence_id)
            .collect();
        if occurrences.len() < versions.len() {
            continue;
        }
        // Until ticket 186 stores the tree, every Entry Version's is empty.
        let tree = UnimplementedFields::default();
        let events: Vec<_> = versions.iter().map(|(_, fields)| (fields, &tree)).collect();
        // Any instant does: the stamps it gives aren't read back.
        if let Some(difference) = read_back_differences(&uid, &events, DateTime::UNIX_EPOCH) {
            let ids: Vec<String> = versions.iter().map(|(id, _)| id.to_string()).collect();
            violations.push(violation(
                ENTRY_VERSIONS_READ_BACK,
                format!("entry_version {}: {difference}", ids.join(", ")),
            ));
        }
    }
    Ok(violations)
}

/// The violations of [`RECURRENCE_ID_FORM`] and
/// [`EXCEPTIONS_ONLY_OF_A_RECURRING_EVENT`] among `versions`, the current
/// Entry Versions of one UID, each with its row ID.
fn recurrence_id_violations(versions: &[(i64, EventFields)]) -> Vec<StoreCheckViolation> {
    let not_exception = versions
        .iter()
        .find(|(_, fields)| fields.recurrence_id.is_none())
        .map(|(_, fields)| fields);
    let start = not_exception.map(|fields| &fields.schedule);
    let repeats = not_exception.is_none_or(|fields| fields.rule().is_some());
    let ids: Vec<&RecurrenceId> = (versions.iter())
        .filter_map(|(_, fields)| fields.recurrence_id.as_ref())
        .collect();
    let conforming = RecurrenceId::conforming_among(&ids, start);
    (versions.iter())
        .filter_map(|(id, fields)| {
            let recurrence_id = fields.recurrence_id.as_ref()?;
            let rule = if !repeats {
                EXCEPTIONS_ONLY_OF_A_RECURRING_EVENT
            } else if conforming(recurrence_id) != *recurrence_id {
                RECURRENCE_ID_FORM
            } else {
                return None;
            };
            Some(violation(rule, format!("entry_version {id}")))
        })
        .collect()
}

/// A violation of `invariant`, its name and its rule, by `found`.
fn violation(
    (invariant, rule): (&'static str, &'static str),
    found: String,
) -> StoreCheckViolation {
    StoreCheckViolation {
        invariant,
        rule,
        found,
    }
}

/// The managed text fields of `fields` holding a control character but a
/// tab and a line feed, by column: those not in the reader's form
/// ([`managed_text`]).
fn with_controls(fields: &EventFields) -> Vec<&'static str> {
    [
        ("title", &fields.title),
        ("location", &fields.location),
        ("description", &fields.description),
    ]
    .into_iter()
    .filter(|(_, text)| **text != managed_text(text))
    .map(|(column, _)| column)
    .collect()
}

/// Runs the Store Check on the Local Store in `data_dir`, as the tests do
/// after every scenario, without changing it.
pub fn check_local_store(data_dir: &Path) -> Result<Vec<StoreCheckViolation>> {
    let sql = Connection::open_with_flags(
        data_dir.join(super::FILE_NAME),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    check(&sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Local Store with Snapshot 1, a user's edit, opening a Version Span
    /// of one Entry Version, and Snapshot 2, an Incoming Sync, ending it and
    /// taking in another, current since.
    fn keeping_every_invariant() -> Connection {
        let sql = Connection::open_in_memory().unwrap();
        super::super::schema::migrate(&sql).unwrap();
        sql.execute_batch(
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (0, 'user', 'created');
             INSERT INTO snapshot (made_at, origin) VALUES (1, 'incoming_sync');",
        )
        .unwrap();
        insert(&sql, "dentist", 1, Some(2));
        insert(&sql, "dentist", 2, None);
        sql.execute(
            "INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (2, 2)",
            [],
        )
        .unwrap();
        sql
    }

    /// Inserts an Entry Version of Calendar 1 with the UID `uid`, with a
    /// Version Span from `begin` to `end`.
    fn insert(sql: &Connection, uid: &str, begin: i64, end: Option<i64>) {
        insert_without_span(sql, uid);
        open_span(sql, begin, end);
        if end.is_none() {
            write_instants_of_last(sql, (1_791_158_400, 1_791_244_800));
        }
    }

    /// Inserts an Entry Version of Calendar 1 with the UID `uid` that has no
    /// Version Span, as one an Incoming Sync takes in without making it
    /// the user's version.
    fn insert_without_span(sql: &Connection, uid: &str) {
        let event_entry = event_entry(sql, uid, false);
        sql.execute(
            "INSERT INTO entry_version (event_entry, title, all_day, start_at, end_at, \
             location, description) \
             VALUES (?1, 'Dentist', 1, '2026-10-05', '2026-10-06', '', '')",
            [event_entry],
        )
        .unwrap();
    }

    /// Opens a Version Span of the Entry Version inserted last, from `begin`
    /// to `end`.
    fn open_span(sql: &Connection, begin: i64, end: Option<i64>) {
        sql.execute(
            "INSERT INTO entry_version_span (entry_version, event_entry, \"begin\", \"end\") \
             SELECT id, event_entry, ?1, ?2 FROM entry_version WHERE id = last_insert_rowid()",
            rusqlite::params![begin, end],
        )
        .unwrap();
    }

    /// Writes `instants` as the derived UTC instants of the Entry Version
    /// inserted last, as opening its Version Span does.
    fn write_instants_of_last(sql: &Connection, (start_utc, end_utc): (i64, i64)) {
        sql.execute(
            "INSERT INTO derived_utc_instants (event_entry, entry_version, all_day, start_utc, \
             end_utc) SELECT event_entry, id, all_day, ?1, ?2 FROM entry_version \
             WHERE id = (SELECT max(id) FROM entry_version)",
            [start_utc, end_utc],
        )
        .unwrap();
    }

    /// The Event Entry of Calendar 1 with the UID `uid` that isn't an
    /// Exception, added where there is none, or a new Exception.
    fn event_entry(sql: &Connection, uid: &str, is_exception: bool) -> i64 {
        sql.execute(
            "INSERT INTO event_entry (calendar_id, uid, is_exception) \
             VALUES (1, ?1, ?2) ON CONFLICT DO NOTHING",
            rusqlite::params![uid, is_exception],
        )
        .unwrap();
        sql.query_row(
            "SELECT max(id) FROM event_entry \
             WHERE calendar_id = 1 AND uid = ?1 AND is_exception = ?2",
            rusqlite::params![uid, is_exception],
            |row| row.get(0),
        )
        .unwrap()
    }

    /// Inserts an Entry Version of Calendar 1 with the UID `uid`, current
    /// since Snapshot 1, with `column` set to the SQL literal `value`; its
    /// derived instants (`start_utc`, `end_utc`) are those of its times
    /// without a rule.
    fn insert_with(sql: &Connection, uid: &str, column: &str, value: &str) {
        insert_with_all(sql, uid, &[(column, value)]);
    }

    /// Inserts an Entry Version as [`insert_with`] does, with each column
    /// of `set` set to its SQL literal, and `end` its Version Span's.
    fn insert_with_all(sql: &Connection, uid: &str, set: &[(&str, &str)]) {
        let end = set
            .iter()
            .find(|(column, _)| *column == "\"end\"")
            .map(|(_, end)| end.parse().unwrap());
        let instant = |name: &str, default: i64| {
            set.iter()
                .find(|(column, _)| *column == name)
                .map_or(default, |(_, value)| value.parse().unwrap())
        };
        let instants = (
            instant("start_utc", 1_791_183_600),
            instant("end_utc", 1_791_187_200),
        );
        let set: Vec<_> = set
            .iter()
            .filter(|(column, _)| !["\"end\"", "start_utc", "end_utc"].contains(column))
            .collect();
        let mut columns = vec![
            ("title", "'Dentist'".to_owned()),
            ("all_day", "0".to_owned()),
            ("start_at", "'2026-10-05T09:00:00'".to_owned()),
            ("end_at", "'2026-10-05T10:00:00'".to_owned()),
            ("start_zone", "'Europe/Berlin'".to_owned()),
            ("end_zone", "'Europe/Berlin'".to_owned()),
            ("location", "''".to_owned()),
            ("description", "''".to_owned()),
        ];
        for &&(column, value) in &set {
            match columns.iter_mut().find(|(name, _)| *name == column) {
                Some((_, held)) => *held = value.to_owned(),
                None => columns.push((column, value.to_owned())),
            }
        }
        let is_exception = columns.iter().any(|(name, _)| *name == "recurrence_id");
        let event_entry = event_entry(sql, uid, is_exception);
        let (names, values): (Vec<&str>, Vec<String>) = columns.into_iter().unzip();
        sql.execute(
            &format!(
                "INSERT INTO entry_version (event_entry, {}) VALUES (?1, {})",
                names.join(", "),
                values.join(", ")
            ),
            [event_entry],
        )
        .unwrap();
        open_span(sql, 1, end);
        if end.is_none() {
            write_instants_of_last(sql, instants);
        }
    }

    fn broken(sql: &Connection) -> Vec<(&'static str, String)> {
        check(sql)
            .unwrap()
            .into_iter()
            .map(|violation| (violation.invariant, violation.found))
            .collect()
    }

    #[test]
    fn a_store_that_keeps_every_invariant_has_no_violation() {
        assert_eq!(broken(&keeping_every_invariant()), []);
    }

    /// An Incoming Sync Snapshot that only took in an Entry Version,
    /// without making it the user's version, is no violation.
    #[test]
    fn a_snapshot_without_version_spans_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute(
            "INSERT INTO snapshot (made_at, origin) VALUES (2, 'import')",
            [],
        )
        .unwrap();
        sql.execute(
            "INSERT INTO snapshot (made_at, origin) VALUES (3, 'incoming_sync')",
            [],
        )
        .unwrap();
        insert_without_span(&sql, "dentist");
        sql.execute(
            "INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (4, 3)",
            [],
        )
        .unwrap();

        assert_eq!(
            broken(&sql),
            [("snapshot_has_version_span", "snapshot 3".to_owned())]
        );
    }

    /// The deferred foreign key refuses an Undo of no Snapshot at the
    /// commit, so only the order is left to the Store Check.
    #[test]
    fn an_undo_of_a_newer_snapshot_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute_batch(
            "INSERT INTO snapshot (made_at, origin, undoes) VALUES (2, 'undo', 1);
             INSERT INTO snapshot (made_at, origin, undoes) VALUES (2, 'undo', 4);
             INSERT INTO snapshot (made_at, origin, user_action) VALUES (2, 'user', 'edited');",
        )
        .unwrap();
        insert(&sql, "lunch", 3, None);
        insert(&sql, "dinner", 4, None);
        insert(&sql, "breakfast", 5, None);

        assert_eq!(
            broken(&sql),
            [("undo_takes_back_an_older_snapshot", "snapshot 4".to_owned())]
        );
    }

    /// A History Horizon at a kept Snapshot, and one past every Snapshot
    /// made; one below every kept Snapshot is no violation.
    #[test]
    fn a_kept_snapshot_at_the_history_horizon_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute(
            "INSERT INTO history_horizon (id, snapshot) VALUES (1, 1)",
            [],
        )
        .unwrap();
        assert_eq!(
            broken(&sql),
            [("kept_after_the_history_horizon", "snapshot 1".to_owned())]
        );

        sql.execute("UPDATE history_horizon SET snapshot = 3", [])
            .unwrap();
        assert_eq!(
            broken(&sql),
            [
                ("kept_after_the_history_horizon", "snapshot 1".to_owned()),
                ("kept_after_the_history_horizon", "snapshot 2".to_owned()),
                (
                    "kept_after_the_history_horizon",
                    "history_horizon 3".to_owned()
                ),
            ]
        );

        sql.execute_batch(
            "UPDATE history_horizon SET snapshot = 1;
             UPDATE entry_version_span SET \"begin\" = NULL WHERE \"begin\" = 1;
             DELETE FROM entry_version_span WHERE \"end\" = 1;
             DELETE FROM snapshot WHERE id = 1;",
        )
        .unwrap();
        assert_eq!(broken(&sql), []);
    }

    /// Each kind of stored field that doesn't read as FreeCal stores it,
    /// in an Entry Version of its own; one that does read beside them.
    #[test]
    fn an_entry_version_whose_fields_dont_read_is_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "readable", "rrule", "'FREQ=DAILY;COUNT=1'");
        let kinds = [
            ("start_at", "'tomorrow'"),
            ("end_zone", "'Mars/Olympus'"),
            ("rrule", "'FREQ=FORTNIGHTLY'"),
            ("exdates", "'yesterday'"),
            ("recurrence_id", "'not a time'"),
        ];
        for (column, value) in kinds {
            insert_with(&sql, column, column, value);
        }

        let found: Vec<(&str, String)> = kinds
            .iter()
            .enumerate()
            .map(|(at, (column, _))| {
                (
                    "entry_version_reads",
                    format!("entry_version {}: {column}", at + 4),
                )
            })
            .collect();
        assert_eq!(broken(&sql), found);
    }

    /// Ticket 277: the triggers refuse each; the Store Check names it all
    /// the same, should a trigger go.
    #[test]
    fn a_recurrence_id_that_breaks_a_triggers_rule_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute_batch(
            "DROP TRIGGER entry_version_span_one_current_exception;
             DROP TRIGGER entry_version_recurrence_id_of_an_exception;",
        )
        .unwrap();
        let date = "'2026-10-06T07:00:00[UTC]'";
        insert_with(&sql, "twice", "recurrence_id", date);
        insert_with(&sql, "twice", "recurrence_id", date);
        insert_with(&sql, "without", "recurrence_id", "NULL");

        assert_eq!(
            broken(&sql)
                .into_iter()
                .filter(|(invariant, _)| {
                    ["recurrence_id_of_an_exception", "one_current_exception"].contains(invariant)
                })
                .collect::<Vec<_>>(),
            [
                (
                    "recurrence_id_of_an_exception",
                    "entry_version 5".to_owned()
                ),
                ("one_current_exception", "entry_version 3, 4".to_owned()),
            ]
        );
    }

    /// Ticket 257: excluded dates of another kind than the start, or
    /// without a rule, are reported as a field that doesn't read, in an
    /// Entry Version that has ended too (ADR 0022).
    #[test]
    fn excluded_dates_not_of_their_starts_kind_are_reported() {
        let sql = keeping_every_invariant();
        let daily = ("rrule", "'FREQ=DAILY;COUNT=1'");
        let all_day = [
            ("all_day", "1"),
            ("start_at", "'2026-10-05'"),
            ("end_at", "'2026-10-06'"),
            ("start_zone", "NULL"),
            ("end_zone", "NULL"),
        ];
        insert_with_all(&sql, "date", &[daily, ("exdates", "'2026-10-06'")]);
        insert_with_all(
            &sql,
            "ended",
            &[daily, ("exdates", "'2026-10-06'"), ("\"end\"", "2")],
        );
        let time_beside_a_date = [daily, ("exdates", "'2026-10-06T00:00:00'")];
        insert_with_all(&sql, "time", &[&all_day[..], &time_beside_a_date].concat());
        insert_with(&sql, "no rule", "exdates", "'2026-10-06T09:00:00'");
        insert_with_all(
            &sql,
            "readable",
            &[daily, ("exdates", "'2026-10-06T09:00:00'")],
        );

        let found: Vec<(&str, String)> = (3..=6)
            .map(|id| {
                (
                    "entry_version_reads",
                    format!("entry_version {id}: exdates"),
                )
            })
            .collect();
        assert_eq!(broken(&sql), found);
    }

    /// A tab and a line feed are no stray control characters; a carriage
    /// return is, as the reader makes each line break a line feed.
    #[test]
    fn managed_text_with_a_control_character_is_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "lines", "description", "'a' || char(9, 10) || 'b'");
        insert_with(&sql, "title", "title", "'Den' || char(7) || 'tist'");
        insert_with(&sql, "location", "location", "'Room' || char(0)");
        insert_with(&sql, "description", "description", "char(27) || '[31m'");
        insert_with(
            &sql,
            "carriage",
            "description",
            "'a' || char(13, 10) || 'b'",
        );

        let found: Vec<_> = broken(&sql)
            .into_iter()
            .filter(|(invariant, _)| *invariant == "managed_text_without_controls")
            .collect();
        assert_eq!(
            found,
            [
                (
                    "managed_text_without_controls",
                    "entry_version 4: title".to_owned()
                ),
                (
                    "managed_text_without_controls",
                    "entry_version 5: location".to_owned()
                ),
                (
                    "managed_text_without_controls",
                    "entry_version 6: description".to_owned()
                ),
                (
                    "managed_text_without_controls",
                    "entry_version 7: description".to_owned()
                ),
            ]
        );
    }

    /// The current Entry Versions of a UID that don't read back as held,
    /// here a description with a carriage return, are reported together.
    #[test]
    fn entry_versions_that_dont_read_back_as_held_are_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "lines", "description", "'a' || char(9, 10) || 'b'");
        insert_with(
            &sql,
            "carriage",
            "description",
            "'a' || char(13, 10) || 'b'",
        );

        let found: Vec<_> = broken(&sql)
            .into_iter()
            .filter(|(invariant, _)| *invariant == "entry_versions_read_back")
            .collect();
        assert_eq!(
            found,
            [(
                "entry_versions_read_back",
                "entry_version 4: the writer's text reads back with another description on its \
                 Event 0"
                    .to_owned()
            )]
        );
    }

    /// The findings of `invariant` in `sql`.
    fn found_of(sql: &Connection, invariant: &str) -> Vec<String> {
        broken(sql)
            .into_iter()
            .filter(|(name, _)| *name == invariant)
            .map(|(_, found)| found)
            .collect()
    }

    /// ADR 0022: beside its UID's Event that isn't an Exception, a
    /// current Exception's recurrence ID is in that Event's zone and kind;
    /// without it, a time with a zone is in UTC.
    #[test]
    fn a_recurrence_id_not_in_its_one_form_is_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "daily", "rrule", "'FREQ=DAILY'");
        for recurrence_id in [
            "'2026-10-06T09:00:00[Europe/Berlin]'",
            "'2026-10-07T03:00:00[America/New_York]'",
            "'2026-10-08'",
        ] {
            insert_with(&sql, "daily", "recurrence_id", recurrence_id);
        }
        insert_with(&sql, "alone", "recurrence_id", "'2026-10-06T07:00:00[UTC]'");
        insert_with(&sql, "floating", "recurrence_id", "'2026-10-06T09:00:00'");
        insert_with(
            &sql,
            "berlin",
            "recurrence_id",
            "'2026-10-06T09:00:00[Europe/Berlin]'",
        );

        assert_eq!(
            found_of(&sql, "recurrence_id_form"),
            // By UID: "berlin", then "daily".
            ["entry_version 9", "entry_version 5", "entry_version 6"]
        );
    }

    /// ADR 0022: a UID whose Event doesn't repeat has no Exceptions.
    #[test]
    fn an_exception_beside_an_event_that_does_not_repeat_is_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "once", "title", "'Once'");
        insert_with(
            &sql,
            "once",
            "recurrence_id",
            "'2026-10-06T09:00:00[Europe/Berlin]'",
        );

        assert_eq!(
            found_of(&sql, "exceptions_only_of_a_recurring_event"),
            ["entry_version 4"]
        );
    }

    /// Derived instants that aren't the span of the current Entry
    /// Version's fields are reported by column, a rule's last Occurrence
    /// included.
    #[test]
    fn instants_that_arent_the_span_of_the_fields_are_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "start", "start_utc", "0");
        insert_with(&sql, "end", "end_utc", "0");
        insert_with(&sql, "ruled", "rrule", "'FREQ=DAILY;COUNT=3'");

        assert_eq!(
            broken(&sql),
            [
                ("instants_are_spans", "event_entry 3: start_utc".to_owned()),
                ("instants_are_spans", "event_entry 4: end_utc".to_owned()),
                ("instants_are_spans", "event_entry 5: end_utc".to_owned()),
            ]
        );
    }

    /// Ticket 285: derived instants missing for an open Version Span, kept
    /// for an Event Entry without one, and of an Entry Version that isn't
    /// the open span's are reported.
    #[test]
    fn instants_not_of_the_open_version_span_are_reported() {
        let sql = keeping_every_invariant();
        insert_with(&sql, "missing", "title", "'Missing'");
        insert_with_all(&sql, "extra", &[("\"end\"", "2")]);
        write_instants_of_last(&sql, (1_791_183_600, 1_791_187_200));
        sql.execute_batch(
            "DELETE FROM derived_utc_instants WHERE event_entry = 3;
             UPDATE derived_utc_instants SET entry_version = 1 WHERE event_entry = 1;",
        )
        .unwrap();

        let mut found = found_of(&sql, "instants_of_the_open_version_span");
        found.sort();
        assert_eq!(
            found,
            [
                "event_entry 1: entry_version 1",
                "event_entry 3: missing",
                "event_entry 4: extra",
            ]
        );
    }

    /// Ticket 285's review: derived instants with another `all_day` than
    /// their Entry Version's are reported.
    #[test]
    fn instants_of_another_all_day_are_reported() {
        let sql = keeping_every_invariant();
        sql.execute_batch(
            "UPDATE derived_utc_instants SET all_day = 1 - all_day WHERE event_entry = 1;",
        )
        .unwrap();

        assert_eq!(
            found_of(&sql, "instants_all_day_of_their_version"),
            ["event_entry 1"]
        );
    }

    /// Two Version Spans of one Event Entry that share a stretch of the
    /// line, open or ended, an empty `begin` too; one ending where the next
    /// begins is no overlap.
    #[test]
    fn overlapping_version_spans_of_one_event_entry_are_reported() {
        let sql = keeping_every_invariant();
        sql.execute_batch(
            "INSERT INTO snapshot (made_at, origin, user_action) VALUES (2, 'user', 'edited');
             INSERT INTO entry_version_span (entry_version, event_entry, \"begin\", \"end\") \
               VALUES (1, 1, 1, 3), (1, 1, NULL, 2);",
        )
        .unwrap();
        insert(&sql, "lunch", 1, Some(3));
        insert(&sql, "lunch", 3, None);

        let mut found = broken(&sql);
        found.sort();
        let overlapping = ["1, 3", "1, 4", "2, 3", "3, 4"].map(|rows| {
            (
                "version_spans_dont_overlap",
                format!("entry_version_span {rows}"),
            )
        });
        assert_eq!(found, overlapping);
    }

    /// An Entry Version taken in whose Version Span began with another
    /// Snapshot; one taken in without a Version Span, the server's version
    /// of a Server Event Merge, is no violation.
    #[test]
    fn an_entry_version_taken_in_with_another_version_span_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute(
            "INSERT INTO snapshot (made_at, origin) VALUES (2, 'incoming_sync')",
            [],
        )
        .unwrap();
        insert(&sql, "lunch", 2, None);
        insert(&sql, "merged", 3, None);
        sql.execute_batch(
            "DELETE FROM entry_version_span WHERE entry_version = 4;
             DELETE FROM derived_utc_instants WHERE entry_version = 4;
             INSERT INTO incoming_entry_version (snapshot, entry_version) VALUES (3, 3), (3, 4);",
        )
        .unwrap();

        assert_eq!(
            broken(&sql),
            [(
                "taken_in_with_its_version_span",
                "entry_version 3".to_owned()
            )]
        );
    }
}
