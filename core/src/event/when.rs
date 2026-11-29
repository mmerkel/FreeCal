use chrono::{
    DateTime, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeDelta, TimeZone, Utc,
};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::{ExcludedDates, RecurrenceId};
use crate::{CoreError, ImportedWhen, Result, StructuredText};

/// An Event Row's ID. It changes with every edit (ADR 0018), so it stays
/// inside the core: the core interface names an Event by its
/// [`crate::CombinedEventKey`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Ord, Eq, Hash)]
pub(crate) struct EventId(pub i64);

/// When an Event takes place. Times are wall-clock times in the Display Time
/// Zone; ends are exclusive, so a one-day all-day Event ends the next day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum When {
    AllDay {
        start: NaiveDate,
        end: NaiveDate,
    },
    Timed {
        start: NaiveDateTime,
        end: NaiveDateTime,
    },
}

impl When {
    /// An Event can't end before it starts, and an all-day Event lasts at
    /// least a day.
    fn check(&self) -> Result<()> {
        let valid = match self {
            When::AllDay { start, end } => end > start,
            When::Timed { start, end } => end >= start,
        };
        if valid {
            Ok(())
        } else {
            Err(CoreError::EndBeforeStart)
        }
    }

    /// The date it starts on, and whether it is timed, for ordering:
    /// all-day Events come first on their date.
    pub(super) fn start_date(&self) -> (NaiveDate, bool) {
        match *self {
            When::AllDay { start, .. } => (start, false),
            When::Timed { start, .. } => (start.date(), true),
        }
    }
}

/// When an Event takes place, as the Local Store records it (ADR 0007): a
/// timed Event's start and end as wall-clock times, each with its own Event
/// Time Zone, and an all-day Event's as dates. Ends are exclusive. The
/// Local Store's reader parses them once ([`StoredWhen::read`]), so the code
/// working with them meets only times that read. The UTC instants range
/// queries use are derived from them by [`StoredWhen::instants`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StoredWhen {
    AllDay {
        start: NaiveDate,
        end: NaiveDate,
    },
    Timed {
        start: NaiveDateTime,
        start_zone: Tz,
        end: NaiveDateTime,
        end_zone: Tz,
    },
}

/// A [`StoredWhen`] as the text of its columns in the Local Store: dates as
/// `YYYY-MM-DD`, wall times as `YYYY-MM-DDTHH:MM:SS`, zones by their IANA
/// name, none for an all-day Event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WhenColumns {
    pub all_day: bool,
    pub start: String,
    pub end: String,
    pub start_zone: Option<String>,
    pub end_zone: Option<String>,
}

impl StoredWhen {
    /// A new Event's time: wall times as entered, in the Display Time Zone.
    pub fn new(when: When, display: Tz) -> Result<Self> {
        when.check()?;
        Ok(match when {
            When::AllDay { start, end } => Self::AllDay { start, end },
            When::Timed { start, end } => Self::Timed {
                start,
                start_zone: display,
                end,
                end_zone: display,
            },
        })
    }

    /// An imported Event's time, as the file gives it.
    pub fn imported(when: &ImportedWhen) -> Self {
        match *when {
            ImportedWhen::AllDay { start, end } => Self::AllDay { start, end },
            ImportedWhen::Timed {
                start,
                start_zone,
                end,
                end_zone,
            } => Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            },
        }
    }

    /// Reads the text of its columns as FreeCal writes them
    /// ([`StoredWhen::columns`]); a value that doesn't read back as the same
    /// text is the error, naming its column. The Local Store's reader stops
    /// FreeCal on one (ADR 0021, case 1).
    pub fn read(columns: &WhenColumns) -> std::result::Result<Self, &'static str> {
        fn parsed<T>(
            text: &str,
            column: &'static str,
            parse: impl Fn(&str) -> Option<T>,
            write: impl Fn(&T) -> String,
        ) -> std::result::Result<T, &'static str> {
            parse(text)
                .filter(|value| write(value) == text)
                .ok_or(column)
        }
        let date = |text: &str, column| {
            parsed(text, column, |text| text.parse().ok(), NaiveDate::to_string)
        };
        let wall = |text: &str, column| {
            parsed(
                text,
                column,
                |text| NaiveDateTime::parse_from_str(text, WALL_TIME).ok(),
                |wall| wall_text(*wall),
            )
        };
        let zone = |name: &Option<String>, column| {
            parsed(
                name.as_deref().unwrap_or_default(),
                column,
                |name| name.parse::<Tz>().ok(),
                |zone| zone.name().to_owned(),
            )
        };
        if columns.all_day {
            if columns.start_zone.is_some() {
                return Err("start_zone");
            }
            if columns.end_zone.is_some() {
                return Err("end_zone");
            }
            return Ok(Self::AllDay {
                start: date(&columns.start, "start_at")?,
                end: date(&columns.end, "end_at")?,
            });
        }
        Ok(Self::Timed {
            start: wall(&columns.start, "start_at")?,
            end: wall(&columns.end, "end_at")?,
            start_zone: zone(&columns.start_zone, "start_zone")?,
            end_zone: zone(&columns.end_zone, "end_zone")?,
        })
    }

    /// The text of its columns, as the Local Store holds them and as
    /// [`StoredWhen::read`] reads them back.
    pub fn columns(&self) -> WhenColumns {
        match *self {
            Self::AllDay { start, end } => WhenColumns {
                all_day: true,
                start: start.to_string(),
                end: end.to_string(),
                start_zone: None,
                end_zone: None,
            },
            Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            } => WhenColumns {
                all_day: false,
                start: wall_text(start),
                end: wall_text(end),
                start_zone: Some(start_zone.name().to_owned()),
                end_zone: Some(end_zone.name().to_owned()),
            },
        }
    }

    pub fn is_all_day(&self) -> bool {
        matches!(self, Self::AllDay { .. })
    }

    /// The start as the Local Store writes it, the text of a recurrence ID
    /// in the Normal Form.
    pub fn start_text(&self) -> String {
        self.columns().start
    }

    /// The start, midnight for an all-day Event.
    pub fn first_start(&self) -> NaiveDateTime {
        match *self {
            Self::AllDay { start, .. } => start.and_time(NaiveTime::MIN),
            Self::Timed { start, .. } => start,
        }
    }

    /// The end, midnight for an all-day Event.
    pub fn last_end(&self) -> NaiveDateTime {
        match *self {
            Self::AllDay { end, .. } => end.and_time(NaiveTime::MIN),
            Self::Timed { end, .. } => end,
        }
    }

    /// This time with the start and end `start` and `end`, wall times in
    /// its zones, their dates for an all-day Event.
    pub fn with_walls(&self, start: NaiveDateTime, end: NaiveDateTime) -> Self {
        match *self {
            Self::AllDay { .. } => Self::AllDay {
                start: start.date(),
                end: end.date(),
            },
            Self::Timed {
                start_zone,
                end_zone,
                ..
            } => Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            },
        }
    }

    /// This time's wall times in the Event Time Zones of `pinned`, the time
    /// of an Event whose floating time was pinned before: a new version that
    /// is still floating keeps the zone it was pinned to (ADR 0007, rule 2).
    /// Stays as it is when either is all-day.
    pub fn in_zones_of(self, pinned: &StoredWhen) -> Self {
        match (self, *pinned) {
            (
                Self::Timed { start, end, .. },
                Self::Timed {
                    start_zone,
                    end_zone,
                    ..
                },
            ) => Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            },
            _ => self,
        }
    }

    /// This time edited to `when`, given in the Display Time Zone. A timed
    /// Event keeps its Event Time Zones, and a start or end left as shown
    /// keeps its stored wall time exactly.
    pub fn edit(&self, when: When, display: Tz) -> Result<Self> {
        when.check()?;
        let (
            When::Timed { start, end },
            When::Timed {
                start: was_start,
                end: was_end,
            },
            Self::Timed {
                start: stored_start,
                start_zone,
                end: stored_end,
                end_zone,
            },
        ) = (when, self.to_when(display), *self)
        else {
            return Self::new(when, display);
        };
        let wall = |time: NaiveDateTime, was: NaiveDateTime, stored: NaiveDateTime, zone: Tz| {
            if time == was {
                stored
            } else {
                convert(time, display, zone)
            }
        };
        Ok(Self::Timed {
            start: wall(start, was_start, stored_start, start_zone),
            start_zone,
            end: wall(end, was_end, stored_end, end_zone),
            end_zone,
        })
    }

    /// Reads it back as wall-clock times in the Display Time Zone.
    pub fn to_when(self, display: Tz) -> When {
        match self {
            Self::AllDay { start, end } => When::AllDay { start, end },
            Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            } => {
                let shown = |wall, zone| instant(wall, zone).with_timezone(&display).naive_local();
                When::Timed {
                    start: shown(start, start_zone),
                    end: shown(end, end_zone),
                }
            }
        }
    }

    /// The derived start and end as Unix seconds, under the time zone rules
    /// FreeCal was built with. All-day Events' dates count as midnight UTC,
    /// so that they compare with [`StoredRange`]'s dates.
    pub fn instants(&self) -> (i64, i64) {
        match *self {
            Self::AllDay { start, end } => (date_seconds(start), date_seconds(end)),
            Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            } => (
                instant(start, start_zone).timestamp(),
                instant(end, end_zone).timestamp(),
            ),
        }
    }

    /// Reads it back as an imported time is given, for pairing an imported
    /// Exception with a stored Recurring Event.
    pub fn to_imported(self) -> ImportedWhen {
        match self {
            Self::AllDay { start, end } => ImportedWhen::AllDay { start, end },
            Self::Timed {
                start,
                start_zone,
                end,
                end_zone,
            } => ImportedWhen::Timed {
                start,
                start_zone,
                end,
                end_zone,
            },
        }
    }
}

#[cfg(test)]
impl StoredWhen {
    /// A timed Event's time from wall times as the Local Store writes them,
    /// both in `zone`.
    pub fn timed_in(start: &str, end: &str, zone: &str) -> Self {
        Self::Timed {
            start: start.parse().unwrap(),
            start_zone: zone.parse().unwrap(),
            end: end.parse().unwrap(),
            end_zone: zone.parse().unwrap(),
        }
    }

    /// This time with the start and end given as the Local Store writes
    /// wall times, in its zones.
    pub fn moved_to(&self, start: &str, end: &str) -> Self {
        self.with_walls(start.parse().unwrap(), end.parse().unwrap())
    }

    /// An all-day Event's time from its dates.
    pub fn all_day(start: &str, end: &str) -> Self {
        Self::AllDay {
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
        }
    }
}

/// An Event's fields as the Local Store holds them.
#[derive(Debug, Clone)]
pub(crate) struct EventFields {
    pub title: String,
    pub when: StoredWhen,
    pub location: String,
    /// The description exactly as it was received or written.
    pub description: String,
    /// Whether `description` is HTML (from Google or an import) rather than
    /// plain text.
    pub description_html: bool,
    /// Whether the Event arrived with a floating time that was pinned to its
    /// Event Time Zone (ADR 0007).
    pub zone_pinned: bool,
    /// A Recurring Event's repeat rule, an RFC 5545 `RRULE` value.
    pub rule: Option<String>,
    /// A Recurring Event's excluded dates, the recurrence IDs of its
    /// cancelled Occurrences.
    pub exdates: ExcludedDates,
    /// For an Exception, the recurrence ID of the Occurrence it changed, as
    /// obtained (ADR 0012).
    pub recurrence_id: Option<RecurrenceId>,
}

impl EventFields {
    pub fn description(&self) -> StructuredText {
        StructuredText::from_description(&self.description, self.description_html)
    }

    /// The first of these fields FreeCal can't read, by its column in the
    /// Local Store; none when all read. The Local Store asks it of every
    /// Event it reads and stops FreeCal on one (ADR 0021, case 1), so the
    /// code working with stored fields meets none that doesn't read. The
    /// times, the excluded dates and the recurrence ID are parsed as the row
    /// is read; ticket 232 does the same for the rule.
    pub(crate) fn unreadable_field(&self) -> Option<&'static str> {
        super::rule::written(self).is_err().then_some("rrule")
    }
}

/// A Server Object (ADR 0015): what a server stores as one piece and
/// FreeCal writes back, one CalDAV resource at its href, or one Google event
/// resource. Its row mirrors the server's last known state of it (address,
/// version tag, data as received), and only the Sync Engine changes it, by an
/// Incoming Sync or a successful write to the server. A Calendar's Event Rows
/// with one UID belong to the UID's Corresponding Server Object, found in
/// its Provider's Mirror tables (ADR 0015). A read-only
/// feed has no Server Objects, because FreeCal never writes to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerObject {
    /// The object's address on the server, as the server gave it.
    pub href: String,
    /// The object's ETag, which names its version; none if the server gave
    /// none.
    pub etag: Option<String>,
    /// The object as received, such as a CalDAV iCalendar object.
    pub data: String,
}

/// The bounds of the dates `from` up to `to` (exclusive) in the Display Time
/// Zone, as Unix seconds: for all-day Events the dates as in
/// [`StoredWhen::instants`], for timed Events the instants of their midnights.
pub(crate) struct StoredRange {
    pub from_day_seconds: i64,
    pub to_day_seconds: i64,
    pub from_instant: i64,
    pub to_instant: i64,
}

impl StoredRange {
    pub fn new(from: NaiveDate, to: NaiveDate, display: Tz) -> Self {
        let midnight =
            |date: NaiveDate| instant(date.and_time(NaiveTime::MIN), display).timestamp();
        Self {
            from_day_seconds: date_seconds(from),
            to_day_seconds: date_seconds(to),
            from_instant: midnight(from),
            to_instant: midnight(to),
        }
    }

    /// Whether an Event with the derived `instants` overlaps the range, as
    /// the Local Store's range query has it: an Event of no length counts
    /// when it starts inside the range.
    pub fn overlaps(&self, all_day: bool, (start, end): (i64, i64)) -> bool {
        if all_day {
            start < self.to_day_seconds && end > self.from_day_seconds
        } else {
            start < self.to_instant
                && (end > self.from_instant || (end == start && start >= self.from_instant))
        }
    }
}

pub(crate) const WALL_TIME: &str = "%Y-%m-%dT%H:%M:%S";

pub(crate) fn wall_text(local: NaiveDateTime) -> String {
    local.format(WALL_TIME).to_string()
}

pub(crate) fn date_seconds(date: NaiveDate) -> i64 {
    date.and_time(NaiveTime::MIN).and_utc().timestamp()
}

/// A wall time in `from` as the wall time of the same instant in `to`. Within
/// one zone it stays as it is, even when the clocks skip it.
fn convert(local: NaiveDateTime, from: Tz, to: Tz) -> NaiveDateTime {
    if from == to {
        local
    } else {
        instant(local, from).with_timezone(&to).naive_local()
    }
}

/// The instant a wall-clock time in `zone` names, as RFC 5545 reads it: in
/// the hour that is repeated when clocks go back, the first one; in a gap
/// when clocks go forward, the time shifted by the gap, which is the wall
/// time read with the offset from before the gap.
pub(crate) fn instant(local: NaiveDateTime, zone: Tz) -> DateTime<Utc> {
    match zone.from_local_datetime(&local) {
        LocalResult::Single(time) | LocalResult::Ambiguous(time, _) => time.with_timezone(&Utc),
        LocalResult::None => {
            // A day earlier is safely before the gap: no zone changes its
            // offset twice within a day.
            let before = zone
                .offset_from_utc_datetime(&(local - TimeDelta::days(1)))
                .fix();
            (local - TimeDelta::seconds(before.local_minus_utc().into())).and_utc()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BERLIN: Tz = Tz::Europe__Berlin;
    const NEW_YORK: Tz = Tz::America__New_York;

    fn timed(start: &str, end: &str) -> When {
        When::Timed {
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
        }
    }

    fn utc(rfc3339: &str) -> i64 {
        DateTime::parse_from_rfc3339(rfc3339).unwrap().timestamp()
    }

    #[test]
    fn a_new_event_gets_the_display_time_zone_and_its_wall_times() {
        let when = timed("2026-10-05T09:00:00", "2026-10-05T10:30:00");

        let new = StoredWhen::new(when, NEW_YORK).unwrap();

        assert_eq!(
            new,
            StoredWhen::timed_in(
                "2026-10-05T09:00:00",
                "2026-10-05T10:30:00",
                "America/New_York"
            )
        );
        assert_eq!(
            new.instants(),
            (utc("2026-10-05T13:00:00Z"), utc("2026-10-05T14:30:00Z"))
        );
    }

    #[test]
    fn a_time_the_clocks_skip_is_stored_as_entered_and_kept_by_an_untouched_edit() {
        // On 29 March 2026, Berlin's clocks jump from 02:00 to 03:00.
        let entered = timed("2026-03-29T02:30:00", "2026-03-29T04:00:00");

        let new = StoredWhen::new(entered, BERLIN).unwrap();
        let shown = new.to_when(BERLIN);
        let edited = new.edit(shown, BERLIN).unwrap();

        assert_eq!(new.columns().start, "2026-03-29T02:30:00");
        assert_eq!(new.instants().0, utc("2026-03-29T01:30:00Z"));
        assert_eq!(shown, timed("2026-03-29T03:30:00", "2026-03-29T04:00:00"));
        assert_eq!(edited, new);
    }

    #[test]
    fn a_time_the_clocks_repeat_is_stored_as_entered_and_is_the_first_instant() {
        // On 25 October 2026, Berlin's clocks go back from 03:00 to 02:00.
        let entered = timed("2026-10-25T02:30:00", "2026-10-25T02:45:00");

        let new = StoredWhen::new(entered, BERLIN).unwrap();

        assert_eq!(new.columns().start, "2026-10-25T02:30:00");
        assert_eq!(new.instants().0, utc("2026-10-25T00:30:00Z"));
        assert_eq!(new.to_when(BERLIN), entered);
    }

    #[test]
    fn an_edit_from_another_display_time_zone_keeps_the_event_time_zone() {
        let made_in_new_york = StoredWhen::new(
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
            NEW_YORK,
        )
        .unwrap();

        // 16:00 to 17:30 in Berlin is 10:00 to 11:30 in New York.
        let edited = made_in_new_york
            .edit(timed("2026-10-05T16:00:00", "2026-10-05T17:30:00"), BERLIN)
            .unwrap();

        assert_eq!(
            edited,
            StoredWhen::timed_in(
                "2026-10-05T10:00:00",
                "2026-10-05T11:30:00",
                "America/New_York"
            )
        );
    }

    #[test]
    fn an_edit_keeps_each_zone_and_the_wall_time_left_as_shown() {
        let flight = StoredWhen::Timed {
            start: "2026-03-29T02:30:00".parse().unwrap(),
            start_zone: BERLIN,
            end: "2026-03-29T05:00:00".parse().unwrap(),
            end_zone: Tz::Europe__London,
        };
        let When::Timed { start, .. } = flight.to_when(NEW_YORK) else {
            unreachable!()
        };

        // Only the end moves: to 01:00 in New York, 06:00 in London.
        let edited = flight
            .edit(
                When::Timed {
                    start,
                    end: "2026-03-29T01:00:00".parse().unwrap(),
                },
                NEW_YORK,
            )
            .unwrap();

        assert_eq!(
            edited.columns(),
            WhenColumns {
                all_day: false,
                start: "2026-03-29T02:30:00".to_owned(),
                end: "2026-03-29T06:00:00".to_owned(),
                start_zone: Some("Europe/Berlin".to_owned()),
                end_zone: Some("Europe/London".to_owned()),
            }
        );
    }

    #[test]
    fn an_all_day_event_made_timed_gets_the_display_time_zone() {
        let day = StoredWhen::new(
            When::AllDay {
                start: "2026-10-05".parse().unwrap(),
                end: "2026-10-06".parse().unwrap(),
            },
            NEW_YORK,
        )
        .unwrap();

        let edited = day
            .edit(timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"), BERLIN)
            .unwrap();

        assert_eq!(
            edited,
            StoredWhen::timed_in(
                "2026-10-05T09:00:00",
                "2026-10-05T10:00:00",
                "Europe/Berlin"
            )
        );
        assert_eq!(day.columns().start_zone, None);
    }

    /// An all-day Event with a zone would lose it when written back, so it
    /// doesn't read; the schema's `CHECK` keeps it out of the Local Store.
    #[test]
    fn an_all_day_time_with_a_zone_doesnt_read() {
        let mut columns = StoredWhen::all_day("2026-10-05", "2026-10-06").columns();
        assert!(StoredWhen::read(&columns).is_ok());

        columns.end_zone = Some("Europe/Berlin".to_owned());

        assert_eq!(StoredWhen::read(&columns), Err("end_zone"));
    }
}
