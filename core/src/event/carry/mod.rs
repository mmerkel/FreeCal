//! How a change made in FreeCal carries the Unimplemented Fields from one
//! Entry Version to the next (ADR 0017, "Part of the version"): all of them,
//! but for those under the name of a managed property the change gives
//! another value, as they described the value before, and those that no
//! longer fit the Event ([`UnimplementedFields::fitting`]). An edit, in
//! whatever scope, goes through [`EntryVersionContent::edited`], a new
//! Exception first through [`EntryVersionContent::occurrence`].
//!
//! The one place that changes an Unimplemented Field rather than carry or
//! drop it: where a change gives a pinned Event's times their zone for good
//! (ADR 0007, rule 4), the floating times beside them get the Pinned Zone
//! too, as RFC 5545 wants them of the start's kind
//! ([`UnimplementedFields::given_zone`]).

use std::collections::HashSet;

use chrono::{NaiveDate, NaiveDateTime};
use chrono_tz::Tz;

use super::{EventFields, EventSchedule, EventTimes, RecurrenceId, instant};
use crate::comparison::EntryVersionContent;
use crate::ical::read::reads_as_rule;
use crate::ical::{Field, ManagedField, PropertyRule, tree_tzids, tzid_of_kept_zone};
use crate::logged::logged;
use crate::unimplemented::{
    ICAL, Parameter, Property, UnimplementedField, UnimplementedFields, UnimplementedValue,
};

impl EntryVersionContent {
    /// (new term) The content an edit makes of this, its Managed Fields
    /// being `fields` afterwards. Of the Unimplemented Fields, those under
    /// the name of a managed property whose value changed go, and those that
    /// then fit no property of it ([`UnimplementedFields::fitting`]). A
    /// pinned Event's floating times get the zone it was pinned to where
    /// `fields` is no longer pinned, whatever zone the edit chose; one that
    /// doesn't read stays as it is, with a Log line that names the Event by
    /// its UID `uid`.
    pub(crate) fn edited(&self, uid: &str, fields: EventFields) -> Self {
        let was = &self.fields;
        let changed = |field| changed(field, was, &fields);
        let mut unimplemented = (self.unimplemented)
            .without(|held| matches!(read_into(held), Some(field) if changed(field)));
        if let Some(zone) = was.pinned_zone().filter(|_| !fields.zone_pinned) {
            let (given, unread) = unimplemented.given_zone(zone);
            if !unread.is_empty() {
                log::warn!("{}", unread_times_line(uid, zone, &unread));
            }
            unimplemented = given;
        }
        let is_exception = fields.recurrence_id.is_some();
        Self {
            unimplemented: unimplemented.fitting(uid, &fields.schedule, is_exception),
            fields,
        }
    }

    /// The Occurrence `recurrence_id` of this Recurring Event, at `times`,
    /// as the content of an Event that doesn't repeat: what an Exception
    /// for it starts with. It has the Unimplemented Fields of the Recurring
    /// Event, without those of the rule and its excluded dates, which an
    /// Exception has none of.
    pub(crate) fn occurrence(&self, recurrence_id: RecurrenceId, times: EventTimes) -> Self {
        let of_rule = [ManagedField::Rule, ManagedField::ExcludedDates];
        let fields = self.fields.occurrence(recurrence_id, times);
        let unimplemented = (self.unimplemented)
            .without(|held| read_into(held).is_some_and(|field| of_rule.contains(&field)))
            .without_unused_zones();
        Self {
            fields,
            unimplemented,
        }
    }
}

/// The Managed Field the reader reads the property of the Unimplemented
/// Field `held` into, if any. A component is no property, whatever its name.
fn read_into(held: &UnimplementedField) -> Option<ManagedField> {
    // No failure: a component, or a name of another format or of no managed
    // property, describes no Managed Field.
    if matches!(held.value, UnimplementedValue::Component(_)) {
        return None;
    }
    let rule = PropertyRule::of_unimplemented_field(held.name.strip_prefix(ICAL)?)?;
    match rule.field? {
        Field::Read(field) => Some(field),
        Field::KeptWith(_) => None,
    }
}

/// Whether the value of the managed property of `field` differs between
/// `was` and `now`. Excluded dates are those of their rule, so they change
/// with its coming and going; a recurrence ID names the same Occurrence in
/// every form (ADR 0022), so that [`UnimplementedFields::fitting`] alone
/// decides on its Unimplemented Fields.
fn changed(field: ManagedField, was: &EventFields, now: &EventFields) -> bool {
    let rule = |fields: &EventFields| fields.rule().map(|rule| rule.text().to_owned());
    match field {
        ManagedField::Uid | ManagedField::RecurrenceId => false,
        ManagedField::Times => was.times() != now.times(),
        ManagedField::Rule => rule(was) != rule(now),
        ManagedField::ExcludedDates => {
            was.rule().is_some() != now.rule().is_some()
                || was.schedule.excluded_text() != now.schedule.excluded_text()
        }
        ManagedField::Title => was.title != now.title,
        ManagedField::Location => was.location != now.location,
        ManagedField::Description => {
            (&was.description, was.description_html) != (&now.description, now.description_html)
        }
    }
}

/// The Log line for the floating times of an Event that got the zone `zone`
/// by an edit, in the Unimplemented Fields `names`, that don't read and stay
/// as they are. It names no value, as that is Event content.
fn unread_times_line(uid: &str, zone: Tz, names: &[&str]) -> String {
    format!(
        "An edit gave the Event {} the time zone {}, but not its times that don't read: {}",
        logged(uid),
        zone.name(),
        names.join(", ")
    )
}

/// The Log line for a repeat rule FreeCal couldn't expand, dropped from the
/// Event `uid` with its excluded dates as it reads at the Event's times now.
/// It names no value, as that is Event content.
fn dropped_rule_line(uid: &str) -> String {
    format!(
        "Left out the repeat rule kept for the Event {}, with its excluded dates: FreeCal \
         couldn't expand it and can now, and the Event would start to repeat",
        logged(uid)
    )
}

impl UnimplementedFields {
    /// These without the ones `left_out` picks.
    fn without(&self, left_out: impl Fn(&UnimplementedField) -> bool) -> Self {
        let kept = self.fields().iter().filter(|field| !left_out(field));
        Self::new(kept.cloned().collect())
    }

    /// These without the `VTIMEZONE` of a time zone none of the others use.
    fn without_unused_zones(&self) -> Self {
        let used: HashSet<String> = (tree_tzids(self.fields()).into_iter())
            .map(|(tzid, _)| tzid)
            .collect();
        self.without(|field| tzid_of_kept_zone(field).is_some_and(|tzid| !used.contains(&tzid)))
    }

    /// (new term) Whether what an Exception can have of its own in these
    /// differs from `others`: all of them but those of the recurrence set,
    /// which is its Recurring Event's, and of the recurrence ID.
    pub(super) fn differ_for_exception(&self, others: &Self) -> bool {
        let own = |tree: &Self| {
            tree.without(|field| {
                matches!(
                    read_into(field),
                    Some(
                        ManagedField::Rule
                            | ManagedField::ExcludedDates
                            | ManagedField::RecurrenceId
                    )
                ) || field.name.strip_prefix(ICAL) == Some("RDATE")
            })
            .without_unused_zones()
        };
        own(self) != own(others)
    }

    /// (new term) Those of these that fit the Event `uid` with `schedule`, an
    /// Exception where `is_exception`, as the reader would keep them of it:
    /// without those of a recurrence ID for one that isn't an Exception;
    /// without the parameters of excluded dates for one that has none;
    /// without the rule of one FreeCal shows as not repeating, nor its
    /// excluded dates, where FreeCal would read that rule at the times of
    /// `schedule`, as the Event would start to repeat unasked, with a Log
    /// line; and without the `VTIMEZONE` of a time zone none of the others
    /// use any more.
    pub(crate) fn fitting(&self, uid: &str, schedule: &EventSchedule, is_exception: bool) -> Self {
        let rule_reads = !is_exception
            && schedule.rule().is_none()
            && (self.fields().iter()).any(|field| {
                read_into(field) == Some(ManagedField::Rule)
                    && reads_as_rule_at(field, schedule.times())
            });
        if rule_reads {
            log::warn!("{}", dropped_rule_line(uid));
        }
        let none_excluded = schedule.excluded().next().is_none();
        self.without(|field| match read_into(field) {
            Some(ManagedField::RecurrenceId) => !is_exception,
            Some(ManagedField::Rule) => rule_reads,
            Some(ManagedField::ExcludedDates) => {
                let parameters = matches!(field.value, UnimplementedValue::Parameters(_));
                rule_reads || (parameters && none_excluded)
            }
            _ => false,
        })
        .without_unused_zones()
    }

    /// (new term) These with the zone `zone` given to each floating time of
    /// an `RDATE`, and of the `EXDATE`s and the `UNTIL` of a rule FreeCal
    /// can't expand, at its wall time; the `UNTIL` in UTC, as RFC 5545
    /// wants it. Dates, and times that have a zone, stay as they are. With
    /// the names of the properties that don't read, which stay whole.
    fn given_zone(&self, zone: Tz) -> (Self, Vec<&str>) {
        let mut given = Vec::new();
        let mut unread = Vec::new();
        for field in self.fields() {
            let UnimplementedValue::Property { parameters, value } = &field.value else {
                given.push(field.clone());
                continue;
            };
            let name = field.name.strip_prefix(ICAL).unwrap_or_default();
            let properties = match name {
                "RDATE" | "EXDATE" => list_in_zone(parameters, value, zone),
                "RRULE" => until_in_utc(value, zone).map(|value| vec![(parameters.clone(), value)]),
                _ => Some(vec![(parameters.clone(), value.clone())]),
            };
            match properties {
                Some(properties) => {
                    given.extend(properties.into_iter().map(|(parameters, value)| {
                        UnimplementedField {
                            name: field.name.clone(),
                            value: UnimplementedValue::Property { parameters, value },
                        }
                    }))
                }
                None => {
                    unread.push(name);
                    given.push(field.clone());
                }
            }
        }
        (Self::new(given), unread)
    }
}

/// Whether FreeCal reads the Unimplemented Field `field`, an `RRULE`, as the
/// rule of an Event at `times`.
fn reads_as_rule_at(field: &UnimplementedField, times: &EventTimes) -> bool {
    match &field.value {
        UnimplementedValue::Property { parameters, value } => {
            let property = Property {
                name: "RRULE".to_owned(),
                parameters: parameters.clone(),
                value: value.clone(),
            };
            reads_as_rule(&property, times)
        }
        UnimplementedValue::Parameters(_) | UnimplementedValue::Component(_) => false,
    }
}

/// A time in a list of an `RDATE` or `EXDATE`, as written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    /// A date, or a time in UTC.
    Fixed,
    Floating,
}

/// How `time` is written, if it is a date or a date with a time.
fn written(time: &str) -> Option<Written> {
    if NaiveDate::parse_from_str(time, "%Y%m%d").is_ok() {
        return Some(Written::Fixed);
    }
    let (wall, written) = match time.strip_suffix(['Z', 'z']) {
        Some(wall) => (wall, Written::Fixed),
        None => (time, Written::Floating),
    };
    // No failure: the caller logs a list with a time that doesn't read.
    wall_time(wall).map(|_| written)
}

fn wall_time(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%S").ok()
}

/// The `RDATE` or `EXDATE` with `parameters` and the list `value`, as the
/// parameters and values of the properties that give its floating times the
/// zone `zone`: two where it also holds other times, as a `TZID` counts for
/// a whole list. None when one of its times doesn't read.
fn list_in_zone(
    parameters: &[Parameter],
    value: &str,
    zone: Tz,
) -> Option<Vec<(Vec<Parameter>, String)>> {
    let as_it_is = || vec![(parameters.to_vec(), value.to_owned())];
    if parameters.iter().any(|parameter| parameter.name == "TZID") {
        return Some(as_it_is());
    }
    let (mut floating, mut fixed) = (Vec::new(), Vec::new());
    for item in value.split(',').map(str::trim) {
        // A period is a start with an end or a length.
        let (start, end) = match item.split_once('/') {
            Some((start, end)) => (start, Some(end)),
            None => (item, None),
        };
        let start_written = written(start)?;
        let end_time = end.filter(|end| !end.trim_start_matches('+').starts_with(['P', 'p']));
        if let Some(end) = end_time
            && written(end)? != start_written
        {
            return None;
        }
        match start_written {
            Written::Fixed => fixed.push(item.to_owned()),
            Written::Floating if zone == Tz::UTC => floating.push(match end {
                Some(end) if end_time.is_some() => format!("{start}Z/{end}Z"),
                Some(length) => format!("{start}Z/{length}"),
                None => format!("{start}Z"),
            }),
            Written::Floating => floating.push(item.to_owned()),
        }
    }
    if floating.is_empty() {
        return Some(as_it_is());
    }
    let mut zoned = parameters.to_vec();
    if zone != Tz::UTC {
        zoned.push(Parameter {
            name: "TZID".to_owned(),
            values: vec![zone.name().to_owned()],
        });
    }
    let mut properties = vec![(zoned, floating.join(","))];
    if !fixed.is_empty() {
        properties.push((parameters.to_vec(), fixed.join(",")));
    }
    Some(properties)
}

/// The rule `rule` with a floating `UNTIL` as the instant it names in the
/// zone `zone`, in UTC. None when its `UNTIL` doesn't read.
fn until_in_utc(rule: &str, zone: Tz) -> Option<String> {
    let parts = rule.split(';').map(|part| {
        let Some((name, until)) =
            (part.split_once('=')).filter(|(name, _)| name.trim().eq_ignore_ascii_case("UNTIL"))
        else {
            return Some(part.to_owned());
        };
        let until = until.trim();
        Some(match written(until)? {
            Written::Fixed => part.to_owned(),
            Written::Floating => {
                let until = instant(wall_time(until)?, zone).format("%Y%m%dT%H%M%SZ");
                format!("{name}={until}")
            }
        })
    });
    let parts: Option<Vec<String>> = parts.collect();
    Some(parts?.join(";"))
}

#[cfg(test)]
mod tests;
