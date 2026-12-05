//! A Recurring Event's excluded dates (ticket 219): the original starts of
//! its cancelled Occurrences, as a set. They are part of its Event Schedule
//! ([`super::EventSchedule`]), which alone holds them, so their zone and
//! kind are those of its times (ADR 0022, ticket 257). The Local Store
//! keeps them as one text without a zone, sorted and each once; this module
//! alone splits and joins that text.

use std::collections::BTreeSet;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

use super::times::{WALL_TIME, wall_text};

/// A Recurring Event's excluded dates: the original starts of its cancelled
/// Occurrences as the repeat rule's steps give them, wall times in the Event
/// Time Zone of its start, or midnight for an all-day one, each once. Its
/// Event Schedule keeps them of its start's kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ExcludedDates(BTreeSet<NaiveDateTime>);

impl ExcludedDates {
    /// The excluded dates in `text`, as the Local Store keeps them beside an
    /// all-day start when `all_day`, untrusted: dates for an all-day start,
    /// otherwise wall times without a zone, separated by commas, in any
    /// order, with repeats, spaces and empty entries ignored. None when one
    /// doesn't read as that kind, as a date beside a timed start, which
    /// would read as midnight and cancel nothing.
    pub(super) fn read(text: &str, all_day: bool) -> Option<Self> {
        text.split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(|entry| match all_day {
                true => (entry.parse::<NaiveDate>().ok()).map(|date| date.and_time(NaiveTime::MIN)),
                false => NaiveDateTime::parse_from_str(entry, WALL_TIME).ok(),
            })
            .collect()
    }

    /// The text the Local Store writes, of an all-day start's kind when
    /// `all_day`: sorted, each once, separated by commas.
    pub(super) fn to_text(&self, all_day: bool) -> String {
        let entries: Vec<String> = (self.iter())
            .map(|start| match all_day {
                true => start.date().to_string(),
                false => wall_text(start),
            })
            .collect();
        entries.join(",")
    }

    /// The original starts, sorted.
    pub(super) fn iter(&self) -> impl Iterator<Item = NaiveDateTime> + '_ {
        self.0.iter().copied()
    }

    pub(super) fn contains(&self, start: NaiveDateTime) -> bool {
        self.0.contains(&start)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl FromIterator<NaiveDateTime> for ExcludedDates {
    fn from_iter<T: IntoIterator<Item = NaiveDateTime>>(starts: T) -> Self {
        Self(starts.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_as_written_sorted_and_each_once() {
        let times = ExcludedDates::read(
            " 2026-10-19T09:00:00,2026-10-12T9:0:0,,2026-10-12T09:00:00",
            false,
        )
        .unwrap();
        let dates = ExcludedDates::read("2026-10-19, 2026-10-12,2026-10-12", true).unwrap();

        let text = times.to_text(false);
        assert_eq!(text, "2026-10-12T09:00:00,2026-10-19T09:00:00");
        assert_eq!(ExcludedDates::read(&text, false), Some(times));
        let text = dates.to_text(true);
        assert_eq!(text, "2026-10-12,2026-10-19");
        assert_eq!(ExcludedDates::read(&text, true), Some(dates));
    }

    /// One that doesn't read, or is of the other kind than its start, fails
    /// them all, so that none is left out: an Occurrence the user cancelled
    /// would come back (ADR 0022).
    #[test]
    fn one_that_doesnt_read_as_its_starts_kind_fails_the_read() {
        for (entry, all_day) in [
            ("yesterday", false),
            ("2026-10-19T09:00:00[Europe/Berlin]", false),
            ("2026-10-19", false),
            ("2026-10-19T00:00:00", true),
        ] {
            let first = if all_day {
                "2026-10-12"
            } else {
                "2026-10-12T09:00:00"
            };
            let text = format!("{first},{entry}");
            assert_eq!(ExcludedDates::read(&text, all_day), None, "{entry}");
        }
    }
}
