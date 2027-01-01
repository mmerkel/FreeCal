//! The writer of one CalDAV resource (ADR 0017): the iCalendar text of a
//! UID's single Events, each built from its Managed Fields and its
//! Unimplemented Fields alone, with no text from a server. The reader
//! ([`super::read`]) reads what it writes back to the same Managed Fields
//! and an equal tree.
//!
//! - **Managed properties** are written from the Managed Fields, each with
//!   the unknown parameters the tree holds under its name. The end is
//!   always a `DTEND`, also one read from `DURATION`.
//! - **The times of a pinned Event** are written floating in all its
//!   properties, as a floating time was received (ADR 0007, rule 4): see
//!   [`Floating`]. So is a time received with a zone where the other end
//!   floated, or with a `TZID` FreeCal doesn't know (ticket 346).
//! - **The Unimplemented Fields** go back as properties and components after
//!   the managed properties, in the tree's order. One without the `ical:`
//!   prefix isn't written, as a Calendar of another Provider holds it. What
//!   can't be written of one with the prefix is returned ([`LeftOut`]).
//! - **The calendar level**, outside the `VEVENT`s, holds `VERSION`,
//!   `PRODID` and the `VTIMEZONE`s alone.
//! - **Fresh on every write:** `DTSTAMP`, `LAST-MODIFIED`, `VERSION`,
//!   `PRODID`, and a `VTIMEZONE` for each zone a written time is given in,
//!   by a Managed Field or by a `TZID` of the tree that names a zone
//!   FreeCal knows, covering from the earliest time given in it. The
//!   `VTIMEZONE` of a `TZID` FreeCal doesn't know is the one the tree keeps
//!   (named `ical:VTIMEZONE`), written at the calendar level, once.
//!   `SEQUENCE` is an Unimplemented Field like any other, written back
//!   unchanged.
//! - **Order:** the Event that isn't an Exception first, then its
//!   Exceptions by recurrence ID, so that the same input gives the same
//!   text.
//!
//! Managed Fields and tree alike are untrusted (spec: "Untrusted content").
//! The writer writes every content line itself: a TEXT value of a Managed
//! Field loses the control characters iCalendar can't hold and is escaped;
//! a value of the tree is written as it is held, escapes and all, without
//! its control characters; a parameter value loses those and its quotes,
//! and is quoted where it holds `:`, `;` or `,`; a name that isn't an
//! iCalendar name, or that would begin or end a component, isn't written.
//! Lines are folded at 75 octets, between characters, and end with CRLF.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Offset, TimeDelta, TimeZone, Utc};
use chrono_tz::{OffsetComponents, OffsetName, Tz, TzOffset};

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::read::{
    PinningZones, ReadFile, Time, iana_zone, read_events, reads_as_excluded_dates, reads_as_rule,
};
use super::{
    Field, ManagedField, PropertyRule, is_name, managed_text, tree_tzids, tzid_of_kept_zone,
    used_tzids,
};
use crate::EventTimes;
use crate::Result;
use crate::comparison::EntryVersionContent;
use crate::event::{EventFields, EventSchedule, RecurrenceId};
use crate::unimplemented::{
    Component, Parameter, Property, UnimplementedField, UnimplementedFields, UnimplementedValue,
};

/// The `PRODID` of every resource FreeCal writes.
const PRODID: &str = "-//FreeCal//FreeCal//EN";

/// The iCalendar text of the CalDAV resource of the UID `uid`, holding
/// `events`, its single Events, stamped and last modified `now`. `events`
/// are what the Local Store holds, one Entry Version per Occurrence: two of
/// one Occurrence are a caller's bug, and panic.
pub(crate) fn write_resource(
    uid: &str,
    events: &[&EntryVersionContent],
    now: DateTime<Utc>,
) -> Result<Written> {
    let events = in_writer_order(events);
    let written = write_without_read_back(uid, &events, now, Vtimezones::All)?;
    // A release build returns what was left out, which the sender writes to
    // the Log (ADR 0021).
    if cfg!(debug_assertions) {
        read_back(uid, &events, &written);
    }
    Ok(written)
}

/// The Events `events` of [`write_resource`] in the writer's order of
/// Occurrences, by recurrence ID: the Event that isn't an Exception first.
/// Two of one Occurrence, which the Local Store refuses, are a caller's
/// bug, and panic.
fn in_writer_order<'e>(events: &[&'e EntryVersionContent]) -> Vec<&'e EntryVersionContent> {
    let mut events = events.to_vec();
    events.sort_by(|a, b| a.fields.recurrence_id.cmp(&b.fields.recurrence_id));
    assert!(
        events
            .windows(2)
            .all(|pair| pair[0].fields.recurrence_id != pair[1].fields.recurrence_id),
        "the writer was given two Entry Versions of one Occurrence"
    );
    events
}

/// The Event Schedule of the Event that isn't an Exception of `events`, in
/// the writer's order; none when they are all Exceptions.
fn schedule_of<'a>(events: &[&'a EntryVersionContent]) -> Option<&'a EventSchedule> {
    match events.first().map(|event| &event.fields) {
        Some(fields) if fields.recurrence_id.is_none() => Some(&fields.schedule),
        _ => None,
    }
}

/// (new term, code only) Which Events of a UID are written with floating
/// times (ADR 0007, rule 4): those pinned to the zone that the UID's
/// floating times are read in again.
struct Floating {
    /// The Pinned Zone of the Event that isn't an Exception, otherwise the
    /// one all pinned Exceptions have; none where there is none, or they
    /// have several, as the text then can't tell them apart.
    zone: Option<Tz>,
    /// Whether the Event that isn't an Exception is one of them.
    recurring: bool,
}

impl Floating {
    /// Those of `events`, in the writer's order.
    fn of(events: &[&EntryVersionContent]) -> Self {
        let pinned = |event: &&EntryVersionContent| event.fields.pinned_zone();
        let recurring = (events.first())
            .filter(|event| event.fields.recurrence_id.is_none())
            .and_then(pinned);
        let mut zones = events.iter().filter_map(pinned);
        let first = zones.next();
        let zone = recurring.or(first.filter(|first| zones.all(|zone| zone == *first)));
        Self {
            zone,
            recurring: recurring.is_some(),
        }
    }

    /// Whether the start and end of `fields` float. Those of an Event
    /// pinned to another zone than the UID's are written in theirs, as they
    /// would read in the UID's.
    fn holds(&self, fields: &EventFields) -> bool {
        fields.pinned_zone().is_some_and(|zone| {
            let ends = match *fields.times() {
                EventTimes::Timed { end_zone, .. } => end_zone == zone,
                EventTimes::AllDay { .. } => false,
            };
            ends && self.zone == Some(zone)
        })
    }
}

/// `time` without its zone.
fn floated(time: Time) -> Time {
    match time {
        Time::Wall(wall, _) => Time::Wall(wall, None),
        date @ Time::Date(_) => date,
    }
}

/// (new term, code only) Which `VTIMEZONE`s the writer writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Vtimezones {
    /// Those of every `TZID` used: fresh where FreeCal knows the zone,
    /// otherwise the one kept.
    All,
    /// The kept ones alone, as the round-trip check doesn't compare the fresh
    /// ones: each takes milliseconds to build and stays in memory
    /// ([`vtimezone`]), and hostile text can name one zone in any number of
    /// ways.
    Kept,
}

/// The text of `events`, in the writer's order ([`in_writer_order`]), with
/// `vtimezones`, without the read-back.
fn write_without_read_back(
    uid: &str,
    events: &[&EntryVersionContent],
    now: DateTime<Utc>,
    vtimezones: Vtimezones,
) -> Result<Written> {
    let recurring = schedule_of(events);
    let floating = Floating::of(events);
    let mut vevents = Lines::default();
    for EntryVersionContent {
        fields,
        unimplemented: tree,
    } in events
    {
        vevent(uid, fields, tree, recurring, &floating, now, &mut vevents)?;
    }
    let mut out = Lines::default();
    out.begin("VCALENDAR");
    out.line("VERSION", &[], "2.0");
    out.line("PRODID", &[], PRODID);
    if vtimezones == Vtimezones::All {
        for (tzid, zone, from) in &vevents.zones {
            vtimezone(tzid, *zone, *from, &mut out);
        }
    }
    for kept in kept_vtimezones(events, &vevents.zones, &mut out) {
        out.tree_component(&kept);
    }
    out.text.push_str(&vevents.text);
    out.end("VCALENDAR");
    for left_out in vevents.left_out {
        out.leave_out(left_out);
    }
    Ok(Written {
        text: out.text,
        left_out: out.left_out,
    })
}

/// (new term, code only) What the reader reads from `written`, the text of
/// `events`, in the writer's order, their floating times in the zone they
/// were written floating from ([`Floating`]).
fn read_written(events: &[&EntryVersionContent], written: &Written) -> Result<ReadFile> {
    read_events(
        "the written resource",
        written.text.as_bytes(),
        &PinningZones::to(Floating::of(events).zone.unwrap_or(Tz::UTC)),
    )
}

/// (new term, code only) The text of `events` of the UID `uid`, one per
/// Occurrence, as [`write_resource`] writes it at `now`, but for the
/// `VTIMEZONE`s it writes fresh ([`Vtimezones::Kept`]), and what the reader
/// reads from it, for the round-trip check ([`super::roundtrip`]), which
/// reports a difference where the read-back panics on it.
pub(super) fn write_and_read(
    uid: &str,
    events: &[EntryVersionContent],
    now: DateTime<Utc>,
) -> Result<(String, ReadFile)> {
    let events = in_writer_order(&events.iter().collect::<Vec<_>>());
    let written = write_without_read_back(uid, &events, now, Vtimezones::Kept)?;
    let read = read_written(&events, &written)?;
    Ok((written.text, read))
}

/// Reads `written`, the text of `events` of the UID `uid`, back with the
/// reader, as tests and debug builds do after every write: panics on
/// anything that [`first_difference`] finds.
fn read_back(uid: &str, events: &[&EntryVersionContent], written: &Written) {
    if let Some(difference) = first_difference(uid, events, written) {
        panic!("{difference}");
    }
}

/// What the Store Check asks of the current Entry Versions `events` of the
/// UID `uid` of one Calendar, written at `now`: what the writer's read-back
/// finds ([`first_difference`]), if anything, and a text that doesn't
/// write. The caller passes one per Occurrence (ADR 0022): two of one
/// are a bug, and panic.
pub(crate) fn read_back_differences(
    uid: &str,
    events: &[&EntryVersionContent],
    now: DateTime<Utc>,
) -> Option<String> {
    let events = in_writer_order(events);
    match write_without_read_back(uid, &events, now, Vtimezones::All) {
        Ok(written) => first_difference(uid, &events, &written),
        // Its error may name a value, which the Store Check never shows.
        Err(_) => Some("the writer refuses it".to_owned()),
    }
}

/// The first thing reading `written`, the text of `events` of the UID `uid`, back with
/// the reader finds: anything left out, which a valid Local Store never
/// holds, a text that doesn't read or holds an RFC Violation, or a part of
/// an Event that reads back other than it went in ([`parts`]); none when it
/// reads back exactly. It names the part, what was left out and the RFC
/// Violations, never a value.
fn first_difference(
    uid: &str,
    events: &[&EntryVersionContent],
    written: &Written,
) -> Option<String> {
    if !written.left_out.is_empty() {
        return Some(format!(
            "the writer left out what the Local Store holds: {:?}",
            written.left_out
        ));
    }
    let Ok(read) = read_written(events, written) else {
        return Some("the writer's text doesn't read".to_owned());
    };
    if !read.violations.is_empty() {
        return Some(format!(
            "the writer's text breaks RFC 5545: {:?}",
            read.violations
        ));
    }
    let read: Vec<_> = read.events.iter().chain(&read.exceptions).collect();
    let read_fields: Vec<EventFields> =
        read.iter().map(|event| EventFields::from(*event)).collect();
    let went_in = parts((events.iter()).map(|event| (uid, &event.fields, &event.unimplemented)));
    let came_back = parts(
        read.iter()
            .zip(&read_fields)
            .map(|(event, fields)| (event.uid.as_str(), fields, &event.unimplemented)),
    );
    if went_in.len() != came_back.len() {
        return Some("the writer's text reads back as another number of Events".to_owned());
    }
    for (at, (went_in, came_back)) in went_in.iter().zip(&came_back).enumerate() {
        for ((part, went_in), (_, came_back)) in went_in.iter().zip(came_back) {
            if went_in != came_back {
                return Some(format!(
                    "the writer's text reads back with another {part} on its Event {at}"
                ));
            }
        }
    }
    None
}

/// The named parts of one Event the read-back compares.
type Parts = Vec<(&'static str, String)>;

/// Each part of `events` the read-back compares, named, in the writer's
/// order of Occurrences: the UID, the Managed Fields, each exactly as
/// held, and the Unimplemented Fields with the prefix `ical:`, the only
/// ones written.
pub(super) fn parts<'e>(
    events: impl Iterator<Item = (&'e str, &'e EventFields, &'e UnimplementedFields)>,
) -> Vec<Parts> {
    let events: Vec<_> = events.collect();
    let mut parts: Vec<(Option<RecurrenceId>, Parts)> = events
        .iter()
        .map(|(uid, fields, tree)| {
            let id = fields.recurrence_id.as_ref();
            let rule = fields.rule().map(|rule| rule.text());
            let written = tree
                .fields()
                .iter()
                .filter(|field| field.ical_name().is_some());
            let tree = UnimplementedFields::new(written.cloned().collect());
            let parts = vec![
                ("UID", (*uid).to_owned()),
                ("times", format!("{:?}", fields.times())),
                ("title", fields.title.clone()),
                ("location", fields.location.clone()),
                ("description", fields.description.clone()),
                ("description's form", fields.description_html.to_string()),
                ("rule", format!("{rule:?}")),
                ("excluded dates", fields.schedule.excluded_text()),
                ("recurrence ID", format!("{id:?}")),
                ("tree", tree.canonical()),
            ];
            (id.cloned(), parts)
        })
        .collect();
    // Stable, as the writer's order.
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    parts.into_iter().map(|(_, parts)| parts).collect()
}

/// The text of a resource, and what of its fields and trees isn't in it.
pub(crate) struct Written {
    pub(crate) text: String,
    /// What the writer can't write of what it was given, each kind once,
    /// which the sender writes to the Log (ADR 0021, case 2).
    pub(crate) left_out: Vec<LeftOut>,
}

/// What of the fields or the tree the writer leaves out. It names no
/// untrusted content, so a Log line may hold it as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LeftOut {
    /// A control character other than a tab.
    ControlCharacter,
    /// A quote in a parameter value.
    Quote,
    /// A property, parameter or component whose name has characters other
    /// than letters, digits and dashes.
    NotAName,
    /// A property `BEGIN` or `END`, which would change the text's
    /// structure.
    Structure,
    /// A second copy of a property RFC 5545 allows once in its component,
    /// beside the managed one or another of the tree.
    Repeated,
    /// A property the writer sets itself, such as `DTSTAMP` or `DURATION`
    /// (the end is always a `DTEND`), the `TZID` or `VALUE` of a time, or a
    /// `VTIMEZONE` it writes fresh.
    SetByWriter,
    /// An Unimplemented Field where the reader never puts it: the parameters
    /// of a property that isn't written; a property the reader would read as
    /// a Managed Field (a `RECURRENCE-ID` on an Event that isn't an
    /// Exception, a rule FreeCal can expand, a readable `EXDATE` of a
    /// Recurring Event); a managed property held whole that the reader never
    /// keeps whole ([`PropertyRule::kept_whole`]); a `VCALENDAR`, as the
    /// calendar level isn't kept; a `VTIMEZONE` that isn't a component, or
    /// one of a `TZID` the tree doesn't use.
    Misplaced,
}

impl fmt::Display for LeftOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LeftOut::ControlCharacter => "control characters",
            LeftOut::Quote => "quotes in a parameter value",
            LeftOut::NotAName => "a name with characters other than letters, digits and dashes",
            LeftOut::Structure => "a property that would change the structure",
            LeftOut::Repeated => "a second copy of a property allowed once",
            LeftOut::SetByWriter => "a property the writer sets itself",
            LeftOut::Misplaced => "an Unimplemented Field where the reader never puts it",
        })
    }
}

/// The `VTIMEZONE`s of the `TZID`s FreeCal doesn't know, which the
/// Unimplemented Fields `ical:VTIMEZONE` of `events` hold: one per `TZID`,
/// the first, by `TZID`, none for a zone written fresh.
fn kept_vtimezones(
    events: &[&EntryVersionContent],
    fresh: &[(String, Tz, NaiveDateTime)],
    out: &mut Lines,
) -> Vec<Component> {
    let mut kept: BTreeMap<String, Component> = BTreeMap::new();
    let is_zone = |field: &&UnimplementedField| {
        (field.ical_name()).is_some_and(|name| name.eq_ignore_ascii_case("VTIMEZONE"))
    };
    for tree in events.iter().map(|event| &event.unimplemented) {
        let others = tree.fields().iter().filter(|field| !is_zone(field));
        let used = used_tzids(others);
        for field in tree.fields().iter().filter(is_zone) {
            let UnimplementedValue::Component(zone) = &field.value else {
                out.leave_out(LeftOut::Misplaced);
                continue;
            };
            // RFC 5545 requires the `TZID`; the reader keeps none without.
            let Some(tzid) = tzid_of_kept_zone(field) else {
                out.leave_out(LeftOut::Misplaced);
                continue;
            };
            if fresh.iter().any(|(written, ..)| *written == tzid) {
                out.leave_out(LeftOut::SetByWriter);
            } else if !used.contains(&tzid) {
                // The reader keeps only the VTIMEZONE of a TZID the tree uses.
                out.leave_out(LeftOut::Misplaced);
            } else {
                kept.entry(tzid).or_insert_with(|| zone.clone());
            }
        }
    }
    kept.into_values().collect()
}

/// Writes the `VEVENT` of `fields` and `tree`, a single Event of the UID
/// `uid` and of the Recurring Event with the Event Schedule `recurring`,
/// if it has one; its times as `floating` says.
fn vevent(
    uid: &str,
    fields: &EventFields,
    tree: &UnimplementedFields,
    recurring: Option<&EventSchedule>,
    floating: &Floating,
    now: DateTime<Utc>,
    out: &mut Lines,
) -> Result<()> {
    // The managed properties written, whose parameters the tree may hold.
    let mut managed = vec![
        "UID",
        "DTSTART",
        "DTEND",
        "SUMMARY",
        "LOCATION",
        "DESCRIPTION",
    ];
    let unknown = |name: &str| unknown_parameters(tree, name);
    out.begin("VEVENT");
    out.escaped_text("UID", &unknown("UID"), uid);
    let now = [Time::Wall(now.naive_utc(), Some(Tz::UTC))];
    out.times("DTSTAMP", &[], &now);
    out.times("LAST-MODIFIED", &[], &now);
    if let Some(recurrence_id) = &fields.recurrence_id {
        // In the form RFC 5545 asks for beside the Recurring Event's start,
        // which a valid Local Store already holds: the read-back finds
        // another.
        let conforming = recurrence_id.conforming_to(recurring);
        let mut original = conforming.original().clone();
        if floating.recurring {
            original = floated(original);
        }
        out.times("RECURRENCE-ID", &unknown("RECURRENCE-ID"), &[original]);
        managed.push("RECURRENCE-ID");
    }
    let times = *fields.times();
    let floats = floating.holds(fields);
    let (start, end) = match times {
        EventTimes::AllDay { start, end } => (Time::Date(start), Time::Date(end)),
        EventTimes::Timed {
            start,
            start_zone,
            end,
            end_zone,
        } => (
            Time::Wall(start, Some(start_zone)),
            Time::Wall(end, Some(end_zone)),
        ),
    };
    let as_held = |time: Time| if floats { floated(time) } else { time };
    out.times("DTSTART", &unknown("DTSTART"), &[as_held(start)]);
    out.times("DTEND", &unknown("DTEND"), &[as_held(end)]);
    if let Some(rule) = fields.rule() {
        let text = match floats {
            true => rule.text_floating(&times),
            false => rule.text().to_owned(),
        };
        out.line("RRULE", &unknown("RRULE"), &text);
        managed.push("RRULE");
        let cancelled: Vec<Time> = (fields.schedule.excluded_originals().into_iter())
            .map(as_held)
            .collect();
        if !cancelled.is_empty() {
            out.times("EXDATE", &unknown("EXDATE"), &cancelled);
            managed.push("EXDATE");
        }
    }
    for (name, text) in [
        ("SUMMARY", &fields.title),
        ("LOCATION", &fields.location),
        ("DESCRIPTION", &fields.description),
    ] {
        out.escaped_text(name, &unknown(name), text);
    }
    let unimplemented = tree.fields().iter();
    let unimplemented = unimplemented.filter_map(|field| Some((field.ical_name()?, &field.value)));
    let (never_in_event, unimplemented): (Vec<_>, Vec<_>) =
        unimplemented.partition(|(name, _)| PropertyRule::never_in_event(name).is_some());
    // A `VTIMEZONE` is written, or reported, by `kept_vtimezones`.
    if never_in_event
        .iter()
        .any(|(name, _)| !name.eq_ignore_ascii_case("VTIMEZONE"))
    {
        out.leave_out(LeftOut::Misplaced);
    }
    let exception = fields.recurrence_id.is_some();
    let ruled = managed.contains(&"RRULE");
    for (name, value) in &unimplemented {
        if let UnimplementedValue::Parameters(parameters) = value
            && !parameters.is_empty()
            && !managed.contains(name)
        {
            out.leave_out(LeftOut::Misplaced);
        }
    }
    for (name, value) in &unimplemented {
        if let UnimplementedValue::Property { parameters, value } = value {
            let rule = PropertyRule::of_event(name);
            if rule.is_some_and(|rule| rule.set_by_writer) {
                out.leave_out(LeftOut::SetByWriter);
                continue;
            }
            // The reader reads it, or leaves it out, written field or not.
            if rule.is_some_and(PropertyRule::never_whole) {
                out.leave_out(LeftOut::Misplaced);
                continue;
            }
            // A second copy of a property RFC 5545 allows once, after the
            // managed one or the tree's first.
            if rule.is_some_and(|rule| rule.once) && out.holds(name) {
                out.leave_out(LeftOut::Repeated);
                continue;
            }
            let property = Property {
                name: (*name).to_owned(),
                parameters: parameters.clone(),
                value: value.clone(),
            };
            let (written, _) = as_written(name, parameters, value);
            // What the reader would read, as written, as a Managed Field,
            // where the managed property doesn't come first.
            let read_as_managed = match rule.and_then(|rule| rule.field) {
                Some(Field::Read(ManagedField::Rule)) => {
                    !exception && !ruled && reads_as_rule(&written, fields.times())
                }
                Some(Field::Read(ManagedField::ExcludedDates)) => {
                    ruled && reads_as_excluded_dates(&written)
                }
                _ => false,
            };
            if read_as_managed {
                out.leave_out(LeftOut::Misplaced);
                continue;
            }
            out.tree_property(&property);
        }
    }
    for (_, value) in &unimplemented {
        if let UnimplementedValue::Component(component) = value {
            out.tree_component(component);
        }
    }
    out.end("VEVENT");
    out.tree_zones(tree, &times);
    Ok(())
}

/// The parameters the Unimplemented Fields of `tree` hold for the managed
/// property `name`.
fn unknown_parameters(tree: &UnimplementedFields, name: &str) -> Vec<Parameter> {
    let unimplemented = tree.fields().iter();
    let held = unimplemented.filter(|field| field.ical_name() == Some(name));
    held.filter_map(|field| match &field.value {
        UnimplementedValue::Parameters(parameters) => Some(parameters.iter().cloned()),
        _ => None,
    })
    .flatten()
    .collect()
}

/// Content lines written, with the zones their times are given in: each
/// `TZID` with its zone and the earliest wall time given in it, from which
/// its `VTIMEZONE` covers.
#[derive(Default)]
struct Lines {
    text: String,
    zones: Vec<(String, Tz, NaiveDateTime)>,
    left_out: Vec<LeftOut>,
    /// The names of the properties written in each component begun and not
    /// yet ended, the innermost last.
    written: Vec<Vec<String>>,
}

impl Lines {
    fn begin(&mut self, kind: &str) {
        self.line("BEGIN", &[], kind);
        self.written.push(Vec::new());
    }

    fn end(&mut self, kind: &str) {
        self.written.pop();
        self.line("END", &[], kind);
    }

    /// Whether the component being written holds the property `name`.
    fn holds(&self, name: &str) -> bool {
        self.written
            .last()
            .is_some_and(|names| names.iter().any(|held| held.eq_ignore_ascii_case(name)))
    }

    /// The content line `name`, with `parameters` and `value` as given, but
    /// for what [`as_written`] leaves out; folded.
    fn line(&mut self, name: &str, parameters: &[Parameter], value: &str) {
        let (property, left_out) = as_written(name, parameters, value);
        for left_out in left_out {
            self.leave_out(left_out);
        }
        if let Some(names) = self.written.last_mut() {
            names.push(property.name.clone());
        }
        let mut line = property.name;
        for parameter in &property.parameters {
            line.push(';');
            line.push_str(&parameter.name);
            match parameter.values.as_slice() {
                [] => {}
                [one] if !one.contains([':', ';', ',']) => {
                    line.push('=');
                    line.push_str(one);
                }
                several => {
                    line.push('=');
                    let quoted: Vec<String> = several.iter().map(|v| format!("\"{v}\"")).collect();
                    line.push_str(&quoted.join(","));
                }
            }
        }
        line.push(':');
        line.push_str(&property.value);
        self.folded(&line);
    }

    /// Notes that something of the fields or the tree isn't written.
    fn leave_out(&mut self, left_out: LeftOut) {
        if !self.left_out.contains(&left_out) {
            self.left_out.push(left_out);
        }
    }

    /// `line`, folded to lines of at most 75 octets, between characters.
    fn folded(&mut self, line: &str) {
        let mut rest = line;
        let mut limit = 75;
        while rest.len() > limit {
            let mut at = limit;
            while !rest.is_char_boundary(at) {
                at -= 1;
            }
            self.text.push_str(&rest[..at]);
            self.text.push_str("\r\n ");
            rest = &rest[at..];
            // A continued line starts with the space.
            limit = 74;
        }
        self.text.push_str(rest);
        self.text.push_str("\r\n");
    }

    /// A TEXT property, escaped; none if `value` is empty
    /// and there are no parameters to keep.
    fn escaped_text(&mut self, name: &str, parameters: &[Parameter], value: &str) {
        let held = managed_text(value);
        if held.chars().count() != value.replace("\r\n", "\n").chars().count() {
            self.leave_out(LeftOut::ControlCharacter);
        }
        let value = escaped(&held);
        if !value.is_empty() || !parameters.is_empty() {
            self.line(name, parameters, &value);
        }
    }

    /// A property of the times `times`, all of the kind of the first, as
    /// `DTSTART`, `DTEND`, `RECURRENCE-ID` and `EXDATE` take them: a date as
    /// a date, a wall time in UTC as a UTC time, one in another zone with
    /// its `TZID`, whose `VTIMEZONE` it then needs, and one without a zone
    /// floating. `unknown`'s parameters follow, but for those of a time.
    fn times(&mut self, name: &str, unknown: &[Parameter], times: &[Time]) {
        let Some(first) = times.first() else {
            return;
        };
        let (format, parameter) = match first {
            Time::Date(_) => ("%Y%m%d", Some(("VALUE", "DATE"))),
            Time::Wall(_, Some(Tz::UTC)) => ("%Y%m%dT%H%M%SZ", None),
            Time::Wall(_, Some(zone)) => ("%Y%m%dT%H%M%S", Some(("TZID", zone.name()))),
            Time::Wall(_, None) => ("%Y%m%dT%H%M%S", None),
        };
        let values: Vec<String> = times
            .iter()
            .map(|time| match time {
                Time::Date(date) => date.format(format).to_string(),
                Time::Wall(wall, _) => wall.format(format).to_string(),
            })
            .collect();
        if let Time::Wall(_, Some(zone)) = first
            && *zone != Tz::UTC
        {
            for time in times {
                if let Time::Wall(wall, _) = time {
                    self.zone(zone.name(), *zone, *wall);
                }
            }
        }
        let mut parameters: Vec<Parameter> = parameter
            .map(|(name, value)| Parameter {
                name: name.to_owned(),
                values: vec![value.to_owned()],
            })
            .into_iter()
            .collect();
        for parameter in unknown {
            if PropertyRule::of_parameter(name, &parameter.name)
                .is_some_and(|rule| rule.set_by_writer)
            {
                self.leave_out(LeftOut::SetByWriter);
            } else {
                parameters.push(parameter.clone());
            }
        }
        self.line(name, &parameters, &values.join(","));
    }

    /// A property of the tree, as held; none if its name isn't one.
    fn tree_property(&mut self, property: &Property) {
        if !is_name(&property.name) {
            self.leave_out(LeftOut::NotAName);
        } else if matches!(property.name.as_str(), "BEGIN" | "END") {
            self.leave_out(LeftOut::Structure);
        } else {
            self.line(&property.name, &property.parameters, &property.value);
        }
    }

    /// A component of the tree, with its properties and components; none if
    /// its name isn't one.
    fn tree_component(&mut self, component: &Component) {
        if !is_name(&component.name) {
            self.leave_out(LeftOut::NotAName);
            return;
        }
        self.begin(&component.name);
        for property in &component.properties {
            self.tree_property(property);
        }
        for inner in &component.components {
            self.tree_component(inner);
        }
        self.end(&component.name);
    }

    /// Notes the zones the `TZID`s of `tree`'s properties name, where
    /// FreeCal knows them, as given from the start of `times` or the
    /// property's own earliest time.
    fn tree_zones(&mut self, tree: &UnimplementedFields, times: &EventTimes) {
        let start = times.first_start();
        for (tzid, walls) in tree_tzids(tree.fields()) {
            let tzid = without_controls(&tzid).replace('"', "");
            if let Some(zone) = iana_zone(&tzid).filter(|zone| *zone != Tz::UTC) {
                let from = walls.into_iter().fold(start, NaiveDateTime::min);
                self.zone(&tzid, zone, from);
            }
        }
    }

    /// Notes that the wall time `wall` is given in `zone`, named `tzid`.
    fn zone(&mut self, tzid: &str, zone: Tz, wall: NaiveDateTime) {
        match self.zones.iter_mut().find(|(known, ..)| known == tzid) {
            Some((_, _, earliest)) => *earliest = (*earliest).min(wall),
            None => self.zones.push((tzid.to_owned(), zone, wall)),
        }
    }
}

/// The property `name` with `parameters` and `value` as the writer writes
/// it, and what it leaves out: a parameter whose name isn't one, the quotes
/// of a parameter value, and the control characters a content line can't
/// hold.
fn as_written(name: &str, parameters: &[Parameter], value: &str) -> (Property, Vec<LeftOut>) {
    let mut left_out = Vec::new();
    let mut kept = |value: &str| {
        let kept = without_controls(value);
        if kept.len() != value.len() {
            left_out.push(LeftOut::ControlCharacter);
        }
        kept
    };
    let mut written = Vec::new();
    let mut not_a_name = false;
    let mut quote = false;
    for parameter in parameters {
        if !is_name(&parameter.name) {
            not_a_name = true;
            continue;
        }
        let values = parameter.values.iter().map(|value| {
            quote |= value.contains('"');
            kept(value).replace('"', "")
        });
        written.push(Parameter {
            name: parameter.name.clone(),
            values: values.collect(),
        });
    }
    let value = kept(value);
    left_out.extend(not_a_name.then_some(LeftOut::NotAName));
    left_out.extend(quote.then_some(LeftOut::Quote));
    let property = Property {
        name: name.to_owned(),
        parameters: written,
        value,
    };
    (property, left_out)
}

fn without_controls(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect()
}

/// A TEXT value escaped (RFC 5545, 3.3.11).
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(',', "\\,")
        .replace(';', "\\;")
        .replace('\n', "\\n")
}

/// The last year a `VTIMEZONE` covers: the time zone rules FreeCal is built
/// with give no changes after it.
const LAST_COVERED_YEAR: i32 = 2099;

/// The `VTIMEZONE` texts built so far, by name, zone and first year: one
/// takes milliseconds to build, and the Store Check writes every UID.
type BuiltVtimezones = Mutex<HashMap<(String, Tz, i32), Arc<str>>>;

/// Writes the `VTIMEZONE` of `zone`, named `tzid`, covering the year of
/// `from` on, built once per process by [`built_vtimezone`].
fn vtimezone(tzid: &str, zone: Tz, from: NaiveDateTime, out: &mut Lines) {
    static BUILT: OnceLock<BuiltVtimezones> = OnceLock::new();
    let key = (tzid.to_owned(), zone, from.year());
    let built = BUILT.get_or_init(BuiltVtimezones::default);
    // A panic elsewhere while it was held leaves only whole texts behind.
    let cached = built
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned();
    let text = cached.unwrap_or_else(|| {
        let text: Arc<str> = built_vtimezone(tzid, zone, from.year()).into();
        built
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, Arc::clone(&text));
        text
    });
    out.text.push_str(&text);
}

/// Builds the `VTIMEZONE` of `zone`, named `tzid`, from the time zone rules
/// FreeCal is built with, so that clients that don't know IANA names read
/// the times as FreeCal does: each offset change from the start of
/// `first_year` to the end of [`LAST_COVERED_YEAR`], those of one kind in one
/// observance, its first as its `DTSTART` and the others as `RDATE`s, after
/// an observance for the offset the year starts with.
fn built_vtimezone(tzid: &str, zone: Tz, first_year: i32) -> String {
    let mut out = Lines::default();
    let year_start = |year: i32| {
        NaiveDate::from_ymd_opt(year, 1, 1)
            .expect("the first of January exists")
            .and_hms_opt(0, 0, 0)
            .expect("midnight exists")
    };
    // A day early, so that the start of the year in the zone is covered.
    let start = year_start(first_year).and_utc() - TimeDelta::days(1);
    let until = year_start(LAST_COVERED_YEAR + 1).and_utc();
    let first = ZoneOffset::of(zone, start);
    let mut observances = vec![Observance {
        from: first.utc_offset,
        kind: first.clone(),
        onsets: vec![start.naive_utc() + first.delta()],
    }];
    let mut day = start;
    let mut current = first;
    // Compared without building a `ZoneOffset`, which is made of it, on
    // every day: those are tens of thousands.
    let mut current_raw = zone.offset_from_utc_datetime(&start.naive_utc());
    while day < until {
        let next_day = day + TimeDelta::days(1);
        let next_raw = zone.offset_from_utc_datetime(&next_day.naive_utc());
        if next_raw == current_raw {
            day = next_day;
            continue;
        }
        current_raw = next_raw;
        let next = ZoneOffset::from(next_raw);
        if next != current {
            // The first second of the new offset, as no zone changes its
            // offset twice within a day.
            let (mut before, mut after) = (day, next_day);
            while after - before > TimeDelta::seconds(1) {
                let middle = before + (after - before) / 2;
                if ZoneOffset::of(zone, middle) == current {
                    before = middle;
                } else {
                    after = middle;
                }
            }
            let onset = after.naive_utc() + current.delta();
            match observances
                .iter_mut()
                .find(|observance| observance.kind == next && observance.from == current.utc_offset)
            {
                Some(observance) => observance.onsets.push(onset),
                None => observances.push(Observance {
                    kind: next.clone(),
                    from: current.utc_offset,
                    onsets: vec![onset],
                }),
            }
            current = next;
        }
        day = next_day;
    }
    out.begin("VTIMEZONE");
    out.escaped_text("TZID", &[], tzid);
    for observance in &observances {
        let kind = if observance.kind.dst {
            "DAYLIGHT"
        } else {
            "STANDARD"
        };
        out.begin(kind);
        let (first, others) = observance
            .onsets
            .split_first()
            .expect("an observance has an onset");
        out.times("DTSTART", &[], &[Time::Wall(*first, None)]);
        let others: Vec<Time> = others
            .iter()
            .map(|onset| Time::Wall(*onset, None))
            .collect();
        out.times("RDATE", &[], &others);
        out.line("TZOFFSETFROM", &[], &utc_offset(observance.from));
        out.line("TZOFFSETTO", &[], &utc_offset(observance.kind.utc_offset));
        if let Some(name) = &observance.kind.name {
            out.escaped_text("TZNAME", &[], name);
        }
        out.end(kind);
    }
    out.end("VTIMEZONE");
    out.text
}

/// The offsets of one kind that a zone changes to, from the offset
/// `from`, with the wall times they start at in the offset before.
struct Observance {
    kind: ZoneOffset,
    from: i32,
    onsets: Vec<NaiveDateTime>,
}

/// A zone's offset from UTC at one moment, as a `VTIMEZONE` tells them
/// apart.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ZoneOffset {
    utc_offset: i32,
    dst: bool,
    name: Option<String>,
}

impl ZoneOffset {
    fn of(zone: Tz, at: DateTime<Utc>) -> Self {
        Self::from(zone.offset_from_utc_datetime(&at.naive_utc()))
    }

    fn from(offset: TzOffset) -> Self {
        Self {
            utc_offset: offset.fix().local_minus_utc(),
            dst: !offset.dst_offset().is_zero(),
            name: offset.abbreviation().map(str::to_owned),
        }
    }

    fn delta(&self) -> TimeDelta {
        TimeDelta::seconds(self.utc_offset.into())
    }
}

/// An offset in seconds as a `UTC-OFFSET` value, such as `+0100` or
/// `+005328`.
fn utc_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let seconds = seconds.unsigned_abs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if seconds == 0 {
        format!("{sign}{hours:02}{minutes:02}")
    } else {
        format!("{sign}{hours:02}{minutes:02}{seconds:02}")
    }
}

#[cfg(test)]
mod tests;
