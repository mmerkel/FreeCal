//! Recurrence IDs in their one stored form (ADR 0022). A recurrence ID is
//! put into it when it comes in, from a file, a server or the window
//! ([`RecurrenceId::conforming_to`]), so two of one UID in a Calendar name
//! the same Occurrence when their texts are equal, in SQL as in Rust.
//! A recurrence ID always names the original start of an Occurrence: text
//! that doesn't read is refused where it comes in (ticket 215).

use std::cmp::Ordering;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use chrono_tz::Tz;

use super::times::{WALL_TIME, instant, wall_text};
use crate::EventTimes;
use crate::ical::read::Time;

/// A recurrence ID in its one form (ADR 0022): with the Event of its UID
/// that isn't an Exception, a date beside an all-day start, otherwise the
/// wall time in that start's zone, with the zone; without it, a time with a
/// zone in UTC, and a date or a time without a zone as it came. Its text
/// follows from the original start it holds, so it is equal and ordered by
/// that text, as SQL compares the stored one. The form isn't in the type:
/// which one is right depends on another row, so the Store Check asks it
/// (ADR 0022, `store/check.rs`).
#[derive(Debug, Clone)]
pub(crate) struct RecurrenceId {
    /// The original start of the Occurrence it names.
    original: Time,
}

impl PartialEq for RecurrenceId {
    fn eq(&self, other: &Self) -> bool {
        self.to_text() == other.to_text()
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
        self.to_text().cmp(&other.to_text())
    }
}

impl RecurrenceId {
    /// The recurrence ID a stored field holds as `text`, untrusted; none
    /// when it doesn't read or isn't written as [`Self::to_text`] writes
    /// it, as a Local Store Malfunction, so that equal ones are equal in
    /// SQL.
    pub fn read(text: &str) -> Option<Self> {
        let read = Self {
            original: original_of(text)?,
        };
        (read.to_text() == text).then_some(read)
    }

    /// The recurrence ID the window gives as `text` for an Occurrence of
    /// the Events whose Event that isn't an Exception is at `start`, if
    /// they have one, in its one form ([`Self::conforming_to`]); none when
    /// it doesn't read.
    pub fn from_window(text: &str, start: Option<&EventTimes>) -> Option<Self> {
        let original = original_of(text)?;
        Some(Self { original }.conforming_to(start))
    }

    /// The recurrence ID naming `original`, the original start of an
    /// Occurrence as a file or a server gives it, in its one form beside the
    /// Event that isn't an Exception at `start`, if there is one
    /// ([`Self::conforming_to`]).
    pub fn of_original(original: Time, start: Option<&EventTimes>) -> Self {
        Self { original }.conforming_to(start)
    }

    /// The text the Local Store holds and the window gets:
    /// `2026-10-12`, `2026-10-12T03:00:00` or
    /// `2026-10-12T03:00:00[America/New_York]`.
    pub fn to_text(&self) -> String {
        match &self.original {
            Time::Date(date) => date.to_string(),
            Time::Wall(wall, None) => wall_text(*wall),
            Time::Wall(wall, Some(zone)) => format!("{}[{}]", wall_text(*wall), zone.name()),
        }
    }

    /// The original start it names, as the iCalendar writer writes it.
    pub fn original(&self) -> &Time {
        &self.original
    }

    /// The recurrence ID in its one form beside the Event of its UID that
    /// isn't an Exception, at `start`, or without one when `start` is none
    /// (ADR 0022). Beside a start, a date for an all-day one, otherwise the
    /// wall time in its zone, with the zone: a time in another zone is
    /// converted by its instant, a time without a zone taken in the start's
    /// zone, and a date means the Occurrence on that date. Without one, a
    /// time with a zone is converted to UTC, and a date or a time without a
    /// zone stays. One already in the form stays as it is. An Exception
    /// whose recurrence ID names no Occurrence of its Recurring Event's rule
    /// takes the form all the same.
    pub fn conforming_to(self, start: Option<&EventTimes>) -> Self {
        let original = match (start, self.original) {
            (Some(start), original) => in_normal_form(&original, start).original(start),
            (None, Time::Wall(wall, Some(zone))) => {
                Time::Wall(instant(wall, zone).naive_utc(), Some(Tz::UTC))
            }
            (None, original) => original,
        };
        Self { original }
    }

    /// The Occurrence it names of the Recurring Event at `recurring`, as the
    /// repeat rule's steps take it: its wall time in the Recurring Event's
    /// zone, one of another zone converted, or its date.
    pub fn normal_form(&self, recurring: &EventTimes) -> NormalForm {
        in_normal_form(&self.original, recurring)
    }
}

/// A recurrence ID in the Normal Form, until ticket 257 ends it (ADR 0022):
/// the Occurrence's wall time
/// in the Event Time Zone of its Recurring Event's start, or its date when
/// that is all-day. It is computed against one Recurring Event, or read back
/// from that Recurring Event's excluded dates ([`Self::read`]), so two
/// compare by Occurrence when they are of the same one, by the original
/// start they hold. FreeCal writes the recurrence IDs of the Exceptions it
/// makes in it, a timed one with the Event Time Zone
/// ([`NormalForm::to_recurrence_id`]), which is their one form, and the
/// window gets an Occurrence's ID so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NormalForm {
    /// The original start, midnight for a date.
    start: NaiveDateTime,
    /// Whether it is a wall time rather than a date.
    timed: bool,
}

impl NormalForm {
    /// The Normal Form of the Occurrence of a Recurring Event at `recurring`
    /// that starts at `start`, a wall time in its Event Time Zone, of which
    /// an all-day one takes the date.
    pub(super) fn at(start: NaiveDateTime, recurring: &EventTimes) -> Self {
        if recurring.is_all_day() {
            Self::date(start.date())
        } else {
            Self { start, timed: true }
        }
    }

    fn date(date: NaiveDate) -> Self {
        Self {
            start: date.and_time(NaiveTime::MIN),
            timed: false,
        }
    }

    /// The Normal Form [`Self::to_text`] wrote as `text`, untrusted; none
    /// when it isn't one, such as a wall time with a zone.
    pub(super) fn read(text: &str) -> Option<Self> {
        match original_of(text)? {
            Time::Date(date) => Some(Self::date(date)),
            Time::Wall(start, None) => Some(Self { start, timed: true }),
            Time::Wall(_, Some(_)) => None,
        }
    }

    /// The original start it names, midnight for a date.
    pub fn start(self) -> NaiveDateTime {
        self.start
    }

    /// The text, as the window gets it and the excluded dates are stored.
    pub fn to_text(self) -> String {
        if self.timed {
            wall_text(self.start)
        } else {
            self.start.date().to_string()
        }
    }

    /// The original start in the form RFC 5545 asks for beside the start of
    /// its Recurring Event at `recurring`: a date, or a wall time in the
    /// Event Time Zone.
    pub fn original(self, recurring: &EventTimes) -> Time {
        match *recurring {
            EventTimes::AllDay { .. } => Time::Date(self.start.date()),
            EventTimes::Timed { start_zone, .. } => Time::Wall(self.start, Some(start_zone)),
        }
    }

    /// The recurrence ID of the Exception FreeCal makes for it, of its
    /// Recurring Event at `recurring`, in its one form.
    pub fn to_recurrence_id(self, recurring: &EventTimes) -> RecurrenceId {
        RecurrenceId {
            original: self.original(recurring),
        }
    }
}

/// The Normal Form of the Occurrence of a Recurring Event at `recurring`
/// that starts at `original`. A time without a zone is taken as given in
/// the Event Time Zone; a date for a timed Event means the Occurrence on
/// that date.
pub(crate) fn in_normal_form(original: &Time, recurring: &EventTimes) -> NormalForm {
    let start = match (*recurring, original) {
        (_, Time::Date(date)) => date.and_time(recurring.first_start().time()),
        (EventTimes::Timed { start_zone, .. }, &Time::Wall(wall, Some(zone)))
            if zone != start_zone =>
        {
            instant(wall, zone).with_timezone(&start_zone).naive_local()
        }
        (_, Time::Wall(wall, _)) => *wall,
    };
    NormalForm::at(start, recurring)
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
        RecurrenceId {
            original: original_of(text).unwrap(),
        }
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
            let id = RecurrenceId::of_original(obtained(text).original, Some(&start));
            assert_eq!(id.to_text(), expected, "{text}");
        }
        let from_window = RecurrenceId::from_window("2026-10-12T09:00:00", Some(&timed()));
        assert_eq!(
            from_window.unwrap().to_text(),
            "2026-10-12T09:00:00[Europe/Berlin]"
        );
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
}
