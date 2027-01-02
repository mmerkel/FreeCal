# 364: The Provider is chosen once

**What to build:** `Remote` (`core/src/remote.rs`) is the CalDAV client under a general name, and the sync engine asks twice more which Provider it has, with `unreachable!` for the others (`core/src/sync/mod.rs`). A feed would add arms to each. The trait **`AccountServer`** replaces it, one implementation for each Provider, and only `connect` names the Providers. Its steps are whole:

1. **The Calendars the server offers;** a feed offers none.
2. **An Incoming Sync of one Calendar:** the Provider finds what changed in its own way, and then calls the shared `take_in`.
3. **Sending, which a Provider may lack:** an Outgoing Sync, and whether the user may write to a Calendar. A Provider without it has only Read-only Calendars.

- **Shared by the Providers** is what follows after reading: the contents of each UID through `SettledUid` (361), then `take_in`. What sending shares is 365's and 213's.
- **The types for Server Objects and ETags** move to the CalDAV code; `remote.rs` goes.
- **Tests never replace a Provider** (spec), so there is no implementation for tests.

Spec: "Provider interface"; "Sync engine"; "Testing Decisions". ADR 0019.

**Blocked by:** 361, 363

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] Outside `connect` no code of the sync engine or the core interface matches on the Provider, and no `unreachable!` stands for one
- [ ] A Provider without the sending part needs no code for it, and its Calendars are read-only
- [ ] No behaviour changes: the tests against Radicale pass unchanged
- [ ] The spec's "Provider interface" describes the three steps

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02: the user approved `AccountServer` (code only) and chose the trait over an enum, as it couples the sync engine less to the Providers. Strongest con: the shape is settled before Google's needs are known.
