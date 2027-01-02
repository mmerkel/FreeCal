# 364: The Provider is chosen once

**What to build:** `Remote` (`core/src/remote.rs`) is the CalDAV client under a general name, and the sync engine asks twice more which Provider it has, with `unreachable!` for the others (`core/src/sync/mod.rs`). A feed would add arms to each. The trait **`AccountServer`** replaces it, one implementation for each Provider, and only `connect` chooses between them. Its steps are whole:

1. **The Calendars the server offers;** a feed offers none.
2. **An Incoming Sync of one Calendar:** the Provider finds what changed in its own way, and then calls the shared `take_in`.
3. **Sending, which a Provider may lack:** an Outgoing Sync, and whether the user may write to a Calendar. A Provider without it has only Read-only Calendars.

- **Shared by the Providers** is what follows after reading: the contents of each UID through `SettledUid` (361), then `take_in`. What sending shares is 365's and 213's.
- **"Local or with a server?"** is asked in six places that have no login, so the trait can't answer: five in the core interface (`core/src/lib.rs`: sync an Account, remove one, create a Calendar, delete or remove one, list the Accounts to sync) and the keyring key (`account_keyring_key`, `core/src/store/sql/mod.rs`). They ask one function, **`Provider::has_server`**.
- **The types for Server Objects and ETags** move to the CalDAV code; `remote.rs` goes.
- **Tests never replace a Provider** (spec), so there is no implementation for tests.

Spec: "Provider interface"; "Sync engine"; "Testing Decisions". ADR 0019.

**Blocked by:** 361, 363

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.1

- [ ] The sync engine never matches on the Provider, and no `unreachable!` stands for one
- [ ] The core interface and the keyring key ask only `Provider::has_server`; adding a CalDAV Account stays a call of its own
- [ ] Besides `has_server`, a `match` on the Provider remains only in `connect`, in reading an Account (`list_accounts`), in the kinds of Unimplemented Fields (`prefixes`) and in the Provider's stored name
- [ ] A Provider without the sending part needs no code for it, and its Calendars are read-only
- [ ] No behaviour changes: the tests against Radicale pass unchanged
- [ ] The spec's "Provider interface" describes the three steps

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02: the user approved `AccountServer` (code only) and chose the trait over an enum, as it couples the sync engine less to the Providers. Strongest con: the shape is settled before Google's needs are known.
- 2027-01-02, with the user: the first box said that the core interface never matches on the Provider, which the trait alone can't achieve. The user approved `Provider::has_server` (code only) for the six places. Strongest con: the compiler no longer points at four of them when a Provider is added, so one that needs something special there, such as Google withdrawing its login when an Account is removed, could be overlooked.
