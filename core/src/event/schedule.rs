//! The Event Schedule: an Event's Event Times with its Repeat Rule and the
//! excluded dates of its cancelled Occurrences.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDateTime, Utc};

use super::excluded_dates::ExcludedDates;
use super::recurrence_id::{of_start_kind, original_at, original_start};
use super::times::instant;
use super::{EventTimes, RepeatRule, rule};
use crate::Result;
use crate::ical::read::Time;

/// An Event Schedule: an Event's Event Times and, for a Recurring Event, its
/// Repeat Rule built at them with its excluded dates, wall times of the kind
/// and in the zone of its start (ADR 0022). The fields are private and
/// nothing here takes a built [`RepeatRule`] or excluded dates without the
/// times, so no Event has a rule built at other times than its own, excluded
/// dates of another kind than its start, or excluded dates without a rule.
#[derive(Debug, Clone)]
pub(crate) struct EventSchedule {
    times: EventTimes,
    repeat: Option<Repeating>,
}

/// A Recurring Event's rule with its excluded dates.
#[derive(Debug, Clone)]
struct Repeating {
    rule: RepeatRule,
    excluded: ExcludedDates,
}

impl EventSchedule {
    /// The Event Schedule at `times` of an Event that doesn't repeat.
    pub(crate) fn once(times: EventTimes) -> Self {
        Self {
            times,
            repeat: None,
        }
    }

    /// The Event Schedule at `times` of a Recurring Event with the rule `text`,
    /// none of its Occurrences cancelled: [`CoreError::InvalidRepeat`] when
    /// it doesn't build there ([`RepeatRule::build`]).
    ///
    /// [`CoreError::InvalidRepeat`]: crate::CoreError::InvalidRepeat
    pub(crate) fn repeating(times: EventTimes, text: String) -> Result<Self> {
        Self::excluding_at(times, text, ExcludedDates::default())
    }

    /// The Event Schedule at `times` of a Recurring Event with the rule
    /// `text` and the excluded dates `excluded`, of the kind of `times`.
    fn excluding_at(times: EventTimes, text: String, excluded: ExcludedDates) -> Result<Self> {
        let rule = RepeatRule::build(text, &times)?;
        Ok(Self {
            times,
            repeat: Some(Repeating { rule, excluded }),
        })
    }

    /// The Event Schedule the Local Store holds as `times`, the rule `rule`
    /// and the excluded dates `excluded`, untrusted; the column that doesn't
    /// read if one doesn't: `rrule` when the rule doesn't build at the
    /// times, `exdates` when an excluded date isn't of the start's kind
    /// ([`ExcludedDates::read`]) or there are some without a rule.
    pub(crate) fn read(
        times: EventTimes,
        rule: Option<String>,
        excluded: &str,
    ) -> std::result::Result<Self, &'static str> {
        let excluded = ExcludedDates::read(excluded, times.is_all_day()).ok_or("exdates")?;
        match rule {
            Some(text) => Self::excluding_at(times, text, excluded).map_err(|_| "rrule"),
            None if excluded.is_empty() => Ok(Self::once(times)),
            None => Err("exdates"),
        }
    }

    pub(crate) fn times(&self) -> &EventTimes {
        &self.times
    }

    pub(crate) fn rule(&self) -> Option<&RepeatRule> {
        self.repeat.as_ref().map(|repeat| &repeat.rule)
    }

    /// The original starts of a Recurring Event's cancelled Occurrences, as
    /// the repeat rule's steps give them, sorted; none for an Event that
    /// doesn't repeat.
    pub(crate) fn excluded(&self) -> impl Iterator<Item = NaiveDateTime> + '_ {
        (self.repeat.iter()).flat_map(|repeat| repeat.excluded.iter())
    }

    /// The excluded dates in the form RFC 5545 asks for beside the start, as
    /// `EXDATE` writes them: dates for an all-day Event, otherwise wall times
    /// in its Event Time Zone.
    pub(crate) fn excluded_originals(&self) -> Vec<Time> {
        (self.excluded())
            .map(|start| original_at(start, &self.times))
            .collect()
    }

    /// The original starts of the Occurrences that `originals`, original
    /// starts as a file or a server gives them, name (ADR 0022): for a
    /// Recurring Event's timed start and a wall time in another zone, the
    /// Occurrence its rule gives that starts at the same instant
    /// ([`rule::skipped_starts_at`], ticket 252); otherwise, or where none
    /// does, as [`original_start`] converts it. The rule is walked once for
    /// all of them.
    pub(crate) fn original_starts(&self, originals: &[Time]) -> Vec<NaiveDateTime> {
        let skipped = self.skipped_starts(originals);
        (originals.iter())
            .map(|original| self.original_start_beside(original, &skipped))
            .collect()
    }

    /// Each of `starts`, original starts beside this schedule's start, with
    /// the original start of `to` that names the same Occurrence, as an
    /// incoming one is named ([`Self::original_starts`]): `to`'s rule is
    /// walked once for all of them.
    pub(crate) fn original_starts_in(
        &self,
        starts: Vec<NaiveDateTime>,
        to: &Self,
    ) -> Vec<(NaiveDateTime, NaiveDateTime)> {
        let originals: Vec<Time> = (starts.iter())
            .map(|start| original_at(*start, &self.times))
            .collect();
        starts
            .into_iter()
            .zip(to.original_starts(&originals))
            .collect()
    }

    /// The original start `original` names, `skipped` holding the skipped
    /// wall times its instant names ([`Self::skipped_starts`]).
    pub(super) fn original_start_beside(
        &self,
        original: &Time,
        skipped: &BTreeMap<DateTime<Utc>, NaiveDateTime>,
    ) -> NaiveDateTime {
        (self.instant_in_another_zone(original))
            .and_then(|at| skipped.get(&at).copied())
            .unwrap_or_else(|| original_start(original, &self.times))
    }

    /// Of the instants of `originals` in another zone, those at which this
    /// Recurring Event has an Occurrence at a skipped wall time, with its
    /// original start ([`rule::skipped_starts_at`]).
    pub(super) fn skipped_starts<'a>(
        &self,
        originals: impl IntoIterator<Item = &'a Time>,
    ) -> BTreeMap<DateTime<Utc>, NaiveDateTime> {
        match (self.times, self.rule()) {
            (EventTimes::Timed { start_zone, .. }, Some(rule)) => rule::skipped_starts_at(
                rule,
                start_zone,
                (originals.into_iter())
                    .filter_map(|original| self.instant_in_another_zone(original)),
            ),
            _ => BTreeMap::new(),
        }
    }

    /// The instant of `original` when it is a wall time in another zone
    /// than this timed start's.
    fn instant_in_another_zone(&self, original: &Time) -> Option<DateTime<Utc>> {
        match (self.times, original) {
            (EventTimes::Timed { start_zone, .. }, &Time::Wall(wall, Some(zone)))
                if zone != start_zone =>
            {
                Some(instant(wall, zone))
            }
            _ => None,
        }
    }

    /// Whether the Occurrence with the original start `start` is cancelled.
    pub(crate) fn is_excluded(&self, start: NaiveDateTime) -> bool {
        (self.repeat.as_ref()).is_some_and(|repeat| repeat.excluded.contains(start))
    }

    /// This Event Schedule with the Occurrences whose original starts are
    /// `starts` cancelled too, each of the start's kind: an all-day Event's
    /// at midnight of its date. An Event that doesn't repeat has no
    /// Occurrence to cancel: the callers give `starts` only beside a rule
    /// (an edit's from its Recurring Event's rule, an import's `EXDATE`s
    /// only beside an `RRULE`), and a debug assertion checks it.
    pub(crate) fn excluding(&self, starts: impl IntoIterator<Item = NaiveDateTime>) -> Self {
        let mut schedule = self.clone();
        let starts = (starts.into_iter()).map(|start| of_start_kind(start, &self.times));
        match &mut schedule.repeat {
            Some(repeat) => repeat.excluded = repeat.excluded.iter().chain(starts).collect(),
            None => debug_assert!(
                starts.count() == 0,
                "excluded dates given to an Event that doesn't repeat"
            ),
        }
        schedule
    }

    /// The excluded dates as the Local Store keeps them: dates for an
    /// all-day Event, otherwise wall times without a zone.
    pub(crate) fn excluded_text(&self) -> String {
        (self.repeat.as_ref())
            .map(|repeat| repeat.excluded.to_text(self.times.is_all_day()))
            .unwrap_or_default()
    }

    /// This Event Schedule at `times`, its rule built again at them, and each
    /// excluded date put into their form as an incoming one is
    /// ([`Self::original_starts_in`]): [`CoreError::InvalidRepeat`] when the
    /// rule doesn't build there.
    ///
    /// [`CoreError::InvalidRepeat`]: crate::CoreError::InvalidRepeat
    pub(crate) fn at(&self, times: EventTimes) -> Result<Self> {
        let Some(repeat) = &self.repeat else {
            return Ok(Self::once(times));
        };
        let moved = Self::repeating(times, repeat.rule.text().to_owned())?;
        let excluded = self.original_starts_in(self.excluded().collect(), &moved);
        Ok(moved.excluding(excluded.into_iter().map(|(_, start)| start)))
    }
}

#[cfg(test)]
mod tests {
    use chrono_tz::Tz;

    use super::*;

    /// A daily Event from `start`, a wall time on 28 March 2026, in `zone`.
    fn daily(start: &str, zone: Tz) -> EventSchedule {
        let start = start.parse().unwrap();
        let times = EventTimes::Timed {
            start,
            start_zone: zone,
            end: start,
            end_zone: zone,
        };
        EventSchedule::repeating(times, "FREQ=DAILY;COUNT=3".to_owned()).unwrap()
    }

    fn wall(text: &str, zone: Tz) -> Time {
        Time::Wall(text.parse().unwrap(), Some(zone))
    }

    /// Ticket 252: of the original starts at the instant of the Occurrence
    /// in the skipped hour, the one in another zone names it, and one in
    /// the start's zone stays its own wall time, though they come together.
    #[test]
    fn only_a_time_in_another_zone_names_the_occurrence_in_the_skipped_hour() {
        let schedule = daily("2026-03-28T02:30:00", Tz::Europe__Berlin);

        let starts = schedule.original_starts(&[
            wall("2026-03-29T01:30:00", Tz::UTC),
            wall("2026-03-29T03:30:00", Tz::Europe__Berlin),
        ]);

        let expected = ["2026-03-29T02:30:00", "2026-03-29T03:30:00"];
        assert_eq!(starts, expected.map(|text| text.parse().unwrap()));
    }

    /// Ticket 252: a Recurring Event moved into a zone whose skipped hour
    /// one of its excluded dates falls in keeps that Occurrence cancelled.
    #[test]
    fn an_excluded_date_moved_into_the_skipped_hour_stays_excluded() {
        let in_utc = daily("2026-03-28T01:30:00", Tz::UTC)
            .excluding(["2026-03-29T01:30:00".parse().unwrap()]);

        let moved = in_utc.at(*daily("2026-03-28T02:30:00", Tz::Europe__Berlin).times());

        let excluded: Vec<_> = moved.unwrap().excluded().collect();
        assert_eq!(excluded, ["2026-03-29T02:30:00".parse().unwrap()]);
    }
}
