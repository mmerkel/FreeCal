# Discussion: Occurrence Identity, Occurrence Reference and Following an Occurrence

Held with the user on 2026-12-26, after the review of ticket 321 (commit `51203c6`). It led to ADR 0025, the rewrite of ticket 322 and the new ticket 323 (commit `1a0b75e`). A critique of those decisions followed, with an alternative that is **not yet decided** (see "Open"). Pick up from "Open".

## 1. Starting point: the review finding on deletes

The review of 321 found that "a delete could remove an Exception it never read". The user asked whether the delete doesn't take the Snapshot too, so that a later Exception gives a Divergence.

Answer:
- Yes. `Core::delete_occurrence` hands back the Occurrence Reference. The one check (`Opened::find_as_read`, `core/src/event/mod.rs`) compares the Occurrence's parts at the reference's Snapshot with now (`OccurrenceParts::of`, `Opened::is_as_read`). These are the Recurring Event's Entry Version and the Exception at the recurrence ID.
- An Exception made since the Snapshot makes the delete a Stale Edit, which in the glossary is a User-Triggered Divergence. Today it is refused as `ChangedSinceRead`; the Divergence call (311) builds on that. The test `an_exception_made_at_the_occurrence_refuses_each_change` (`core/tests/stale_reads.rs`) covers it.
- The hole came from two rules for "the Exception at this Occurrence". Decision 2 of 321 made `Loaded::cancel` delete any Exception with the same original start, while the check found it by exact recurrence-ID text. An Exception stored in another form after the read would have been invisible to the check but deleted.
- That state is unreachable. The Store Check (`recurrence_id_form`) keeps every recurrence ID in its one form (ADR 0022), and a test that stored one stopped at the Store Check. So it was an inconsistency, not a live bug, and "the worst one" overstated it. The review reverted decisions 1 and 2, and everything compares as text again.

## 2. Why tickets 321 and 322

**321.** An identity without a recurrence ID meant two things, depending on what was stored: an Event Entry that is itself one Occurrence, or a Recurring Event read whole. So its meaning depended on the Snapshot, and each way in (the details, each change, the delete, the counts) resolved it its own way. 321 gave it one meaning, and one check that judges every reference at its Snapshot.

**322 (as first written in the review of 321).** After the check, each change works out the target again from the Event as it is now (`Target::of` in `core/src/event/scope.rs`, and `Loaded::reshape`), with its own `OccurrenceNotFound` refusals that the check has made unreachable. There are also an `unreachable!` and an `expect`, and the counts keep an `Option`. So two places judge a reference, and a bug would show "the event no longer has that date" instead of stopping FreeCal. 322 makes the check hand the change what it found.

## 3. The user's framing

The underlying issue is the identity of Occurrences:
- It should be as independent of the Snapshot as possible, but it can't be. An Occurrence of the rule without an Exception is named only by its recurrence ID, and what that names changes with the rule.
- So identities make sense only at a Snapshot.
- Some things must carry an identity from one Snapshot to another. That needs rules, which also say when it isn't possible.

Agreed, with these refinements:
- **The event ID** (the UID / Event Entry ID) holds across Snapshots.
- **An Exception's identity** is its Event Entry's ID and holds for its life. But its link to an Occurrence, the recurrence ID, is bound to the Snapshot (the user's correction): a Reconform changes its form, a change of the rule can leave it naming no Occurrence (single-kind), and a deleted Exception and a new one can share it.
- **Within one Snapshot**, mapping an Exception to its Occurrence is easy: equal text, since the Local Store holds the one form (ADR 0022). Across Snapshots it isn't.
- **"The same Occurrence" across a rule change is a choice, not a fact.**
- **Rejected:** an identity made up by FreeCal that holds across Snapshots. No server or other client shares it, and it needs the same mapping rules, only hidden.
- **The carry-over rules already exist in the check:** as read, changed since (a Stale Edit, the user decides), deleted since, a Snapshot it can't tell, a reference no read gave (a bug). FreeCal never silently claims "same Occurrence" across a change of its parts.

Where Occurrences are carried across Snapshots today, each by its own rule:
- the check before a change (`find_as_read`);
- the details (`Opened::named`): they follow an Exception made or removed at the same recurrence ID, and close silently when the Event switches between single and repeating;
- the changes (`Target::of`, `reshape`);
- the window's Selection Key and marks (`identityText`, `sameIdentity`, `src/lib/occurrenceIdentity.ts`);
- the change journal, which works on Event Entries.

## 4. What was decided and committed (`1a0b75e`)

The user asked for:
- one place in the core that translates a reference to another Snapshot;
- rules inspired by the decisions for edits of Recurring Events;
- the window identifying things exclusively by Occurrence Reference, never by Occurrence Identity.

All agreed. Written as:

- **ADR 0025**, `docs/adr/0025-an-occurrence-is-followed-in-one-place.md`. One function does **Following an Occurrence** (glossary, approved by the user). Its rules are taken from ADR 0022's "A change of a Recurring Event's timing keeps what still fits":
  1. by original start, put into the other Snapshot's form, never by a shift or a number in the series;
  2. an Exception and the Occurrence of the rule at its start are one Occurrence;
  3. an Exception is followed by its Event Entry's ID, with its Occurrence Kind taken anew;
  4. a single Event and the first Occurrence of the Recurring Event it became are mapped by start, and the reverse;
  5. gone, with the reason, rather than guessed;
  6. following lets no change through: Stale Edits are still decided by the parts.

  The window holds only Occurrence References: opaque in TypeScript, compared whole and only within one answer. A grid read takes the held references and gives them back followed, and Event History is named by the Event Entry ID.
- **Notes in ADR 0020 and ADR 0022** pointing to 0025.
- **Glossary:** "Following an Occurrence" added; the Occurrence Identity and Occurrence Reference entries amended, marked planned.
- **Ticket 322**, renamed `322-an-occurrence-is-followed-in-one-place.md`, Effort L: the core part.
- **Ticket 323**, `323-the-window-holds-only-occurrence-references.md`, Effort M, blocked by 322: the window part.
- Both are needs-triage, listed under "Not scheduled" in the layout plan and in the redesign plan.

## 5. Critique of those decisions (asked by the user)

Criteria: code quality, robustness, maintainability, fewer special cases, user experience, interface size, cost.

**Better than before:**
- **One function that finds an Occurrence at a Snapshot, with changes built from what it found** (the original 322). Better on every criterion: one rule instead of four, a bug stops FreeCal instead of refusing politely, and the `unreachable!`, the `expect` and the `Option` go.
- **Stating that an identity is bound to its Snapshot**, and that following is a chosen rule.

**Worse than before:**
- **Rules 1 and 4 duplicate ADR 0024 and break its principle.** Wherever they do anything (a Reconform from a change of zone or start; starting or stopping repeating), what makes the Occurrences has changed. So any change there is a Stale Edit whose merge is a Repeat Rule Clash, chosen whole, and changes and "Save mine anyway" never need them.
- **They give two rules for "the same Occurrence across states" again**: the merge keys by recurrence ID within one way of making Occurrences, and following would use a wider rule. That is the same kind of mismatch 321's review removed.
- **What rules 1 and 4 still buy:** open details stay open over a rare sync-made change. That loses no data, and 321 called closing silently "fine for now". ADR 0024: "A rule for a case is added only where the general rule loses data."
- **The grid read carrying held references (323) is not needed.** The Selection Key exists only while the details or the editor are open, and is cleared otherwise (`openDetails`, `select` in `src/lib/windowModel.svelte.ts`). The details are re-read after each change anyway, so their answer can hand back the followed reference. The window takes the Selection Key from it.
- **The grid-read mechanism also costs:** a larger interface, coupling between scrolling and selection, and the fragile "never compare across answers" rule.

**Alternative proposed:**
- **Following uses the merge's rule:**
  - an Exception by its Event Entry's ID;
  - an Occurrence of the rule by equal recurrence-ID text;
  - an Exception and the Occurrence of the rule at the same recurrence ID as one Occurrence;
  - anything else gone.
- **One function in the core** applies it, and changes are built from what it found (322, Effort M).
- **The details** are read by their Occurrence Reference and answer it followed. The window takes the Selection Key from the details' answer, so the selection follows an Exception made or removed there, which today's text comparison loses.
- **Optionally**, the identity becomes opaque (branded) in TypeScript, so no window module reads the recurrence ID. This folds into 322.
- **323** becomes wontfix.
- **The term "Following an Occurrence"** stays, with the narrower definition.

| Criterion | Before (after 321) | ADR 0025 as written | Alternative |
|---|---|---|---|
| Code quality | four rules for finding an Occurrence | one function, rule wider than the merge's | one function, the merge's rule |
| Robustness | a bug can show as a refusal | fixed | fixed |
| Maintainability | rules spread out | one place, plus rules 1 and 4 to keep against ADR 0024 | one place, nothing beyond ADR 0024 |
| Special cases | `unreachable!`, `expect`, `Option` | gone, but rules 1 and 4 add two cases | gone, none added |
| User experience | details close silently on a Reconform or a switch | stay open there | close silently there (rare); the selection follows an Exception made or removed |
| Interface size | as today | the grid read grows | the details read takes a reference |
| Cost | none | L plus M | M |

**Strongest cons of the alternative:**
- The details still close without a word when a sync changes the series' zone or makes the open Event repeat. Rules 1 and 4 could come back later, in the one place, as their own decision.
- It reverses parts of `1a0b75e`, which touches only documents so far.

## 6. Open

1. **Take the alternative?** If yes:
   - amend ADR 0025 to one place, the merge's rule, the window holding references and the Selection Key from the details' answer;
   - move rules 1 and 4, and the grid read carrying held references, to its Considered Options with the reasons in section 5;
   - narrow the glossary entry "Following an Occurrence";
   - rewrite 322 (Effort M, details part and opaque type included);
   - mark 323 wontfix;
   - update the layout plan and the redesign plan lines;
   - rebuild `tickets.pdf`.
2. **When 322 runs.** Proposed: right after 307 and before 308, since 308 starts touching Recurring Events and 306, 311 and 301 would then build on the one function. The alternative is folding it into the `/simplify` after 310, which avoids churn now but builds 311's "Save mine anyway" on the old paths first.
3. **Promotion.** 322 (and 323, if kept) to ready-for-agent once placed.
4. **The open editor (added 2026-12-31, the user's idea).** Ticket 330 gives 0.1 a call of its own to tell an open editor that its Event changed. With either outcome of 1, once the details are read by their Occurrence Reference and answer it followed to now, that answer can also say whether the Occurrence is as read, changed since or gone. An open editor then uses the same read, and `Core::is_read_current` (330) goes. The core has to say it, by Entry Versions, as at Save: the window comparing the values the editor shows would miss a change to the Unimplemented Fields only, which Save refuses, and one Occurrence Reference differing from another proves nothing, as its Snapshot moves with every change to any Event.

## Pointers

- ADRs: 0020 ("No Recurring Event is opened whole"), 0021 ("A call the window never makes"), 0022 ("Compared as text", "A change of a Recurring Event's timing keeps what still fits"), 0024 ("Recurring Events are compared per Occurrence…", "No extra rules for rare cases"), 0025.
- Glossary: Occurrence Identity, Occurrence Reference, Occurrence Kind, Following an Occurrence, Stale Edit, Divergence, Repeat Rule Clash, Reconform.
- Code:
  - `Opened::find_as_read`, `Opened::named`, `OccurrenceParts::of`, `Opened::is_as_read`, `Loaded::cancel` (`core/src/event/mod.rs`);
  - `Target::of`, `Loaded::reshape` (`core/src/event/scope.rs`);
  - `RecurrenceId::conforming_to` (`core/src/event/recurrence_id.rs`);
  - `Core::occurrences`, `Core::occurrence_details` (`core/src/lib.rs`);
  - `identityText`, `sameIdentity` (`src/lib/occurrenceIdentity.ts`);
  - `openDetails`, `select`, `marks` (`src/lib/windowModel.svelte.ts`).
- Tickets: 321 (done), 322, 323; layout plan `.scratch/freecal/redesign-layout.md` ("Not scheduled").
