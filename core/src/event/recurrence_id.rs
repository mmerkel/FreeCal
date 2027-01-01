//! Recurrence IDs in their one stored form (ADR 0022). A recurrence ID is
//! put into it when it comes in, from a file, a server or the window
//! ([`RecurrenceId::conforming_to`]), so two of one UID in a Calendar name
//! the same Occurrence when their texts are equal, in SQL as in Rust.
//! A recurrence ID always names the original start of an Occurrence: text
//! that doesn't read is refused where it comes in (ticket 215).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{NaiveDateTime, NaiveTime};
use chrono_tz::Tz;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::EventSchedule;
use super::times::{WALL_TIME, instant, wall_text};
use crate::ical::read::Time;
use crate::{CoreError, EventTimes, Result};

/// A recurrence ID in its one form (ADR 0022): with the Event of its UID
/// that isn't an Exception, a date beside an all-day start, otherwise the
/// wall time in that start's zone, with the zone; without it, a time with a
/// zone in UTC, and a date or a time without a zone as it came. Its text
/// follows from the original start it holds, so it is equal and ordered by
/// that text, as SQL compares the stored one; none, the Event that isn't an
/// Exception, comes first in an `Option`'s order. The form isn't in the
/// type: which one is right depends on another row, so the Store Check asks
/// it (ADR 0022, `store/check.rs`).
///
/// The window gets it as its text, branded in TypeScript so that the window
/// can't make one; the core reads it back untrusted, as the Local Store's
/// ([`Self::read`]), and refuses one that doesn't read when it is
/// deserialized, as it refuses an [`crate::OccurrenceIdentity`] with one.
#[derive(Debug, Clone)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(type = "string & { readonly __brand: \"RecurrenceId\" }")
)]
pub struct RecurrenceId {
    /// The original start of the Occurrence it names.
    original: Time,
    /// Its text, made once from `original` by [`Self::new`], as it is
    /// compared often.
    text: String,
}

impl PartialEq for RecurrenceId {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text
    }
}

impl Eq for RecurrenceId {}

impl PartialOrd for RecurrenceId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RecurrenceId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.text.cmp(&other.text)
    }
}

impl Serialize for RecurrenceId {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

/// The window's recurrence ID, untrusted: read as the Local Store's is, so
/// one that doesn't read, or isn't in the text FreeCal writes, is refused
/// (ticket 221).
impl<'de> Deserialize<'de> for RecurrenceId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::read(&text)
            .ok_or_else(|| serde::de::Error::custom("a recurrence ID that doesn't read"))
    }
}

impl RecurrenceId {
    /// The recurrence ID naming `original`, as it is; the only maker, so
    /// that its text always follows from `original`.
    fn new(original: Time) -> Self {
        let text = match &original {
            Time::Date(date) => date.to_string(),
            Time::Wall(wall, None) => wall_text(*wall),
            Time::Wall(wall, Some(zone)) => format!("{}[{}]", wall_text(*wall), zone.name()),
        };
        Self { original, text }
    }

    /// The recurrence ID a stored field holds as `text`, untrusted; none
    /// when it doesn't read or isn't written as [`Self::to_text`] writes
    /// it, as a Local Store Malfunction, so that equal ones are equal in
    /// SQL.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let read = Self::new(original_of(text)?);
        (read.text == text).then_some(read)
    }

    /// The recurrence ID naming `original`, the original start of an
    /// Occurrence as a file or a server gives it, in its one form beside the
    /// Event that isn't an Exception with the Event Schedule `start`, if
    /// there is one ([`Self::conforming_to`]).
    pub(crate) fn of_original(original: Time, start: Option<&EventSchedule>) -> Self {
        Self::new(original).conforming_to(start)
    }

    /// The text the Local Store holds and the window gets:
    /// `2026-10-12`, `2026-10-12T03:00:00` or
    /// `2026-10-12T03:00:00[America/New_York]`.
    pub(crate) fn to_text(&self) -> String {
        self.text.clone()
    }

    /// The original start it names, as the iCalendar writer writes it.
    pub(crate) fn original(&self) -> &Time {
        &self.original
    }

    /// The recurrence ID in its one form beside the Event of its UID that
    /// isn't an Exception, with the Event Schedule `start`, or without one
    /// when `start` is none (ADR 0022). Beside a start, a date for an
    /// all-day one, otherwise the wall time in its zone, with the zone: a
    /// time in another zone names the Occurrence the rule gives that starts
    /// at its instant, or else is converted by its instant
    /// ([`EventSchedule::original_starts`], ticket 252), a time without a
    /// zone is taken in the start's zone, and a date means the Occurrence on
    /// that date. Without one, a time with a zone is converted to UTC, and a
    /// date or a time without a zone stays. One already in the form stays
    /// as it is. An Exception whose recurrence ID names no Occurrence of its
    /// Recurring Event's rule takes the form all the same.
    /// One of [`Self::conforming_among`].
    pub(crate) fn conforming_to(&self, start: Option<&EventSchedule>) -> Self {
        Self::conforming_among(&[self], start)(self)
    }

    /// Puts each of `ids` in its one form beside the Event that isn't an
    /// Exception with the Event Schedule `start`, or without one, as
    /// [`Self::conforming_to`] says, the rule walked once for all of them
    /// when it is built ([`EventSchedule::skipped_starts`], ticket 268). A
    /// step asks it about each of `ids`, so that no caller pairs the forms
    /// with the recurrence IDs by their place; asked about another, it gives
    /// the form as if the rule gave no Occurrence at that one's instant.
    pub(crate) fn conforming_among<'s>(
        ids: &[&Self],
        start: Option<&'s EventSchedule>,
    ) -> impl Fn(&Self) -> Self + use<'s> {
        let skipped = (start.map(|start| start.skipped_starts(ids.iter().map(|id| &id.original))))
            .unwrap_or_default();
        move |id| match start {
            Some(start) => Self::new(original_at(
                start.original_start_beside(&id.original, &skipped),
                start.times(),
            )),
            None => id.without_start(),
        }
    }

    /// Puts each of `ids` in its one form, as [`Self::conforming_among`]
    /// does, and tells whether it is the first of that form: the smallest
    /// of `ids` that takes it, in the order of recurrence IDs, so that two
    /// that take one form, as on one day beside an all-day start, keep one
    /// winner whatever their order. For an import and the user's change of
    /// timing; an Incoming Sync goes by Event Entry instead (ADR 0019,
    /// `sync/matching.rs`). Of two
    /// equal ones, the one asked about first is first. Asked about another,
    /// it is first where none of `ids` takes its form.
    pub(crate) fn conforming_first_wins<'s>(
        ids: &[&Self],
        start: Option<&'s EventSchedule>,
    ) -> impl FnMut(&Self) -> (Self, bool) + use<'s> {
        let conforming = Self::conforming_among(ids, start);
        let mut sorted = ids.to_vec();
        sorted.sort();
        let mut winners = BTreeMap::new();
        for id in sorted {
            winners.entry(conforming(id)).or_insert_with(|| id.clone());
        }
        let mut claimed = BTreeSet::new();
        move |id| {
            let form = conforming(id);
            let first = winners.get(&form).is_none_or(|winner| winner == id)
                && claimed.insert(form.clone());
            (form, first)
        }
    }

    /// The recurrence ID in its one form without a start
    /// ([`Self::conforming_to`]).
    fn without_start(&self) -> Self {
        match self.original {
            Time::Wall(wall, Some(zone)) => {
                Self::new(Time::Wall(instant(wall, zone).naive_utc(), Some(Tz::UTC)))
            }
            _ => self.clone(),
        }
    }

    /// The recurrence ID FreeCal makes for the Occurrence of the Recurring
    /// Event at `recurring` whose original start is `start`, as the repeat
    /// rule's steps give it ([`original_start`]), in its one form.
    pub(crate) fn of_start(start: NaiveDateTime, recurring: &EventTimes) -> Self {
        Self::new(original_at(start, recurring))
    }

    /// The original start of the Occurrence it names of the Recurring Event
    /// at `recurring`, as the repeat rule's steps take it
    /// ([`original_start`]).
    pub(crate) fn original_start(&self, recurring: &EventTimes) -> NaiveDateTime {
        original_start(&self.original, recurring)
    }

    /// The original start of the Occurrence it names of the Recurring Event
    /// at `recurring`, as [`Self::original_start`], when it is the
    /// recurrence ID FreeCal gives that Occurrence ([`Self::of_start`]);
    /// `OccurrenceNotFound` for one in another form, such as another zone
    /// for the same instant, so that the recurrence ID of an Occurrence Identity
    /// is compared as it is (ticket 221).
    pub(crate) fn original_start_named(&self, recurring: &EventTimes) -> Result<NaiveDateTime> {
        let start = self.original_start(recurring);
        if Self::of_start(start, recurring) == *self {
            Ok(start)
        } else {
            Err(CoreError::OccurrenceNotFound)
        }
    }
}

/// The original start `start` of an Occurrence of the Recurring Event at
/// `recurring`, as the repeat rule's steps give it, in the form RFC 5545
/// asks for beside its start: a date, or a wall time in its Event Time
/// Zone.
pub(crate) fn original_at(start: NaiveDateTime, recurring: &EventTimes) -> Time {
    match *recurring {
        EventTimes::AllDay { .. } => Time::Date(start.date()),
        EventTimes::Timed { start_zone, .. } => Time::Wall(start, Some(start_zone)),
    }
}

/// The original start of the Occurrence of the Recurring Event at
/// `recurring` that `original` names, as the repeat rule's steps take it:
/// a wall time in its Event Time Zone, or midnight of its date when it is
/// all-day (ADR 0022). A time in another zone is converted by its instant,
/// without the rule: one that comes in names an Occurrence by
/// [`EventSchedule::original_starts`], which asks the rule first (ticket
/// 252). A time without a zone is taken in that zone, and a date beside a
/// timed start means the Occurrence on that date.
pub(super) fn original_start(original: &Time, recurring: &EventTimes) -> NaiveDateTime {
    let start = match (*recurring, original) {
        (_, Time::Date(date)) => date.and_time(recurring.first_start().time()),
        (EventTimes::Timed { start_zone, .. }, &Time::Wall(wall, Some(zone)))
            if zone != start_zone =>
        {
            instant(wall, zone).with_timezone(&start_zone).naive_local()
        }
        (_, Time::Wall(wall, _)) => *wall,
    };
    of_start_kind(start, recurring)
}

/// The original start `start` of the kind of the start at `recurring`, as
/// the repeat rule's steps take it: midnight of its date when that is
/// all-day, otherwise as it is.
pub(super) fn of_start_kind(start: NaiveDateTime, recurring: &EventTimes) -> NaiveDateTime {
    if recurring.is_all_day() {
        start.date().and_time(NaiveTime::MIN)
    } else {
        start
    }
}

/// The original start the recurrence ID `text`, as
/// [`RecurrenceId::to_text`] writes it, names; none when it isn't one.
fn original_of(text: &str) -> Option<Time> {
    let (wall, zone) = match text.strip_suffix(']').and_then(|rest| rest.split_once('[')) {
        Some((wall, zone)) => (wall, Some(zone.parse::<Tz>().ok()?)),
        None => (text, None),
    };
    match (NaiveDateTime::parse_from_str(wall, WALL_TIME), zone) {
        (Ok(wall), zone) => Some(Time::Wall(wall, zone)),
        // No failure: a text that is no wall time may be a date, which has
        // no zone.
        (Err(_), None) => wall.parse().ok().map(Time::Date),
        (Err(_), Some(_)) => None,
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use chrono_tz::Europe::Berlin;

    use super::*;

    fn wall(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, WALL_TIME).unwrap()
    }

    /// A Recurring Event at 9:00 in Berlin on 12 October 2026.
    fn timed() -> EventTimes {
        EventTimes::Timed {
            start: wall("2026-10-12T09:00:00"),
            start_zone: Berlin,
            end: wall("2026-10-12T10:00:00"),
            end_zone: Berlin,
        }
    }

    fn all_day() -> EventTimes {
        let date = NaiveDate::from_ymd_opt(2026, 10, 12).unwrap();
        EventTimes::AllDay {
            start: date,
            end: date.succ_opt().unwrap(),
        }
    }

    /// The recurrence ID `text`, as obtained from a file, a server or the
    /// window, which reads.
    fn obtained(text: &str) -> RecurrenceId {
        RecurrenceId::new(original_of(text).unwrap())
    }

    /// A stored field is untrusted: only a zone FreeCal knows reads, only
    /// text written as FreeCal writes it, and text that doesn't read is no
    /// recurrence ID.
    #[test]
    fn reads_back_only_as_written_and_with_a_zone_freecal_knows() {
        for text in [
            "2026-10-12",
            "2026-10-12T03:00:00",
            "2026-10-12T03:00:00[America/New_York]",
        ] {
            assert_eq!(RecurrenceId::read(text).unwrap().to_text(), text);
        }
        for unreadable in [
            "2026-10-12T3:0:0[America/New_York]",
            "2026-10-12T03:00:00[<img src=x>]",
            "2026-10-12T03:00:00[]",
            "2026-10-12[America/New_York]",
            "2026-10-12T03:00:00[America/New_York",
            "<b>",
        ] {
            assert!(RecurrenceId::read(unreadable).is_none(), "{unreadable}");
        }
    }

    /// Beside its Event that isn't an Exception, every spelling of one
    /// Occurrence takes one text (ADR 0022).
    #[test]
    fn takes_the_form_of_its_events_start() {
        let cases = [
            (
                "2026-10-12T03:00:00[America/New_York]",
                timed(),
                "2026-10-12T09:00:00[Europe/Berlin]",
            ),
            (
                "2026-10-12T07:00:00[UTC]",
                timed(),
                "2026-10-12T09:00:00[Europe/Berlin]",
            ),
            (
                "2026-10-12T09:00:00",
                timed(),
                "2026-10-12T09:00:00[Europe/Berlin]",
            ),
            ("2026-10-12", timed(), "2026-10-12T09:00:00[Europe/Berlin]"),
            (
                "2026-10-12T09:00:00[Europe/Berlin]",
                timed(),
                "2026-10-12T09:00:00[Europe/Berlin]",
            ),
            (
                "2026-10-12T15:00:00[America/New_York]",
                all_day(),
                "2026-10-12",
            ),
            ("2026-10-12T09:00:00", all_day(), "2026-10-12"),
        ];
        for (text, start, expected) in cases {
            let start = EventSchedule::once(start);
            let id = RecurrenceId::of_original(obtained(text).original, Some(&start));
            assert_eq!(id.to_text(), expected, "{text}");
        }
    }

    /// Without it, a time with a zone is in UTC, so two names of one
    /// instant are one text; a date and a time without a zone stay, and
    /// name other Occurrences.
    #[test]
    fn without_its_events_start_a_zoned_time_is_in_utc() {
        let alone = |text| RecurrenceId::of_original(obtained(text).original, None);
        assert_eq!(
            alone("2026-10-12T03:00:00[America/New_York]"),
            alone("2026-10-12T09:00:00[Europe/Berlin]")
        );
        assert_eq!(
            alone("2026-10-12T03:00:00[America/New_York]").to_text(),
            "2026-10-12T07:00:00[UTC]"
        );
        assert_eq!(alone("2026-10-12").to_text(), "2026-10-12");
        assert_eq!(
            alone("2026-10-12T07:00:00").to_text(),
            "2026-10-12T07:00:00"
        );
        assert_ne!(
            alone("2026-10-12T07:00:00"),
            alone("2026-10-12T07:00:00[UTC]")
        );
    }

    /// Of two that take one form, the smaller recurrence ID is first,
    /// whichever is asked about first; of two equal ones, the one asked
    /// about first.
    #[test]
    fn the_smallest_of_a_form_is_first_whatever_the_order_asked() {
        let new_york = obtained("2026-10-12T03:00:00[America/New_York]");
        let berlin = obtained("2026-10-12T09:00:00[Europe/Berlin]");
        let in_utc = obtained("2026-10-12T07:00:00[UTC]");
        let ids = [&berlin, &new_york, &new_york];
        let mut conforming = RecurrenceId::conforming_first_wins(&ids, None);

        assert_eq!(conforming(&berlin), (in_utc.clone(), false));
        assert_eq!(conforming(&new_york), (in_utc.clone(), true));
        assert_eq!(conforming(&new_york), (in_utc, false));
        let other = obtained("2026-10-13");
        assert_eq!(conforming(&other), (other.clone(), true));
    }
}
