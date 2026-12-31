# 326: Rectified Versions for broken server shapes

**Idea:** Where a server holds a form FreeCal can't keep as it is, the server's form is stored as it came, as Entry Versions without a Version Span carrying only the server's Current-Version Mark (as a Server Event Merge stores the server's version, ADR 0019), and a **Rectified Version** (new term, glossary) becomes the user's current version: the user's form of a server version FreeCal can't keep as it is. The user's current Entry Versions then never hold the broken form, and the Store Check can say so.

**Where it came from:** the grilling of ticket 297 of `.scratch/freecal` (with the user, 2026-12-22), Q3 and Q4. Rejected for v1: no server is known to produce such shapes, and ADR 0022 already handles the one known (Exceptions beside an Event that doesn't repeat) without it.

**The form it needs** (from the grilling):

- `rectify` is a pure, deterministic function of the server's version. The server's side is read through it everywhere: what to send is where the user's current version differs from `rectify(server's version)`, not from the server's version itself (ADR 0019 derives what to send, so without this the rectification is sent at once, a write only to repair that ADR 0022 rejects); the Unsent Mark the same; an Incoming Sync compares `rectify(fetched)`, the user's current version and `rectify(server's version)`, or a rectified Field Group (the times, for a rule added) is a false Conflict against any server change. Intent stays derived.
- The server's form changes only with a change by the user, which sends the user's version.
- An Event's History leaves out a version that only rectifies, as it leaves out one that only changes a recurrence ID's form (ADR 0022).

**Cases it could take:**

- Exceptions beside an Event that doesn't repeat: the user's design rectifies into a Recurring Event that repeats once, so the case becomes an Exception that names no Occurrence (ADR 0022) and the Event Entries keep their UIDs and kinds. Cons from the grilling: the window shows a single Event as repeating and asks the scope question for a series of one, unless a rule that repeats once is special; after the first change the server holds a series of one with Exceptions that name no Occurrence, which other clients may read worse than single Events; an Exception whose recurrence ID is the start becomes that Occurrence's Exception and hides the Event's own content. The split of ADR 0022 instead gives new UIDs, so the two forms would be different Event Entries.
- Two UIDs in one CalDAV resource (reported today, ADR 0013): needs a Server Object holding several UIDs, and the repair on the server is a rewrite and a create, which can't be atomic.

**Strongest con:** a later change of `rectify` makes every rectified Event differ at once and be sent; the Mass-Change Guard catches it only by pausing the Calendar. `rectify` would need a version, or a change of it a migration of its own.

**Condition:** a server that produces such a shape, found in a bug report or a tester's Log.

**Questions for the triage:** Which shapes, each with its `rectify`? Is a rule that repeats once shown as a single Event? How is a change of `rectify` rolled out?

**Status:** needs-triage

**Effort:** M

**Version:** unassigned

**Blocked by:** none
