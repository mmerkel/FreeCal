# 248: Event Times can be floating

**What to build:** Event Times (`EventTimes`, `core/src/event/times.rs`) have a third kind beside all-day and timed with zones: wall times without a zone. The Local Store holds them, and range reads and the window's times handle them. Nothing makes one yet; ticket 249 does.

- **Found by wall time:** their stored derived instants count as if in UTC, as an all-day Event's dates do, and the range read compares them with the range's wall times instead of its instants (`StoredRange`, `shown_events_sql`). A changed Display Time Zone then recomputes nothing. If ticket 247 applies the Calendar's setting here, those of a Calendar that pins get their instants from its zone instead, recomputed when the setting changes.
- **Shown at their wall time,** whatever the Display Time Zone; an edit of the shown times keeps them floating (as ticket 247 decides).

Spec: as ticket 247 leaves it. ADR 0007.

**Blocked by:** 195, 197, 203, 206, 207, 209, 214, 217, 247, 256

**Status:** needs-info

**Effort:** M

**Version:** unassigned

- [ ] The Local Store holds a Floating Event and refuses one with a single zone; the Store Check covers its derived instants
- [ ] A Floating Event shows at the same wall time before and after the Display Time Zone changes, and is found at the edges of a range in zones east and west of UTC
- [ ] A floating Recurring Event's Occurrences have the same wall time on both sides of a clock change

## Comments

- 2026-12-02 (with the user): a draft; waits for the decisions of ticket 247.
