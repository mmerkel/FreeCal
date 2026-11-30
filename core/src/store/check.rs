//! The Store Check (ADR 0018, "Where the invariants are recorded"): the
//! invariants of the Local Store that a stored state can be asked for and
//! the schema can't enforce, each a named query with the rule it checks,
//! reporting every violation it finds. The tests run it after every
//! scenario (`core/tests/support/Harness`), and debug builds after every
//! Database Transaction that writes the Calendar History, panicking on a
//! violation ([`super::DatabaseTransaction::commit`]); FreeCal's release
//! builds never run it.
//!
//! It doesn't cover ADR 0019's invariant on the Incoming Sync: that is about
//! how a state was reached, which no query of the state can ask, and stays
//! a rule of the interface, stated in ADR 0019.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::Result;

/// An invariant: its name, the rule it states with its ADR, and the query
/// reading one line naming the rows for each violation.
struct Invariant {
    name: &'static str,
    rule: &'static str,
    query: &'static str,
}

const INVARIANTS: &[Invariant] = &[
    Invariant {
        name: "end_after_begin",
        rule: "An Event Version ends after it begins, or with it in an Incoming Sync Snapshot \
               (ADR 0018, \"Event Versions\", \"Zero-length Event Versions\").",
        query: "SELECT 'event_version ' || version.id FROM event_version AS version \
                JOIN snapshot ON snapshot.id = version.\"end\" \
                WHERE version.\"end\" < version.\"begin\" \
                   OR (version.\"end\" = version.\"begin\" AND snapshot.origin <> 'incoming_sync')",
    },
    Invariant {
        name: "snapshot_has_event_version",
        rule: "Every Snapshot has an Event Version beginning or ending with it \
               (ADR 0018, \"Snapshots\").",
        query: "SELECT 'snapshot ' || snapshot.id FROM snapshot \
                WHERE NOT EXISTS (SELECT 1 FROM event_version WHERE \"begin\" = snapshot.id) \
                  AND NOT EXISTS (SELECT 1 FROM event_version WHERE \"end\" = snapshot.id)",
    },
    Invariant {
        name: "key_begun_once_per_snapshot",
        rule: "A Snapshot begins one Event Version per Combined Event Key, besides the \
               zero-length ones of an Incoming Sync Snapshot (ADR 0018, \"Snapshots\").",
        query: "SELECT 'event_version ' || group_concat(id, ', ') FROM event_version \
                WHERE \"begin\" IS NOT NULL AND \"end\" IS NOT \"begin\" \
                GROUP BY \"begin\", calendar_id, uid, recurrence_id HAVING count(*) > 1",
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

/// Runs every invariant's query on `sql` and gives each violation found.
pub(super) fn check(sql: &Connection) -> Result<Vec<StoreCheckViolation>> {
    let mut violations = Vec::new();
    for invariant in INVARIANTS {
        let mut statement = sql.prepare_cached(invariant.query)?;
        let found = statement.query_map([], |row| row.get::<_, String>(0))?;
        for found in found {
            violations.push(StoreCheckViolation {
                invariant: invariant.name,
                rule: invariant.rule,
                found: found?,
            });
        }
    }
    Ok(violations)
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

    /// A Local Store with Snapshot 1, a user's edit, beginning one Event
    /// Version, and Snapshot 2, an Incoming Sync, ending it.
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
        sql
    }

    /// Inserts an Event Version of Calendar 1 with the UID `uid`, beginning
    /// in `begin` and ending in `end`.
    fn insert(sql: &Connection, uid: &str, begin: i64, end: Option<i64>) {
        sql.execute(
            "INSERT INTO event_version (calendar_id, uid, title, all_day, start_at, end_at, \
             start_utc, end_utc, location, description, \"begin\", \"end\") \
             VALUES (1, ?1, 'Dentist', 1, '2026-10-05', '2026-10-06', 0, 86400, '', '', ?2, ?3)",
            rusqlite::params![uid, begin, end],
        )
        .unwrap();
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

    #[test]
    fn an_event_version_ending_before_it_begins_is_reported() {
        let sql = keeping_every_invariant();
        insert(&sql, "lunch", 2, Some(1));

        assert_eq!(
            broken(&sql),
            [("end_after_begin", "event_version 3".to_owned())]
        );
    }

    /// The trigger refuses it; the Store Check names it all the same, should
    /// the trigger go.
    #[test]
    fn a_zero_length_event_version_outside_an_incoming_sync_snapshot_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute_batch("DROP TRIGGER event_version_zero_length_inserted")
            .unwrap();
        insert(&sql, "lunch", 1, Some(1));
        insert(&sql, "merged", 2, Some(2));

        assert_eq!(
            broken(&sql),
            [("end_after_begin", "event_version 3".to_owned())]
        );
    }

    #[test]
    fn a_snapshot_without_event_versions_is_reported() {
        let sql = keeping_every_invariant();
        sql.execute(
            "INSERT INTO snapshot (made_at, origin) VALUES (2, 'import')",
            [],
        )
        .unwrap();

        assert_eq!(
            broken(&sql),
            [("snapshot_has_event_version", "snapshot 3".to_owned())]
        );
    }

    /// A zero-length Event Version beside the one of its key in the same
    /// Incoming Sync Snapshot is no violation.
    #[test]
    fn a_key_begun_twice_in_one_snapshot_is_reported() {
        let sql = keeping_every_invariant();
        insert(&sql, "dentist", 2, Some(2));
        insert(&sql, "lunch", 1, Some(2));
        insert(&sql, "lunch", 1, None);

        assert_eq!(
            broken(&sql),
            [(
                "key_begun_once_per_snapshot",
                "event_version 4, 5".to_owned()
            )]
        );
    }
}
