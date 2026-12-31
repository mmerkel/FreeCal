# 250: A Calendar can pin its Floating Events to a zone (core)

**What to build:** Each Calendar has a setting for its Floating Events: not pinned, or pinned to a chosen IANA zone. The core interface reads and changes it, and the import preview's answer uses it as ticket 247 decides. It is FreeCal's own, never sent to a server.

Spec: as ticket 247 leaves it. ADR 0007.

**Blocked by:** 249

**Status:** needs-info

**Effort:** M

**Version:** unassigned

- [ ] The Local Store holds the setting per Calendar; a zone FreeCal doesn't know is refused
- [ ] Turning it on shows the Calendar's Floating Events at the instants of that zone, the ones it already holds included; turning it off shows them at their wall times again
- [ ] Changing it sends nothing to the server, and works for a read-only Calendar
- [ ] Other Calendars' Events and Events with a zone stay as they are
- [ ] The import offers what ticket 247 decides for floating times

## Comments

- 2026-12-02 (with the user): a draft; waits for the decisions of ticket 247.
