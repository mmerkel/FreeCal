# An Occurrence is followed to another Snapshot in one place; the window holds only Occurrence References

**Not in 0.1, and under discussion** (2026-12-31): nothing of this ADR is built in 0.1, and its design isn't settled. `.scratch/freecal/later/occurrence-following-discussion.md` holds a simpler alternative, which has to be decided before tickets 322 and 323 are started (planned for 0.2).

Decided with the user on 2026-12-26, after the review of ticket 321; the code follows with tickets 322 and 323. It amends ADR 0020 ("No Recurring Event is opened whole": open details closed when their Event started or stopped repeating) and ADR 0022 ("Compared as text", which holds within one Snapshot).

**An identity means something only at a Snapshot.** An Occurrence Identity names an Exception by its Event Entry's ID, which holds for its whole life, but what links the Exception to an Occurrence, its recurrence ID, is of one Snapshot: a Reconform puts it into another form, a change of the rule can leave it naming no Occurrence, and a deleted Exception and a new one can share it. An Occurrence of the rule is named by a recurrence ID that is stored nowhere: it exists because the Snapshot's rule gives it. Within one Snapshot the Local Store holds every recurrence ID in its one form, so equal text is the same Occurrence (ADR 0022). Across Snapshots it isn't, and whether an Occurrence at one Snapshot is "the same" as one at another is a rule FreeCal chooses, not a fact it finds.

**Following an Occurrence** finds, at another Snapshot, the Occurrence an Occurrence Reference named at its own, or the reason it is gone. One function of the core does it, and every way in that carries an Occurrence to another Snapshot calls it: the check of the reference a change or a count hands back, the refresh of open details, the window's held references at each read of the grid, and a change saved over a later one ("Save mine anyway", the Divergence call of ADR 0024). Its rules are those ADR 0022 gives a change of a Recurring Event's timing ("keeps what still fits"):

1. **By original start, never by a shift or a count.** An Occurrence of the rule is followed by its original start, put into the other Snapshot's form as an incoming recurrence ID is; it is there only where that Snapshot's rule gives that start. A move by a shift names the wrong Occurrence where months differ in length, and a number in the series pairs the wrong ones after a change of the rule (ADR 0022, "Considered Options").
2. **An Exception and the Occurrence of the rule it changes are one Occurrence.** Where an Exception now stands at that original start, it is followed to the Exception; where the Exception was removed and the rule gives the start, to the Occurrence of the rule.
3. **An Exception is followed by its Event Entry's ID**, and its Occurrence Kind is taken anew at the other Snapshot: an Exception may have become single-kind.
4. **A single Event and a Recurring Event by start.** A single Event that started repeating is followed to the Occurrence at its start, the first one; an Occurrence of a Recurring Event that stopped repeating is followed to the single Event where it was at the start, and is gone otherwise. This is no alias: an alias reads one identity two ways at one Snapshot, which ADR 0020 rules out; following maps between two.
5. **Gone, not guessed.** Where a rule above finds nothing, the Occurrence is gone, with the reason: the Event deleted, or its Occurrences made another way. So most changes of a Recurring Event's timing end the Occurrences of the rule, as they end the link of their Exceptions (ADR 0022).
6. **Following lets no change through.** It says where the Occurrence is; whether a change on it is a Stale Edit is decided by comparing its parts between the two Snapshots, as before, and the user is asked as ADR 0024 says. A reference no read gave stays a bug (ADR 0021).

**The window holds only Occurrence References.** It never holds a bare Occurrence Identity: the grid's Occurrences, the details, the Selection Key, a drag and every change carry the Occurrence Reference, which is opaque in TypeScript. The window reads only its Occurrence Kind, compares two only whole, and only two from one answer of the core: two references from different Snapshots never compare equal, even for the same Occurrence. A read of the grid takes the references the window holds (the Selection Key, the open details) and gives them back followed to the read's Snapshot, or says they are gone; the details are read by their reference and answer it followed. An Event's History and its Server Object are named by the Event Entry's ID, which the details answer on its own.

## Considered Options

- **An identity that holds across Snapshots**, made by FreeCal for each Occurrence: no server or other client shares it, and a change of the rule still needs the same rules to say which Occurrence it names, only hidden.
- **Following by each way in** (until ticket 322): the check, the details (`Opened::named`), the changes (`Target::of`, `Loaded::reshape`) and the window's Selection Key each had a rule of their own, which agreed only where nothing between the Snapshots changed the Occurrences' form.
- **The window comparing Occurrence Identities as text**, as until ticket 323: no call to the core, but it compares across Snapshots without saying so, and a Reconform or a switch between single and repeating loses the selection or closes the details.
- **Following by the first Occurrence's shift or by number in the series**: rejected for Exceptions in ADR 0022, for the same reasons.

## Consequences

- The core has one function for following, and the check before a change is "follow to now, then compare the parts".
- Open details stay open when their Event starts or stops repeating, on the Occurrence at its start, and over a Reconform of a zone; they close where the Occurrence is gone, without a message, as on deletion.
- Each read of the grid carries the references the window holds; a comparison of references across answers is a bug in the window.
- The window loses its own rule for the Selection Key and its text form of an identity (`identityText`, `sameIdentity`).
