# 274: A benchmark of the grid's read

**What to build:** A benchmark that times the window's read of a range (`Core::occurrences`, `core/src/lib.rs:828`) on a large Calendar, run today and again after 275, so that 223 decides with numbers whether the read needs an index, an R\*Tree or rereading only what a change named. Decided with the user on 2026-12-13, from the discussion of 185 (`.scratch/freecal-v1/drop-without-roots.md`): the window keeps full reads, and they are measured.

- **The data:** a generated iCalendar file of about 20,000 Events over 5 years, about a tenth Recurring Events with some Exceptions, imported through the core as a user would. Importing keeps the benchmark independent of the schema, so the same program runs before and after 270, 272 and 275.
- **A history behind it** (decided 2026-12-13, review of the design): after the import, edits and Undos through the core give the Events about ten Event Versions each on average, some many more, so that the read meets old versions as a Local Store in use after 90 days does. An empty history would hide what the Version Spans cost.
- **The runs:** the read of a week around today and of a week 3 years back, and the read of the week around today right after an edit in it (the read the window makes after every change), each the median of repeated runs in a release build; the import's and the history's time too.
- **Run only when asked:** an ignored test (`cargo test -p freecal-core --release -- --ignored grid_read`), which prints its numbers; the checks don't run it.
- **The numbers** today's, with the commit and the machine, go into a comment in 223.

Spec: "Local Store". ADR 0023 (the two Current-Version Marks). Layout: "By phase", P2, 274.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

- [ ] The data has a history of about ten Event Versions per Event before anything is timed
- [ ] The benchmark runs only when asked and prints the times of the two reads, of the read after an edit, and of the import
- [ ] Today's numbers in a comment in 223
