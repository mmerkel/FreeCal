# 350: An Event whose rule FreeCal can't expand says that it repeats

**What to build:** An Event with a Repeat Rule FreeCal can't expand is shown at its first Occurrence, and nothing in the window says that it repeats. The rule sits with its `EXDATE`s among the Unimplemented Fields (ADR 0017) and goes back to the server, where other clients may show the whole series. So whoever deletes this "single" Event deletes the series.

- **A hint in the details and the editor,** the text to be agreed: "This event repeats in a way FreeCal can't show. Only its first occurrence is shown. Changes and deletion apply to the whole series."
- **Any change keeps the rule,** as today.
- **An edit that makes the rule readable adopts it:** where FreeCal can expand the kept rule at the edited times, it becomes the Event's Repeat Rule, with its Excluded Dates. Today the rule is dropped with only a Log line (`UnimplementedFields::fitting` and `dropped_rule_line`, `core/src/event/carry/mod.rs`). Strongest con: the Event starts to repeat in the window although the user only moved it; the hint has said that it repeats.
- **"Remove the repeat"** in the editor, beside the hint: drops the kept rule with its `EXDATE`s, so that the Event is a single one here and on the server.

Rejected: any change turns the Event into a single one. It matches what the window shows today, but a new title would end the series in every other client, and nobody would be told.

**With 345:** both are about the same Events. 345 puts the `UNTIL` and `EXDATE`s of the kept rule into the form of the new start on a change to or from all-day; whether the rule is readable is asked after that.

Spec: "Recurrence"; "Event details". ADRs 0017, 0021.

**Blocked by:** 186

**Status:** needs-triage

**Effort:** M

**Version:** 0.4

- [ ] The details and the editor of an Event with a kept rule show the hint; those of other Events don't
- [ ] A change of the title or the time keeps the kept rule, and the server holds it after the next Outgoing Sync (against Radicale)
- [ ] An edit of the time that makes the rule readable makes the Event a Recurring Event with that rule and its Excluded Dates; Ctrl+Z takes both back; the Log line is gone
- [ ] "Remove the repeat" leaves a single Event, with no `RRULE` or `EXDATE` here or on the server; Ctrl+Z brings them back
- [ ] An Exception that becomes a single Event still takes no rule

## Comments

- 2027-01-01, the user, on decision 8 of ticket 186: agreed to the hint, to keeping the rule and to adopting it, with "Remove the repeat"; for 0.4, unless the check of their Google exports (336) finds such Events; then whether it moves into 0.1 is decided with the user before the import.
- 2027-01-01: the user's Google exports hold three such Events (336), all of one kind: the rule's `UNTIL` lies before the Event's own start, so it happens once and nothing is hidden. The hint would be untrue there. To settle at triage: show none for such a rule.
