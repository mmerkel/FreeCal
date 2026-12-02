//! Recurring Events: their repeat rules and the Occurrences those give.
//!
//! A Recurring Event keeps its rule as an RFC 5545 `RRULE` value, with
//! `UNTIL` as RFC 5545 asks: a date for an all-day Event, a UTC time for a
//! timed one. Rules are expanded in wall time in the Event Time Zone of the
//! start (ADR 0007), so a weekly meeting at 9:00 stays at 9:00 when the clocks
//! change. The `rrule` library expands them; it is given wall times dressed
//! as UTC, so that its own time zone handling never comes into it.
//!
//! A rule is stored text, untrusted like every stored field: the Local
//! Store's reader builds it once, at its Event's times, into a [`RepeatRule`]
//! in the Event's [`EventSchedule`], and one that doesn't build stops FreeCal
//! (ADR 0021, case 1). The uses take the built rule and don't fail on it; a
//! rule an edit makes that doesn't build is [`CoreError::InvalidRepeat`].
//!
//! A leaf of the Event module: outside it, only [`RepeatRule`], [`span`],
//! and [`imported`] are open.
//! Recurrence IDs here are in the Normal Form ([`super::recurrence_id`]).

use std::str::FromStr;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use rrule::{RRule, RRuleSet, Unvalidated};
use serde::{Deserialize, Serialize};

use super::times::{EventFields, EventTimes, StoredRange, WALL_TIME, date_seconds, instant};
use super::{EventSchedule, ExcludedDates, NormalForm};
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
pub(super) fn repeat_of(fields: &EventFields) -> (Option<Repeat>, bool) {
    let Some(rule) = fields.rule().map(|built| &built.rule) else {
        return (None, false);
    };
    let custom = rule
        .parts
        .iter()
        .any(|(key, _)| !EDITOR_PARTS.contains(&key.as_str()) && key != "WKST");
    let Some(frequency) = Frequency::of(rule.rrule.get_freq()) else {
        return (None, true);
    };
    let end = match (rule.rrule.get_count(), rule.until_wall(fields.times())) {
        (Some(count), _) => RepeatEnd::Count { count },
        (None, Some(until)) => RepeatEnd::Until { date: until.date() },
        (None, None) => RepeatEnd::Never,
    };
    let repeat = Repeat {
        frequency,
        interval: rule.rrule.get_interval(),
        end,
    };
    (Some(repeat), custom)
}

/// The Event Schedule at `times` with the rule for `repeat`. The parts
/// of `kept`, the rule the Event had, that the editor doesn't set are kept
/// while the frequency stays, so that "every 2 weeks on Sunday and Tuesday" made
/// weekly stays on Sunday and Tuesday. Rules keep their own `WKST`; new
/// rules get RFC 5545's default, Monday.
pub(super) fn schedule_for(
    repeat: Repeat,
    kept: Option<&RepeatRule>,
    times: &EventTimes,
) -> Result<EventSchedule> {
    let start = times.first_start();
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
    let kept = match kept.map(|built| &built.rule) {
        Some(rule) if rule.rrule.get_freq() == frequency => Some(
            RRule::<Unvalidated>::from_str(&rule.without(&["INTERVAL", "COUNT"]))
                .map_err(|_| CoreError::InvalidRepeat)?,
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
        text.push_str(&format!(";UNTIL={}", until_value(end_of_day(date), times)));
    }
    EventSchedule::repeating(*times, text)
}

/// The Event Schedule at `times` with a rule from a file as FreeCal
/// stores it: the rule as obtained, but with an `UNTIL` in the form RFC 5545
/// asks for the Event at `times`, where one without a zone is read in the
/// Event Time Zone. None when FreeCal can't expand it.
pub(crate) fn imported(text: &str, times: &EventTimes) -> Option<EventSchedule> {
    let rule = Rule::parse(text)?;
    let mut stored = rule.without(&[]);
    // No failure: each `None` is the answer "FreeCal can't expand it", and
    // the reader keeps the rule in the Unimplemented Fields.
    if let Some(until) = rule.until_wall(times) {
        stored.push_str(&format!(";UNTIL={}", until_value(until, times)));
    }
    EventSchedule::repeating(*times, stored).ok()
}

/// The `UNTIL` value for the last start `until`, a wall time in the start's
/// zone of the Event at `times`, in the form RFC 5545 asks for it: a date for
/// an all-day Event, otherwise the UTC instant.
fn until_value(until: NaiveDateTime, times: &EventTimes) -> String {
    match *times {
        EventTimes::AllDay { .. } => until.format("%Y%m%d").to_string(),
        EventTimes::Timed { start_zone, .. } => instant(until, start_zone)
            .format("%Y%m%dT%H%M%SZ")
            .to_string(),
    }
}

/// The last second of `date`: the last start an `UNTIL` date allows.
fn end_of_day(date: NaiveDate) -> NaiveDateTime {
    date.and_time(NaiveTime::MIN) + TimeDelta::days(1) - TimeDelta::seconds(1)
}

/// The span of an Event's Occurrences: its derived start and end as Unix
/// seconds (see [`EventTimes::instants`]), for a Recurring Event the start of
/// its first Occurrence and the end of its last, `i64::MAX` when it never
/// ends.
pub(crate) fn span(fields: &EventFields) -> (i64, i64) {
    let first = fields.times().instants();
    let Some(rule) = fields.rule() else {
        return first;
    };
    if !rule.ends {
        return (first.0, i64::MAX);
    }
    let mut end = first.1;
    for (index, start) in rule.starts().enumerate() {
        if index >= MAX_COUNTED {
            return (first.0, i64::MAX);
        }
        end = end.max(occurrence(fields.times(), start).instants().1);
    }
    (first.0, end)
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
) -> Option<Vec<(String, EventTimes)>> {
    let starts = fields.rule()?.starts();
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
    for start in starts.take(MAX_COUNTED) {
        if date_seconds(start.date()) > last_day {
            break;
        }
        if skipped.contains(&start) {
            continue;
        }
        let times = occurrence(fields.times(), start);
        if range.overlaps(times.is_all_day(), times.instants()) {
            found.push((times.start_text(), times));
        }
    }
    Some(found)
}

/// The time of the Occurrence of a Recurring Event with the recurrence ID
/// `id`, as its rule gives it; none when the rule gives no such Occurrence
/// or it is cancelled.
pub(super) fn occurrence_at(fields: &EventFields, id: &str) -> Option<EventTimes> {
    let starts = fields.rule()?.starts();
    let wanted = start_of_id(id)?;
    if fields.exdates.starts().any(|cancelled| cancelled == wanted) {
        return None;
    }
    for start in starts.take(MAX_COUNTED) {
        if start == wanted {
            return Some(occurrence(fields.times(), start));
        }
        if start > wanted {
            break;
        }
    }
    None
}

/// The Event Schedule at `to` of an Event with the rule `text` whose first
/// Occurrence moved there from `from`, with the days the rule names moved by
/// as many days: "Mondays and Wednesdays" a day later is "Tuesdays and
/// Thursdays", "the 5th" the 6th. A day of the month moved outside 1 to 31
/// can't be kept, and the rule repeats from its start instead. Its `UNTIL`
/// does as `end_date` says.
pub(super) fn schedule_moved(
    text: &str,
    from: &EventTimes,
    to: &EventTimes,
    end_date: EndDate,
) -> Result<EventSchedule> {
    let rule = Rule::read(text)?;
    let (from_start, to_start) = (from.first_start(), to.first_start());
    if to_start == from_start && from.is_all_day() == to.is_all_day() {
        return EventSchedule::repeating(*to, text.to_owned());
    }
    let days = (to_start.date() - from_start.date()).num_days();
    let until = rule.until_wall(from).map(|until| {
        let moved = match end_date {
            EndDate::MovesWithStart if until == end_of_day(until.date()) => {
                until + TimeDelta::days(days)
            }
            EndDate::MovesWithStart => until + (to_start - from_start),
            EndDate::Stays => end_of_day(until.date()),
        };
        until_value(moved, to)
    });
    let mut parts = Vec::new();
    for (key, value) in &rule.parts {
        let value = match key.as_str() {
            "BYDAY" => value
                .split(',')
                .map(|day| weekday_moved(day, days).ok_or(CoreError::InvalidRepeat))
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
    EventSchedule::repeating(*to, parts.join(";"))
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
    let day: i64 = value.trim().parse().map_err(|_| CoreError::InvalidRepeat)?;
    if day < 0 {
        return Ok(Some(day.to_string()));
    }
    Ok((1..=31)
        .contains(&(day + days))
        .then(|| (day + days).to_string()))
}

/// Whether a Recurring Event's rule gives no Occurrence at all.
pub(super) fn gives_none(fields: &EventFields) -> bool {
    (fields.rule()).is_some_and(|rule| rule.starts().next().is_none())
}

/// `times` changed as the change from `from` to `to` changed another time:
/// its start and its end moved by as much as theirs, in wall time. A change
/// between all-day and timed puts `to` on `times`'s date instead.
pub(super) fn shifted(
    times: &EventTimes,
    from: &EventTimes,
    to: &EventTimes,
) -> Result<EventTimes> {
    let all_day = times.is_all_day();
    if all_day != from.is_all_day() || from.is_all_day() != to.is_all_day() {
        let days = times.first_start().date() - from.first_start().date();
        return Ok(occurrence(to, to.first_start() + days));
    }
    let start = times.first_start() + (to.first_start() - from.first_start());
    let end = times.last_end() + (to.last_end() - from.last_end());
    let valid = if all_day { end > start } else { end >= start };
    if !valid {
        return Err(CoreError::EndBeforeStart);
    }
    Ok(times.with_walls(start, end))
}

/// `times` changed as [`shifted`] changes it, but where that would end it
/// before it starts, its start moved by as much and its length kept.
pub(super) fn shifted_or_moved(
    times: &EventTimes,
    from: &EventTimes,
    to: &EventTimes,
) -> Result<EventTimes> {
    match shifted(times, from, to) {
        Err(CoreError::EndBeforeStart) => Ok(occurrence(
            times,
            times.first_start() + (to.first_start() - from.first_start()),
        )),
        shifted => shifted,
    }
}

/// The original start the recurrence ID `id` of a Recurring Event names,
/// moved by as much as its first Occurrence moved from `from` to `to`;
/// none when `id` isn't one.
pub(super) fn moved_original(id: &str, from: &EventTimes, to: &EventTimes) -> Option<Time> {
    let start = start_of_id(id)? + (to.first_start() - from.first_start());
    Some(original_at(start, to.is_all_day()))
}

/// A Recurring Event's excluded dates `dates`, moved by as much as its
/// first Occurrence moved from `from` to `to`.
pub(super) fn moved_dates(
    dates: &ExcludedDates,
    from: &EventTimes,
    to: &EventTimes,
) -> ExcludedDates {
    let by = to.first_start() - from.first_start();
    let moved = |start| NormalForm::of(original_at(start + by, to.is_all_day()));
    dates.starts().map(moved).collect()
}

/// The original start of the first Occurrence of an Event at `times`, in
/// the Normal Form.
pub(super) fn first_original(times: &EventTimes) -> Time {
    original_at(times.first_start(), times.is_all_day())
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
pub(super) fn rule_from(fields: &EventFields, id: &str) -> Option<String> {
    let built = fields.rule()?;
    let (Some(start), Some(count)) = (start_of_id(id), built.rule.rrule.get_count()) else {
        return Some(built.text.clone());
    };
    let without_count = built.rule.without(&["COUNT"]);
    let before = starts_before(built, start).count();
    // `before` is at most MAX_COUNTED, which fits.
    let left = count.saturating_sub(u32::try_from(before).unwrap_or(u32::MAX));
    Some(format!("{without_count};COUNT={}", left.max(1)))
}

/// A Recurring Event's Event Schedule with its rule ended with the last
/// Occurrence before the one with the recurrence ID `id`; none when it has
/// no rule, `id` isn't one, or there is none before.
pub(super) fn schedule_until(fields: &EventFields, id: &str) -> Result<Option<EventSchedule>> {
    let (Some(built), Some(start)) = (fields.rule(), start_of_id(id)) else {
        return Ok(None);
    };
    let without_count = built.rule.without(&["COUNT"]);
    let Some(last) = starts_before(built, start).last() else {
        return Ok(None);
    };
    let until = until_value(last, fields.times());
    EventSchedule::repeating(*fields.times(), format!("{without_count};UNTIL={until}")).map(Some)
}

/// The starts of `rule`'s Occurrences before `start`, at most
/// `MAX_COUNTED` of them.
fn starts_before(
    rule: &RepeatRule,
    start: NaiveDateTime,
) -> impl Iterator<Item = NaiveDateTime> + '_ {
    (rule.starts())
        .take(MAX_COUNTED)
        .take_while(move |earlier| *earlier < start)
}

/// The start a recurrence ID in the Normal Form names, midnight for a
/// date.
pub(super) fn start_of_id(id: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(id, WALL_TIME)
        .ok()
        .or_else(|| Some(id.parse::<NaiveDate>().ok()?.and_time(NaiveTime::MIN)))
}

/// The Occurrence of an Event at `times` that starts at `start`, a wall time
/// in its start's zone (midnight for an all-day Event). It lasts as long as
/// the Event in wall time, so that a meeting from 9:00 to 10:00 keeps those
/// times when the clocks change; one that ends in another zone, such as a
/// flight, keeps its exact length.
fn occurrence(times: &EventTimes, start: NaiveDateTime) -> EventTimes {
    let first = times.first_start();
    let end = match *times {
        EventTimes::Timed {
            start_zone,
            end,
            end_zone,
            ..
        } if start_zone != end_zone => {
            let length = instant(end, end_zone) - instant(first, start_zone);
            (instant(start, start_zone) + length)
                .with_timezone(&end_zone)
                .naive_local()
        }
        _ => start + (times.last_end() - first),
    };
    times.with_walls(start, end)
}

/// A Recurring Event's Repeat Rule, an RFC 5545 `RRULE` value, built at its
/// Event Times: the text as stored, which the writers send unchanged, and
/// the starts it gives, built once. Building doesn't expand it. The Local
/// Store's reader builds every stored rule and stops FreeCal on one that
/// doesn't build; a rule an edit makes that doesn't build is
/// [`CoreError::InvalidRepeat`].
#[derive(Clone)]
pub(crate) struct RepeatRule {
    text: String,
    rule: Rule,
    set: RRuleSet,
    /// Whether the rule has a `COUNT` or an `UNTIL`.
    ends: bool,
}

impl std::fmt::Debug for RepeatRule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RepeatRule").field(&self.text).finish()
    }
}

impl RepeatRule {
    /// `text` built at `times`: [`CoreError::InvalidRepeat`] for a rule
    /// FreeCal can't expand, or one not in the form of an `RRULE` value
    /// ([`Rule::well_formed`]), so that the writers send the text as it is.
    /// Only [`EventSchedule`] calls it, which keeps the rule with `times`.
    pub(super) fn build(text: String, times: &EventTimes) -> Result<Self> {
        let allowed =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '=' | ';' | ',' | '+' | '-');
        if !text.chars().all(allowed) || !Rule::well_formed(&text) {
            return Err(CoreError::InvalidRepeat);
        }
        let rule = Rule::read(&text)?;
        let ends = rule.rrule.get_count().is_some() || rule.until.is_some();
        let mut rrule = rule.rrule.clone();
        if let Some(until) = rule.until_wall(times) {
            rrule = rrule.until(dressed(until));
        }
        let set = rrule
            .build(dressed(times.first_start()))
            .map_err(|_| CoreError::InvalidRepeat)?
            .limit();
        Ok(Self {
            text,
            rule,
            set,
            ends,
        })
    }

    /// The rule as stored, and as the writers send it.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The starts the rule gives its Event, in order, as wall times in its
    /// start's zone. Cancelled ones are among them.
    fn starts(&self) -> impl Iterator<Item = NaiveDateTime> + '_ {
        self.set.into_iter().map(|start| start.naive_utc())
    }
}

/// A wall time dressed as UTC for the `rrule` library.
fn dressed(wall: NaiveDateTime) -> chrono::DateTime<rrule::Tz> {
    rrule::Tz::UTC.from_utc_datetime(&wall)
}

/// A rule, read: its parts in order with upper-case names, the rule
/// without `UNTIL` for the `rrule` library, and the `UNTIL` FreeCal reads
/// itself, because the library reads one without a zone in the system's.
#[derive(Clone)]
struct Rule {
    parts: Vec<(String, String)>,
    rrule: RRule<Unvalidated>,
    until: Option<Until>,
}

#[derive(Clone)]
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

    /// Whether `text` has the form RFC 5545 gives a rule (§3.3.10): parts
    /// `NAME=value` with none empty and no name twice, and a `COUNT` or
    /// `INTERVAL` of digits only. [`Rule::parse`] is lenient, for the
    /// import's tidying; a rule that builds is written as it is.
    fn well_formed(text: &str) -> bool {
        let mut names = std::collections::HashSet::new();
        text.split(';').all(|part| {
            part.split_once('=').is_some_and(|(name, value)| {
                let name = name.to_ascii_uppercase();
                let digits = !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
                !name.is_empty()
                    && !value.is_empty()
                    && (digits || !matches!(name.as_str(), "COUNT" | "INTERVAL"))
                    && names.insert(name)
            })
        })
    }

    /// A rule: [`CoreError::InvalidRepeat`] for one that doesn't parse.
    fn read(text: &str) -> Result<Self> {
        Self::parse(text).ok_or(CoreError::InvalidRepeat)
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
    /// the Event at `times`; a date allows its whole day.
    fn until_wall(&self, times: &EventTimes) -> Option<NaiveDateTime> {
        Some(match (self.until.as_ref()?, times) {
            (Until::Utc(utc), EventTimes::AllDay { .. }) => *utc,
            (Until::Utc(utc), EventTimes::Timed { start_zone, .. }) => {
                start_zone.from_utc_datetime(utc).naive_local()
            }
            (Until::Date(date), _) => end_of_day(*date),
            (Until::Floating(wall), _) => *wall,
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A rule FreeCal can't expand, or one holding what an `RRULE` value
    /// can't, doesn't build, so no writer can be given one: the Local
    /// Store's reader stops FreeCal on such a stored rule (ADR 0021, case
    /// 1), and an edit that makes one gets [`CoreError::InvalidRepeat`].
    #[test]
    fn a_rule_freecal_cant_expand_or_write_doesnt_build() {
        let times = EventTimes::timed_in("2026-10-05T09:00:00", "2026-10-05T10:00:00", "UTC");
        for text in [
            "FREQ=DAILY\r\nATTENDEE:mailto:rule@example.com",
            "RRULE:FREQ=DAILY",
            "FREQ=DAILY; COUNT=2",
            "FREQ=SOMETIMES",
            "FREQ=DAILY;UNTIL=tomorrow",
            "FREQ=DAILY;UNTIL=20261001T000000Z",
            "FREQ=DAILY;;COUNT=2",
            "FREQ=DAILY;",
            "",
            "FREQ=DAILY;COUNT=2;count=3",
            "FREQ=DAILY;COUNT=+5",
            "FREQ=DAILY;INTERVAL=-2",
        ] {
            assert!(
                matches!(
                    EventSchedule::repeating(times, text.to_owned()),
                    Err(CoreError::InvalidRepeat)
                ),
                "{text:?}"
            );
        }
        let text = "byday=MO;FREQ=WEEKLY";
        let built = EventSchedule::repeating(times, text.to_owned()).unwrap();
        assert_eq!(built.rule().unwrap().text(), text);
    }

    /// Other times build the rule again: it gives its starts from the new
    /// one, and fails where it ends before it.
    #[test]
    fn a_schedule_at_other_times_has_its_rule_built_there() {
        let times = EventTimes::timed_in("2026-10-05T09:00:00", "2026-10-05T10:00:00", "UTC");
        let text = "FREQ=DAILY;UNTIL=20261007T235959Z";
        let schedule = EventSchedule::repeating(times, text.to_owned()).unwrap();

        let later = times.moved_to("2026-10-06T11:00:00", "2026-10-06T12:00:00");
        let moved = schedule.at(later).unwrap();

        let starts: Vec<String> = (moved.rule().unwrap().starts())
            .map(|start| start.to_string())
            .collect();
        assert_eq!(starts, ["2026-10-06 11:00:00", "2026-10-07 11:00:00"]);
        assert_eq!(*moved.times(), later);
        let past_the_end = times.moved_to("2026-10-09T11:00:00", "2026-10-09T12:00:00");
        assert!(matches!(
            schedule.at(past_the_end),
            Err(CoreError::InvalidRepeat)
        ));
    }
}
