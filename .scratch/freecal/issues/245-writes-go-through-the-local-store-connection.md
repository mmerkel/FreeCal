# 245: Every write goes through the Local Store Connection; no rusqlite handle leaves it

**What to build:** After 244 every read goes through the Local Store Connection. Do the same for everything else that still reaches the raw rusqlite connection: the writes, the Calendar History's SQL, the Store Check and the migrations. Then no code outside the Local Store Connection's file holds a rusqlite connection, transaction or row.

- **Writes:** `execute`, and `insert`, which runs the statement and returns the new row's ID in place of `execute` + `last_insert_rowid`, so the ID can't come from another statement. Every write still runs in a Database Transaction, by its type (ADR 0023, "Who may write").
- **The Calendar History** (`history/versions.rs`, `history/mod.rs`) writes through a write-only handle, `execute` and `insert` with no reads, in place of the rusqlite `Transaction` it reaches today (`history_sql` until 196, or what 196 leaves).
- **The Store Check and the migrations** (`store/check.rs`, `store/schema.rs`) run on the Local Store Connection: `execute_batch`, `user_version` and setting it, and the Store Check's invariant lines through a reader of their own, the one computed reader not named in 244.
- **The lint:** `core/clippy.toml`'s entries on `Row::get` and its kin go, as no `Row` leaves the Local Store Connection; in their place it disallows `rusqlite::Connection::open` (and its kin), whose one call, in the Local Store Connection, carries the `#[expect]`, so no other code opens a second connection to the Local Store. Test code keeps its direct access (`Store::connection` under `cfg(test)`, the Harness).
- **Docs:** `CODING_STANDARDS.md`, "Local Store", says SQL runs only through the Local Store Connection and what the lint refuses; `conformance.md` item 3 says how the rule is enforced.

Spec: "Untrusted content". ADR 0015; ADR 0023 ("Who may write"); ADR 0021 (case 1). `CODING_STANDARDS.md`, "Local Store". Layout: "By phase", P3, 245.

**Blocked by:** 244

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] Every write runs through the Local Store Connection; `insert` returns the new row's ID; no `last_insert_rowid` is left
- [ ] The Calendar History writes through a write-only handle; the Store Check and the migrations run on the Local Store Connection
- [ ] No code outside the Local Store Connection's file names a rusqlite connection, transaction or row, test code aside
- [ ] `core/clippy.toml` refuses opening a connection outside it; a second one added to the library fails the pre-commit hook (checked by hand once, then removed)
- [ ] `CODING_STANDARDS.md` and `conformance.md` item 3 say the rule, without the reads they leave to review until this ticket; every test that passed before passes

## Comments

- 2026-12-02 (with the user, discussing 241): written `ready-for-agent`. Strongest con: a lint stays, on opening a connection instead of on reading a row; it is the one way past the Local Store Connection left, and one a review sees at once.
