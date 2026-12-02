# 244: Every read goes through the Local Store Connection, and every reader stops FreeCal

**What to build:** Ticket 241 made Clippy refuse a direct column read, but every query's closure still gets a raw rusqlite `Row`, and `row_id` and `computed` (`core/src/store/sql/mod.rs`) return an ordinary error where `stored` stops FreeCal. Put the connection behind a type of its own whose reads hand out no `Row`, and make all three readers stop FreeCal on a value that doesn't read.

- **The Local Store Connection** (new term, proposed: the one owner of the Local Store's SQLite connection, through which every read and write runs; name to confirm at review), in a file of its own in `store/`, held privately by `Store` and the Database Transaction. Its reads fuse what always comes together: many rows (`prepare` + `query_map` + collect), at most one row (`query_row` + `optional`), exactly one row. Each hands its closure Stored Columns.
- **Stored Columns** (new term, proposed: a row a query returned, whose stored values can be read only once its Stored Row is named): a query of a table's rows selects the row's ID first; naming the Stored Row reads it and gives the reader of that row's stored values, so `stored` takes no `at` and can't name the wrong row. `stored_instant`, `event_fields`, `has_guests` and `sync_record` become its methods. A row of a join names its other rows by their own IDs, read through the row-ID reader.
- **One rule for every reader:** a value that doesn't read through the stored-value, row-ID or computed reader is a Local Store Malfunction, and FreeCal stops (ADR 0021, case 1: a bug or a hand-made change). The readers return no `rusqlite::Result`. A computed value has no Stored Row; its Malfunction line names the query's table and column.
- **Computed values, tighter:** a value SQL computes is built only from row IDs and constants, read through a named method: a count, and the smallest row ID of a group, which names the Stored Row (`snapshot_uids`, `undo_uids`, `unsent_uids` if 192 leaves it). An expression over a stored column (`max(made_at)`, `coalesce(location, '')`) isn't read: the rows are read through the stored-value reader and the value computed in Rust. `known_server_resources` (`store/sql/mirror/caldav.rs`, or where 187 and 196 leave it) loses its `TRUE`/`FALSE` literal, reading the two tables apart. No general computed reader outside the Store Check (245).
- **Every read moves:** the readers in `store/sql/` and its Provider's files. Writes, the Store Check, the migrations and the Calendar History's SQL are 245; until then they reach the raw connection through the Local Store Connection, and `core/clippy.toml` stays.
- **Docs:** `CODING_STANDARDS.md`, "Local Store", states the readers as the Local Store Connection's and the tightened rule for computed values; `GLOSSARY.md`'s Internals get the two terms once the user approves them.

Spec: "Untrusted content". ADR 0015 (reads are methods of `Store`); ADR 0021 (case 1). `CODING_STANDARDS.md`, "Local Store". Layout: "By phase", P3, 244.

**Blocked by:** 196

**Status:** ready-for-agent

**Effort:** M

- [ ] The Local Store Connection owns the SQLite connection; `Store` and the Database Transaction hold it privately
- [ ] No read outside it gets a rusqlite `Row`; its reads take a closure over Stored Columns
- [ ] Stored values are read only after the Stored Row is named, without an `at` argument
- [ ] A value that doesn't read through any of the three readers stops FreeCal; a test sees each stop, a computed value's line naming its table and column
- [ ] Computed values come only from row IDs and constants, through named methods; no `TRUE`/`FALSE` literal is read
- [ ] `CODING_STANDARDS.md` states the readers and the rule for computed values
- [ ] The Store Check passes; every test that passed before passes

## Comments

- 2026-12-02 (with the user, discussing 241): written `ready-for-agent`, after 196 (and so after 192), so that reads 192 deletes or 196 moves aren't rewritten first. Reverses 241's decision 3: every reader stops FreeCal. Strongest con: a wrapper of our own to keep up; a rusqlite feature used later, such as streaming a large read, needs a method on it first. The judgement whether a column is a row's own ID stays with review, but misjudging it now only names the wrong row in a Malfunction line.
