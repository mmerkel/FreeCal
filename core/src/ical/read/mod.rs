//! The reader of iCalendar text, a CalDAV resource or an `.ics` file alike:
//! each `VEVENT` read in one pass into the fields FreeCal manages and its
//! Unimplemented Fields (ADR 0017), so that no property is in both or in
//! neither.
//!
//! What a precise rule decides is consumed; what the reader can't represent
//! exactly goes into the tree whole: an unmanaged property or component, or
//! a value form FreeCal doesn't model (a rule it can't expand, with the
//! excluded dates, or an excluded date on an Event without a rule), the
//! only managed properties it keeps whole ([`PropertyRule::kept_whole`]).
//! Another managed property that doesn't read, such as a `DTEND`, is left
//! out. The unknown parameters of a
//! managed property go into the tree under its name, without its value.
//! `SEQUENCE` is an Unimplemented Field like any other; the reader also
//! looks at it to tell revisions of one Occurrence apart. What the precise
//! rules leave out on purpose, and which parameters of a managed property
//! they read, is said by the Property Rules ([`PROPERTIES`]), and nowhere
//! else; the writer asks [`reads_as_rule`] and [`reads_as_excluded_dates`]
//! what of its tree the reader would read as a Managed Field, and an edit
//! asks the first (`event/carry`).
//!
//! What a text holds at the calendar level, outside its Events, describes
//! the calendar it came from and isn't kept, but for the `VTIMEZONE` of a
//! `TZID` FreeCal doesn't know, an Unimplemented Field `ical:VTIMEZONE` on
//! each Event whose tree uses that `TZID`. Which names of what is left out
//! come back with what the reader read is said at
//! [`ReadFile::left_out_of_calendar_level`].
//!
//! The text is untrusted (spec: "Untrusted content"): it is parsed by the
//! `icalendar` library, and one it can't read is refused whole. The RFC
//! violations the reader notices come back with what it read, for the
//! caller's Log.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};
use chrono_tz::Tz;
use icalendar::parser::{
    Component as Parsed, Parameter as ParsedParameter, ParseString, Property as ParsedProperty,
};
use icalendar::{CalendarDateTime, DatePerhapsTime, Property as IcalProperty};

use super::windows_zones::WINDOWS_ZONES;
use super::{
    ONCE_RULE, PROPERTIES, PropertyRule, UNREADABLE_RULE, is_name, managed_text, stray_control,
    used_tzids, without_stray_controls,
};
use crate::event::{EventSchedule, EventTimes, RecurrenceId, instant, new_uid, rule};
use crate::import::ImportedEvent;
use crate::logged::{logged, logged_list};
use crate::unimplemented::{
    Component, ICAL, Parameter, Property, UnimplementedField, UnimplementedFields,
    UnimplementedValue,
};
use crate::{CoreError, Result};

/// What the reader's precise rules leave out on purpose, each with the
/// rule: the dropped rows of [`PROPERTIES`], by path; those RFC 5545
/// allows once, but where it drops every value, whose second copy it
/// leaves out ([`ONCE_RULE`]); and the managed properties it never keeps
/// whole, one of which that doesn't read it leaves out
/// ([`UNREADABLE_RULE`]). Each breaks an RFC FreeCal writes to or is from
/// the calendar level; what the writer sets fresh is replaced, not
/// dropped. The round-trip check ([`super::roundtrip`]) accepts these as
/// missing, by the same rules, but for a lost time zone and the `VTIMEZONE` of
/// one FreeCal doesn't know; the tests read the list.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the list for a reader of the code, held by the tests"
    )
)]
pub(crate) static DROPPED: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    PROPERTIES
        .iter()
        .flat_map(|rule| {
            [
                rule.dropped.map(|dropped| (rule.path, dropped.why)),
                (rule.once && !rule.drops_all()).then_some((rule.path, ONCE_RULE)),
                (rule.dropped.is_none() && rule.never_whole())
                    .then_some((rule.path, UNREADABLE_RULE)),
            ]
        })
        .flatten()
        .collect()
});

/// What iCalendar text holds: its Events, without their `exists` yet, and
/// the Exceptions of Recurring Events, each with the original start of the
/// Occurrence it changed.
#[derive(Default)]
pub(crate) struct ReadFile {
    pub(crate) events: Vec<ImportedEvent>,
    pub(crate) exceptions: Vec<ImportedEvent>,
    /// The RFC violations noticed while reading, for the caller's Log.
    pub(crate) violations: Vec<RfcViolation>,
    /// The names, without values, of the properties and components left out
    /// at the calendar level, for the caller's Log. Not in it: what the
    /// writer sets fresh, `METHOD`, a `CALSCALE:GREGORIAN`, an
    /// `X-WR-TIMEZONE` whose zone the times were read in, and what is
    /// reported as an RFC violation instead: any other `CALSCALE`, a
    /// `VTIMEZONE` without a `TZID`, and what has a name that isn't one
    /// ([`RfcViolation::NotAName`]). Untrusted content.
    pub(crate) left_out_of_calendar_level: BTreeSet<String>,
}

/// A violation of RFC 5545 the reader noticed in a text. It names no
/// untrusted content, so a Log line may hold it as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RfcViolation {
    /// A property the RFC allows once in its component came more than
    /// once, by its rule's path (`VEVENT.SUMMARY`, `VCALENDAR.CALSCALE`).
    Repeated(&'static str),
    /// A required property is missing.
    Missing(&'static str),
    /// Both `DTEND` and `DURATION`.
    EndAndDuration,
    /// A property whose value doesn't read, read past: a `SEQUENCE` taken as
    /// 0, a `DURATION` or a `DTEND` left out.
    Unreadable(&'static str),
    /// A `DTSTART` and a `DTEND` one a date, the other a time: the end is
    /// taken of the start's kind.
    EndOfAnotherKind,
    /// A `VTIMEZONE` without a `TZID`, which nothing can name; left out.
    ZoneWithoutTzid,
    /// An end before its start, or for an all-day Event not after it.
    EndBeforeStart,
    /// A `CALSCALE` other than `GREGORIAN`, the only one the RFC defines;
    /// left out, and the times read as Gregorian.
    CalscaleNotGregorian,
    /// A `VCALENDAR` or `VTIMEZONE` in a `VEVENT`, by its name, or a
    /// property of that name; left out.
    NotInEvent(&'static str),
    /// A control character other than a tab, which the reader leaves out.
    ControlCharacter,
    /// A `RECURRENCE-ID` a date beside a `DTSTART` that is a time, a time
    /// beside a date, or a time without a zone beside one with: taken in
    /// the form of the start.
    RecurrenceIdOfAnotherKind,
    /// A property, parameter or component whose name has characters other
    /// than letters, digits and dashes, which the reader leaves out.
    NotAName,
}

impl fmt::Display for RfcViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RfcViolation::Repeated(path) => {
                // No failure: every rule's path is `COMPONENT.NAME`
                // (`PROPERTIES`), so the whole path is never taken.
                let (component, name) = path.split_once('.').unwrap_or(("component", path));
                write!(f, "a {component} has {name} more than once")
            }
            RfcViolation::Missing(name) => write!(f, "a VEVENT has no {name}"),
            RfcViolation::EndAndDuration => write!(f, "a VEVENT has both DTEND and DURATION"),
            RfcViolation::Unreadable(name) => write!(f, "a VEVENT's {name} doesn't read"),
            RfcViolation::EndOfAnotherKind => {
                write!(
                    f,
                    "a VEVENT's DTEND is a date and its DTSTART a time, or the other way"
                )
            }
            RfcViolation::RecurrenceIdOfAnotherKind => write!(
                f,
                "a VEVENT's RECURRENCE-ID is not of the kind of its recurring DTSTART"
            ),
            RfcViolation::ZoneWithoutTzid => write!(f, "a VTIMEZONE has no TZID, left out"),
            RfcViolation::CalscaleNotGregorian => {
                write!(
                    f,
                    "a VCALENDAR has a CALSCALE other than GREGORIAN, left out; \
                     its times are read as Gregorian"
                )
            }
            RfcViolation::NotInEvent(name) => write!(f, "a VEVENT holds a {name}, left out"),
            RfcViolation::EndBeforeStart => write!(f, "a VEVENT ends before it starts"),
            RfcViolation::ControlCharacter => {
                write!(f, "the text holds control characters, left out")
            }
            RfcViolation::NotAName => write!(
                f,
                "a name holds characters other than letters, digits and dashes; \
                 left out with what it names"
            ),
        }
    }
}

/// Writes to the Log the distinct RFC violations in `violations`, noticed
/// in the iCalendar text `source` names, an untrusted file name or href.
pub(crate) fn log_violations(source: &str, violations: &[RfcViolation]) {
    let mut distinct: Vec<String> = Vec::new();
    for violation in violations {
        let violation = violation.to_string();
        if !distinct.contains(&violation) {
            distinct.push(violation);
        }
    }
    if !distinct.is_empty() {
        log::info!(
            "{} breaks RFC 5545: {}",
            logged(source),
            distinct.join("; ")
        );
    }
}

/// The most names a Log line of [`log_left_out_of_calendar_level`] lists.
const LOGGED_NAMES: usize = 20;

/// Writes to the Log, in one line, the names `left_out` of what the reader
/// left out at the calendar level of the iCalendar text `source` names
/// ([`ReadFile::left_out_of_calendar_level`]); nothing if it left out
/// nothing. Only a Log line, by decision (ADR 0017, Consequences).
pub(crate) fn log_left_out_of_calendar_level(source: &str, left_out: &BTreeSet<String>) {
    if !left_out.is_empty() {
        log::warn!("{}", left_out_of_calendar_level_line(source, left_out));
    }
}

/// The Log line of [`log_left_out_of_calendar_level`]. The names are
/// untrusted as `source` is, so each is [`logged`], and only the first
/// [`LOGGED_NAMES`] are listed.
fn left_out_of_calendar_level_line(source: &str, left_out: &BTreeSet<String>) -> String {
    format!(
        "{} holds outside its Events what FreeCal doesn't keep: {}",
        logged(source),
        logged_list(left_out, LOGGED_NAMES)
    )
}

/// The zone each UID's floating times are pinned to while they are read
/// (ADR 0007), so that nothing moves them afterwards: the UID's Pinned Zone
/// where its Events in the Calendar have one (rule 2), otherwise the zone of
/// rule 1. Only a version floating at both ends takes it; one floating end
/// takes the zone of the other (rule 3).
pub(crate) struct PinningZones {
    /// The Pinned Zone of each UID that has one.
    pinned: HashMap<String, Tz>,
    /// The zone of rule 1: the Calendar's, else the Display Time Zone.
    otherwise: Tz,
}

impl PinningZones {
    /// Every UID pinned to `zone`, as for a Calendar that has none pinned.
    pub(crate) fn to(zone: Tz) -> Self {
        Self::new(HashMap::new(), zone)
    }

    /// The UIDs of `pinned` pinned to their zones, every other to
    /// `otherwise`.
    pub(crate) fn new(pinned: HashMap<String, Tz>, otherwise: Tz) -> Self {
        Self { pinned, otherwise }
    }

    fn of(&self, uid: Option<&str>) -> Tz {
        uid.and_then(|uid| self.pinned.get(uid))
            .copied()
            .unwrap_or(self.otherwise)
    }
}

/// The Events of the iCalendar text `contents`, named `name` in errors,
/// their floating times pinned per UID by `pinning`.
pub(crate) fn read_events(name: &str, contents: &[u8], pinning: &PinningZones) -> Result<ReadFile> {
    let not_calendar = || CoreError::ImportNotCalendar {
        file: name.to_owned(),
    };
    let text = std::str::from_utf8(contents).map_err(|_| not_calendar())?;
    let mut read = read_vcalendars(text, |roots| read_roots(&roots, pinning))
        .flatten()
        .ok_or_else(not_calendar)?;
    if text.chars().any(stray_control) {
        read.violations.push(RfcViolation::ControlCharacter);
    }
    Ok(read)
}

/// The most components FreeCal reads inside each other. RFC 5545 nests
/// three, as an alarm in an Event in a calendar. The limit keeps hostile
/// text from exhausting the parser's stack, and every tree the Local Store
/// holds within the 128 levels `serde_json` reads back, two for each
/// component (spec, "Untrusted content").
const MAX_NESTING: usize = 32;

/// Whether the unfolded text `unfolded` nests its components deeper than
/// [`MAX_NESTING`], counted before the parser, which recurses into each.
fn nested_too_deep(unfolded: &str) -> bool {
    let starts = |line: &str, with: &str| {
        (line.get(..with.len())).is_some_and(|start| start.eq_ignore_ascii_case(with))
    };
    let mut depth = 0_usize;
    unfolded.lines().any(|line| {
        if starts(line, "BEGIN:") {
            depth += 1;
        } else if starts(line, "END:") {
            depth = depth.saturating_sub(1);
        }
        depth > MAX_NESTING
    })
}

/// Gives `read` the `VCALENDAR` components at the top of iCalendar text,
/// and returns what it makes of them; nothing if the text can't be read or
/// nests its components too deep ([`nested_too_deep`]).
/// Every reader of iCalendar text starts here, so that they agree on what
/// FreeCal can read.
pub(crate) fn read_vcalendars<R>(text: &str, read: impl FnOnce(Vec<Parsed<'_>>) -> R) -> Option<R> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = without_stray_controls(text);
    let unfolded = names_in_lower_case(&icalendar::parser::unfold(&text));
    if nested_too_deep(&unfolded) {
        return None;
    }
    let roots = icalendar::parser::read_components(&unfolded).ok()?;
    Some(read(
        roots
            .into_iter()
            .filter(|root| is(&root.name, "VCALENDAR"))
            .collect(),
    ))
}

/// The unfolded text `unfolded` with the names of its properties and their
/// parameters in lower case, `BEGIN` and `END` lines as they are. The
/// parser unescapes the values of the text properties it knows, but only of
/// a name in upper case; given none, it unescapes no value, so that every
/// value is as written, whatever the case of its name, and the reader
/// unescapes those it manages ([`unescaped`]).
fn names_in_lower_case(unfolded: &str) -> String {
    let mut text = String::with_capacity(unfolded.len());
    for line in unfolded.split_inclusive('\n') {
        let head = line.get(..6).unwrap_or(line).to_ascii_uppercase();
        if head.starts_with("BEGIN:") || head.starts_with("END:") {
            text.push_str(line);
            continue;
        }
        let mut in_name = true;
        let mut quoted = false;
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => quoted = !quoted,
                ':' if !quoted => {
                    text.push(c);
                    text.push_str(chars.as_str());
                    break;
                }
                ';' if !quoted => in_name = true,
                '=' if !quoted => in_name = false,
                _ => {}
            }
            text.push(if in_name { c.to_ascii_lowercase() } else { c });
        }
    }
    text
}

/// The value `value` of a text property, as written, unescaped (RFC 5545,
/// 3.3.11).
pub(super) fn unescaped(value: &str) -> String {
    ParseString::from(value).unescape_text().into_owned().into()
}

/// The first property `name` of `component`, whatever the case of names.
fn first_named<'c>(component: &'c Parsed<'_>, name: &str) -> Option<&'c ParsedProperty<'c>> {
    component
        .properties
        .iter()
        .find(|property| is(&property.name, name))
}

/// The IANA time zone of a CalDAV Calendar's `calendar-timezone` (RFC 4791),
/// an iCalendar object with one `VTIMEZONE`, if FreeCal can tell.
pub(crate) fn calendar_zone(text: &str) -> Option<Tz> {
    read_vcalendars(text, |roots| {
        roots.iter().find_map(|root| {
            let zones = Zones::of(root);
            root.components
                .iter()
                .filter(|component| is(&component.name, "VTIMEZONE"))
                .find_map(|zone| zones.zone(&unescaped(first_named(zone, "TZID")?.val.as_ref())))
        })
    })
    .flatten()
}

/// What the `VCALENDAR`s `roots` hold; none if one of their Events can't be
/// read, or there are none.
fn read_roots(roots: &[Parsed<'_>], pinning: &PinningZones) -> Option<ReadFile> {
    if roots.is_empty() {
        return None;
    }
    let mut read = ReadFile::default();
    if !roots.iter().all(all_named) {
        read.violations.push(RfcViolation::NotAName);
    }
    let vtimezones = roots.iter().flat_map(|root| &root.components);
    let mut vtimezones = vtimezones.filter(|component| is(&component.name, "VTIMEZONE"));
    if vtimezones.any(|zone| first_named(zone, "TZID").is_none()) {
        read.violations.push(RfcViolation::ZoneWithoutTzid);
    }
    for root in roots {
        let zones = Zones::of(root);
        let mut seen = HashSet::new();
        for property in root.properties.iter().filter(named).map(tree_property) {
            let rule = PropertyRule::of_calendar_property(&property.name);
            if let Some(rule) = rule.filter(|rule| rule.once)
                && !seen.insert(rule.path)
            {
                read.violations.push(RfcViolation::Repeated(rule.path));
            }
            if rule.is_some_and(|rule| rule.drops(&property.value)) || zones.hold(&property) {
                continue;
            }
            if property.name == "CALSCALE" {
                read.violations.push(RfcViolation::CalscaleNotGregorian);
            } else {
                read.left_out_of_calendar_level.insert(property.name);
            }
        }
        for component in &root.components {
            if is(&component.name, "VEVENT") {
                let event = read_vevent(component, &zones, pinning, &mut read.violations)?;
                match event.recurrence_id {
                    None => read.events.push(event),
                    Some(_) => read.exceptions.push(event),
                }
            } else if is_name(component.name.as_ref())
                && !PropertyRule::of_calendar_component(component.name.as_ref())
                    .is_some_and(PropertyRule::drops_all)
            {
                let name = component.name.as_ref().to_ascii_uppercase();
                read.left_out_of_calendar_level.insert(name);
            }
        }
    }
    conform_recurrence_ids(&mut read);
    let unknown_zones = unknown_zones(roots);
    let mut kept_zones: HashSet<&str> = HashSet::new();
    if !unknown_zones.is_empty() {
        for event in read.events.iter_mut().chain(&mut read.exceptions) {
            let used = used_tzids(event.unimplemented.fields());
            for (tzid, zone) in unknown_zones
                .iter()
                .filter(|(tzid, _)| used.contains(*tzid))
            {
                kept_zones.insert(tzid);
                event.unimplemented.push(UnimplementedField {
                    name: format!("{ICAL}VTIMEZONE"),
                    value: UnimplementedValue::Component(zone.first.clone()),
                });
            }
        }
    }
    if unknown_zones
        .iter()
        .any(|(tzid, zone)| !zone.located && (zone.another || !kept_zones.contains(tzid.as_str())))
    {
        read.left_out_of_calendar_level
            .insert("VTIMEZONE".to_owned());
    }
    Some(read)
}

/// The `VTIMEZONE`s of one `TZID` that FreeCal doesn't know.
struct UnknownZone {
    /// The first of them, the one a tree can keep.
    first: Component,
    /// Whether another differs from the first.
    another: bool,
    /// Whether the `X-LIC-LOCATION` of one names a zone FreeCal knows: the
    /// times are read in that zone, which the writer writes fresh.
    located: bool,
}

/// The `VTIMEZONE`s of `roots` whose `TZID` FreeCal doesn't know, by
/// `TZID`.
fn unknown_zones(roots: &[Parsed<'_>]) -> BTreeMap<String, UnknownZone> {
    let mut zones: BTreeMap<String, UnknownZone> = BTreeMap::new();
    for root in roots {
        let vtimezones = root.components.iter();
        for zone in vtimezones.filter(|component| is(&component.name, "VTIMEZONE")) {
            // One without a `TZID` is an RFC violation (`read_roots`).
            let Some(tzid) = first_named(zone, "TZID") else {
                continue;
            };
            let tzid = unquoted(&unescaped(tzid.val.as_ref())).to_owned();
            if iana_zone(&tzid).is_some() {
                continue;
            }
            let located = first_named(zone, "X-LIC-LOCATION")
                .is_some_and(|name| iana_zone(&unescaped(name.val.as_ref())).is_some());
            let component = tree_component(zone);
            match zones.entry(tzid) {
                Entry::Vacant(entry) => {
                    entry.insert(UnknownZone {
                        first: component,
                        another: false,
                        located,
                    });
                }
                Entry::Occupied(mut entry) => {
                    let zone = entry.get_mut();
                    zone.another |= zone.first != component;
                    zone.located |= located;
                }
            }
        }
    }
    zones
}

/// Gives each Exception in `read` its recurrence ID in its one form
/// (ADR 0022, [`RecurrenceId::conforming_to`]): beside the start of its
/// UID's Recurring Event, if `read` holds it, otherwise without it, also
/// beside an Event that doesn't repeat, which has no Occurrences to name
/// (ticket 284). One of another kind than the start of its UID's Event that
/// isn't an Exception, repeating or not, breaks RFC 5545 and is reported,
/// but a wall time without a zone beside a start that had none either and
/// was given one (ADR 0007); one in another zone doesn't.
fn conform_recurrence_ids(read: &mut ReadFile) {
    let mut starts: HashMap<&str, &ImportedEvent> = HashMap::new();
    for event in &read.events {
        // The first of a UID, should a text hold several.
        starts.entry(&event.uid).or_insert(event);
    }
    // Each UID's Exceptions conformed together, so that its rule is walked
    // once for them all (ticket 268).
    let mut ids: HashMap<&str, Vec<&RecurrenceId>> = HashMap::new();
    for exception in &read.exceptions {
        if let Some(id) = &exception.recurrence_id {
            ids.entry(&exception.uid).or_default().push(id);
        }
    }
    let conforming_by_uid: HashMap<String, _> = (ids.into_iter())
        .map(|(uid, ids)| {
            let start = recurring_start(starts.get(uid));
            (uid.to_owned(), RecurrenceId::conforming_among(&ids, start))
        })
        .collect();
    for exception in &mut read.exceptions {
        let Some(obtained) = exception.recurrence_id.take() else {
            continue;
        };
        let event = starts.get(exception.uid.as_str());
        // Each UID with a recurrence ID has its own; the fallback asks the
        // rule for this one alone and gives the same form.
        let conforming = match conforming_by_uid.get(exception.uid.as_str()) {
            Some(conforming) => conforming(&obtained),
            None => obtained.conforming_to(recurring_start(event)),
        };
        #[derive(PartialEq)]
        enum Kind {
            Date,
            Floating,
            Zoned,
        }
        let kind = |id: &RecurrenceId| match id.original() {
            Time::Date(_) => Kind::Date,
            Time::Wall(_, None) => Kind::Floating,
            Time::Wall(_, Some(_)) => Kind::Zoned,
        };
        let was_floating = kind(&obtained) == Kind::Floating;
        // The kind the Event's start gives: beside one that doesn't repeat
        // `conforming` keeps the kind it had, so the start's is asked.
        let of_start = |event: &ImportedEvent| match recurring_start(Some(&event)) {
            Some(_) => kind(&conforming),
            None => kind(&obtained.conforming_to(Some(&event.schedule))),
        };
        if let Some(event) = event
            && of_start(event) != kind(&obtained)
            && !(was_floating && event.zone_pinned)
        {
            read.violations
                .push(RfcViolation::RecurrenceIdOfAnotherKind);
        }
        exception.recurrence_id = Some(conforming);
    }
}

/// The Event Schedule of `event`, a UID's Event that isn't an Exception,
/// when it repeats: what gives the UID's recurrence IDs their form.
fn recurring_start<'a>(event: Option<&&'a ImportedEvent>) -> Option<&'a EventSchedule> {
    event
        .filter(|event| event.rule().is_some())
        .map(|event| &event.schedule)
}

/// The `VEVENT` `vevent` of a `VCALENDAR` naming its zones `zones`, with
/// floating times pinned to its UID's zone in `pinning`; none if it can't
/// be read. Adds the RFC violations it notices to `violations`.
fn read_vevent(
    vevent: &Parsed<'_>,
    zones: &Zones,
    pinning: &PinningZones,
    violations: &mut Vec<RfcViolation>,
) -> Option<ImportedEvent> {
    let mut properties = Properties::of(vevent);
    let uid = properties.read("UID", |uid| Some(unescaped(uid.value())));
    let uid = uid.filter(|uid| !uid.is_empty());
    if uid.is_none() {
        properties.violations.push(RfcViolation::Missing("UID"));
    }
    // A floating time is pinned once, here, to the zone it keeps.
    let pinned_to = pinning.of(uid.as_deref());
    let start = properties.read("DTSTART", DatePerhapsTime::from_property)?;
    let end = properties.read("DTEND", DatePerhapsTime::from_property);
    // `DURATION` is only another way to give the end, which the writer
    // writes as `DTEND`.
    let duration = match end {
        Some(_) => None,
        None => properties.read("DURATION", |property| duration(property.value())),
    };
    if properties.has("DURATION") && end.is_some() {
        properties.violations.push(RfcViolation::EndAndDuration);
    }
    if properties.has("DURATION") && end.is_none() && duration.is_none() {
        properties
            .violations
            .push(RfcViolation::Unreadable("DURATION"));
    }
    if end
        .as_ref()
        .is_some_and(|end| is_date(end) != is_date(&start))
    {
        properties.violations.push(RfcViolation::EndOfAnotherKind);
    }
    let read_times = zones.times(start, end, duration, pinned_to);
    if read_times.end_before_start {
        properties.violations.push(RfcViolation::EndBeforeStart);
    }
    let times = read_times.times;
    // A `RECURRENCE-ID` that doesn't read makes the text unreadable, as a
    // start does, rather than its Exception a second Event of the UID
    // (ticket 215).
    let recurrence_id = properties.read("RECURRENCE-ID", |property| {
        DatePerhapsTime::from_property(property)
            .map(|original| RecurrenceId::of_original(zones.time(original), None))
    });
    if recurrence_id.is_none() && properties.has("RECURRENCE-ID") {
        return None;
    }
    // A rule FreeCal can't expand stays in the tree with its excluded
    // dates, and the Event is its first Occurrence.
    let repeating = match recurrence_id {
        None => properties.read("RRULE", |property| read_schedule(property, &times)),
        Some(_) => None,
    };
    // Each `EXDATE` names the Occurrence its original start gives beside
    // the start, in whatever zone or kind it comes (ADR 0022).
    // The rule is walked once for them all (`EventSchedule::original_starts`).
    let repeating = repeating.map(|schedule| {
        let originals: Vec<Time> = (properties.read_all("EXDATE", excluded_times).into_iter())
            .flatten()
            .map(|time| zones.time(time))
            .collect();
        schedule.excluding(schedule.original_starts(&originals))
    });
    let text = |properties: &mut Properties, name| {
        properties
            .read(name, |text| Some(managed_text(&unescaped(text.value()))))
            .unwrap_or_default()
    };
    let title = text(&mut properties, "SUMMARY");
    let location = text(&mut properties, "LOCATION");
    let description = text(&mut properties, "DESCRIPTION");
    if !properties.has("DTSTAMP") {
        properties.violations.push(RfcViolation::Missing("DTSTAMP"));
    }
    properties.drop_dropped();
    properties.drop_unreadable();
    // The `SEQUENCE` stays in the tree, read or not.
    let sequence = match properties.value("SEQUENCE").map(|text| text.trim().parse()) {
        None => 0,
        Some(Ok(sequence)) => sequence,
        Some(Err(_)) => {
            properties
                .violations
                .push(RfcViolation::Unreadable("SEQUENCE"));
            0
        }
    };
    violations.append(&mut properties.violations);
    Some(ImportedEvent {
        uid: uid.unwrap_or_else(new_uid),
        title,
        schedule: repeating.unwrap_or_else(|| EventSchedule::once(times)),
        location,
        description_html: looks_like_html(&description),
        description,
        zone_pinned: read_times.zone_pinned,
        all_floating: read_times.all_floating,
        exists: false,
        sequence,
        exceptions: Vec::new(),
        recurrence_id,
        unimplemented: properties.into_tree(vevent),
    })
}

/// The properties of one `VEVENT` while it is read: those not read yet, and
/// the Unimplemented Fields so far.
struct Properties {
    /// In the order of the text; a read one is taken out.
    left: Vec<Option<Property>>,
    tree: Vec<UnimplementedField>,
    violations: Vec<RfcViolation>,
}

impl Properties {
    /// The properties of `vevent`, without every copy after the first of
    /// one RFC 5545 allows once, and without those named `VCALENDAR` or
    /// `VTIMEZONE`, which would read in the tree as that component. Each is
    /// an RFC violation, as is such a component in `vevent`, which
    /// [`Properties::into_tree`] leaves out.
    fn of(vevent: &Parsed<'_>) -> Self {
        let mut left = Vec::new();
        let mut violations = Vec::new();
        let mut seen = HashSet::new();
        for component in &vevent.components {
            if let Some(rule) = PropertyRule::never_in_event(component.name.as_ref()) {
                violations.push(RfcViolation::NotInEvent(rule.name()));
            }
        }
        for property in vevent.properties.iter().filter(named).map(tree_property) {
            if let Some(rule) = PropertyRule::never_in_event(&property.name) {
                violations.push(RfcViolation::NotInEvent(rule.name()));
                continue;
            }
            let once = PropertyRule::of_event(&property.name).filter(|rule| rule.once);
            if let Some(rule) = once
                && !seen.insert(rule.path)
            {
                violations.push(RfcViolation::Repeated(rule.path));
                continue;
            }
            left.push(Some(property));
        }
        Self {
            left,
            tree: Vec::new(),
            violations,
        }
    }

    /// The property `name`, one RFC 5545 allows once, read by `read`, a
    /// precise rule. When it reads it, the property is consumed, but for
    /// the parameters [`PROPERTIES`] doesn't drop, which go into the tree.
    /// When it doesn't, the property stays for the tree, whole.
    fn read<T>(&mut self, name: &str, read: impl FnOnce(&IcalProperty) -> Option<T>) -> Option<T> {
        let at = self.position(name)?;
        self.consume(at, read)
    }

    /// Each property `name`, read by `read` as [`Properties::read`] reads
    /// one; the RFC allows several.
    fn read_all<T>(&mut self, name: &str, read: impl Fn(&IcalProperty) -> Option<T>) -> Vec<T> {
        let named: Vec<usize> = (0..self.left.len())
            .filter(|&at| self.left[at].as_ref().is_some_and(|left| left.name == name))
            .collect();
        named
            .into_iter()
            .filter_map(|at| self.consume(at, &read))
            .collect()
    }

    fn consume<T>(
        &mut self,
        at: usize,
        read: impl FnOnce(&IcalProperty) -> Option<T>,
    ) -> Option<T> {
        let value = read(&ical_property(self.left[at].as_ref()?))?;
        let property = self.left[at].take()?;
        if PropertyRule::of_event(&property.name).is_some_and(PropertyRule::drops_all) {
            return Some(value);
        }
        let unknown: Vec<Parameter> = property
            .parameters
            .into_iter()
            .filter(|parameter| {
                let rule = PropertyRule::of_parameter(&property.name, &parameter.name);
                !rule.is_some_and(PropertyRule::drops_all)
            })
            .collect();
        if !unknown.is_empty() {
            self.tree.push(UnimplementedField {
                name: format!("{ICAL}{}", property.name),
                value: UnimplementedValue::Parameters(unknown),
            });
        }
        Some(value)
    }

    /// Leaves out every property not read yet that [`PROPERTIES`] drops.
    fn drop_dropped(&mut self) {
        for left in &mut self.left {
            let dropped = left.as_ref().is_some_and(|left| {
                PropertyRule::of_event(&left.name).is_some_and(|rule| rule.drops(&left.value))
            });
            if dropped {
                *left = None;
            }
        }
    }

    /// Leaves out every managed property not read yet that the reader
    /// never keeps whole: one whose value doesn't read, each an RFC
    /// violation.
    fn drop_unreadable(&mut self) {
        for left in &mut self.left {
            let rule = left
                .as_ref()
                .and_then(|left| PropertyRule::of_event(&left.name))
                .filter(|rule| rule.never_whole());
            if let Some(rule) = rule {
                self.violations.push(RfcViolation::Unreadable(rule.name()));
                *left = None;
            }
        }
    }

    /// The value of the first property `name` not read yet, which stays.
    fn value(&self, name: &str) -> Option<&str> {
        Some(self.left[self.position(name)?].as_ref()?.value.as_str())
    }

    fn has(&self, name: &str) -> bool {
        self.position(name).is_some()
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.left
            .iter()
            .position(|left| left.as_ref().is_some_and(|left| left.name == name))
    }

    /// The tree: the Unimplemented Fields so far, then every property not
    /// read, whole but for the parameters
    /// [`PropertyRule::drops_from_whole`] names, and every component of
    /// `vevent`, whole, but for a `VCALENDAR`, a `VTIMEZONE` and those whose
    /// name isn't one.
    fn into_tree(self, vevent: &Parsed<'_>) -> UnimplementedFields {
        let mut fields = self.tree;
        fields.extend(self.left.into_iter().flatten().map(|mut property| {
            (property.parameters).retain(|parameter| {
                !PropertyRule::drops_from_whole(&property.name, &parameter.name)
            });
            UnimplementedField {
                name: format!("{ICAL}{}", property.name),
                value: UnimplementedValue::Property {
                    parameters: property.parameters,
                    value: property.value,
                },
            }
        }));
        fields.extend(
            vevent
                .components
                .iter()
                .filter(|component| {
                    let name = component.name.as_ref();
                    is_name(name) && PropertyRule::never_in_event(name).is_none()
                })
                .map(tree_component)
                .map(|component| UnimplementedField {
                    name: format!("{ICAL}{}", component.name),
                    value: UnimplementedValue::Component(component),
                }),
        );
        UnimplementedFields::new(fields)
    }
}

/// Whether the name `name` of a component is `expected`, whatever its case.
pub(super) fn is(name: &impl AsRef<str>, expected: &str) -> bool {
    name.as_ref().eq_ignore_ascii_case(expected)
}

/// The component `parsed`, but for what has a name that isn't one.
fn tree_component(parsed: &Parsed<'_>) -> Component {
    let properties = parsed.properties.iter().filter(named);
    let components = parsed.components.iter();
    let components = components.filter(|component| is_name(component.name.as_ref()));
    Component {
        name: parsed.name.as_ref().to_ascii_uppercase(),
        properties: properties.map(tree_property).collect(),
        components: components.map(tree_component).collect(),
    }
}

/// The property `parsed`, but for the parameters whose name isn't one.
fn tree_property(parsed: &ParsedProperty<'_>) -> Property {
    let parameters = parsed.params.iter();
    let parameters = parameters.filter(|parameter| is_name(parameter.key.as_ref()));
    Property {
        name: parsed.name.as_ref().to_ascii_uppercase(),
        parameters: parameters.map(tree_parameter).collect(),
        value: parsed.val.as_ref().to_owned(),
    }
}

/// Whether the property `parsed` has a name that is one.
fn named(parsed: &&ParsedProperty<'_>) -> bool {
    is_name(parsed.name.as_ref())
}

/// Whether every name in `parsed` is one: of it, its properties, their
/// parameters and its components.
fn all_named(parsed: &Parsed<'_>) -> bool {
    is_name(parsed.name.as_ref())
        && parsed.properties.iter().all(|property| {
            is_name(property.name.as_ref())
                && property
                    .params
                    .iter()
                    .all(|parameter| is_name(parameter.key.as_ref()))
        })
        && parsed.components.iter().all(all_named)
}

/// A parameter with its values: those of a quoted list, such as
/// `MEMBER="mailto:a@example.org","mailto:b@example.org"`, each unquoted.
/// The parser unquotes a single quoted value, such as `CN="Doe, Jane"`, so
/// a value without quotes is one value, commas and all: an unquoted list,
/// which RFC 5545 allows only of values without `:`, `;` or `,`, reads as
/// one value.
fn tree_parameter(parsed: &ParsedParameter<'_>) -> Parameter {
    let mut values = Vec::new();
    match parsed.val.as_ref().map(AsRef::as_ref) {
        None => {}
        Some(value) if !value.contains('"') => values.push(value.to_owned()),
        Some(list) => {
            let mut current = String::new();
            let mut quoted = false;
            for c in list.chars() {
                match c {
                    '"' => quoted = !quoted,
                    ',' if !quoted => values.push(std::mem::take(&mut current)),
                    c => current.push(c),
                }
            }
            values.push(current);
        }
    }
    Parameter {
        name: parsed.key.as_ref().to_ascii_uppercase(),
        values,
    }
}

/// A property of the tree as the `icalendar` library reads its value.
fn ical_property(property: &Property) -> IcalProperty {
    let mut ical = IcalProperty::new(&property.name, &property.value);
    for parameter in &property.parameters {
        ical.add_parameter(&parameter.name, &parameter.values.join(","));
    }
    ical
}

/// The Event Schedule at `times` with the rule of the `RRULE`
/// `property`, if FreeCal can expand it.
fn read_schedule(property: &IcalProperty, times: &EventTimes) -> Option<EventSchedule> {
    rule::imported(property.value(), times)
}

/// Whether the reader reads the `RRULE` `property`, the first of the
/// `VEVENT` of an Event at `times` that isn't an Exception, as its rule.
pub(crate) fn reads_as_rule(property: &Property, times: &EventTimes) -> bool {
    read_schedule(&ical_property(property), times).is_some()
}

/// The times of the `EXDATE` `property`, each value trimmed, if each
/// reads; one in a `TZID` FreeCal doesn't know reads too, as floating.
fn excluded_times(property: &IcalProperty) -> Option<Vec<DatePerhapsTime>> {
    let singles = single_values(property);
    singles.iter().map(DatePerhapsTime::from_property).collect()
}

/// Whether the reader reads the `EXDATE` `property` of a Recurring Event
/// whose rule it read as excluded dates.
pub(crate) fn reads_as_excluded_dates(property: &Property) -> bool {
    excluded_times(&ical_property(property)).is_some()
}

/// (new term, code only) Whether the reader reads the value of `property`, a
/// `DTSTART`, `DTEND` or `RECURRENCE-ID`, as a time.
pub(crate) fn reads_as_time(property: &Property) -> bool {
    DatePerhapsTime::from_property(&ical_property(property)).is_some()
}

/// The Event Times of a `VEVENT`, as [`Zones::times`] reads them.
struct ReadTimes {
    times: EventTimes,
    /// Whether a floating time was pinned.
    zone_pinned: bool,
    /// Whether both were.
    all_floating: bool,
    /// Whether the end given was before the start, which then is the end
    /// too, or for an all-day Event not after it.
    end_before_start: bool,
}

/// A property such as `EXDATE` with one value per property, for each value
/// of its comma-separated list.
fn single_values(property: &IcalProperty) -> Vec<IcalProperty> {
    property
        .value()
        .split(',')
        .map(|value| {
            let mut single = IcalProperty::new(property.key(), value.trim());
            for parameter in property.params().values() {
                single.append_parameter(parameter.clone());
            }
            single
        })
        .collect()
}

/// A start or end as a file gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Time {
    Date(NaiveDate),
    /// A wall time in a zone, or floating when FreeCal has no zone for it.
    Wall(NaiveDateTime, Option<Tz>),
}

/// How one `VCALENDAR` names its time zones.
pub(super) struct Zones {
    /// Its `X-WR-TIMEZONE`, which Google writes for the Calendar.
    calendar: Option<Tz>,
    /// Each `VTIMEZONE`'s `TZID` with its `X-LIC-LOCATION`.
    locations: HashMap<String, String>,
}

impl Zones {
    pub(super) fn of(calendar: &Parsed<'_>) -> Self {
        let locations = calendar
            .components
            .iter()
            .filter(|component| is(&component.name, "VTIMEZONE"))
            .filter_map(|zone| {
                Some((
                    unescaped(first_named(zone, "TZID")?.val.as_ref()),
                    unescaped(first_named(zone, "X-LIC-LOCATION")?.val.as_ref()),
                ))
            })
            .collect();
        let calendar = first_named(calendar, "X-WR-TIMEZONE");
        Self {
            calendar: calendar.and_then(|zone| iana_zone(&unescaped(zone.val.as_ref()))),
            locations,
        }
    }

    /// Whether these hold what `property`, one of the calendar level, says:
    /// it is an `X-WR-TIMEZONE` of the zone the UTC times are read in.
    fn hold(&self, property: &Property) -> bool {
        property.name == "X-WR-TIMEZONE"
            && self.calendar.is_some()
            && iana_zone(&unescaped(&property.value)) == self.calendar
    }

    /// The IANA time zone `tzid` stands for, if FreeCal can tell.
    pub(super) fn zone(&self, tzid: &str) -> Option<Tz> {
        let tzid = unquoted(tzid);
        iana_zone(tzid).or_else(|| {
            self.locations
                .iter()
                .find(|(id, _)| unquoted(id) == tzid)
                .and_then(|(_, name)| iana_zone(name))
        })
    }

    fn time(&self, time: DatePerhapsTime) -> Time {
        match time {
            DatePerhapsTime::Date(date) => Time::Date(date),
            DatePerhapsTime::DateTime(CalendarDateTime::Floating(wall)) => Time::Wall(wall, None),
            DatePerhapsTime::DateTime(CalendarDateTime::Utc(utc)) => self.utc(utc),
            DatePerhapsTime::DateTime(CalendarDateTime::WithTimezone { date_time, tzid }) => {
                Time::Wall(date_time, self.zone(&tzid))
            }
        }
    }

    /// A UTC time in the Calendar's zone if the file names one: the same
    /// instant, in the zone the user meant.
    fn utc(&self, utc: DateTime<Utc>) -> Time {
        let zone = self.calendar.unwrap_or(Tz::UTC);
        Time::Wall(utc.with_timezone(&zone).naive_local(), Some(zone))
    }

    /// When an Event takes place, a floating time pinned
    /// to the zone of the other end if only one end floats, otherwise to
    /// `pinned_to` (ADR 0007). A missing end follows the duration or RFC 5545's
    /// default, a day for an all-day Event and no length for a timed one.
    fn times(
        &self,
        start: DatePerhapsTime,
        end: Option<DatePerhapsTime>,
        duration: Option<TimeDelta>,
        pinned_to: Tz,
    ) -> ReadTimes {
        let given = end.is_some() || duration.is_some();
        let end = end.map(|end| self.time(end));
        match self.time(start) {
            Time::Date(start) => {
                let end = match end {
                    Some(Time::Date(end)) => end,
                    Some(Time::Wall(end, _)) => end.date(),
                    None => duration.map_or(start, |duration| start + duration),
                };
                let end_before_start = given && end <= start;
                let end = if end > start {
                    end
                } else {
                    start + TimeDelta::days(1)
                };
                ReadTimes {
                    times: EventTimes::AllDay { start, end },
                    zone_pinned: false,
                    all_floating: false,
                    end_before_start,
                }
            }
            Time::Wall(start, start_zone) => {
                let (end, end_zone) = match end {
                    Some(Time::Wall(end, zone)) => (end, zone),
                    Some(Time::Date(end)) => (end.and_time(NaiveTime::MIN), start_zone),
                    None => (start + duration.unwrap_or_default(), start_zone),
                };
                let zone_pinned = start_zone.is_none() || end_zone.is_none();
                let all_floating = start_zone.is_none() && end_zone.is_none();
                let start_zone = start_zone.or(end_zone).unwrap_or(pinned_to);
                let end_zone = end_zone.unwrap_or(start_zone);
                let end_before_start = instant(end, end_zone) < instant(start, start_zone);
                let (end, end_zone) = if end_before_start {
                    (start, start_zone)
                } else {
                    (end, end_zone)
                };
                let times = EventTimes::Timed {
                    start,
                    start_zone,
                    end,
                    end_zone,
                };
                ReadTimes {
                    times,
                    zone_pinned,
                    all_floating,
                    end_before_start,
                }
            }
        }
    }
}

/// The IANA time zone a `TZID` names: an IANA name, a path ending in one
/// (`/mozilla.org/20050126_1/Europe/Berlin`) or a Windows name as Outlook
/// writes it (`W. Europe Standard Time`).
pub(crate) fn iana_zone(name: &str) -> Option<Tz> {
    let name = unquoted(name);
    if let Ok(zone) = name.parse() {
        return Some(zone);
    }
    if let Some((_, iana)) = WINDOWS_ZONES.iter().find(|(windows, _)| *windows == name) {
        return iana.parse().ok();
    }
    name.match_indices('/')
        .find_map(|(index, _)| name[index + 1..].parse().ok())
}

/// Whether `time` is a date, not a time of day.
fn is_date(time: &DatePerhapsTime) -> bool {
    matches!(time, DatePerhapsTime::Date(_))
}

/// A parameter value without the quotes RFC 5545 allows around it.
pub(crate) fn unquoted(value: &str) -> &str {
    value.trim().trim_matches('"')
}

/// An RFC 5545 duration, such as `PT1H30M` or `P2D`.
fn duration(text: &str) -> Option<TimeDelta> {
    let parsed = iso8601::duration(text.trim()).ok()?;
    TimeDelta::from_std(parsed.into()).ok()
}

/// The tags whose presence makes a description HTML rather than plain text
/// that happens to hold a `<`.
const HTML_TAGS: &[&str] = &[
    "a",
    "b",
    "i",
    "u",
    "s",
    "p",
    "br",
    "hr",
    "em",
    "strong",
    "span",
    "div",
    "font",
    "ul",
    "ol",
    "li",
    "img",
    "html",
    "body",
    "script",
    "style",
    "table",
    "tr",
    "td",
    "th",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "code",
    "blockquote",
    "sub",
    "sup",
    "small",
    "big",
    "center",
];

/// Whether a description is HTML: whether it has an opening or closing tag
/// of [`HTML_TAGS`], such as `<br>`, `</p>` or `<a href=…>`.
pub(crate) fn looks_like_html(text: &str) -> bool {
    text.match_indices('<').any(|(index, _)| {
        let rest = &text[index + 1..];
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let name_end = rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let after = rest[name_end..].chars().next();
        HTML_TAGS.contains(&rest[..name_end].to_ascii_lowercase().as_str())
            && matches!(after, Some('>' | '/') | Some(' ' | '\t' | '\r' | '\n'))
    })
}

#[cfg(test)]
pub(crate) mod tests;
