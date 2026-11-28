# 219: Excluded dates are a set

**What to build:** A Recurring Event's excluded dates are held as one comma-separated text (`EventFields.exdates`, `core/src/event/when.rs`; the `exdates` column), so every reader that compares or changes them has to split, sort and drop repeats itself: the Event Comparison does (`Times::form`, `core/src/comparison/mod.rs`, through `rule::exdates_of` and `split_ids`, made `pub(crate)` for it), the edits by scope do (`core/src/event/scope.rs`), the reader and the writer do. Found by `/simplify` over 174 to 177; decided with the user on 2026-11-28.

- **The field:** a set of excluded dates, each in the form the rule code uses today, read once where the row is read, as the recurrence ID is (`RecurrenceId`'s `FromSql`); equality of two sets falls out of the type, and `Times::form` writes the set as it is.
- **The column** stays text, in one canonical order (sorted, no repeats), written from the set; a value that doesn't read fails the read as an unreadable recurrence ID does (ticket 215).
- **Not here:** the window never sees the excluded dates; no interface type changes. No data from older versions (no real Local Store).

Spec: "Untrusted content". ADRs 0012 (recurrence IDs as obtained, for the excluded dates in their Normal Form), 0019 ("Whether the server changed"). Layout: "By phase", P1, 219.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] `EventFields`' excluded dates are a set; no code outside the store and the reader splits or joins their text
- [ ] The column holds them sorted without repeats; a test writes a set in another order with a repeat and reads the canonical text back
- [ ] A stored value that doesn't read fails as an unreadable time does, with a test
- [ ] The Event Comparison's test `excluded dates compare as a set` (177) passes without `split_ids` in `comparison/`

## Comments

- 2026-11-28: From the grilling on `/simplify`'s skipped items. Not in 178, which is already the largest ticket; the column stays text, so nothing ties it to 178's table. Strongest con: one more ticket before 178.
