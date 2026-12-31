# 251: Floating Events in the window

**What to build:** The window shows that an Event has no time zone, lets the user set or remove it, and has the Calendar's setting from ticket 250.

- **Details and editor:** a note for a Floating Event, and "No time zone" beside the zones of ticket 50's list, as ticket 247 decides.
- **The Calendar's setting** in its ⋮ menu: not pinned, or pinned to a zone chosen from the same list.
- **The import preview** says how many Events have no time zone and offers what ticket 247 decides.

Spec: as ticket 247 leaves it. ADR 0007.

**Blocked by:** 50, 250

**Status:** needs-info

**Effort:** S

**Version:** unassigned

- [ ] The details and the editor say that a Floating Event has no time zone, and, in a Calendar that pins, which zone FreeCal uses
- [ ] Changing a Floating Event's title or dragging it keeps it as ticket 247 decides
- [ ] The Calendar's menu shows and changes the setting, with the keyboard too
- [ ] The import preview's texts match what the import does
- [ ] Every string goes through `t()`

## Comments

- 2026-12-02 (with the user): a draft; waits for the decisions of ticket 247.
