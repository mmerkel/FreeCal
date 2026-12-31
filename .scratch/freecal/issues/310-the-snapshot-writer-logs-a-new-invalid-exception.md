# 310: The Snapshot Writer logs a new invalid Exception

**What to build:** From the Undo and Divergence decisions (2026-12-25, `.scratch/freecal/later/undo-and-conflicts-decisions.md`), after 308. No Divergence, Undo, merge, choice in the dialog or import leaves an Exception that names no Occurrence of its Recurring Event, unless it named none already; 308 holds that by construction. The Snapshot Writer writes a Log line where it happens anyway (ADR 0022, as amended 2026-12-25).

- **Where:** for each UID whose written state FreeCal computed (an edit, a merge, an Undo, a Save in the Field Group Comparison), not a Server Version taken in as it is, which may hold one legitimately.
- **What:** an Exception that names no Occurrence of the new Repeat Rule (`Loaded::kind_of_exception` giving single, `core/src/event/mod.rs`; `Loaded::names_no_occurrence` before ticket 321) but named one before writes a Log line; nothing else happens. Such an Exception still shows, as a single Event (ADR 0022), so the Log line is enough under ADR 0021. No second check in the merge.
- **Cost:** a walk of the rule per written Recurring Event with Exceptions; measured on a Recurring Event with many Exceptions and named in the ticket comment.

Spec: "Untrusted content", "Calendar History". ADRs 0021, 0022, 0024 ("No invalid Exception is made"). Layout: "The store of Entry Versions: `SnapshotWriter`".

**Blocked by:** 309

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.3

- [ ] A computed write that leaves an Exception naming no Occurrence, which named one before, writes one Log line (a test that bypasses the merge, through the Snapshot Writer)
- [ ] A Server Version taken in as it is, holding such an Exception, writes none; nor an Exception that named none already
- [ ] The cost measured and named in the ticket comment

## Comments
