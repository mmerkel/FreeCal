# 244: Every read goes through the Local Store Connection, and every reader stops FreeCal

**What to build:** Ticket 241 made Clippy refuse a direct column read, but every query's closure still gets a raw rusqlite `Row`, and `row_id` and `computed` (`core/src/store/sql/mod.rs`) return an ordinary error where `stored` stops FreeCal. Put the connection behind a type of its own whose reads hand out no `Row`, and make all three readers stop FreeCal on a value that doesn't read.

- **The Local Store Connection** (new term, approved 2026-12-02: the one owner of the Local Store's SQLite connection, through which every read and write runs), in a file of its own in `store/`, held privately by `Store` and the Database Transaction. Its reads fuse what always comes together: many rows (`prepare` + `query_map` + collect), at most one row (`query_row` + `optional`), exactly one row. Each hands its closure Stored Columns.
- **Stored Columns** (new term, approved 2026-12-02: a row a query returned, whose stored values can be read only once its Stored Row is identified): Stored Columns have no stored-value reader. Their one way to one is identifying a Stored Row: given its table, it reads the row's ID (column 0, or a column given for a join's other rows, none where a `LEFT JOIN` found none) and returns a reader tied to that Stored Row (the existing `StoredRow`, which gains the Calendar once `calendar_id` is read). So `stored` takes no `at`, and no stored value is read before its row is identified. `stored_instant`, `event_fields`, `has_guests` and `sync_record` read through that reader. A group's smallest row ID (`min(id)`) identifies the Stored Row the same way.
- **One rule for every reader:** a value that doesn't read through the stored-value, row-ID or computed reader is a Local Store Malfunction, and FreeCal stops (ADR 0021, case 1: a bug or a hand-made change). The readers return no `rusqlite::Result`. A computed value has no Stored Row; its Malfunction line names the query's table and column.
- **Computed values, tighter:** a value SQL computes is built only from row IDs and constants, read through a named method: a count, and the smallest row ID of a group, which identifies the Stored Row (`snapshot_uids`, `undo_uids`, `unsent_uids` if 192 leaves it). An expression over a stored column (`max(made_at)`, `coalesce(location, '')`) isn't read: the rows are read through the stored-value reader and the value computed in Rust. `known_server_resources` (`store/sql/mirror/caldav.rs`, or where 187 and 196 leave it) loses its `TRUE`/`FALSE` literal, reading the two tables apart. No general computed reader outside the Store Check (245).
- **One table name per Stored Row:** a row of `entry_version` is named `entry_version` in a Malfunction line, also when read through the view `event_entry`, which holds the current Entry Versions only. Today `StoredRow::event` and `event_row` (`store/sql/mod.rs`) name `event_entry`, so a line about an ended Entry Version, as an Undo reads them (`uid_around_snapshot`), names a row that `event_entry` doesn't hold.
- **Every read moves:** the readers in `store/sql/` and its Provider's files. Writes, the Store Check, the migrations and the Calendar History's SQL are 245; until then they reach the raw connection through the Local Store Connection, and `core/clippy.toml` stays.
- **Docs:** `CODING_STANDARDS.md`, "Local Store", states the readers as the Local Store Connection's and the tightened rule for computed values; `GLOSSARY.md`'s Internals get the two terms.

Spec: "Untrusted content". ADR 0015 (reads are methods of `Store`); ADR 0021 (case 1). `CODING_STANDARDS.md`, "Local Store". Layout: "By phase", P3, 244.

**Blocked by:** 196

**Status:** ready-for-agent

**Effort:** M

**Version:** unassigned

- [ ] The Local Store Connection owns the SQLite connection; `Store` and the Database Transaction hold it privately
- [ ] No read outside it gets a rusqlite `Row`; its reads take a closure over Stored Columns
- [ ] Stored values are read only after the Stored Row is identified, without an `at` argument
- [ ] A value that doesn't read through any of the three readers stops FreeCal; a test sees each stop, a computed value's line naming its table and column
- [ ] A Malfunction line names every Entry Version's row as one of `entry_version`; a test sees it for an ended one
- [ ] Computed values come only from row IDs and constants, through named methods; no `TRUE`/`FALSE` literal is read
- [ ] `CODING_STANDARDS.md` states the readers and the rule for computed values
- [ ] `GLOSSARY.md`'s Internals have the Local Store Connection and Stored Columns
- [ ] The Store Check passes; every test that passed before passes

## Comments

- 2026-12-02 (with the user, discussing 241): written `ready-for-agent`, after 196 (and so after 192), so that reads 192 deletes or 196 moves aren't rewritten first. Reverses 241's decision 3: every reader stops FreeCal. Strongest con: a wrapper of our own to keep up; a rusqlite feature used later, such as streaming a large read, needs a method on it first. The judgement whether a column is a row's own ID stays with review, but misjudging it now only names the wrong row in a Malfunction line.
- 2026-12-02 (with the user, from the second P2 `/simplify`): the one table name per Stored Row added, with its box.
