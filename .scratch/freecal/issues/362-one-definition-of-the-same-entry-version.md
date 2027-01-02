# 362: One definition of "the same Entry Version"

**What to build:** Three places decide whether two Entry Versions hold the same: the Snapshot Writer by the stored columns (`EntryVersionColumns`, `core/src/history/versions.rs`), the Event Comparison by the Field Groups as one text (`EntryVersionContent::canonical`, `core/src/comparison/mod.rs`), and the view `equal_entry_version` in SQL (`core/src/store/schema.rs`), which decides what is an Unsent Change. They agree today. If one went another way, a change could go unwritten or unsent, or be sent for ever.

- **In Rust there is one:** two Entry Version Contents are equal (`==`) when no Field Group differs. The Snapshot Writer, the plan, the matching and an Event's History use it. The list of columns stays, for writing alone, and can't be compared.
- **The view is held to it by a test** through the real Local Store: for each stored field, two Entry Versions that differ only there are different to both; equal contents are equal to both, also with their Unimplemented Fields or excluded dates given in another order.
- **No schema change.**

Spec: "Testing Decisions". ADRs 0019 ("What to send"), 0023.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] `EntryVersionContent` has `==`; no other comparison of whole contents is left in Rust
- [ ] The test above; a column of `entry_version` without a case in it fails the test
- [ ] A large import is timed before and after, in a release build, and the numbers are in the report; if it is clearly slower, the user decides

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02, strongest con: it prevents a future bug and fixes none, as the compiler and a test on the view's columns already hold the three together. If 0.1 takes too long, this and 360 are the first to drop.
