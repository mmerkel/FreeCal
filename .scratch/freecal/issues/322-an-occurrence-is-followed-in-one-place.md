# 322: An Occurrence is followed in one place, and a change acts on what it found

**What to build:** From the review of 321, rewritten with the user on 2026-12-26 (ADR 0025). An Occurrence is carried from one Snapshot to another by several rules today:

- the one check of the Occurrence Reference a change or a count hands back (`Opened::find_as_read`, `core/src/event/mod.rs`) works out what the identity names at the reference's Snapshot (`Opened::named`) and compares the parts with now;
- the details are read again by a bare Occurrence Identity (`Core::occurrence_details`, `core/src/lib.rs`), by `Opened::named` too, and close when their Event starts or stops repeating;
- after the check, a change works out the same again from the Event as it is: `Target::of` (`core/src/event/scope.rs`) refuses with `OccurrenceNotFound` ("the event no longer has that date") an Exception that isn't the one opened, a missing Exception without a Recurring Event, a recurrence ID in another form (`original_start_named`) and a recurrence ID the rule doesn't give with no Exception at it; `Loaded::reshape` refuses a missing slot in "this and following events" the same way; `Opened::load_occurrence_as_read` and `cancel_occurrence` hold the same as `unreachable!` and `expect`;
- the counts keep `Option<ExceptionCounts>`, whose `None`, a single-kind Exception, the check stops first (decision 4 of 321), and the window handles a `null` nothing sends.

So a bug would show the user "the event no longer has that date" instead of stopping FreeCal, and a Reconform of a zone or a switch between single and repeating loses an Occurrence that ADR 0022's rules for a change of timing would keep.

One function of the core does **Following an Occurrence** by the rules of ADR 0025: by original start in the other Snapshot's form, an Exception by its Event Entry's ID with its Occurrence Kind taken anew, an Exception and the Occurrence of the rule at its start as one Occurrence, a single Event and the first Occurrence of the Recurring Event it became by their start, and otherwise gone, with the reason. It answers what it found as a type (the Occurrence of the rule with its times and original start, the Exception, or the single Event), and:

- the check is "follow to now, then compare the parts at both Snapshots": the outcomes stay as they are (as read, changed since, deleted since, a Snapshot it can't tell, a reference no read gave);
- `Target` is built from what was found, so a change can't name an Occurrence following didn't find; where a Stale Edit is saved over a later change ("Save mine anyway"), the change acts on the Occurrence followed to now, and what is gone there stays a refusal, a change since, not a call the window never makes;
- `Core::occurrence_details` takes an Occurrence Reference and answers it followed to now, or `OccurrenceNotFound` where it is gone; `Opened::named` goes.

The window keeps its bare identities until 323: it hands the details' reference back as it got it.

Spec: "Creating and editing Events". ADRs 0020, 0021, 0022, 0025. Layout: "By phase", 321.

**Blocked by:** 321, 265

**Status:** needs-triage

**Effort:** L

**Version:** 0.2

- [ ] One function follows an Occurrence Reference to a Snapshot by ADR 0025's rules 1 to 5 and answers what it found as a type; tests through the core interface for each rule: a Reconform of the zone, an Exception made and removed at the Occurrence, an Exception become single-kind, a single Event that starts repeating and a Recurring Event that stops, a change of the rule that ends the Occurrence
- [ ] The check before a change and a count follows to now, then compares the parts; its outcomes and the tests for them stay
- [ ] `Target` is built from what following found; `Target::of`'s and `reshape`'s `OccurrenceNotFound` for a reference judged as read go, as do the `unreachable!` in `Opened::load_occurrence_as_read` and the `expect` in `cancel_occurrence`
- [ ] `exception_counts` and `reschedule_exception_counts` give `ExceptionCounts`, not an `Option`; the window's handling of `null` goes
- [ ] `Core::occurrence_details` takes an Occurrence Reference and answers it followed; `Opened::named` goes; open details stay open when their Event starts or stops repeating (the window test for it follows)
- [ ] ADR 0025 rule 6 holds: a test that following never turns a Stale Edit into a change as read

## Comments

2026-12-26: From the review of 321. Strongest con: churn in the change paths (`event/scope.rs`) for refusals no call reaches today, just before 306, 311 and 301 write on the same paths; it could instead be folded into the `/simplify` after 310.

2026-12-26 (rewritten with the user, ADR 0025): an identity means something only at a Snapshot, so following an Occurrence to another Snapshot is a rule FreeCal chooses, taken from ADR 0022's rules for a change of timing, in one place; the window's part is 323. Approved by the user: **Following an Occurrence** (glossary). A made-up identity that holds across Snapshots was rejected: no server shares it, and it needs the same rules, hidden. Strongest con: following by start gains little for most changes of timing, which end every Occurrence anyway (ADR 0022); the gain is in a Reconform of the zone, single and repeating, and one place for the rule before 306, 311 and 301 build on it.

- 2026-12-31 (session 3 of the 0.1 plan): version 0.2. Not started before the open question in `.scratch/freecal/later/occurrence-following-discussion.md` ("Critique", "Open") is decided: it holds an alternative simpler than ADR 0025, and the outcome may replace this ticket. If it stays, it is split, as it is above M.
- 2026-12-31 (from the user's idea, to be decided together with the open question): once the details are read by their Occurrence Reference and answer it followed to now, that answer can also say whether the Occurrence is as read, changed since or gone. An open editor then uses the same read, and `Core::is_read_current` (330) goes. The core has to say it, by Entry Versions, as at Save: the window comparing the values the editor shows would miss a change to the Unimplemented Fields only, which Save refuses, and one Occurrence Reference differing from another proves nothing, as its Snapshot moves with every change to any Event.
