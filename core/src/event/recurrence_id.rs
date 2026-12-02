//! Recurrence IDs as obtained (ADR 0012). Every Event Row, Unsent Change
//! and Server Object keeps the recurrence ID of an Exception as it was
//! obtained: a date, a wall time with no zone, or a wall time in the zone it
//! was obtained in. Whether two of them name the same Occurrence depends on
//! the Recurring Event, so it is worked out when comparing, against the
//! Recurring Event, through their Normal Forms, of which only the excluded
//! dates are stored. Without a Recurring Event there is no Normal Form, and a
//! recurrence ID counts as obtained (ticket 88): the Occurrence Key compares
//! either.
//! A recurrence ID always names the original start of an Occurrence: text
//! that doesn't read is refused where it comes in (ticket 215).

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use chrono_tz::Tz;

use super::times::{WALL_TIME, instant, wall_text};
use crate::EventTimes;
use crate::ical::read::Time;

/// A recurrence ID as obtained: from a file or a server, from FreeCal in the
/// Normal Form, zoned when timed, for the Exceptions it makes, or read back from a stored field
/// or from the window, untrusted. It is read once, when FreeCal obtains it
/// (ticket 105), and always names the original start of an Occurrence
/// (ticket 215). It has no `PartialEq`: recurrence IDs compare by their
/// [`NormalForm`] against a Recurring Event, or, where that may be missing,
/// by their [`OccurrenceKey`].
#[derive(Debug, Clone)]
pub(crate) struct RecurrenceId {
    /// The text as obtained, which the Local Store writes.
    obtained: String,
    /// The original start of the Occurrence it names.
    original: Time,
}

impl RecurrenceId {
    /// The recurrence ID `text`, as a stored field or the window gives it;
    /// none when it doesn't read, such as one with a zone FreeCal doesn't
    /// know.
    pub fn read(text: impl Into<String>) -> Option<Self> {
        let obtained = text.into();
        let original = original_of(&obtained)?;
        Some(Self { obtained, original })
    }

    /// The recurrence ID that names `original`, the original start of an
    /// Occurrence as a file or a server gives it: a date, a wall time with
    /// no zone, or one in the zone it was given in, written after it as
    /// `2026-10-12T03:00:00[America/New_York]`.
    pub fn of_original(original: Time) -> Self {
        Self {
            obtained: recurrence_id_text(&original),
            original,
        }
    }

    /// The text as obtained, which the Local Store writes.
    pub fn as_obtained(&self) -> &str {
        &self.obtained
    }

    /// The original start of the Occurrence it names, as obtained.
    pub fn original(&self) -> &Time {
        &self.original
    }

    /// The recurrence ID in the form RFC 5545 asks for of an Exception of a
    /// Recurring Event at `recurring` (§3.8.4.4): a date beside an all-day
    /// start, a wall time with a zone beside a timed one. One in that form
    /// stays as it is; another becomes its Normal Form, a timed one in the
    /// Event Time Zone. With no Recurring Event, it stays as it is. The
    /// reader, the writer and the Exceptions FreeCal makes take recurrence
    /// IDs so, so that each is written and read back as it is held.
    pub fn conforming_to(self, recurring: Option<&EventTimes>) -> Self {
        match (recurring, &self.original) {
            (None, _)
            | (Some(EventTimes::AllDay { .. }), Time::Date(_))
            | (Some(EventTimes::Timed { .. }), Time::Wall(_, Some(_))) => self,
            (Some(recurring), _) => self.normal_form(recurring).to_recurrence_id(recurring),
        }
    }

    /// The Normal Form of the Occurrence it names of a Recurring Event at
    /// `recurring`.
    pub fn normal_form(&self, recurring: &EventTimes) -> NormalForm {
        in_normal_form(&self.original, recurring)
    }

    /// What it compares by: its Normal Form against the Recurring Event at
    /// `recurring`, or, with none, itself as obtained, written as
    /// [`Self::of_original`] writes it.
    pub fn occurrence_key(&self, recurring: Option<&EventTimes>) -> OccurrenceKey {
        match recurring {
            Some(recurring) => self.normal_form(recurring).occurrence_key(),
            None => OccurrenceKey(recurrence_id_text(&self.original)),
        }
    }
}

/// The text of a recurrence ID naming `original`, as
/// [`RecurrenceId::of_original`] writes it.
fn recurrence_id_text(original: &Time) -> String {
    match original {
        Time::Date(date) => date.to_string(),
        Time::Wall(wall, None) => wall_text(*wall),
        Time::Wall(wall, Some(zone)) => format!("{}[{}]", wall_text(*wall), zone.name()),
    }
}

/// A recurrence ID in the Normal Form (ADR 0012): the Occurrence's wall time
/// in the Event Time Zone of its Recurring Event's start, or its date when
/// that is all-day. It is computed against one Recurring Event, or read back
/// from that Recurring Event's excluded dates ([`Self::read`]), so two
/// compare by Occurrence when they are of the same one, by the original
/// start they hold. FreeCal writes the recurrence IDs of the Exceptions it
/// makes in it, a timed one with the Event Time Zone
/// ([`NormalForm::to_recurrence_id`]), and the window gets an Occurrence's
/// as its ID.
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

    /// The recurrence ID to store for it, of an Exception of its Recurring
    /// Event at `recurring`, as FreeCal writes those it makes: a timed one
    /// in the Event Time Zone ([`RecurrenceId::conforming_to`]).
    pub fn to_recurrence_id(self, recurring: &EventTimes) -> RecurrenceId {
        RecurrenceId::of_original(self.original(recurring))
    }

    /// What it compares by with recurrence IDs that may have no Normal Form.
    pub fn occurrence_key(self) -> OccurrenceKey {
        OccurrenceKey(self.to_text())
    }
}

/// What the recurrence IDs of one UID compare by where their Recurring Event
/// may be missing: the Normal Form against it, or, without one, the
/// recurrence ID as obtained. Two are equal, and ordered, by their text
/// alone, so that a date or a wall time with no zone is the same with the
/// Recurring Event as without.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OccurrenceKey(String);

impl OccurrenceKey {
    /// The text, as the window gets it.
    pub fn into_string(self) -> String {
        self.0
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
/// [`RecurrenceId::of_original`] writes it, names; none when it isn't one.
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
    use chrono_tz::America::New_York;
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

    impl RecurrenceId {
        /// Whether it and `other` name the same Occurrence of a Recurring
        /// Event at `recurring`, or, with none, the same original start as
        /// obtained, as the pairing of Exceptions compares them.
        fn same_occurrence(&self, other: &Self, recurring: Option<&EventTimes>) -> bool {
            self.occurrence_key(recurring) == other.occurrence_key(recurring)
        }
    }

    /// The recurrence ID `text`, which reads.
    fn id(text: &str) -> RecurrenceId {
        RecurrenceId::read(text).unwrap()
    }

    /// A stored field is untrusted: only a zone FreeCal knows reads, and
    /// text that doesn't read is no recurrence ID.
    #[test]
    fn reads_back_as_written_and_only_with_a_zone_freecal_knows() {
        let wall = wall("2026-10-12T03:00:00");
        for original in [
            Time::Date(wall.date()),
            Time::Wall(wall, None),
            Time::Wall(wall, Some(New_York)),
        ] {
            let text = RecurrenceId::of_original(original.clone()).obtained;
            assert_eq!(id(&text).original, original, "{text}");
        }
        assert_eq!(
            id("2026-10-12T3:0:0[America/New_York]")
                .occurrence_key(None)
                .into_string(),
            "2026-10-12T03:00:00[America/New_York]"
        );
        for unreadable in [
            "2026-10-12T03:00:00[<img src=x>]",
            "2026-10-12T03:00:00[]",
            "2026-10-12[America/New_York]",
            "2026-10-12T03:00:00[America/New_York",
            "<b>",
        ] {
            assert!(RecurrenceId::read(unreadable).is_none(), "{unreadable}");
        }
    }

    /// Ticket 88's pairing: a time in another zone at the same instant, a
    /// floating time as wall time in the Event Time Zone, a date for a
    /// timed Recurring Event as its Occurrence on that date, and a time for
    /// an all-day one as its date.
    #[test]
    fn names_the_same_occurrence_as_ticket_88_pairs_them() {
        let pairs = [
            (
                "2026-10-12T03:00:00[America/New_York]",
                "2026-10-12T09:00:00",
                timed(),
            ),
            (
                "2026-10-12T09:00:00[Europe/Berlin]",
                "2026-10-12T09:00:00",
                timed(),
            ),
            (
                "2026-10-12T09:00:00",
                "2026-10-12T09:00:00[Europe/Berlin]",
                timed(),
            ),
            ("2026-10-12", "2026-10-12T09:00:00", timed()),
            (
                "2026-10-12T15:00:00[America/New_York]",
                "2026-10-12",
                all_day(),
            ),
            ("2026-10-12T09:00:00", "2026-10-12", all_day()),
        ];
        for (one, other, recurring) in pairs {
            let (one, other) = (id(one), id(other));
            assert!(
                one.same_occurrence(&other, Some(&recurring)),
                "{one:?} {other:?}"
            );
        }
        let in_new_york = id("2026-10-12T03:00:00[America/New_York]");
        assert!(!in_new_york.same_occurrence(&id("2026-10-12T03:00:00"), Some(&timed())));
    }

    /// Without their Recurring Event, two recurrence IDs obtained in
    /// different forms pair only when they are written alike.
    #[test]
    fn without_a_recurring_event_counts_as_obtained() {
        let in_new_york = id("2026-10-12T03:00:00[America/New_York]");
        let in_berlin = id("2026-10-12T09:00:00[Europe/Berlin]");
        assert!(!in_new_york.same_occurrence(&in_berlin, None));
        assert!(in_new_york.same_occurrence(&id("2026-10-12T3:0:0[America/New_York]"), None));
        assert!(in_new_york.same_occurrence(&in_berlin, Some(&timed())));
    }
}
