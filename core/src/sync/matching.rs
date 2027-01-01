//! Which Event Entry an incoming Exception is (ADR 0019): a server names an
//! Exception only by its recurrence ID, FreeCal by its Event Entry, so an
//! Incoming Sync looks for it among those of the Calendar and UID. Pure: it
//! reads and writes nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::comparison::EntryVersionContent;
use crate::event::{EventFields, EventSchedule, RecurrenceId, rule};
use crate::store::EventEntryId;

/// (new term, code only) An Entry Version of one side, by its Event Entry.
pub(super) type Stored<'a> = (EventEntryId, &'a EntryVersionContent);

/// (new term, code only) The Event Entry each incoming Exception of one UID
/// is, by its recurrence ID; none for one that is a new Event Entry. No Event
/// Entry is there twice. `marked` are the UID's Entry Versions with the
/// server's Current-Version Mark and `current` the user's current ones, each
/// with the Event that isn't an Exception where that side has one; `incoming`
/// is what the server holds now, one for each Occurrence, in the one form of
/// its recurrence IDs (ADR 0022). Of ADR 0019's steps, the first that applies:
///
/// 1. the user's current Exception of the Occurrence with the incoming content;
/// 2. the one whose version in `marked` names the Occurrence, deleted or not;
/// 3. the user's current Exception of the Occurrence;
/// 4. a new Event Entry.
///
/// Both sides' recurrence IDs are compared in the form `incoming` gives them.
/// Each step is asked for every incoming Exception before the next, so that
/// the order they come in decides nothing.
pub(crate) fn match_exceptions(
    marked: &[Stored],
    current: &[Stored],
    incoming: &[EntryVersionContent],
) -> BTreeMap<RecurrenceId, EventEntryId> {
    let schedule = not_exception(incoming).map(|fields| &fields.schedule);
    let marked = by_occurrence(marked, schedule);
    let current = by_occurrence(current, schedule);
    let mut matched = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for (side, only_equal) in [(&current, true), (&marked, false), (&current, false)] {
        for content in incoming {
            let Some(occurrence) = &content.fields.recurrence_id else {
                continue;
            };
            if matched.contains_key(occurrence) {
                continue;
            }
            let found =
                (side.get(occurrence).into_iter().flatten()).find(|(event_entry, stored)| {
                    !taken.contains(event_entry)
                        && (!only_equal || holds(stored, occurrence, content))
                });
            if let Some(&(event_entry, _)) = found {
                taken.insert(event_entry);
                matched.insert(occurrence.clone(), event_entry);
            }
        }
    }
    matched
}

/// (new term, code only) Whether `stored`, an Exception of `occurrence`, has
/// the content `incoming` once its recurrence ID has the incoming form.
fn holds(
    stored: &EntryVersionContent,
    occurrence: &RecurrenceId,
    incoming: &EntryVersionContent,
) -> bool {
    let mut stored = stored.clone();
    stored.fields.recurrence_id = Some(occurrence.clone());
    stored.canonical() == incoming.canonical()
}

/// (new term, code only) The fields of the Event among `contents`, those of
/// one UID, that isn't an Exception.
fn not_exception<'a>(
    contents: impl IntoIterator<Item = &'a EntryVersionContent>,
) -> Option<&'a EventFields> {
    (contents.into_iter())
        .map(|content| &content.fields)
        .find(|fields| fields.recurrence_id.is_none())
}

/// (new term, code only) The Exceptions of `side`, one side's Entry Versions
/// of a UID, by the Occurrence each names in the form `schedule` gives it,
/// that of the incoming Event that isn't an Exception. Where several name one,
/// as two on one day once the server made the Recurring Event all-day, those
/// that named an Occurrence of `side`'s own rule go first, then the older
/// Event Entry. A cancelled Occurrence is none, as for the Occurrence Kind.
pub(super) fn by_occurrence<'a>(
    side: &[Stored<'a>],
    schedule: Option<&EventSchedule>,
) -> BTreeMap<RecurrenceId, Vec<Stored<'a>>> {
    let exceptions: Vec<(&RecurrenceId, Stored)> = (side.iter())
        .filter_map(|&(event_entry, content)| {
            Some((
                content.fields.recurrence_id.as_ref()?,
                (event_entry, content),
            ))
        })
        .collect();
    let ids: Vec<&RecurrenceId> = exceptions.iter().map(|(id, _)| *id).collect();
    let conforming = RecurrenceId::conforming_among(&ids, schedule);
    let recurring = not_exception(side.iter().map(|(_, content)| *content))
        .filter(|fields| fields.rule().is_some());
    let of_the_rule = (recurring.map(|recurring| {
        let originals = ids.iter().map(|id| id.original_start(recurring.times()));
        rule::occurrences_at(recurring, originals)
    }))
    .unwrap_or_default();
    let named_one = |id: &RecurrenceId| {
        recurring.is_some_and(|recurring| {
            of_the_rule.contains_key(&id.original_start(recurring.times()))
        })
    };
    let mut by_occurrence: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (id, event) in exceptions {
        (by_occurrence.entry(conforming(id)).or_default()).push((!named_one(id), event));
    }
    (by_occurrence.into_iter())
        .map(|(occurrence, mut events)| {
            events.sort_by_key(|(named_none, (event_entry, _))| (*named_none, *event_entry));
            let events = events.into_iter().map(|(_, event)| event).collect();
            (occurrence, events)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::event::EventTimes;

    fn rid(text: &str) -> RecurrenceId {
        RecurrenceId::read(text).expect("a recurrence ID")
    }

    const MONDAY: &str = "2026-10-12T08:00:00[UTC]";
    const TUESDAY: &str = "2026-10-13T08:00:00[UTC]";

    fn content(
        title: &str,
        schedule: EventSchedule,
        recurrence_id: Option<&str>,
    ) -> EntryVersionContent {
        EntryVersionContent::of_fields(EventFields {
            title: title.to_owned(),
            schedule,
            location: String::new(),
            description: String::new(),
            description_html: false,
            zone_pinned: false,
            recurrence_id: recurrence_id.map(rid),
        })
    }

    /// An Exception of the Occurrence `recurrence_id`.
    fn exception(title: &str, recurrence_id: &str) -> EntryVersionContent {
        let times = EventTimes::timed_in("2026-10-12T14:00:00", "2026-10-12T15:00:00", "UTC");
        content(title, EventSchedule::once(times), Some(recurrence_id))
    }

    /// A Recurring Event every day from 1 October 2026, at the wall time
    /// `hour` in `zone`.
    fn daily(hour: u32, zone: &str) -> EntryVersionContent {
        let times = EventTimes::timed_in(
            &format!("2026-10-01T{hour:02}:00:00"),
            &format!("2026-10-01T{:02}:00:00", hour + 1),
            zone,
        );
        let schedule = EventSchedule::repeating(times, "FREQ=DAILY".to_owned()).unwrap();
        content("Daily", schedule, None)
    }

    fn daily_all_day() -> EntryVersionContent {
        let start = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let end = start.succ_opt().unwrap();
        let times = EventTimes::AllDay { start, end };
        let schedule = EventSchedule::repeating(times, "FREQ=DAILY".to_owned()).unwrap();
        content("Daily", schedule, None)
    }

    type Side = Vec<(EventEntryId, EntryVersionContent)>;

    /// One side: the Recurring Event `recurring`, the Event Entry 1, and
    /// Exceptions by their Event Entries.
    fn side(
        recurring: EntryVersionContent,
        exceptions: impl IntoIterator<Item = (i64, EntryVersionContent)>,
    ) -> Side {
        (std::iter::once((1, recurring)).chain(exceptions))
            .map(|(event_entry, content)| (EventEntryId(event_entry), content))
            .collect()
    }

    /// A side in UTC at 8, whose Occurrences [`MONDAY`] and [`TUESDAY`] name.
    fn utc(exceptions: impl IntoIterator<Item = (i64, EntryVersionContent)>) -> Side {
        side(daily(8, "UTC"), exceptions)
    }

    /// What is matched of `incoming` beside the Recurring Event `recurring`,
    /// by recurrence ID. Asked in both orders of every list, as none decides.
    fn matched_beside(
        recurring: EntryVersionContent,
        mut marked: Side,
        mut current: Side,
        incoming: impl IntoIterator<Item = EntryVersionContent>,
    ) -> Vec<(String, i64)> {
        let mut incoming: Vec<_> = std::iter::once(recurring).chain(incoming).collect();
        let asked = |marked: &Side, current: &Side, incoming: &[_]| {
            let [marked, current] = [marked, current]
                .map(|side| (side.iter().map(|(id, content)| (*id, content))).collect::<Vec<_>>());
            match_exceptions(&marked, &current, incoming)
        };
        let matched = asked(&marked, &current, &incoming);
        marked.reverse();
        current.reverse();
        incoming.reverse();
        assert_eq!(matched, asked(&marked, &current, &incoming));
        (matched.into_iter())
            .map(|(occurrence, event_entry)| (occurrence.to_text(), event_entry.0))
            .collect()
    }

    fn matched(
        marked: Side,
        current: Side,
        incoming: impl IntoIterator<Item = EntryVersionContent>,
    ) -> Vec<(String, i64)> {
        matched_beside(daily(8, "UTC"), marked, current, incoming)
    }

    fn is(recurrence_id: &str, event_entry: i64) -> Vec<(String, i64)> {
        vec![(recurrence_id.to_owned(), event_entry)]
    }

    #[test]
    fn step_1_the_users_exception_with_the_incoming_content() {
        let current = utc([(2, exception("Same", MONDAY))]);

        assert_eq!(
            matched(utc([]), current, [exception("Same", MONDAY)]),
            is(MONDAY, 2)
        );
    }

    /// Deleted here and changed on the server: one Event Entry.
    #[test]
    fn step_2_the_exception_with_the_servers_mark_also_when_deleted_here() {
        let marked = utc([(2, exception("Before", MONDAY))]);

        assert_eq!(
            matched(marked, utc([]), [exception("Changed", MONDAY)]),
            is(MONDAY, 2)
        );
    }

    #[test]
    fn step_3_the_users_exception_with_other_content() {
        let current = utc([(2, exception("Mine", MONDAY))]);

        assert_eq!(
            matched(utc([]), current, [exception("Theirs", MONDAY)]),
            is(MONDAY, 2)
        );
    }

    /// With none of its Occurrence, or none at all, as where both sides
    /// deleted it and the server has it again.
    #[test]
    fn step_4_a_new_event_entry() {
        let other = || utc([(2, exception("Other", TUESDAY))]);

        assert_eq!(matched(other(), other(), [exception("New", MONDAY)]), []);
        assert_eq!(matched(utc([]), utc([]), [exception("Back", MONDAY)]), []);
        assert_eq!(matched(vec![], vec![], [exception("New", MONDAY)]), []);
    }

    /// Steps 1 and 2, and 2 and 3: an Exception deleted and made again here.
    /// Unchanged or changed on the server it is the first, and equal to the
    /// second, as after a send whose answer was lost, the second.
    #[test]
    fn deleted_and_made_again_here() {
        let marked = || utc([(2, exception("First", MONDAY))]);
        let current = || utc([(3, exception("Second", MONDAY))]);

        for (incoming, event_entry) in [("First", 2), ("Changed", 2), ("Second", 3)] {
            assert_eq!(
                matched(marked(), current(), [exception(incoming, MONDAY)]),
                is(MONDAY, event_entry),
                "{incoming}"
            );
        }
    }

    /// Steps 1 and 3: of two of the user's that take one date, the one with
    /// the incoming content, though the other goes first.
    #[test]
    fn of_the_users_two_on_one_day_the_one_with_the_incoming_content() {
        let late = "2026-10-12T20:00:00[UTC]";
        let date = "2026-10-12";
        let current = || {
            utc([
                (2, exception("Early", MONDAY)),
                (3, exception("Late", late)),
            ])
        };
        let matched = |title| {
            matched_beside(
                daily_all_day(),
                utc([]),
                current(),
                [exception(title, date)],
            )
        };

        assert_eq!(matched("Late"), is(date, 3));
        assert_eq!(matched("Other"), is(date, 2));
    }

    /// An Event Entry whose two versions name different Occurrences is
    /// matched once: by the earlier step, whichever Occurrence comes first.
    #[test]
    fn no_event_entry_is_matched_twice() {
        let marked = || utc([(2, exception("Before", MONDAY))]);
        let current = || utc([(2, exception("Moved", TUESDAY))]);

        // Steps 1 and 2.
        assert_eq!(
            matched(
                marked(),
                current(),
                [exception("Before", MONDAY), exception("Moved", TUESDAY)]
            ),
            is(TUESDAY, 2)
        );
        // Steps 2 and 3.
        assert_eq!(
            matched(
                marked(),
                current(),
                [exception("Before", MONDAY), exception("Other", TUESDAY)]
            ),
            is(MONDAY, 2)
        );
    }

    /// The server changed the zone: the same Occurrence under another
    /// recurrence ID, on either side, equal content too.
    #[test]
    fn a_changed_zone_compares_the_recurrence_ids_in_its_form() {
        let in_berlin = "2026-10-12T10:00:00[Europe/Berlin]";
        let mine = || utc([(2, exception("Mine", MONDAY))]);
        let marked = || utc([(3, exception("First", MONDAY))]);
        let matched = |marked, current, title| {
            matched_beside(
                daily(10, "Europe/Berlin"),
                marked,
                current,
                [exception(title, in_berlin)],
            )
        };

        assert_eq!(matched(mine(), mine(), "Changed"), is(in_berlin, 2));
        assert_eq!(matched(utc([]), mine(), "Changed"), is(in_berlin, 2));
        assert_eq!(matched(marked(), mine(), "Mine"), is(in_berlin, 2));
        assert_eq!(matched(marked(), mine(), "Changed"), is(in_berlin, 3));
    }

    /// The server made the series all-day, with two Exceptions on one day:
    /// the one that named an Occurrence of the rule goes first, though its
    /// Event Entry is newer, and of two alike the older Event Entry.
    #[test]
    fn two_exceptions_on_one_day_of_a_series_made_all_day() {
        let date = "2026-10-12";
        let no_occurrence = "2026-10-12T07:00:00[UTC]";
        let nor_this = "2026-10-12T06:00:00[UTC]";
        let matched = |exceptions: [(i64, EntryVersionContent); 2]| {
            let [marked, current] = [exceptions.clone(), exceptions].map(utc);
            matched_beside(
                daily_all_day(),
                marked,
                current,
                [exception("Changed", date)],
            )
        };

        assert_eq!(
            matched([
                (2, exception("None", no_occurrence)),
                (3, exception("Of the rule", MONDAY))
            ]),
            is(date, 3)
        );
        assert_eq!(
            matched([
                (2, exception("None", no_occurrence)),
                (3, exception("None either", nor_this))
            ]),
            is(date, 2)
        );
    }
}
