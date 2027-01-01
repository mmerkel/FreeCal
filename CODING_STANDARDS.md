# Coding standards

The rules a review checks a diff against. They are judgement calls; mechanical rules are enforced by the checks in `.husky/pre-commit` instead.

## Words

- The core's push messages are always called Signals, never "events" (calendar Events) or "notifications" (desktop notifications).
- Domain terms follow `GLOSSARY.md`.
- A comment claims only what the code holds. "Only", "every", "always" and "can't" name what enforces them (a type, private fields, a constraint, a lint), or go.
- A change to what a function returns or does also changes its name and every comment that describes it, where they no longer fit.

## Invariants

- An invariant is held by the first of these that can hold it: (1) a type with private fields, or the Local Store's schema for what is stored; (2) a lint or a check in `.husky/pre-commit`; (3) a test or a debug assertion; (4) review. A ticket or decision that takes a later one says why each earlier one doesn't fit, and what it would cost.
- A runtime check of the whole Local Store, as the Store Check, runs in debug builds only; a check of a value already being read or written runs in every build.

## Signals

- A write that changes what a core read returns sends the Signal that makes the window read it again, also when it makes no Snapshot, as a send or a stored Send Failure does. A test checks the Signal goes out.

## Frontend

- Every UI string goes through the i18n layer (`t` in `src/i18n`).
- Colours, spacing and controls that more than one component uses live once in `src/app.css` as tokens or classes (spec: "Visual style"). A component that copies another component's control styles is a finding.
- A side effect that relies on the DOM showing new `$state`, such as showing the window once the theme is applied, runs after `await tick()`. Its test checks what is visible at the moment of the effect, not only the order of the calls.

## Untrusted content

Every stored field is untrusted, whatever its origin (spec: "Untrusted content" in `.scratch/freecal/spec.md`):

- `.ics`, XML and SQL are produced only through a library's writer or bound parameters; `.ics` also through FreeCal's iCalendar writer (`core/src/ical/write/`), which checks every name and value it writes. Nothing else builds them as strings.
- Code that reads or writes untrusted content accounts for everything it doesn't carry over: the reader lists it in `DROPPED` (`core/src/ical/read/mod.rs`) or reports an RFC violation, and a writer returns it (`LeftOut`). Every skip (`continue`, a `filter`, an early return) is one of these (see "Failures").
- The CSP never gets looser for scripts or remote content.
- Links open in the system browser through the shell (`openLink`), never in the window.
- A field that gains a new way of being shown, such as links or markup pieces, gets a matching payload and `expected` entry in `fixtures/hostile-event.json`.

## Failures

No failure is silent (ADR 0021). A failure is a value or an action the input, the user or FreeCal asked for that doesn't happen as asked.

- Every failure is reported by the first of these that fits: (1) the action fails or the window shows it (an error, a Sync Error, a Send Failure, a Conflict), always where data the user made or the server holds would be lost; (2) it is returned to a caller that can decide (`Result`, `DROPPED`, an RFC violation, `LeftOut`, a report of what was skipped); (3) a Log line, only where FreeCal goes on on purpose and nothing above can act on it.
- A Log line where (1) or (2) fits is a finding, as silence is. "It is logged" never answers a finding about lost data.
- Look at every `.ok()`, `unwrap_or…`, `filter_map`, `let … else { return/continue }`, `Err(_) =>` and `#[expect(clippy::let_underscore_must_use)]` in the diff: each is either no failure (an attempt with another answer taken, or a reason that says why) or reported as above. A reason that only says "best effort" is a finding.
- In the window the same holds for every `catch {}`, `catch (error)`, `.catch(…)` and rejection handler of `.then(…, …)`, and for a promise left unhandled (`void` before a core call): each is no failure, with a comment saying why, or reported as above. The window writes its Log line through the core's `logWindowFailure`, by `logFailure` (`src/lib/logFailure.ts`), never `console`; it is `warn`, its text fixed English followed by the error, and at most 100 a run (ADR 0021, "The window's Log lines"). `catch {}` and `.catch(() => {})` without such a comment are findings; `logFailure`'s own, for a Log line that can't be written, is the one end of the order.
- A Log line has the Log Level of ADR 0021 (`error`, `warn`, `info`; never `debug` or `trace`), is logged once per finding rather than at every sync that finds it again, holds IDs, hrefs and error messages but no Event content, passes untrusted text through `logged()`, and, where it holds untrusted text, is built by a function of its own that a test checks.

## Conformance

- The Local Store holds only values its readers read: every stored field reads back as the type FreeCal stores it as. The schema enforces what it can (`STRICT` tables, `CHECK`s); the Store Check (`core/src/store/check.rs`) checks the rest.
- A stored text reads only in the form FreeCal writes it: its reader writes the value back and compares it with the text, as `RecurrenceId::read` does, so a second spelling of the same value is a Local Store Malfunction (ADR 0021; until ticket 266 for the other readers).
- What FreeCal writes conforms to RFC 5545, and a CalDAV resource to RFC 4791 too. The writer leaves out what would break them and returns it (`LeftOut`).
- The one exception is the content of properties and components FreeCal doesn't manage, which the Unimplemented Fields keep as received and the writer writes back unchanged. What the Unimplemented Fields keep of a managed property (its unknown parameters, a second copy, a value form FreeCal doesn't model) is no exception.
- A change that lets the Local Store or a writer break these, on purpose or as the price of a trade-off, is a Conformance Breach: the ticket comment names it, and `.scratch/freecal/conformance.md` lists it until a ticket ends it.

## Local Store

- SQL lives only in `core/src/store/`: `schema.rs` holds the schema and its migrations, and `sql/` every query and write, but the Calendar History's writes of `event_entry`, `entry_version`, `entry_version_span`, `incoming_entry_version`, `snapshot` and `derived_utc_instants`, which only `core/src/history/` makes, in `history/versions.rs`, through its Snapshot Writer, for the derived UTC instants under other time zone rules its recompute, for the server's Current-Version Mark of what was sent `server_took`, and for a Calendar that is removed `remove_calendar` (ADR 0023, "Who may write"). The guards (the Calendar History in `core/src/history/`, the Sync Engine in `core/src/sync/`) hold no SQL but those Calendar History writes. The Sync Engine keeps each Provider's code in a module of its own (CalDAV's in `sync/caldav/`, with CalDAV's Incoming Sync in `sync/caldav/incoming.rs`), and what every Provider shares in `sync/mod.rs`: the entry that picks the Provider's Sync Engine by an exhaustive `match` on the Provider, the recorder it makes Snapshots through, which Calendars have a sync activity now (`SyncActivities`), the writing of what was fetched (`take_in`), and the Write Permission (ADR 0015); but which Event Entry an incoming Exception is, a pure function, is in `sync/matching.rs`, and what an Incoming Sync will write, pure too, in `sync/plan.rs`, which the `IncomingSyncWriter` in `history/incoming.rs` writes, with the server's marks (ADR 0019; that no other code writes an Incoming Sync's Entry Versions is left to review). The core interface names no Provider's Sync Engine.
- In `sql/`, each write sits in the file of the guard whose Write Permission covers it: `mod.rs` holds the readers, but those of a Provider's own tables (CalDAV's Known Server Resources and the Corresponding Server Object's address and ETag, and the mark that FreeCal couldn't read everything of one), which sit beside that Provider's writes in `caldav.rs`; whether an Event has guests, which the grid and every edit ask, stays in `mod.rs`; `history.rs` the Calendar History's other writes (the Send Failures it removes, deleting Calendars and accounts); the Sync Engine's (a Server Object in its Provider's tables, CalDAV's Ignored Resources, the Sender's Send Failures, and the Unconfirmed Sent Changes) in one file per Provider (`caldav.rs`, ADR 0015); `unguarded.rs` the writes no guard holds (accounts, Calendars, settings, sidebar, view, time zone rules).
- Every write is a method of `DatabaseTransaction`, or for the Calendar History's writes takes the SQL a Database Transaction hands out against the History Write Permission (`DatabaseTransaction::history_sql`), so none runs outside a Database Transaction; reads are methods of `Store` (ADR 0015). Code writes through `Store::write`, which commits once its closure succeeds; only what must hold a Database Transaction, as a Snapshot Writer does, calls `Store::begin`.
- Every statement that writes a guarded table (`event_entry`, `entry_version`, `entry_version_span`, `incoming_entry_version`, `snapshot`, `caldav_server_object`, `caldav_ignored_resource`, `send_failure`, `unconfirmed_sent_change`) is in a function that takes its Guard's Write Permission (`send_failure` has two: the Sync Engine keeps one, the Calendar History removes it): `&HistoryWritePermission` in `history.rs` and `history/` (until ticket 196, ADR 0023), `&SyncEngineWritePermission` in `caldav.rs` (ADR 0015). Unguarded Writes in `unguarded.rs` take none.
- A Write Permission's field stays private, so that only its Guard's module can make one.
- Every column is read through a reader in `sql/mod.rs`: a stored value, foreign-key IDs and `uid` included, through `stored`, which stops FreeCal on one that doesn't read (ADR 0021, case 1); an Event's fields through `read_event_fields`, and its whole Entry Version Content, Unimplemented Fields included, through `read_event_content`, each of which returns the first that doesn't read, for `event_fields` and `event_content` to stop FreeCal on and the Store Check to report; a row's own ID, its `INTEGER PRIMARY KEY` or `rowid`, through `row_id`, which also names the Stored Row; a value SQL computes, an aggregate, a literal, a `PRAGMA`'s, through `computed`, never a column read straight from a table. Clippy refuses rusqlite's `Row::get` and its kin anywhere else (`core/clippy.toml`); `row_id` refuses a column not named `id` or `rowid` in a debug build, so a test must run each query; any other column under the wrong reader, or one read through rusqlite's `TryFrom<&Row>` for tuples, is left to review (until ticket 245). Test code may read directly.

## Dependencies

- Every npm dependency is GPLv3-compatible (ADR 0003). `cargo deny check licenses` checks the Rust ones.
