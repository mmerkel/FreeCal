# 205: The Conflict list in the window

**What to build:** The user sees the open Conflicts of all Calendars or of one and resolves each in the Field Group Comparison, on the core's list (190), the Conflict's rows (199) and the calls that resolve (191). Old ticket 137 (`git show design/snapshot-line:.scratch/freecal-v1/issues/137-conflicts-in-the-window.md`), rewritten 2026-12-25 for the Undo and Divergence decisions (`.scratch/freecal/later/undo-and-conflicts-decisions.md`): "Keep the server's version", "Restore my version" and "Keep all" give way to the Field Group Comparison's "All server" and "All yours" and, for a Calendar's Conflicts together, the Event Comparison List (ADR 0019, "What a Conflict shows", "How a Conflict ends"; ADR 0024, "One dialog for every Divergence").

- **The Conflict list** is a dialog through the Window Dialogs, for all Calendars or one, grouped by Calendar, each Conflict with its Event's title, the Field Groups its rows name (316's words), whether it has a Clash, and when the Incoming Sync was. It is read again on "Conflicts changed"; a Conflict ended elsewhere leaves it, and it closes when none is left.
- **Where it opens:** the click on a Calendar's Conflict Status Mark (202 leaves that click doing nothing; this ticket wires it), with that Calendar's Conflicts; an Event's details when the Event is in Conflict (204's flag), with its Calendar's Conflicts and that one open; and "Review" on the Conflict bar (206).
- **One Conflict** opens its Field Group Comparison (316), labelled "Server" / "Yours", with 199's rows, presets and Clash marks; Save writes through 191 (311's second call), "All server" ends it writing nothing, "All yours" brings back the User's Version whole. A side where the Event was deleted is a whole-Event row. Nothing here may assume a Conflict has a Clash (ticket 328).
- **A Calendar's Conflicts together:** "Compare all" per Calendar opens the Event Comparison List (320) over them; its Save is one Snapshot ending every Conflict in it.
- **A Save over an ended or changed Conflict:** one ended meanwhile fails (191) and the list is read again; one whose Event an Incoming Sync changed is a Stale Edit, merged or shown again.
- **The editor of an Event in Conflict** (the grilling of 298, Q33; changed 2026-12-25): from 204's flag, the editor shows 291's Editor Notice: "The server's version replaced yours. Saving ends the Conflict.", with "Compare", which opens this Conflict's Field Group Comparison.
- **The Event's History** (Q34; changed 2026-12-25): the line "replaced by the server's version" offers Restore Version (314) of the user's version ("Restore my version", wording open) while the Conflict's Incoming Sync Snapshot is kept, with 314's warning for a Recurring Event.
- **Conflict Expiry** (ADR 0019): each Conflict says until when the user's version is kept ("Your version is kept until 12 March"), from 190's list.
- **A Calendar with the read-only mark** has no open Conflict (200), so the list needs no rule for it.
- All text in `src/i18n/en.ts`; Event fields and Calendar names are untrusted text.

Spec: US-71, US-73 to US-77, US-153, US-157; "Core application interface"; the status indicator and the Conflict bar under the frontend; "Untrusted content". ADRs 0019 ("What a Conflict shows", "How a Conflict ends"), 0024. Layout: "By phase", "P5 and P6".

**Blocked by:** 191, 199, 202, 204, 291, 320

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.3

- [ ] The list for all Calendars or one, grouped by Calendar, opened from the Conflict Status Mark, an Event's details and the bar, kept current by "Conflicts changed"
- [ ] A Conflict opens its Field Group Comparison labelled "Server" / "Yours" with 199's rows; Save, "All server" and "All yours" each end it; a deleted side is a whole-Event row
- [ ] "Compare all" opens the Event Comparison List for a Calendar's Conflicts; its Save ends each
- [ ] A Save over a Conflict ended meanwhile reads the list again
- [ ] The editor of an Event in Conflict shows the Notice with "Compare"; the Event's History offers Restore Version on "replaced by the server's version"
- [ ] Each Conflict says until when the user's version is kept
- [ ] Component tests on the fake core; one run in the real window against Radicale (`run-freecal`)

## Comments

- 2026-12-25, rewritten for the Undo and Divergence decisions (batch D7 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`; approved by the user in D4): keep, restore and "Keep all" go for the Field Group Comparison (316) and the Event Comparison List (320); the Stale Edit's "Compare" goes (291 opens 316 itself); the read-only rule goes (200); the History's restore is Restore Version (314). Inferred in D7, for review: the per-Calendar button is named "Compare all".
