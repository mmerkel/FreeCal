# A Divergence is merged at four levels; a Clash is chosen per row in one dialog

**Not in 0.1** (2026-12-31, ADR 0027): nothing of this ADR is built in 0.1, which merges nothing and has none of its dialogs. It stays the target; from 0.3 on it is decided separately for a Sync Divergence, an Undo and a Stale Edit how much of it is built. The import stays as it is in 0.1.

Decided with the user from 2026-12-23 to 2026-12-25 (the decisions in `.scratch/freecal/later/undo-and-conflicts-decisions.md`); the code follows with later tickets. Until then each case where one Event changed along two lines had rules of its own: an Incoming Sync combined by field groups but kept the times apart and never combined a Recurring Event with its Exceptions (ADR 0019); an Undo over later changes asked in the Undo Prompt, with answers such as "Undo and keep changes since" (ADR 0020); a Stale Edit offered "Save mine anyway", "Take the current version" and "Compare" in its Editor Notice (ADR 0019); an import chose once to update, skip or copy. They are now one comparison, one merge and one dialog. This reverses ADR 0019's and ADR 0020's rule that the times clash with every other Field Group shown, ADR 0019's rule that nothing is combined across a Recurring Event and its Exceptions, and ADR 0020's "Where both changed"; ADRs 0019 and 0020 are rewritten to it.

Amended on 2026-12-25, with the tickets for the core: a call that meets a Divergence answers with it, in place of a call of its own that only computes ("The core").

**The Divergence.** A Divergence is one Event changed along two lines since a common Base, from which FreeCal makes one state. Its sides are the Base, Ours and Theirs:

| Case | Base | Ours | Theirs | Shown as (Theirs / Ours) |
|---|---|---|---|---|
| Incoming Sync | the Last Agreed Version | the User's Version | the Server Version | Server / Yours |
| Its read-back of FreeCal's own write | what was sent | the User's Version | the Server Version | Server / Yours |
| Undo, redo, Revert Change | the state after the Snapshot taken back | the state before it | the state now | Now / Before |
| Stale Edit | what the editor or dialog read | the draft or the choice, not stored | the state now | Changed meanwhile / Your edit |

An Undo, a redo, a Revert Change and a Stale Edit are **User-Triggered Divergences**: they appear while the core handles an action of the user, so the window can ask before anything is written. An Incoming Sync's, the read-back's included, is a **Sync Divergence**: it arrives on its own schedule, with nobody to ask. A Divergence ends combined or in a **Clash**, where both lines changed the same Field Group differently, deleted against changed (the whole Event or one Occurrence), or a Repeat Rule Clash. A Clash an Incoming Sync leaves open is a Conflict (ADR 0019); every other Clash is answered before anything is written.

**The Two-Way Comparison** resolves two states without a Base, by choosing a side for each part where they differ. It serves the import compared with its Calendar, which is no Divergence (the user always chooses), an Event created on both sides, a Stale Edit whose read Snapshot is gone, and a Conflict with no Last Agreed Version. An Undo whose Base is gone has nothing to go back to and isn't one.

**One Divergence per Calendar and UID.** An action over several UIDs or Calendars, such as "this and following events" or a move between Calendars, is one Divergence per Calendar and UID; they aren't coupled in the comparison or in its resolution. The presets of the dialog (below) keep such an action together where they can.

**One merge at four levels.** Every comparison is of three values of one kind, Base `b`, Ours `o` and Theirs `t`, absent being a value too. Three values fall into five patterns of equality, and four steps cover them all, so no case is missing:

```
merge(b, o, t):
  o == t  → agreed          (covers b == o == t)
  o == b  → take t
  t == b  → take o
  else    → descend into the parts, if the level allows it; otherwise Clash
```

| Level | Value | Parts | Descend when | Otherwise |
|---|---|---|---|---|
| 1. UID | the Event with its Exceptions | the Recurring Event's Field Groups, and the Occurrences | `o` and `t` both present | a Clash of the whole Event (deleted against changed) |
| 2. Occurrences | what makes them (the Repeat Rule, the start, its time zone, all-day), the Exceptions, the Excluded Dates | one Occurrence per key | the Repeat Rule, start, time zone and all-day agree in every state present | a Repeat Rule Clash |
| 3. One Occurrence | its Exception, the Occurrence its Recurring Event makes, or absent | its Field Groups | `o` and `t` both present | a Clash of the Occurrence (cancelled against changed) |
| 4. Field Group | the title, the Location, the duration, … | none | never | a Clash of that row |

- The Occurrence at a key in one state is its Exception there; else the Occurrence its Recurring Event makes, so a change of the series reaches it; absent where the state excludes the key or its rule doesn't make it.
- The keys are the recurrence IDs of the Exceptions and Excluded Dates in Ours or Theirs. Every other Occurrence follows the merged Recurring Event and is no part of its own.
- An Event that doesn't repeat has no rule and no keys; its start belongs to level 2, so both sides moving it differently is a Clash of its times, and starting or stopping to repeat is a change at level 2.
- Before level 1 each state is read into this form. Two versions of one Occurrence in one state stay an error. A rule that doesn't read makes no Occurrence: its keys are compared as stored, and the rule as text.
- Recurrence IDs in different forms never meet: level 2 descends only where the forms agree (ADR 0022).

**Duration, not end.** The comparison sees an Event's times as its start, the start's time zone and all-day, which make the Occurrences, and a duration Field Group holding the length, the end's time zone and all-day. The stored start and end stay, and the CalDAV writer still writes `DTEND`. The length is the difference of the instants for a timed Event, of the wall times for a Floating Event, and in days for an all-day one; the merged end is the merged start plus the merged length, in the merged end's time zone. So a move against a change of length combines (9–10 moved to 10–11 against 9–11 gives 10–12), and a series made longer is no Repeat Rule Clash. All-day is part of the duration's value too, so a toggle against a change of length is a Clash of that row, never days added to a time. A property test checks that the conversion back gives the stored end exactly.

**The form of the result.** The merged Recurring Event is made from the merged Field Groups and what makes the Occurrences. At each key, an absent outcome gives an Excluded Date where the rule makes the key; a present one gives an Exception where the side the outcome came from had one there (either side, where they combined), or where it differs from what the merged Recurring Event makes. So an Exception equal to the series that neither side removed stays, and nothing reaches the server that neither side made.

**Only the same Field Group clashes.** The times no longer clash with the other Field Groups: changes to different Field Groups combine, the times included. A wrong guess is no likelier for the times than for any other pair, and the old rule made a Conflict of the most common case in a shared Calendar, one person moving a meeting and another adding its agenda. A merge has its toast, and is taken back like the action it belongs to (below).

**Recurring Events are compared per Occurrence while their Occurrences are made the same way.** Where one side changed what makes the Occurrences and the other changed that too, or any Exception or Excluded Date, the Occurrences with their Exceptions and Excluded Dates are one part, chosen whole: a **Repeat Rule Clash**. A Repeat Rule is built at its Event Times, so the start, its time zone, all-day and repeating at all belong to it; the Excluded Dates don't, and are compared per Occurrence like Exceptions. Otherwise the Recurring Event's Field Groups combine as usual, even beside a change of the Occurrences on one side, and each Occurrence is compared on its own. A change of the series counts for every Occurrence without an Exception, so a series renamed on one side clashes with an Exception given another title, or with a cancelled Occurrence, on the other. Where what makes the Occurrences differs, nothing of the series is inherited: with Ours making the series all-day and Theirs renaming it, Ours' Occurrences are taken as stored, and Ours' Exceptions keep the old title.

**No extra rules for rare cases.** A rule for a case is added only where the general rule loses data, not where it asks the user something an extra rule could have merged. So a cancelled Occurrence against a change of the series is a Clash, and the same change of what makes the Occurrences on both sides, with any change of an Occurrence on either, is a Repeat Rule Clash unless the Occurrences agree too. Both are rare: the read-back's Base is what was sent, so they only come from two equal changes made independently, or from an Undo of a rule change that someone else already took back.

**An Event created on both sides is the same Event.** Different Events with one UID need a broken UID generator and two creations in one Calendar between two syncs; the same Event twice is common: an invitation placed by the server and imported from the email, one file imported on two devices, a deleted Event brought back on both sides. Its Base and every part of it are absent, and the same four steps give a Two-Way Comparison, with differing Repeat Rules a Repeat Rule Clash.

**A change chosen over a deletion keeps its UID**, as an Undo of a deletion brings the Event back with it. A server that refuses it gives a Sync Error.

**No invalid Exception is made.** No merge, Undo, choice in the dialog or import leaves an Exception that names no Occurrence of its Recurring Event, unless it named none already in the state it was taken from. It holds by construction: the merge's result is the Repeat Rule and one outcome per Occurrence it makes, and the Exceptions and Excluded Dates are built from that alone. An Exception or Excluded Date that names no Occurrence already in its state is compared by its recurrence ID as a key of its own; no rule makes an Occurrence there, so a missing Exception at that key is absent. A property test over random states checks that no new invalid Exception appears, and the Snapshot Writer writes a Log line where one does (ADR 0022).

**Property tests.** Besides the two above: `merge(b, o, o) = o`, `merge(b, b, t) = t`, `merge(b, o, b) = o`; swapping Ours and Theirs swaps the outcome and keeps the same Clashes; the result, read back at each key, gives the outcome of each Occurrence. A test table holds one case for each pair of kinds of change (none, created, deleted, a Field Group, what makes the Occurrences, one Occurrence).

**Automatic merge, always.** What combines without a Clash is made without asking, in every case, with a toast, and is taken back with the action it belongs to: by Ctrl+Z for a Stale Edit or an import, by a redo for an Undo, and for an Incoming Sync, which isn't in Ctrl+Z's line, by the merge toast's button, a Restore Version of the version before. The toast's "Undo" goes. A Clash anywhere in a UID merges nothing of that UID: a User-Triggered Divergence shows it in the dialog, and an Incoming Sync leaves a Conflict with the Server Version current (ADR 0019). Other UIDs of the same action merge as usual. A setting to turn the automatic merge off waits for ticket 328: off, every User-Triggered Divergence would open the dialog and every Sync Divergence would become a Conflict, so nothing that shows a Conflict may assume it has a Clash.

**One dialog for every Divergence.** The **Field Group Comparison** shows one Event ("Compare 'Standup'"); the **Event Comparison List** many ("Compare 3 Events"). They replace the Undo Prompt, the Editor Notice's choices for a Clash and the Conflict's choices of keeping or restoring; the Editor Notice stays, as a notice.

- Two columns, Theirs on the left and Ours on the right, labelled as in the table above, and for an import File and Calendar.
- One row per part where Ours and Theirs differ, and one for a whole Event deleted on one side. Each row chooses its side; "All theirs" and "All ours" take that side whole. In a sync, "All yours" is the whole User's Version; in an Undo, "All before" is the state before the Snapshot, so it also takes back later changes the Snapshot didn't touch, which the rows show before Save. Only Cancel and Save close it.
- Changes show as a diff against the Base on each side: removed red and struck through, added blue and bold, the same in black. For an import, the file's version against the Calendar's.
- What is lost is named from the rows: per Event, the Field Groups that differ and who made the later change ("the time, changed on the server"), or that it was deleted since or comes back; a Recurring Event chosen whole says so ("the series and one of its events"). The words for the Field Groups are those of the Editor Notice. Where the choice is sent, a line says "This changes N Events on the server, for everyone who shares '…'". No button says "overwrite" or "keep".
- A Repeat Rule Clash is one row showing, per side, the rule in words (as the editor's repeat summary), the start and time zone, and that side's changed Occurrences ("12 Jan moved to 10:00", "19 Jan cancelled"). Where what makes the Occurrences agrees, the Occurrences with an Exception or Excluded Date on either side are rows of their own.
- The Unimplemented Fields are rows of the Field Groups they belong to, and those that belong to none are one row, "Other details" (ADR 0017).
- **Presets.** Every row is preset to the side the merge takes; a clashing row to Theirs, in every case, and marked, so Save with the presets writes nothing on a Clash. Where one UID of a move or a split is preset to Theirs for a Clash, every UID of that action is preset to Theirs too, so the action is left as it is rather than half taken back; and where the sides chosen for its UIDs differ, a line says the Event is left in two places ("'Standup' stays in both 'Work' and 'Team'").
- **Many Events, nested.** The Event Comparison List lists the Events that diverge (title, date, the Field Groups that differ, whether there is a Clash), each set to Theirs, Ours or "select"; "select" opens that Event's Field Group Comparison, which closes with OK or Cancel (Cancel drops that Event's choices only), and the line then says "mixed". Only the list's Save writes: one action, one Snapshot. For one Event the Field Group Comparison stands alone, with Save and Cancel.
- **The core.** Every call that meets a Divergence answers with it: an action (an Undo, a redo, a Save over a changed Event, a delete) merges what doesn't clash and writes it, and where any of its UIDs clashes writes nothing and answers the Divergences, per Calendar and UID, with their rows, presets and Clash marks and the UIDs that belong to one move or split; Revert Change and the import's "compare" always answer them, and the open Conflicts are listed with them. They are computed in the action's Database Transaction, so the rows are those the action met, and carry the action, so the window needn't describe it again; the window words the rows. A second call writes a choice of side per row, each row named by a typed key (Calendar, UID, the series or an Occurrence's key, a Field Group or the whole part), together with the Snapshot read, from which the core computes again the rows the dialog showed.
- **A Save over a changed Event is a Stale Edit**: Base what the dialog showed, Ours the choice, Theirs the state now; merged, or the dialog again on a Clash. So every Snapshot writer, the Undo's included, takes the Snapshot it read. Cancel in the dialog of an editor's Stale Edit goes back to the editor, with the draft kept.

**The import asks first: copy, replace or compare.** Where Events of the file already exist in the Calendar, "copy" adds the file's with new UIDs, "replace" puts the file's versions in their place, and "compare" opens the dialog. "Skip" goes: "compare" with "All ours" does the same. The import is compared with Base equal to Ours, the Calendar, so only the file's side changed anything; the window shows one column, the file's version diffed against the Calendar's, each row taking the file's or not. The code's choice stays Theirs or Ours.

## Considered Options

- **The times clashing with every other Field Group shown** (ADRs 0019 and 0020 until 2026-12-24): a moved meeting is never combined with an edit written for its old day, but the most common case in a shared Calendar became a Conflict, and the risk of a wrong guess is no greater than for other pairs.
- **The Recurring Event's Field Groups joining level 2 where a side has Exceptions**, so that a series renamed on one side reaches the other side's Exceptions while what makes the Occurrences differs: no change lost there, but an extra rule for one case.
- **Rows the Snapshot didn't change shown but not choosable**, so that "All before" in an Undo keeps later changes elsewhere, as the Undo Prompt's "overwrite" did: two kinds of row, and "All …" would mean something else per case.
- **A "Base" choice per row**, taking neither side's change: rarely meant, absent where both sides created the Event, and Restore Version covers it.
- **"Keep both"** for an Event created on both sides, the two as different Events: right only for a broken UID generator, and it doubles the common case of the same Event twice.
- **A new UID for a change chosen over a deletion** (until 2026-12-25, after "deleted meanwhile"): no server can refuse it, but the same Event comes back as another, with its History and any invitation cut off.
- **A switch for the automatic merge in v1**: lets a cautious user see every merge first; kept for v2, to see first how merges turn out in practice, perhaps with a separate option for the sync.
- **"Shape Clash"** as the name of the Repeat Rule Clash: less telling, as "shape" can mean a lot; the Repeat Rule names what the Clash is about.
- **Other layouts of the dialog**: a row per Field Group for every Event of a many-Event Divergence in one long list (tiring past a few Events, and no place for an Event chosen whole), a dialog per Event one after another (no single Save, so no single Snapshot), or the Event Comparison List always, also for one Event (no list is needed where the Divergence is about one Event). A second layout with one column serves the import alone.
- **A call of its own that computes the Divergences, after the action answered only that it diverged**: smaller answer types for the actions, but a second round trip in a second Database Transaction, whose rows can differ from those the action met (a Clash gone by then), and the action described twice.
- **Each case keeping its own rules and dialog** (until 2026-12-23): no rework of built code, but four sets of rules that differ in ways nobody chose, and four dialogs to keep consistent.

## Consequences

- A wrong guess of the merge in a shared Calendar is sent to everyone sharing it before anyone sees the toast; Restore Version from the toast takes it back.
- Where what makes the Occurrences differs, a change of the series on one side silently fails to reach the other side's Exceptions.
- Two truly different Events with one UID keep only one as current; the other is in the Conflict or the dialog's rows, and in the Calendar History.
- With attendees, an Event kept over a deletion may come back half-cancelled for others (ticket 126).
- A cancelled Occurrence on one side against a renamed series on the server is a Conflict for that Occurrence, though nothing would be lost by combining.
- The dialog can leave duplicates: a split whose old Recurring Event comes back uncut beside the new one, or a moved Event back in its old Calendar against the server's change there. Both are visible and can be resolved.
- "All before" can undo more than the Snapshot did; the rows show it before Save.
- Going through many Events part by part is tedious.
- An import over Events already present takes one step more than before when compared.
- The value compared for the times is not the stored one, so the conversion of the duration back to the end must be exact.
- In the code, one `merge` over a value type with one `parts` per level replaces the per-case comparisons of `compare_event` and the Undo's own, and the two calls of the dialog replace `OnConflict`, `StaleChoice` and `UndoAnswer`.
