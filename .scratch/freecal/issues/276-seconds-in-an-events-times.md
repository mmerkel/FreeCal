# 276: Seconds in an Event's times

**What to build:** An Event's start and end mean what is stored, to the second, as a server or file gave them. FreeCal never drops seconds it didn't change, and shows them where times are read closely, but only when they aren't zero. Decided with the user on 2026-12-13, from the fifth P2 `/simplify`: a change only in seconds read "10:00 → 10:00" in An Event's History. Alternatives declined: times mean whole minutes (FreeCal would rewrite another app's times and send them back), and keeping seconds but showing minutes everywhere (two different times would look equal).

- **Where seconds show:** in the details pane (`describeShownTimes`, `src/lib/shownTimes.ts`), in An Event's History (the before → after of Times, `valueTexts`, `src/lib/historyTexts.ts`) and in the dialogs and toasts naming an Event's time. Not on chips or in the grid, which place Events by the minute. When Snapshots were made (`madeAtText`) stays at minutes: they aren't an Event's times.
- **A pair shows seconds for both or neither:** a range ("10:00:00–11:00:30") and a History line's before → after ("10:00:30 → 10:00:00") show seconds on both times when either has seconds that aren't zero, so a change only in seconds reads as one.
- **The editor keeps seconds it doesn't change:** its time fields show minutes, as now. A time the user changes gets zero seconds; a time left alone keeps its seconds, also when another field changes. A value typed again as it was ("10:00" over 10:00:30) is no change. Where the end moves along with the start, it counts as changed. Today the editor drops seconds on every save (`fieldsOf` keeps minutes, `shownTimesOf` rebuilds the times from them), so renaming an Event at 10:00:30 also moves it to 10:00 and sends that to the server.
- **Dragging and resizing:** a time a drag or resize changes gets zero seconds (`shownTimesAfterDrag`, `src/lib/shownTimes.ts`): 10:00:30–11:00 dragged an hour later is 11:00–12:00. A resize changes the end only; the start keeps its seconds. Con (accepted): a drag changes such an Event's length by its seconds.
- **The core:** no change expected. It compares and stores times to the second, so "changed unshown Times" stays exact: the zone's form changed, the instants didn't. Check that `ShownTimes` gives the window seconds that aren't zero; if it doesn't, it does here.

Spec: "Untrusted content" (times as a server gave them). Layout: "By phase", P2, 276.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** M

**Version:** unassigned

- [ ] The details pane, An Event's History and the dialogs show seconds for both times of a pair when either has some; chips and the grid don't
- [ ] The editor keeps the seconds of a time the user doesn't change, and sets them to zero on one they change, the end moved along included
- [ ] A drag or resize sets the seconds of the times it changes to zero, and keeps the others
- [ ] Window tests for each, with an Event at 10:00:30
