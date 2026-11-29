//! Recurring Events: their repeat rules and the Occurrences those give.
//!
//! A Recurring Event keeps its rule as an RFC 5545 `RRULE` value, with
//! `UNTIL` as RFC 5545 asks: a date for an all-day Event, a UTC time for a
//! timed one. Rules are expanded in wall time in the Event Time Zone of the
//! start (ADR 0007), so a weekly meeting at 9:00 stays at 9:00 when the clocks
//! change. The `rrule` library expands them; it is given wall times dressed
//! as UTC, so that its own time zone handling never comes into it.
//!
//! A rule is stored text, untrusted like every stored field: one FreeCal
//! can't read gives no further Occurrences, so its Event shows as its first
//! Occurrence only.
//!
//! A leaf of the Event module: outside it, only [`span`], [`imported`] and,
//! for writing iCalendar, [`written`] and [`cancelled_starts`] are open.
//! Recurrence IDs here are in the Normal Form ([`super::recurrence_id`]).

use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use chrono_tz::Tz;
use rrule::{RRule, RRuleSet, Unvalidated};
use serde::{Deserialize, Serialize};

use super::when::{
    EventFields, StoredRange, StoredWhen, WALL_TIME, date_seconds, instant, wall_text,
};
use super::{ExcludedDates, NormalForm};
use crate::ical::read::Time;
use crate::{CoreError, Result};

/// A repeat rule as the editor sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Repeat {
    pub frequency: Frequency,
    /// Every how many days, weeks, months or years; at least 1.
    pub interval: u16,
    pub end: RepeatEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    fn rrule(self) -> rrule::Frequency {
        match self {
            Frequency::Daily => rrule::Frequency::Daily,
            Frequency::Weekly => rrule::Frequency::Weekly,
            Frequency::Monthly => rrule::Frequency::Monthly,
            Frequency::Yearly => rrule::Frequency::Yearly,
        }
    }

    fn of(frequency: rrule::Frequency) -> Option<Self> {
        match frequency {
            rrule::Frequency::Daily => Some(Frequency::Daily),
            rrule::Frequency::Weekly => Some(Frequency::Weekly),
            rrule::Frequency::Monthly => Some(Frequency::Monthly),
            rrule::Frequency::Yearly => Some(Frequency::Yearly),
            _ => None,
        }
    }
}

/// When a Recurring Event stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RepeatEnd {
    Never,
    /// Its last Occurrence starts on this date or before, in its Event Time
    /// Zone.
    Until {
        date: NaiveDate,
    },
    /// After this many Occurrences, cancelled ones included; at least 1.
    Count {
        count: u32,
    },
}

/// The rule parts the editor sets. Any other part, such as `BYDAY`, makes a
/// rule custom.
const EDITOR_PARTS: &[&str] = &["FREQ", "INTERVAL", "COUNT", "UNTIL"];

/// How a stored rule reads in the editor: the [`Repeat`] it shows, none for a
/// rule it can't show at all, such as an hourly one, and whether the rule
/// has more than the editor shows.
pub(super) fn repeat_of(fields: &EventFields) -> Result<(Option<Repeat>, bool)> {
    let Some(rule) = stored(fields)? else {
        return Ok((None, false));
    };
    let custom = rule
        .parts
        .iter()
        .any(|(key, _)| !EDITOR_PARTS.contains(&key.as_str()) && key != "WKST");
    let Some(frequency) = Frequency::of(rule.rrule.get_freq()) else {
        return Ok((None, true));
    };
    let end = match (rule.rrule.get_count(), rule.until_wall(&fields.when)?) {
        (Some(count), _) => RepeatEnd::Count { count },
        (None, Some(until)) => RepeatEnd::Until { date: until.date() },
        (None, None) => RepeatEnd::Never,
    };
    let repeat = Repeat {
        frequency,
        interval: rule.rrule.get_interval(),
        end,
    };
    Ok((Some(repeat), custom))
}

/// The rule text for `repeat` on an Event at `when`. The parts of `kept`,
/// the rule the Event had, that the editor doesn't set are kept while the
/// frequency stays, so that "every 2 weeks on Sunday and Tuesday" made
/// weekly stays on Sunday and Tuesday. Rules keep their own `WKST`; new
/// rules get RFC 5545's default, Monday.
pub(super) fn rule_text(repeat: Repeat, kept: Option<&str>, when: &StoredWhen) -> Result<String> {
    let start = first_start(when)?;
    let valid = repeat.interval >= 1
        && match repeat.end {
            RepeatEnd::Never => true,
            RepeatEnd::Count { count } => count >= 1,
            RepeatEnd::Until { date } => date >= start.date(),
        };
    if !valid {
        return Err(CoreError::InvalidRepeat);
    }
    let frequency = repeat.frequency.rrule();
    let kept = match kept.map(Rule::read).transpose()? {
        Some(rule) if rule.rrule.get_freq() == frequency => Some(
            RRule::<Unvalidated>::from_str(&rule.without(&["INTERVAL", "COUNT"]))
                .map_err(|_| CoreError::UnreadableRule)?,
        ),
        _ => None,
    };
    let mut rrule = kept
        .unwrap_or_else(|| RRule::new(frequency))
        .interval(repeat.interval);
    if let RepeatEnd::Count { count } = repeat.end {
        rrule = rrule.count(count);
    }
    let mut text = rrule.to_string();
    if let RepeatEnd::Until { date } = repeat.end {
        // RFC 5545: a date for an all-day Event, otherwise the UTC instant,
        // here the end of that day in the Event Time Zone.
        let until = if when.all_day {
            date.format("%Y%m%d").to_string()
        } else {
            let zone = start_zone(when)?;
            instant(end_of_day(date), zone)
                .format("%Y%m%dT%H%M%SZ")
                .to_string()
        };
        text.push_str(&format!(";UNTIL={until}"));
    }
    Ok(text)
}

/// A rule from a file as FreeCal stores it: the rule as obtained, but with
/// an `UNTIL` in the form RFC 5545 asks for the Event at `when`, where one
/// without a zone is read in the Event Time Zone. None when FreeCal can't
/// expand it.
pub(crate) fn imported(text: &str, when: &StoredWhen) -> Option<String> {
    let rule = Rule::parse(text)?;
    let mut stored = rule.without(&[]);
    if let Some(until) = rule.until_wall(when).ok()? {
        stored.push_str(&format!(";UNTIL={}", until_value(until, when).ok()?));
    }
    OccurrenceStarts::new(Rule::parse(&stored)?, when).ok()??;
    Some(stored)
}

/// The `UNTIL` value for the last start `until`, a wall time in the start's
/// zone of the Event at `when`, in the form RFC 5545 asks for it: a date for
/// an all-day Event, otherwise the UTC instant.
fn until_value(until: NaiveDateTime, when: &StoredWhen) -> Result<String> {
    Ok(if when.all_day {
        until.format("%Y%m%d").to_string()
    } else {
        instant(until, start_zone(when)?)
            .format("%Y%m%dT%H%M%SZ")
            .to_string()
    })
}

/// The last second of `date`: the last start an `UNTIL` date allows.
fn end_of_day(date: NaiveDate) -> NaiveDateTime {
    date.and_time(NaiveTime::MIN) + TimeDelta::days(1) - TimeDelta::seconds(1)
}

/// A Recurring Event's rule as an `RRULE` value to write: its parts as
/// stored, `UNTIL` included; none when it has none. A stored rule is
/// untrusted, so one holding characters a rule can't hold is one FreeCal
/// can't expand too, [`CoreError::UnreadableRule`].
pub(crate) fn written(fields: &EventFields) -> Result<Option<String>> {
    let Some(rule) = stored(fields)? else {
        return Ok(None);
    };
    OccurrenceStarts::of(fields)?;
    let text = rule
        .parts
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(";");
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '=' | ';' | ',' | '+' | '-');
    if !text.chars().all(allowed) {
        return Err(CoreError::UnreadableRule);
    }
    Ok(Some(text))
}

/// The starts of a Recurring Event's cancelled Occurrences, from their
/// recurrence IDs in the Normal Form, midnight for a date.
pub(crate) fn cancelled_starts(fields: &EventFields) -> Vec<NaiveDateTime> {
    fields.exdates.starts().collect()
}

/// The span of an Event's Occurrences: its derived start and end as Unix
/// seconds (see [`StoredWhen::instants`]), for a Recurring Event the start of
/// its first Occurrence and the end of its last, `i64::MAX` when it never
/// ends.
pub(crate) fn span(fields: &EventFields) -> Result<(i64, i64)> {
    let first = fields.when.instants()?;
    let Some(starts) = OccurrenceStarts::of(fields)? else {
        return Ok(first);
    };
    if !starts.ends {
        return Ok((first.0, i64::MAX));
    }
    let mut end = first.1;
    for (index, start) in starts.into_iter().enumerate() {
        if index >= MAX_COUNTED {
            return Ok((first.0, i64::MAX));
        }
        end = end.max(occurrence(&fields.when, start)?.instants()?.1);
    }
    Ok((first.0, end))
}

/// The most Occurrences [`span`] counts to find the last one, and
/// [`occurrences_in`] walks to find those in a range; a rule with more
/// counts as never ending.
const MAX_COUNTED: usize = 50_000;

/// The Occurrences of a Recurring Event in `range`, each with its
/// recurrence ID, the text of its original start as the Local Store writes
/// starts. Without those cancelled in its `exdates` and those in
/// `exceptions`, the recurrence IDs of its changed Occurrences, which are
/// Events of their own. None for an Event that doesn't repeat.
pub(super) fn occurrences_in(
    fields: &EventFields,
    exceptions: &[NormalForm],
    range: &StoredRange,
) -> Result<Option<Vec<(String, StoredWhen)>>> {
    let Some(starts) = OccurrenceStarts::of(fields)? else {
        return Ok(None);
    };
    let skipped: Vec<NaiveDateTime> = (fields.exdates.starts())
        .chain(
            // No failure: an Exception's Normal Form is computed against
            // this Recurring Event, so it reads as a start (ticket 225).
            exceptions
                .iter()
                .map(NormalForm::as_str)
                .filter_map(start_of_id),
        )
        .collect();
    let last_day = range.to_day_seconds + TimeDelta::days(2).num_seconds();
    let mut found = Vec::new();
    // An hourly rule from long ago would otherwise walk for ever; one with
    // more starts than are counted has none further in the range.
    for start in starts.into_iter().take(MAX_COUNTED) {
        if date_seconds(start.date()) > last_day {
            break;
        }
        if skipped.contains(&start) {
            continue;
        }
        let when = occurrence(&fields.when, start)?;
        if range.overlaps(when.all_day, when.instants()?) {
            found.push((when.start.clone(), when));
        }
    }
    Ok(Some(found))
}

/// The time of the Occurrence of a Recurring Event with the recurrence ID
/// `id`, as its rule gives it; none when the rule gives no such Occurrence
/// or it is cancelled.
pub(super) fn occurrence_at(fields: &EventFields, id: &str) -> Result<Option<StoredWhen>> {
    let (Some(starts), Some(wanted)) = (OccurrenceStarts::of(fields)?, start_of_id(id)) else {
        return Ok(None);
    };
    if fields.exdates.starts().any(|cancelled| cancelled == wanted) {
        return Ok(None);
    }
    for start in starts.into_iter().take(MAX_COUNTED) {
        if start == wanted {
            return occurrence(&fields.when, start).map(Some);
        }
        if start > wanted {
            break;
        }
    }
    Ok(None)
}

/// A rule of an Event whose first Occurrence moved from `from` to `to`, with
/// the days it names moved by as many days: "Mondays and Wednesdays" a day
/// later is "Tuesdays and Thursdays", "the 5th" the 6th. A day of the month
/// moved outside 1 to 31 can't be kept, and the rule repeats from its start
/// instead. Its `UNTIL` does as `end_date` says.
pub(super) fn rule_moved(
    text: &str,
    from: &StoredWhen,
    to: &StoredWhen,
    end_date: EndDate,
) -> Result<String> {
    let rule = Rule::read(text)?;
    let (from_start, to_start) = (first_start(from)?, first_start(to)?);
    if to_start == from_start && from.all_day == to.all_day {
        return Ok(text.to_owned());
    }
    let days = (to_start.date() - from_start.date()).num_days();
    let until = rule.until_wall(from)?.map(|until| {
        let moved = match end_date {
            EndDate::MovesWithStart if until == end_of_day(until.date()) => {
                until + TimeDelta::days(days)
            }
            EndDate::MovesWithStart => until + (to_start - from_start),
            EndDate::Stays => end_of_day(until.date()),
        };
        until_value(moved, to)
    });
    let until = until.transpose()?;
    let mut parts = Vec::new();
    for (key, value) in &rule.parts {
        let value = match key.as_str() {
            "BYDAY" => value
                .split(',')
                .map(|day| weekday_moved(day, days).ok_or(CoreError::UnreadableRule))
                .collect::<Result<Vec<_>>>()?
                .join(","),
            "BYMONTHDAY" => {
                // A day moved outside 1 to 31 leaves the part out, as the
                // doc says: the rule then repeats from its start.
                let moved = value
                    .split(',')
                    .map(|day| month_day_moved(day, days))
                    .collect::<Result<Option<Vec<_>>>>()?;
                let Some(moved) = moved else { continue };
                moved.join(",")
            }
            "UNTIL" => until.clone().unwrap_or_else(|| value.clone()),
            _ => value.clone(),
        };
        parts.push(format!("{key}={value}"));
    }
    Ok(parts.join(";"))
}

/// What moving a Recurring Event does to the end date of its rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EndDate {
    /// It moves with the start, so that the rule keeps its last Occurrence:
    /// the end of a day, as a date gives it and as the editor sets it, by as
    /// many days, any other time by as much time. A move in the grid.
    MovesWithStart,
    /// It stays the date it is, as the end of that day: the editor shows it
    /// and the user changes it there.
    Stays,
}

const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// A `BYDAY` value, such as `MO` or `-1FR`, `days` later; its ordinal stays.
fn weekday_moved(value: &str, days: i64) -> Option<String> {
    let value = value.trim();
    let (ordinal, day) = value.split_at(value.len().checked_sub(2)?);
    let index = WEEKDAYS
        .iter()
        .position(|known| known.eq_ignore_ascii_case(day))?;
    let moved = (index as i64 + days).rem_euclid(7) as usize;
    Some(format!("{ordinal}{}", WEEKDAYS[moved]))
}

/// A `BYMONTHDAY` value `days` later; none when it leaves 1 to 31. Days
/// counted from the end of the month stay.
fn month_day_moved(value: &str, days: i64) -> Result<Option<String>> {
    let day: i64 = value
        .trim()
        .parse()
        .map_err(|_| CoreError::UnreadableRule)?;
    if day < 0 {
        return Ok(Some(day.to_string()));
    }
    Ok((1..=31)
        .contains(&(day + days))
        .then(|| (day + days).to_string()))
}

/// Whether a Recurring Event's rule gives no Occurrence at all.
pub(super) fn gives_none(fields: &EventFields) -> Result<bool> {
    Ok(OccurrenceStarts::of(fields)?.is_some_and(|starts| starts.into_iter().next().is_none()))
}

/// `when` changed as the change from `from` to `to` changed another time:
/// its start and its end moved by as much as theirs, in wall time. A change
/// between all-day and timed puts `to` on `when`'s date instead.
pub(super) fn shifted(when: &StoredWhen, from: &StoredWhen, to: &StoredWhen) -> Result<StoredWhen> {
    if when.all_day != from.all_day || from.all_day != to.all_day {
        let days = first_start(when)?.date() - first_start(from)?.date();
        return occurrence(to, first_start(to)? + days);
    }
    let start = first_start(when)? + (first_start(to)? - first_start(from)?);
    let end = last_end(when)? + (last_end(to)? - last_end(from)?);
    let valid = if when.all_day {
        end > start
    } else {
        end >= start
    };
    if !valid {
        return Err(CoreError::EndBeforeStart);
    }
    let text = |time: NaiveDateTime| {
        if when.all_day {
            time.date().to_string()
        } else {
            wall_text(time)
        }
    };
    Ok(StoredWhen {
        start: text(start),
        end: text(end),
        ..when.clone()
    })
}

/// `when` changed as [`shifted`] changes it, but where that would end it
/// before it starts, its start moved by as much and its length kept.
pub(super) fn shifted_or_moved(
    when: &StoredWhen,
    from: &StoredWhen,
    to: &StoredWhen,
) -> Result<StoredWhen> {
    match shifted(when, from, to) {
        Err(CoreError::EndBeforeStart) => occurrence(
            when,
            first_start(when)? + (first_start(to)? - first_start(from)?),
        ),
        shifted => shifted,
    }
}

/// The original start the recurrence ID `id` of a Recurring Event names,
/// moved by as much as its first Occurrence moved from `from` to `to`;
/// none when `id` isn't one.
pub(super) fn moved_original(id: &str, from: &StoredWhen, to: &StoredWhen) -> Result<Option<Time>> {
    let Some(start) = start_of_id(id) else {
        return Ok(None);
    };
    let start = start + (first_start(to)? - first_start(from)?);
    Ok(Some(original_at(start, to.all_day)))
}

/// A Recurring Event's excluded dates `dates`, moved by as much as its
/// first Occurrence moved from `from` to `to`.
pub(super) fn moved_dates(
    dates: &ExcludedDates,
    from: &StoredWhen,
    to: &StoredWhen,
) -> Result<ExcludedDates> {
    let by = first_start(to)? - first_start(from)?;
    let moved = |start| NormalForm::of(original_at(start + by, to.all_day));
    Ok(dates.starts().map(moved).collect())
}

/// The original start of the first Occurrence of an Event at `when`, in
/// the Normal Form.
pub(super) fn first_original(when: &StoredWhen) -> Result<Time> {
    Ok(original_at(first_start(when)?, when.all_day))
}

/// The original start in the Normal Form of an Occurrence starting at
/// `start`: its date when it is all-day.
fn original_at(start: NaiveDateTime, all_day: bool) -> Time {
    if all_day {
        Time::Date(start.date())
    } else {
        Time::Wall(start, None)
    }
}

/// Whether the recurrence ID `id` names the same Occurrence as `split` or a
/// later one. One that isn't a recurrence ID is never later.
pub(super) fn is_from(id: &str, split: &str) -> bool {
    match (start_of_id(id), start_of_id(split)) {
        (Some(id), Some(split)) => id >= split,
        _ => false,
    }
}

/// A Recurring Event's rule for its Occurrences from the one with the
/// recurrence ID `id` on: a `COUNT` less the Occurrences before it.
pub(super) fn rule_from(fields: &EventFields, id: &str) -> Result<Option<String>> {
    let (Some(text), Some(rule)) = (fields.rule.as_deref(), stored(fields)?) else {
        return Ok(None);
    };
    let (Some(start), Some(count)) = (start_of_id(id), rule.rrule.get_count()) else {
        return Ok(Some(text.to_owned()));
    };
    let without_count = rule.without(&["COUNT"]);
    let before = OccurrenceStarts::expand(rule, &fields.when)?
        .into_iter()
        .take(MAX_COUNTED)
        .take_while(|earlier| *earlier < start)
        .count();
    // `before` is at most MAX_COUNTED, which fits.
    let left = count.saturating_sub(u32::try_from(before).unwrap_or(u32::MAX));
    Ok(Some(format!("{without_count};COUNT={}", left.max(1))))
}

/// A Recurring Event's rule ended with the last Occurrence before the one
/// with the recurrence ID `id`; none when it has no rule, `id` isn't one,
/// or there is none before.
pub(super) fn rule_until(fields: &EventFields, id: &str) -> Result<Option<String>> {
    let (Some(rule), Some(start)) = (stored(fields)?, start_of_id(id)) else {
        return Ok(None);
    };
    let without_count = rule.without(&["COUNT"]);
    let Some(last) = OccurrenceStarts::expand(rule, &fields.when)?
        .into_iter()
        .take(MAX_COUNTED)
        .take_while(|earlier| *earlier < start)
        .last()
    else {
        return Ok(None);
    };
    let until = until_value(last, &fields.when)?;
    Ok(Some(format!("{without_count};UNTIL={until}")))
}

/// The start a recurrence ID in the Normal Form names, midnight for a
/// date.
pub(super) fn start_of_id(id: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(id, WALL_TIME)
        .ok()
        .or_else(|| Some(id.parse::<NaiveDate>().ok()?.and_time(NaiveTime::MIN)))
}

/// The Occurrence of an Event at `when` that starts at `start`, a wall time
/// in its start's zone (midnight for an all-day Event). It lasts as long as
/// the Event in wall time, so that a meeting from 9:00 to 10:00 keeps those
/// times when the clocks change; one that ends in another zone, such as a
/// flight, keeps its exact length.
fn occurrence(when: &StoredWhen, start: NaiveDateTime) -> Result<StoredWhen> {
    let first = first_start(when)?;
    if when.all_day {
        let length = when
            .end
            .parse::<NaiveDate>()
            .map_err(|_| unreadable(when))?
            - first.date();
        return Ok(StoredWhen {
            start: start.date().to_string(),
            end: (start.date() + length).to_string(),
            ..when.clone()
        });
    }
    let end = NaiveDateTime::parse_from_str(&when.end, WALL_TIME).map_err(|_| unreadable(when))?;
    let end = if when.start_zone == when.end_zone {
        start + (end - first)
    } else {
        let zone = start_zone(when)?;
        let end_zone: Tz = when
            .end_zone
            .as_deref()
            .and_then(|name| name.parse().ok())
            .ok_or_else(|| unreadable(when))?;
        let length = instant(end, end_zone) - instant(first, zone);
        (instant(start, zone) + length)
            .with_timezone(&end_zone)
            .naive_local()
    };
    Ok(StoredWhen {
        start: wall_text(start),
        end: wall_text(end),
        ..when.clone()
    })
}

/// The start of an Event's first Occurrence, midnight for an all-day one.
fn first_start(when: &StoredWhen) -> Result<NaiveDateTime> {
    if when.all_day {
        let date = when
            .start
            .parse::<NaiveDate>()
            .map_err(|_| unreadable(when))?;
        Ok(date.and_time(NaiveTime::MIN))
    } else {
        NaiveDateTime::parse_from_str(&when.start, WALL_TIME).map_err(|_| unreadable(when))
    }
}

/// The end of an Event, midnight for an all-day one.
fn last_end(when: &StoredWhen) -> Result<NaiveDateTime> {
    if when.all_day {
        let date = when
            .end
            .parse::<NaiveDate>()
            .map_err(|_| unreadable(when))?;
        Ok(date.and_time(NaiveTime::MIN))
    } else {
        NaiveDateTime::parse_from_str(&when.end, WALL_TIME).map_err(|_| unreadable(when))
    }
}

fn start_zone(when: &StoredWhen) -> Result<Tz> {
    when.start_zone
        .as_deref()
        .and_then(|name| name.parse().ok())
        .ok_or_else(|| unreadable(when))
}

fn unreadable(when: &StoredWhen) -> CoreError {
    CoreError::UnreadableEventTime(format!("{} – {}", when.start, when.end))
}

/// An Event's stored rule; none when it has none.
fn stored(fields: &EventFields) -> Result<Option<Rule>> {
    fields.rule.as_deref().map(Rule::read).transpose()
}

/// The starts a Recurring Event's rule gives, in order, as wall times in its
/// start's zone. Cancelled ones are among them.
struct OccurrenceStarts {
    set: RRuleSet,
    /// Whether the rule has a `COUNT` or an `UNTIL`.
    ends: bool,
}

impl OccurrenceStarts {
    /// None for an Event without a rule; [`CoreError::UnreadableRule`] for
    /// one FreeCal can't expand, which the reader never stores.
    fn of(fields: &EventFields) -> Result<Option<Self>> {
        let Some(rule) = stored(fields)? else {
            return Ok(None);
        };
        Self::expand(rule, &fields.when).map(Some)
    }

    /// The starts of a stored `rule` at `when`: [`CoreError::UnreadableRule`]
    /// for one FreeCal can't expand, which the reader never stores.
    fn expand(rule: Rule, when: &StoredWhen) -> Result<Self> {
        Self::new(rule, when)?.ok_or(CoreError::UnreadableRule)
    }

    /// None for a rule FreeCal can't expand at `when`: the reader's attempt
    /// (see [`imported`]); a time of `when` that doesn't read is its error.
    fn new(rule: Rule, when: &StoredWhen) -> Result<Option<Self>> {
        let ends = rule.rrule.get_count().is_some() || rule.until.is_some();
        let start = first_start(when)?;
        let until = rule.until_wall(when)?;
        let mut rrule = rule.rrule;
        if let Some(until) = until {
            rrule = rrule.until(dressed(until));
        }
        let Ok(set) = rrule.build(dressed(start)) else {
            return Ok(None);
        };
        Ok(Some(Self {
            set: set.limit(),
            ends,
        }))
    }
}

impl IntoIterator for OccurrenceStarts {
    type Item = NaiveDateTime;
    type IntoIter = Box<dyn Iterator<Item = NaiveDateTime>>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.set.into_iter().map(|start| start.naive_utc()))
    }
}

/// A wall time dressed as UTC for the `rrule` library.
fn dressed(wall: NaiveDateTime) -> chrono::DateTime<rrule::Tz> {
    rrule::Tz::UTC.from_utc_datetime(&wall)
}

/// A stored rule, read: its parts in order with upper-case names, the rule
/// without `UNTIL` for the `rrule` library, and the `UNTIL` FreeCal reads
/// itself, because the library reads one without a zone in the system's.
struct Rule {
    parts: Vec<(String, String)>,
    rrule: RRule<Unvalidated>,
    until: Option<Until>,
}

enum Until {
    /// The instant, as a UTC wall time.
    Utc(NaiveDateTime),
    Date(NaiveDate),
    Floating(NaiveDateTime),
}

impl Rule {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix("RRULE:").unwrap_or(text);
        let mut parts = Vec::new();
        for part in text.split(';').filter(|part| !part.trim().is_empty()) {
            let (key, value) = part.split_once('=')?;
            parts.push((key.trim().to_ascii_uppercase(), value.trim().to_owned()));
        }
        let until = match parts.iter().find(|(key, _)| key == "UNTIL") {
            None => None,
            Some((_, value)) => Some(Until::parse(value)?),
        };
        let rule = Self {
            parts,
            rrule: RRule::new(rrule::Frequency::Daily),
            until,
        };
        let rrule = RRule::<Unvalidated>::from_str(&rule.without(&[])).ok()?;
        Some(Self { rrule, ..rule })
    }

    /// A stored rule, which the reader stored only as one FreeCal expands.
    fn read(text: &str) -> Result<Self> {
        Self::parse(text).ok_or(CoreError::UnreadableRule)
    }

    /// The rule's text without `UNTIL` and the parts `left_out`.
    fn without(&self, left_out: &[&str]) -> String {
        self.parts
            .iter()
            .filter(|(key, _)| key != "UNTIL" && !left_out.contains(&key.as_str()))
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// The last start `UNTIL` allows, as a wall time in the start's zone of
    /// the Event at `when`; a date allows its whole day.
    fn until_wall(&self, when: &StoredWhen) -> Result<Option<NaiveDateTime>> {
        let Some(until) = self.until.as_ref() else {
            return Ok(None);
        };
        Ok(Some(match until {
            Until::Utc(utc) if when.all_day => *utc,
            Until::Utc(utc) => {
                let zone = start_zone(when)?;
                zone.from_utc_datetime(utc).naive_local()
            }
            Until::Date(date) => end_of_day(*date),
            Until::Floating(wall) => *wall,
        }))
    }
}

impl Until {
    fn parse(value: &str) -> Option<Self> {
        if let Some(utc) = value.strip_suffix('Z') {
            return NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S")
                .ok()
                .map(Until::Utc);
        }
        if value.contains('T') {
            return NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
                .ok()
                .map(Until::Floating);
        }
        NaiveDate::parse_from_str(value, "%Y%m%d")
            .ok()
            .map(Until::Date)
    }
}
