//! The Event Schedule: an Event's Event Times with its Repeat Rule and the
//! excluded dates of its cancelled Occurrences.

use chrono::NaiveDateTime;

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

    /// The original start of the Occurrence that `original`, the original
    /// start of one as a file or a server gives it, names (ADR 0022): for a
    /// Recurring Event's timed start and a wall time in another zone, the
    /// Occurrence its rule gives that starts at the same instant
    /// ([`rule::start_at_instant`], ticket 252); otherwise, or where none
    /// does, as [`original_start`] converts it.
    pub(crate) fn original_start(&self, original: &Time) -> NaiveDateTime {
        if let (EventTimes::Timed { start_zone, .. }, &Time::Wall(wall, Some(zone)), Some(rule)) =
            (self.times, original, self.rule())
            && zone != start_zone
            && let Some(start) = rule::start_at_instant(rule, instant(wall, zone), start_zone)
        {
            return start;
        }
        original_start(original, &self.times)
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
    /// ([`Self::original_start`]): [`CoreError::InvalidRepeat`] when the
    /// rule doesn't build there.
    ///
    /// [`CoreError::InvalidRepeat`]: crate::CoreError::InvalidRepeat
    pub(crate) fn at(&self, times: EventTimes) -> Result<Self> {
        let Some(repeat) = &self.repeat else {
            return Ok(Self::once(times));
        };
        let moved = Self::repeating(times, repeat.rule.text().to_owned())?;
        let excluded = (repeat.excluded.iter())
            .map(|start| moved.original_start(&original_at(start, &self.times)));
        Ok(moved.excluding(excluded))
    }
}
