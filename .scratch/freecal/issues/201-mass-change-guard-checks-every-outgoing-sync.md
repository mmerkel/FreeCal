# 201: The Mass-Change Guard checks every Outgoing Sync

**What to build:** Before an Outgoing Sync sends, the core counts what it would change or delete on the server; past the thresholds it sends nothing and the Calendar is Paused, a Sync Status of its own with the numbers, which the user ends with "Send" or by undoing (ADR 0019, spec "Sync engine"). As what to send is derived since 192, this is what stands between a fault in deriving it and the server. Incoming Syncs aren't checked. The core part of old ticket 22 (`git show design/snapshot-line:.scratch/freecal-v1/issues/22-mass-change-guard.md`); the window's "Send" is 203's, built together with this ticket.

- **Where:** in the Sender (`sync/caldav/sender.rs`), after it has read what differs between the Current-Version Marks and before the first request.
- **What counts:** the Event Entries, a Recurring Event and each of its Exceptions as one each, on both sides of the share (decided 2027-01-01), that it would change or delete on the server: those with a version carrying the server's mark whose current user's version differs or is missing. Creations don't count. The share is of the Events on the server's side. The thresholds are `mass_change_guard::exceeded` as it is (more than 10 Events **and** more than 5%).
- **Not counted:** an Event whose current version began with a Snapshot of origin import or Backup restore (read from `history/`) and doesn't carry the server's mark: the import's choice or the restore's confirmation was the approval. A Backup restore replaces the Calendar's content (ADR 0023, "Restoring a Backup replaces the Calendar's content"), so it also deletes the Events made since the Backup; its warning counts those, so an Event a restore deleted isn't counted either. What an import deleted counts (decided 2027-01-01), as its preview doesn't name it. The one place where sync reads origins. The restore's case is tested once ticket 11 makes restores.
- **Everything else counts:** an Undo or redo (of an import or a Backup restore too), many small edits made offline or while writes were refused. A Server Event Replacement leaves nothing that differs, so it never counts. Not in 0.1, and tested by the tickets that build them: Restore Version and Revert Change as actions of the user (314), also where they take back a Server Event Merge or Replacement (the merge toast's button, 198; a Conflict's "All yours", 191), a Revert Change of an Incoming Sync Snapshot, a choice saved in a Conflict's Field Group Comparison (191), a Server Event Merge's combination.
- **Paused:** past the thresholds nothing is sent, and the Calendar's Sync Status is Paused, a state of its own beside Sync Error, with the numbers to change and delete as values. The overall status has Paused too, after Sync Error and before Offline. The window learns that a Calendar is paused, and the numbers, also while it syncs, so that the pause mark (203) doesn't go at every Poll. A paused Calendar takes in Incoming Syncs and stays editable; every later Outgoing Sync is checked afresh: once under the thresholds it sends and the pause ends, while past them the numbers are brought up to date. An Event's reason for being unsent says its Calendar is paused.
- **"Send":** a call on the core interface for one Calendar that takes the numbers the user was shown, and runs one Outgoing Sync that sends what differs at that moment, unless it would change or delete more on the server than either number says: then nothing is sent and the Calendar stays Paused with the new numbers (decided 2027-01-01). Nothing stores the approval; the next Outgoing Sync is checked again. Refused when the Calendar isn't paused.
- **Types:** the Sync Status and overall state Paused, the unsent reason and the call are interface types; regenerate the TypeScript types. The window's part stays what the type change forces; 203 adds "Send" and the words.

Spec: US-98; the Mass-Change Guard under "Sync engine"; "Backups"; "Signals"; "Core application interface". ADRs 0023 (a Snapshot's origin, "Restoring a Backup replaces the Calendar's content"), 0019 ("The Mass-Change Guard", "Consequences"). Layout: "By ticket", 201.

**Blocked by:** 192

**Status:** done

**Effort:** M

**Version:** 0.1

- [x] Every Outgoing Sync is checked before its first request; Incoming Syncs aren't
- [x] Changes and deletes on the server count; creations don't; an Event last changed by an import the server's side hasn't reached doesn't, nor one a Backup restore changed or deleted (once 11 makes restores)
- [x] Past the thresholds nothing is sent and the Calendar's Sync Status is Paused, with the numbers; the overall status is Paused unless there is a Sync Error; an unsent Event's reason says paused
- [x] A paused Calendar takes in Incoming Syncs and is sent again by itself once under the thresholds
- [x] "Send" runs one Outgoing Sync (unchecked until the box below on the numbers shown), stores nothing, and is refused on a Calendar that isn't paused
- [x] Tests through the core interface against Radicale, test-first: the exact boundaries of both thresholds; changes and deletes counted, creations not; an import past the thresholds sent without a pause; its Undo paused; a redo of that Undo paused; an import the server's side has reached, then edited, counts; "Send" sends and the next Outgoing Sync is checked again; a pause ended because the user undid enough; an Incoming Sync taken in while paused; a large Incoming Sync not checked; a Server Event Replacement isn't counted (old 152's test, moved here)
- [x] "Send" approves only the numbers shown: where the number to change or the number to delete has grown since, nothing is sent and the Calendar stays Paused with the new numbers, which the window's dialog shows; where they are the same or smaller, it sends. Tests through the core interface and of the component
- [x] Event Entries an import deleted count (the Exceptions its version of a Recurring Event lacks); what an import changed still doesn't. Tested both ways; ADR 0019 ("The Mass-Change Guard") and the spec say it
- [x] `ServerChanges` is renamed to `ChangesToServer` (code only), in the generated TypeScript types too: the changes an Outgoing Sync would make on the server, not changes found there
- [x] Where "Send" sent nothing because a number has grown, the paused dialog that opens again begins with the line "Nothing was sent, as the numbers have changed."; opened any other way it doesn't have the line. A test of the component for both

## Comments

- 2026-12-25: rewritten for the Undo and Divergence decisions (batch D6 of `.scratch/freecal/later/undo-and-conflicts-decisions.md`): the Undo of an Incoming Sync Snapshot limited to one Event is gone, and Restore Version and Revert Change count in its place; a Backup restore replaces, so its deletions of the Events made since the Backup aren't counted, like its changes (inferred from ADR 0023's warning naming them; approved by the user, 2026-12-25).
- 2026-12-31 (session 3 of the 0.1 plan): the cases of tickets not in 0.1 (314, 191, 198) are left to them; the restore's case is tested by 11, which is built after this.
- 2027-01-01, the user, before the run of part B, 192 to 18: each Event Entry counts, so a Recurring Event with 11 Exceptions counts as 12, as Unsent Changes are counted. Alternative: one per Recurring Event with its Exceptions. Strongest con, accepted: deleting one such Recurring Event can pause a small Calendar. Both thresholds are "more than", as `exceeded` has them: exactly 10, or exactly 5%, doesn't pause.
- 2027-01-01, the user: Paused is a Sync Status of its own, not a kind of Sync Error, as nothing failed. The overall status is the first that applies of Conflict (not in 0.1), Sync Error, Paused, Offline, Syncing, Synced. Alternative: a kind of Sync Error shown differently, an exception in the sidebar, the status indicator, the tray and 202. `GLOSSARY.md`, ADR 0019 and the spec are amended.
- 2027-01-01 (build, in the run of part B, 192 to 18): Started from commit 23f05c68534f1befe7969d5ad0aaf5ccf619246c. Built with 203 in one commit, as the window's types are checked for every Sync Status, so that 201 alone would need a text 203 deletes again. The boxes are done but for the Backup restore's case, which the box and the ticket leave to 11.
  - **Decisions, for review** (the user was away):
    1. Paused is stored as how the Calendar's last sync ended (its Sync Record), with the numbers. An Incoming Sync that fails for the Calendar itself makes that a Sync Error, which hides the pause until the next sync. Alternative: a column of its own. Strongest con: the mark and "Send" are gone for that time, though nothing is sent meanwhile.
    2. An unsent Event's reason "its calendar is paused" comes from the Calendar's Sync Status, as Offline and writes refused do, not from a Send Failure kept per Event. Alternative: a kind of Send Failure. Strongest con: the ticket calls the reason an interface type, and the core interface doesn't say it on the Event itself.
    3. While a sync the user started runs, the overall status says Syncing, as it does over Offline, so "Send" and "Sync now" are seen to work; in every other sync it stays Paused. Alternative: always Paused. Strongest con: it departs for a moment from the order decided on 2027-01-01.
    4. "Send" runs at once, not through the Sync Scheduler, and the Incoming Sync follows as in every sync. Alternative: ask the Sync Scheduler, which would have to hold the approval. Strongest con: where the server can't be reached the approval is gone, and the user presses again.
    5. After the Incoming Sync a held-back Calendar is counted again, as the server's versions may have replaced some of the changes: its numbers are right at once, and where the rest is under the thresholds the pause ends and the core asks for the sync that sends it. Alternative: count once. Strongest con: one more count for each sync of a paused Calendar.
    6. What an import deleted isn't counted either (the Exceptions its version of a Recurring Event lacks), as the ticket says of "such a Snapshot". Strongest con: an import that drops many Exceptions sends those deletions unasked.
    7. A paused sync doesn't count as the last successful sync, so "last sync" grows older while a Calendar is paused. Alternative: count it, as the Incoming Sync worked. Strongest con: the time then suggests the server's changes don't arrive either.
  - **Builds on:** 192, decisions 1 and 2 (the one view of what differs); 193, decision 1 (a sync waits for the one running on its Calendar); 194, decision 2 as settled in its review (the core asks for another sync where what is unsent waits only for that).
  - **Near misses:** none seen.
  - **New terms, all code only:** `ServerChanges`, how many Event Entries an Outgoing Sync would change and delete on the server; `SyncStart`, how a sync came to be started (by whom, at launch, approved by "Send"); `send_next`, whether what is unsent waits only for the next sync (was `first_sync` of the Calendar Sync Result); `server_changes` and `check`, the count and the guard's question; `account_of_paused`; `send_paused` with the error `CalendarNotPaused`.
  - **Layout plan, changed:** 193's and 201's lines.
  - **Conformance Breaches:** none
  - **Tests:** `core/tests/mass_change_guard.rs`. Switched-off tests: none. Follow-up tickets: none; a comment on 11.
- 2027-01-01: Review of 23f05c6..59d1f42, in the run of part B, 192 to 18, together with 203.
  - **Fixed:**
    - Decision 1 is changed: where the Incoming Sync of a paused Calendar failed, or a "Send" did, the pause mark, the numbers and "Send" were gone for as long as it kept failing, against "always visible" (203). Nothing could be sent unasked meanwhile, as every Outgoing Sync counts afresh and only "Send" approves. Now the Sync Outcome Sync Error keeps what is held back beside the error, counted anew as the sync ends; the Sync Status stays the Sync Error, which ranks above Paused overall, and "Send" works. None is kept where the server takes no writes. No column was added. Strongest con: where both hold, the Calendar's small line says only the Sync Error, and the mark says the pause.
    - A "Send" refused after it waited for another sync gave the Account a successful sync "now" without a request. It leaves the Account's Sync Status as it was.
    - Tests added: both points above, a "Send" the server fails is offered again, Paused above Offline and below Sync Error, and the Signal with Paused as a sync ends. The test at 5% now proves that nothing was sent, and the one of a second "Send" waits for a Signal, not 200 ms.
    - Comments the ticket made untrue or incomplete (the guard's thresholds, `StartedBy`, `SyncStart`, what is sent "right after" a change or at the network's return, the start that sends what waited), and `GLOSSARY.md`, "Sync Outcome", which lacked Paused.
  - **Decisions, for review:**
    - Decision 3 (Syncing overall while a sync the user started runs) stays open. It departs from the order in the spec and of 2027-01-01, but Offline does the same since 15. Alternative: Paused throughout. Strongest con of leaving it: a paused Calendar isn't seen in the status indicator while "Sync now" runs.
    - Decision 4 ("Send" runs at once) agrees with 193, decision 1: it waits for the sync running on the Calendar, and is refused if that ended the pause. But the approval covers what differs when it sends, as the ticket says, which can be more than the dialog showed. Alternative: pass the numbers shown, and stay paused where they have grown. Strongest con of leaving it: a fault or a large change in the seconds between is sent unasked.
    - Decision 6 (what an import deleted isn't counted) is what this ticket says ("such a Snapshot"). The spec and ADR 0019 speak only of a current version that began with an import, which a deleted Event doesn't have. Alternatives: count them; or name them in the import preview, which counts new and existing Events but no Exceptions it removes. Strongest con of leaving it: those deletions are sent though no preview named them; they are only named after the import.
    - Decisions 2, 5 and 7 stay as built; nothing found against them.
  - **Declined:**
    - An enum in place of `SyncStart`'s two flags, and a type for the count `server_changes` returns beside the changes: each has one or two users. Strongest con: "approved" with "at launch" can be written.
    - Refusing by type that an Account ends Paused: an Account's end has one caller, which passes none. Strongest con: only that caller holds it.
    - Other names for `ServerChanges`, `approved`, and `heldBack` beside `heldBackBy`: they are listed for approval. Strongest con: `ServerChanges` can be read as what the server changed.
    - `Store::server_changes` with the origin as a parameter: 11 adds the restore's.
    - `offline()` and `paused()` as one function: two short lines each.
  - **New terms, code only:** `held_back`/`holds_back` and `still_held_back` in `core/src/sync_status.rs`, what the guard holds back after a sync, also a failed one; `approved`; `looks_for_grants`; and those of the build. Terms awaiting approval are unchanged otherwise.
  - Stop: none. Near misses: none; no later ticket of the part builds on an open decision (18 reads that a Calendar is paused, by `heldBack`).
  - **Conformance Breaches:** none
  - Follow-up tickets: none.
- 2027-01-01, the user, on decision 4: "Send" approves the numbers shown, as recommended (new box). Alternative: as built, whatever differs when it sends. Strongest con, accepted: who goes on editing meanwhile may have to press "Send" twice.
- 2027-01-01, the user, on decision 6: what an import deleted counts, as recommended (new box). Alternatives: not counted, as built; or named in the import preview. Strongest con, accepted: a large import that was meant may pause the Calendar.
- 2027-01-01, the user, on the new terms: "pause mark" is approved for the glossary.
- 2027-01-01, the user, on the decisions the part's report listed to keep as built: ok, they stay, the internal ones and the code names of the comments above included. `ServerChanges` becomes `ChangesToServer` (new box).
- 2027-01-01 (second build, for the three boxes opened again, in the run of part B, 192 to 18): Started from commit 908aeed.
  - **Decisions, for review** (the user was away; the numbers start anew):
    1. The dialog closes at "Send", as before; where the numbers have grown it opens again with the new ones, unless the user has opened something else meanwhile: then only the pause mark has them. It says nothing more, as no text was agreed. Alternatives: keep it open until the sync ends; or a sentence such as "More has changed since.". Strongest con: who doesn't compare the numbers may think that "Send" did nothing.
    2. Where what is left is under the thresholds, "Send" sends it even if one number has grown, as any Outgoing Sync would (11 to change shown, now 9 to change and 1 to delete). Alternative: hold it back. Strongest con: that one deletion wasn't in the numbers shown.
    3. The numbers approved are those the dialog shows at the click, which a sync may have brought up to date while it was open. Alternative: those it opened with. Strongest con: numbers that change right before the click are approved unread.
    4. The new numbers are the answer of the "Send" call, no error, as a pause is no failure. Alternative: an error beside `CalendarNotPaused`. Strongest con: a caller has to look at the answer to see that nothing was sent.
  - **Where the changed rules apply:** the approval: the Sender's question (`check`), which alone gets the numbers; the count after the Incoming Sync and the one after a failed sync get none, so a pause is never ended by an approval already used. What an import deleted: the one query, `changes_to_server`; for a Backup restore 11 adds it (comment there). ADR 0019, the spec (US-98, "Core application interface", "Sync engine"), the layout plan and 203 say both.
  - **Builds on:** 201, decisions 1 (as reviewed), 4 and 5; 203, decision 3; all accepted by the user.
  - **Near misses:** none seen.
  - **New terms, code only:** `ChangesToServer` (named by the user), with `changes_to_server` for the functions that count them; `within`, whether the changes are no more than those approved; `held_back_in`, what the guard holds back of a Calendar as its last sync found. `approved` of `SyncStart` now holds the numbers.
  - **Layout plan, changed:** 201's line.
  - **Conformance Breaches:** none
  - Switched-off tests: none. Follow-up tickets: none; comments on 11 and 203.
- 2027-01-01: Review of 908aeed..99208da (the three boxes decided 2027-01-01), in the run of part B, 192 to 18. Standards and spec were read by the reviewer itself, without sub-agents, as the diff is small.
  - **Fixed:**
    - Where the user chose Quit while "Send" ran, and the numbers had grown, the dialog opened again over "Working…" or the quit dialog. It now opens only where nothing at all is open (`isOpen` of the Window Dialogs). Test added.
    - The answer of "Send" was read from the Sync Status after its sync had ended, so what a sync right after it held back could be returned as what "Send" held back, though "Send" had sent. It is now what its own sync held back, and `held_back_in` is gone. Test added. The layout plan's 201 line says it.
    - Two comments in the window's code ran far past the line width, and one of them was made exact ("`null` otherwise").
  - **Checked, nothing found:** nothing can be sent beyond the numbers approved because of a change made meanwhile. The guard's count and the reading of what to send, contents included, happen in one hold of the Local Store (`send`, `core/src/sync/caldav/sender.rs`), after the Incoming Sync that may go before it; the requests send only what was read then. What an import changed is sent uncounted and beside the numbers, as decided.
  - **In the real window** (FreeCal Dev on Xvfb, Radicale paused for a moment so that a change came in between): "Send" at 12 closed the dialog, nothing was sent, and the dialog opened again with 13; "Send" there sent all. The second dialog has the same place, title and text as the first; only the number differs.
  - **Decisions, for review:**
    1. Dialog opens again without a reason: the behaviour stays, a sentence is proposed. The window does show that the changes still wait, but not that "Send" sent nothing, which "No failure is silent" (ADR 0021) asks for. Proposed, as a first line of the dialog only where it opens again: "Nothing was sent, as there are more changes now than you were shown." Alternative: no sentence, as built. Strongest con of the sentence: one more text for a rare case. Strongest con of leaving it: it looks as if the click on "Send" had been missed.
    2. Under the thresholds "Send" sends though a number has grown: stays as built. It departs from the words of this ticket ("then nothing is sent"), and the spec and ADR 0019 already say it ("unless it is past the thresholds and …") under "decided 2027-01-01", which the user hasn't decided in that point. Holding it back would only delay it: the Calendar would no longer be paused, and the next Outgoing Sync, which the same sync asks for, would send it unasked (box 4). Alternative: hold back and stay Paused under the thresholds, against box 4. Strongest con of leaving it: a deletion that no number showed is sent by a click on "Send".
    3. The numbers approved are those shown at the click: stays as built, as the ticket says "the numbers the user was shown". Alternative: those the dialog opened with. Strongest con: numbers that change right before the click are approved unread.
    4. The new numbers are the answer, no error: stays as built, now exact by the fix above. Alternative: an error beside `CalendarNotPaused`. Strongest con: a caller has to look at the answer to see that nothing was sent.
  - **Declined:** a type for a Calendar synced with what was held back of it, a pair now in two private functions. Strongest con: a pair says less than named fields.
  - **New terms, code only:** `changes_to_server` and `within` of the build; `held_back_in` is gone. None new.
  - Stop: none. Near misses: none; no later ticket of the part builds on these decisions.
  - **Conformance Breaches:** none
  - Switched-off tests: none. Follow-up tickets: none.
- 2027-01-02, the user, on the last review's decisions:
  - On decision 1: the line is added where the dialog opens again, and only there (the new box). Strongest con, accepted: one more text for a rare case.
  - On decision 2: kept. Under the thresholds "Send" sends though a number has grown, as ADR 0019 and the spec say. Strongest con, accepted: a deletion the user wasn't shown can go out.
  - On decision 3: kept. The numbers approved are those shown at the click. Strongest con, accepted: they may have changed right before it.
  - On decision 4 and the names used only in the code: kept as listed.
- 2027-01-02 (third build, for the one box opened again, in the run of part B, 192 to 18): Started from commit c377203.
  - **Built:** the dialog of a paused Calendar (`src/lib/PausedDialog.svelte`) begins with the agreed line where it opens again after a "Send" that sent nothing. The Window Dialogs (`src/lib/windowDialogs.svelte.ts`) keep with the open dialog whether that is so; opened by the pause mark it never has the line, also right after the dialog that had it was cancelled. Tests of both in `src/App.sync.test.ts`, with the dialog's other tests. Not looked at in the real window: it is one more paragraph in a dialog the last review saw there.
  - **Spec:** its paragraph on the Mass-Change Guard quotes the line.
  - **Date of "unless it is past the thresholds":** ADR 0019's 2027-01-01 did cover the clause, as the sentences share one date; it now gives 2027-01-02 for that point. The spec has the clause without a date, so nothing was to correct there.
  - **Decisions, for review:**
    1. The line stays as long as that dialog is open, also where a sync or an Undo meanwhile lowers the numbers it shows. Alternative: it goes once the numbers are no longer above those approved. Strongest con: the line can then say "more changes now" above numbers that are no longer more.
  - **Builds on:** 201, last review's decisions 1, 2 and 4, all accepted by the user.
  - **New terms, code only:** `nothingSent` (new term): whether the dialog opens again after a "Send" that sent nothing.
  - **Layout plan:** unchanged, as no module, type or seam it names changed.
  - **Conformance Breaches:** none
  - Switched-off tests: none.
- 2027-01-02: Review of c377203..ef5c20b (the one box opened again), in the run of part B, 192 to 18. Standards and spec were read by the reviewer itself, without sub-agents, as the diff is small.
  - **Fixed:** the Window Dialogs opened the paused dialog through two methods of the same name, one only passing "no line" to the other. It is one now (`reviewPaused`). Nothing changes for the user.
  - **Checked by reading the code, nothing found:**
    - Two paused Calendars: whether the line shows is kept with the open dialog, which names its Calendar, so it can't show for the other one. Where the other Calendar's dialog is open when "Send" ends, that one stays, without the line.
    - The quit dialog, opened by the tray's Quit over the dialog with the line, leaves that one as it is below.
  - **Decisions, for review:**
    1. The build's decision 1, the line stays while the dialog is open: kept. Only a sync can lower the numbers meanwhile, as the window takes no Undo while a dialog is open (the build's "or an Undo" was wrong). Alternative: the line goes once neither number is above those approved. Strongest con of keeping it: "more changes now" can then stand above numbers that are no longer more.
    2. The agreed text can be untrue as soon as the dialog opens again: "Send" is held back where one of the two numbers has grown, also where the other fell by more. The dialog's own test has such a case: 30 changed and 120 deleted were shown, then 121 deleted, so 121 in all after 150, under "there are more changes now". The text stays, as the user set it. Proposed: "Nothing was sent, as the changes are no longer those you were shown.", which is true there and in decision 1's case too. Strongest con of the proposal: it no longer says that there are more, the usual case. Strongest con of leaving it: a false sentence in a rare case, in a dialog about numbers.
  - **Declined:** saying "Nothing was sent" also where the dialog doesn't open again, as something else is open by then (another dialog, this Calendar's own opened by the pause mark, the quit dialog). The box gives the line only to the dialog that opens again. Strongest con: there only the pause mark, still showing, tells that "Send" sent nothing.
  - **New terms, code only:** `nothingSent` (new term), as the build lists it. None added.
  - Stop: none. Near misses: none; both decisions are one text or one condition in the window.
  - **Conformance Breaches:** none
  - Switched-off tests: none. Follow-up tickets: none. The code commits since eab6e3d need no more simplifying, so the release document's table says `ef5c20b`.
- 2027-01-02, the user, on the decisions of the last review (of `ef5c20b`): the line is now "Nothing was sent, as the numbers have changed.", as the first wording was untrue where one number had grown and the other fallen by more, or where a sync lowered them while the dialog is open. So the line stays while the dialog is open. Strongest con, accepted: it no longer says that a number has grown. Changed in the box, the spec, the text and its test by the run's coordinator.
