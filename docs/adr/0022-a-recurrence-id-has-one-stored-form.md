# A recurrence ID has one stored form and is compared as text

RFC 5545 (3.8.4.4) asks that a recurrence ID be a date beside an all-day start and a time without a zone beside a floating one, and only there. It doesn't ask for the start's time zone: `2026-10-12T10:00:00[Europe/Berlin]`, `2026-10-12T08:00:00[UTC]` and `2026-10-12T04:00:00[America/New_York]` name one Occurrence. ADR 0012 stored each as it came and compared them by Occurrence, in Rust, against the Recurring Event. Every comparison then needed a Recurring Event, sides of the Event Comparison without one needed another's, and the unique index on the current Event Versions let two spellings of one Occurrence pass.

**One form.** FreeCal puts a recurrence ID into its one form when it comes in, from a file, a server or the window, and stores only that:

- With its Recurring Event: a date beside an all-day start, otherwise the wall time in that start's time zone, with the zone. A time in another zone names the Occurrence the rule gives that starts at its instant, and takes that Occurrence's original start, also where it lies in the hour skipped when the clocks go forward; where two start at that instant, the one whose own wall time is the instant's; where none does, it is converted by its instant. A date beside a timed start means the Occurrence on that date, and a time without a zone is taken in the start's zone.
- Without it: a time with a zone in UTC; a date or a time without a zone as it came.

An Exception whose recurrence ID names no Occurrence its Recurring Event's rule gives, as after another client changed the rule, is still that Recurring Event's and takes its form.

**Compared as text.** Two recurrence IDs of one UID in a Calendar name the same Occurrence when their texts are equal, in SQL as in Rust. The unique index refuses a second current Exception of one Occurrence.

**A change of a Recurring Event's timing keeps what still fits.** Where the user changes a Recurring Event's start, time zone or repeat rule, each Exception and Excluded Date keeps its original start, put into the changed Event's form as an incoming one is, and keeps its Occurrence only where the changed rule gives one with that start. Nothing is moved by days or hours: a move by the first Occurrence's shift names the wrong Occurrence where months differ in length. So a change of the time, even by minutes, ends every Exception's Occurrence and brings every cancelled one back, as in Google Calendar. The scope question says how many, and the user chooses whether Exceptions with values of their own are removed or kept as single Events (tickets 258 to 260). The day of a whole series changes only from its first Occurrence, as in Google Calendar, so the series moves by a time of day or to where the user put its first Occurrence, and no Occurrence has to be paired across months of different length. An Exception changed for all events gives the series its values and is removed where its Occurrence goes.

**A UID is replaced as a whole when its Event that isn't an Exception arrives or goes.** A Server Object holds all of its UID (RFC 4791, 4.1), so an Incoming Sync replaces the whole UID already. An import that updates existing Events does the same: an imported Event that isn't an Exception replaces everything with its UID, Exceptions stored without it too, and the import's result says how many changed Occurrences were removed. An Exception imported alone adds or replaces its own Occurrence only. A change of a Recurring Event against one of its Exceptions is a Conflict of the whole UID (ADR 0019, ADR 0020), so no comparison mixes two states. So a stored recurrence ID isn't converted when a Recurring Event arrives.

**A UID whose Event doesn't repeat has no Exceptions.** RFC 5545 gives an Exception only to a Recurring Event, and RFC 4791 allows one without it only where that Event is absent. An imported file that has such Exceptions beside an Event that doesn't repeat gives each a single Event of its own, with no recurrence ID and a UID derived from its UID and recurrence ID, so that importing the file again finds it. An Incoming Sync makes such a resource an Ignored Resource (ADR 0019), as FreeCal never writes to a server to repair one: storing the server's version would put the broken form in the Local Store. Where the user stops an Event repeating, its Exceptions whose Occurrence goes are removed or kept as single Events with new UIDs, as the user chooses (ticket 258). So no stored recurrence ID is ever converted after it came in.

**Excluded dates are part of the Event Schedule.** They are wall times, or dates for an all-day Event, without a zone: they lie in their Recurring Event's own row and can't exist without it, so the zone is always its start's. An Exception's recurrence ID names its zone because its row can exist alone, where no zone means a floating time. The repeat rule gets a recurrence ID's wall time only through a function that takes the Recurring Event's times, so no code uses one of another zone as if it were the start's.

**What holds it.** The unique index holds one Exception per Occurrence. That each recurrence ID has the form its UID's Event asks for spans two rows, which no type and no `CHECK` can hold, and a trigger would need time zone rules and would refuse the steps within one Snapshot; the Store Check asks it (ADR 0018), in the tests and, in debug builds, after every Database Transaction that writes the Calendar History.

## Considered Options

- **Stored as obtained, compared by Occurrence** (ADR 0012): keeps the spelling, and a conversion made with outdated time zone rules corrects itself with new ones. But SQL can't compare, and comparing without a Recurring Event needed rules of its own (ticket 246). Its reasons against a stored form were the tables that had to change with the Event Rows (Unsent Changes, the Server Objects' Combined Event Keys, the Change Journal), which the redesign removes.
- **Every recurrence ID in UTC**: can't express a date or a floating time, and new time zone rules move a 10:00 Occurrence away from its stored instant (ADR 0007).
- **Exceptions without their Recurring Event in the zone they came in**, an incoming one taking the recurrence ID of a stored one at the same instant: follows ADR 0007 without exception, but every path that stores one needs that step, and no index can hold it.
- **Exceptions and Excluded Dates moved with the Recurring Event**: by its first Occurrence's shift, as before, names Occurrences the moved rule doesn't give (ticket 253); by their number in the series follows a move, but pairs the wrong ones after a change of rule, so two rules would be needed.
- **Excluded dates with their zone, as recurrence IDs**: one written form, but the zone is repeated in every entry and a wrong one could be stored.
- **Stored Exceptions joined to an imported Recurring Event that lacks them** (ticket 88): keeps an Occurrence an older file doesn't have, but two stored ones can turn out to be one Occurrence, and an import then follows another rule than a sync.

## Consequences

- The spelling a file or a server used is lost, and FreeCal sends its own form back, which RFC 5545 allows. An Incoming Sync compares the server's recurrence IDs in the one form too, so a spelling alone is no change.
- A conversion made with outdated time zone rules stays. The Occurrence then shows beside its Exception until the server or a file sends it again. It takes a recurrence ID in another zone and a rule change for that date.
- Two Exceptions without their Recurring Event that name one Occurrence, one converted to UTC before a change of the time zone rules and one after, both show.
- An import of an older file can remove a changed Occurrence the file doesn't have. It happens only where the user chose to update existing Events, the result says so, and an Undo brings it back.
- A small change of a Recurring Event's time ends the link of its Exceptions to it and brings its cancelled Occurrences back; the scope question says so first.
- The Occurrence of an hourly rule in the skipped hour can't be named in UTC: the instant names the Occurrence an hour later.
- A user's change to an Exception against the server's change of the Recurring Event's time zone is a Conflict.
- A server resource with an Event that doesn't repeat and Exceptions beside it doesn't show in FreeCal; as for every Ignored Resource, a Log line says so (ADR 0021).
- ADR 0007's rule that UTC is never the truth has one exception: the recurrence ID of an Exception without its Recurring Event.
