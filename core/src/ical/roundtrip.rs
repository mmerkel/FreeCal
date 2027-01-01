//! The round-trip check: whether FreeCal would write a CalDAV resource back
//! as the server holds it. What the reader took from a fetched resource is
//! written in memory, and the two texts are compared. What is missing from the
//! second is a Round-Trip Loss (new term, glossary): a change of the Event
//! would remove it from the server.
//!
//! Both texts are parsed here into their components, properties, parameters
//! and values alone, with the `icalendar` library, so that a part the reader
//! leaves out without a rule is found. The reader and the writer are asked
//! only for what a text means: which Managed Field a property is, and what its
//! value is there.
//!
//! No loss is:
//! - another folding, line end, quoting or letter case of a name, or another
//!   order, but among several of one name, as in the canonical form of the
//!   Unimplemented Fields ([`crate::unimplemented`]);
//! - another text of a managed property that reads as the same Managed
//!   Field, such as a `TZID` under another name for the same zone;
//! - what the reader leaves out on purpose by the Property Rules
//!   ([`super::PROPERTIES`], which the tests' `DROPPED` lists), all of the
//!   calendar level among it, but for two parts: the `VTIMEZONE` of a `TZID`
//!   FreeCal doesn't know that the written Events still use, and a lost time
//!   zone ([`zone_lost`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use chrono::DateTime;
use icalendar::parser::Component as Parsed;

use super::read::{
    Zones, iana_zone, is, read_vcalendars, reads_as_excluded_dates, reads_as_time, unescaped,
    unquoted,
};
use super::write::write_and_read;
use super::{Field, ManagedField, PropertyRule, is_name};
use crate::ImportedEvent;
use crate::event::contents_of_uid;
use crate::unimplemented::{Component, Parameter, Property};

/// (new term, code only) The Round-Trip Losses of the CalDAV resource `text`,
/// of which the reader took `events`, all of the UID `uid`, with those of each
/// kind in the order of the text, Exceptions and others: the parts of it that
/// the writer wouldn't write back, each by its path, such as `VEVENT.X-A`,
/// `VEVENT.DTSTART;TZID` or `VEVENT.VALARM.ACTION`. The names are untrusted; no
/// value is in it, nor a name that isn't one ([`shown`]).
pub(crate) fn losses(text: &str, uid: &str, events: &[ImportedEvent]) -> BTreeSet<String> {
    compare(text, uid, events).unwrap_or_else(|| BTreeSet::from(["VEVENT".to_owned()]))
}

/// (new term, code only) [`losses`]; none where the writer refuses `events`, a
/// text doesn't read, or one has another number of `VEVENT`s than was read from
/// it, so that what would be written of it can't be told.
fn compare(text: &str, uid: &str, events: &[ImportedEvent]) -> Option<BTreeSet<String>> {
    // Any time does: what the writer stamps isn't compared.
    let now = DateTime::UNIX_EPOCH;
    let (written, read_back) = write_and_read(uid, &contents_of_uid(events), now).ok()?;
    let original = Resource::parsed(text)?;
    let written = Resource::parsed(&written)?;
    let read_back: Vec<ImportedEvent> =
        (read_back.events.into_iter().chain(read_back.exceptions)).collect();
    let mut written_vevents = BTreeMap::new();
    for pair @ (_, event) in written.paired(&read_back)? {
        (written_vevents.entry(event.recurrence_id.as_ref())).or_insert(pair);
    }
    let mut losses = Losses::default();
    for (vevent, event) in original.paired(events)? {
        match written_vevents.get(&event.recurrence_id.as_ref()) {
            Some(&(written, read_back)) => losses.of_vevent(vevent, event, written, read_back),
            None => losses.add("VEVENT".to_owned()),
        }
    }
    losses.of_zones(&original, &written);
    Some(losses.0)
}

/// (new term, code only) The parts of one iCalendar text the check compares.
struct Resource {
    vevents: Vec<Vevent>,
    /// The first `VTIMEZONE` of each `TZID` FreeCal doesn't know.
    unknown_zones: BTreeMap<String, Component>,
}

/// (new term, code only) A `VEVENT` of a [`Resource`].
struct Vevent {
    component: Component,
    /// The `TZID`s its properties give that FreeCal doesn't know, a zone its
    /// `VCALENDAR` locates being known.
    unknown_tzids: HashSet<String>,
}

impl Resource {
    fn parsed(text: &str) -> Option<Self> {
        read_vcalendars(text, |roots| {
            let mut vevents = Vec::new();
            let mut unknown_zones = BTreeMap::new();
            for root in &roots {
                let zones = Zones::of(root);
                for component in &root.components {
                    if is(&component.name, "VEVENT") {
                        let component = whole(component);
                        let unknown_tzids = (component.properties.iter())
                            .filter_map(tzid)
                            .filter(|tzid| zones.zone(tzid).is_none())
                            .collect();
                        vevents.push(Vevent {
                            component,
                            unknown_tzids,
                        });
                    } else if is(&component.name, "VTIMEZONE") {
                        let zone = whole(component);
                        let tzid = (zone.properties.iter())
                            .find(|property| property.name == "TZID")
                            .map(|tzid| unquoted(&unescaped(&tzid.value)).to_owned());
                        // None can use one without a `TZID`, an RFC violation.
                        if let Some(tzid) = tzid.filter(|tzid| iana_zone(tzid).is_none()) {
                            unknown_zones.entry(tzid).or_insert(zone);
                        }
                    }
                }
            }
            Self {
                vevents,
                unknown_zones,
            }
        })
    }

    /// Each `VEVENT` with the one of `events` the reader read from it: the
    /// reader keeps the order among those with a `RECURRENCE-ID` and among
    /// the others. None when they aren't as many.
    fn paired<'a>(
        &'a self,
        events: &'a [ImportedEvent],
    ) -> Option<Vec<(&'a Vevent, &'a ImportedEvent)>> {
        let (mut exceptions, mut others): (Vec<_>, Vec<_>) =
            (events.iter().rev()).partition(|event| event.recurrence_id.is_some());
        let pairs: Option<Vec<_>> = (self.vevents.iter())
            .map(|vevent| {
                let of_kind = match vevent.copies("RECURRENCE-ID").first() {
                    Some(_) => &mut exceptions,
                    None => &mut others,
                };
                Some((vevent, of_kind.pop()?))
            })
            .collect();
        pairs.filter(|_| exceptions.is_empty() && others.is_empty())
    }
}

impl Vevent {
    /// The properties named `name`, in the order of the text.
    fn copies(&self, name: &str) -> &[Property] {
        named(&self.component.properties, name)
    }
}

/// Those of `properties` named `name`, which are sorted by name, as
/// [`whole`] sorts them.
fn named<'a>(properties: &'a [Property], name: &str) -> &'a [Property] {
    let start = properties.partition_point(|has| has.name.as_str() < name);
    let end = properties.partition_point(|has| has.name.as_str() <= name);
    &properties[start..end]
}

/// The name `name` as a path shows it: one that isn't an iCalendar name can
/// be a piece of a value, such as the next line of a description folded
/// without its space, so it isn't shown.
fn shown(name: &str) -> &str {
    if is_name(name) {
        name
    } else {
        "(invalid name)"
    }
}

/// (new term, code only) The places of the parts of a text, by what they are
/// searched by, so that hostile text with many of one name takes no quadratic
/// time.
struct Places<K>(HashMap<K, Vec<usize>>);

impl<K: Eq + Hash> Places<K> {
    fn of(parts: impl Iterator<Item = K>) -> Self {
        let mut places: HashMap<K, Vec<usize>> = HashMap::new();
        for (at, part) in parts.enumerate() {
            places.entry(part).or_default().push(at);
        }
        Self(places)
    }

    /// The first place of `part` from `from` on.
    fn next(&self, part: &K, from: usize) -> Option<usize> {
        let places = self.0.get(part)?;
        places.get(places.partition_point(|at| *at < from)).copied()
    }
}

/// The component `parsed` with all it holds, what has a name that isn't one
/// too, in the order of the canonical form: names in upper case and sorted,
/// those of one name as they come.
fn whole(parsed: &Parsed<'_>) -> Component {
    let property = |parsed: &icalendar::parser::Property<'_>| {
        let mut parameters: Vec<Parameter> = (parsed.params.iter())
            .map(|parameter| Parameter {
                name: parameter.key.as_ref().to_ascii_uppercase(),
                // As one value, in which the quotes say nothing more.
                values: (parameter.val.iter())
                    .map(|value| value.as_ref().replace('"', ""))
                    .collect(),
            })
            .collect();
        parameters.sort_by(|a, b| a.name.cmp(&b.name));
        Property {
            name: parsed.name.as_ref().to_ascii_uppercase(),
            parameters,
            value: parsed.val.as_ref().to_owned(),
        }
    };
    let mut properties: Vec<Property> = parsed.properties.iter().map(property).collect();
    properties.sort_by(|a, b| a.name.cmp(&b.name));
    let mut components: Vec<Component> = parsed.components.iter().map(whole).collect();
    components.sort_by(|a, b| a.name.cmp(&b.name));
    Component {
        name: parsed.name.as_ref().to_ascii_uppercase(),
        properties,
        components,
    }
}

/// The `TZID` `property` gives, if any.
fn tzid(property: &Property) -> Option<String> {
    (property.parameters.iter())
        .find(|parameter| parameter.name == "TZID")
        .and_then(|parameter| parameter.values.first())
        .map(|tzid| unquoted(tzid).to_owned())
}

/// Every `TZID` the properties in `component` give, nested ones too.
fn used_tzids(component: &Component) -> HashSet<String> {
    let mut used: HashSet<String> = component.properties.iter().filter_map(tzid).collect();
    used.extend(component.components.iter().flat_map(used_tzids));
    used
}

/// The Managed Field the reader read `property` of a `VEVENT` into, which
/// gave `event`; none where it isn't one, or the reader kept it whole.
fn managed_field(property: &Property, event: &ImportedEvent) -> Option<ManagedField> {
    let field = match PropertyRule::of_event(&property.name)?.field? {
        Field::Read(field) => field,
        Field::KeptWith(_) => return None,
    };
    let read = match field {
        ManagedField::Rule => event.rule().is_some(),
        ManagedField::ExcludedDates => event.rule().is_some() && reads_as_excluded_dates(property),
        ManagedField::Uid
        | ManagedField::Times
        | ManagedField::RecurrenceId
        | ManagedField::Title
        | ManagedField::Location
        | ManagedField::Description => true,
    };
    read.then_some(field)
}

/// Whether `a` and `b` have the same `field`.
fn same(field: ManagedField, a: &ImportedEvent, b: &ImportedEvent) -> bool {
    match field {
        ManagedField::Uid => a.uid == b.uid,
        ManagedField::Times => a.times() == b.times(),
        ManagedField::Rule => a.rule().map(|rule| rule.text()) == b.rule().map(|rule| rule.text()),
        ManagedField::ExcludedDates => a.schedule.excluded_text() == b.schedule.excluded_text(),
        ManagedField::RecurrenceId => a.recurrence_id == b.recurrence_id,
        ManagedField::Title => a.title == b.title,
        ManagedField::Location => a.location == b.location,
        ManagedField::Description => {
            a.description == b.description && a.description_html == b.description_html
        }
    }
}

/// (new term, code only) Whether `property`, of the times of a `VEVENT` that
/// gives the `TZID`s `unknown_tzids` FreeCal doesn't know, loses its time zone,
/// written as `written`: it gives one FreeCal doesn't know, or one that isn't
/// written, as where the other end floats. The Event is then at another time
/// for other apps, whatever the Property Rules leave out. A date has no zone,
/// nor what is written as one.
fn zone_lost(
    property: &Property,
    unknown_tzids: &HashSet<String>,
    written: Option<&Property>,
) -> bool {
    let times = |property: &Property, utc: bool| {
        (property.value.split(','))
            .map(str::trim)
            .any(|value| value.contains(['T', 't']) && value.ends_with(['Z', 'z']) == utc)
    };
    if written.is_some_and(|written| !times(written, false) && !times(written, true)) {
        return false;
    }
    let tzid_of_a_wall_time = tzid(property).filter(|_| times(property, false));
    if tzid_of_a_wall_time
        .as_ref()
        .is_some_and(|tzid| unknown_tzids.contains(tzid))
    {
        return true;
    }
    let zoned = tzid_of_a_wall_time.is_some() || times(property, true);
    zoned && written.is_some_and(|written| times(written, false) && tzid(written).is_none())
}

/// (new term, code only) The Round-Trip Losses found so far, by path.
#[derive(Default)]
struct Losses(BTreeSet<String>);

impl Losses {
    fn add(&mut self, path: String) {
        self.0.insert(path);
    }

    /// Adds what of `vevent`, which reads as `event`, isn't in `written`,
    /// which reads as `read_back`.
    fn of_vevent(
        &mut self,
        vevent: &Vevent,
        event: &ImportedEvent,
        written: &Vevent,
        read_back: &ImportedEvent,
    ) {
        // Compared once for each Managed Field: an `EXDATE` can have thousands
        // of copies.
        let mut compared: Vec<(ManagedField, bool)> = Vec::new();
        let mut reads_the_same = |field| {
            let known = compared.iter().find(|(compared, _)| *compared == field);
            known.map(|(_, same)| *same).unwrap_or_else(|| {
                let same = same(field, event, read_back);
                compared.push((field, same));
                same
            })
        };
        let written_parameters: HashSet<(&str, &Parameter)> = (written.component.properties.iter())
            .flat_map(|property| {
                (property.parameters.iter()).map(|has| (property.name.as_str(), has))
            })
            .collect();
        let mut seen: HashSet<&str> = HashSet::new();
        // By name, those to find as they are, without what the rules leave out.
        let mut kept: BTreeMap<&str, Vec<Property>> = BTreeMap::new();
        for property in &vevent.component.properties {
            let name = property.name.as_str();
            let rule = PropertyRule::of_event(name);
            let another = !seen.insert(name);
            // A `DTSTART` or `RECURRENCE-ID` that doesn't read makes the
            // text unreadable, so this one is a `DTEND`.
            let unreadable = || {
                matches!(
                    rule.and_then(|rule| rule.field),
                    Some(Field::Read(
                        ManagedField::Times | ManagedField::RecurrenceId
                    ))
                ) && !reads_as_time(property)
            };
            if PropertyRule::never_in_event(name).is_some()
                || rule.is_some_and(|rule| rule.drops(&property.value) || rule.once && another)
                || unreadable()
            {
                continue;
            }
            match managed_field(property, event) {
                Some(field) if reads_the_same(field) => {
                    let first = written.copies(name).first();
                    let unknown_tzids = &vevent.unknown_tzids;
                    self.of_managed(property, unknown_tzids, &written_parameters, first);
                }
                _ => {
                    let mut property = property.clone();
                    (property.parameters)
                        .retain(|has| !PropertyRule::drops_from_whole(name, &has.name));
                    kept.entry(name).or_default().push(property);
                }
            }
        }
        for (name, kept) in kept {
            self.of_properties("VEVENT", &kept, written.copies(name));
        }
        let components = (vevent.component.components.iter())
            .filter(|component| PropertyRule::never_in_event(&component.name).is_none());
        self.of_components("VEVENT", components, &written.component.components);
    }

    /// Adds what of `property`, whose Managed Field is written, isn't: its
    /// parameters, which any copy may hold, so they are looked for in those of
    /// the whole `VEVENT`, `written_parameters`, by property name; and its time
    /// zone, by the first copy written, `written`.
    fn of_managed(
        &mut self,
        property: &Property,
        unknown_tzids: &HashSet<String>,
        written_parameters: &HashSet<(&str, &Parameter)>,
        written: Option<&Property>,
    ) {
        let name = &property.name;
        for parameter in &property.parameters {
            let dropped = PropertyRule::of_parameter(name, &parameter.name)
                .is_some_and(PropertyRule::drops_all);
            if !dropped && !written_parameters.contains(&(name.as_str(), parameter)) {
                self.add(format!("VEVENT.{name};{}", shown(&parameter.name)));
            }
        }
        if zone_lost(property, unknown_tzids, written) {
            self.add(match tzid(property) {
                Some(_) => format!("VEVENT.{name};TZID"),
                // A UTC time.
                None => format!("VEVENT.{name}"),
            });
        }
    }

    /// Adds what of `properties`, all of one name in the component at
    /// `path`, isn't in `written`, those of that name, in their order.
    fn of_properties(&mut self, path: &str, properties: &[Property], written: &[Property]) {
        let exact = Places::of(written.iter());
        let of_value = Places::of(written.iter().map(|property| property.value.as_str()));
        let mut from = 0;
        for property in properties {
            let name = shown(&property.name);
            let at = (exact.next(&property, from))
                .or_else(|| of_value.next(&property.value.as_str(), from));
            let Some(at) = at else {
                self.add(format!("{path}.{name}"));
                continue;
            };
            from = at + 1;
            let mut left: HashMap<&Parameter, usize> = HashMap::new();
            for parameter in &written[at].parameters {
                *left.entry(parameter).or_default() += 1;
            }
            for parameter in &property.parameters {
                match left.get_mut(parameter) {
                    Some(copies) if *copies > 0 => *copies -= 1,
                    _ => self.add(format!("{path}.{name};{}", shown(&parameter.name))),
                }
            }
        }
    }

    /// Adds what of `components`, in the component at `path`, isn't in
    /// `written`, in the order among those of one name: of as many, part by
    /// part, otherwise each that isn't there whole.
    fn of_components<'a>(
        &mut self,
        path: &str,
        components: impl Iterator<Item = &'a Component>,
        written: &[Component],
    ) {
        let mut by_name: BTreeMap<&str, Vec<&Component>> = BTreeMap::new();
        for component in components {
            by_name.entry(&component.name).or_default().push(component);
        }
        for (name, components) in by_name {
            let path = format!("{path}.{}", shown(name));
            let written: Vec<&Component> = (written.iter())
                .filter(|written| written.name == name)
                .collect();
            if components.len() == written.len() {
                for (component, written) in components.iter().zip(written) {
                    self.of_component(&path, component, written);
                }
                continue;
            }
            let places = Places::of(written.into_iter());
            let mut from = 0;
            for component in components {
                match places.next(&component, from) {
                    Some(at) => from = at + 1,
                    None => self.add(path.clone()),
                }
            }
        }
    }

    /// Adds what of `component`, at `path`, isn't in `written`. No Property
    /// Rule is for what is in it.
    fn of_component(&mut self, path: &str, component: &Component, written: &Component) {
        let names: BTreeSet<&str> = (component.properties.iter())
            .map(|property| property.name.as_str())
            .collect();
        for name in names {
            let written = named(&written.properties, name);
            self.of_properties(path, named(&component.properties, name), written);
        }
        self.of_components(path, component.components.iter(), &written.components);
    }

    /// Adds what of the `VTIMEZONE`s of `original` whose `TZID` FreeCal
    /// doesn't know isn't in `written`, where its Events use them.
    fn of_zones(&mut self, original: &Resource, written: &Resource) {
        let path = "VCALENDAR.VTIMEZONE";
        let used: HashSet<String> = (written.vevents.iter())
            .flat_map(|vevent| used_tzids(&vevent.component))
            .collect();
        for (tzid, zone) in &original.unknown_zones {
            if !used.contains(tzid) {
                continue;
            }
            match written.unknown_zones.get(tzid) {
                Some(written) => self.of_component(path, zone, written),
                None => self.add(path.to_owned()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::ical::read::tests::{STAMP, read};
    use crate::ical::read::{DROPPED, PinningZones, read_events};
    use crate::ical::server_texts::SERVER_TEXTS;
    use crate::unimplemented::UnimplementedFields;

    /// A text with one `VEVENT` of `lines`.
    fn vevent(lines: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nBEGIN:VEVENT\r\n{lines}\
         END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    /// What the reader takes from `text`, all of one UID.
    fn taken(text: &str) -> Vec<ImportedEvent> {
        let read = read(text);
        read.events.into_iter().chain(read.exceptions).collect()
    }

    /// The losses of `text`, of which the reader took `events`.
    fn losses_of(text: &str, events: &[ImportedEvent]) -> Vec<String> {
        (losses(text, &events[0].uid, events).into_iter()).collect()
    }

    /// The losses of `text` through the reader.
    fn lost(text: &str) -> Vec<String> {
        losses_of(text, &taken(text))
    }

    const START: &str = "DTSTART;TZID=Europe/Berlin:20261012T090000\r\n";
    const END: &str = "DTEND;TZID=Europe/Berlin:20261012T093000\r\n";

    /// A `VCALENDAR` with one `VEVENT` from nine to half past in Berlin with
    /// `lines` more.
    fn berlin(lines: &str) -> String {
        vevent(&format!("UID:a\r\n{STAMP}{START}{END}{lines}"))
    }

    #[test]
    fn the_server_texts_lose_nothing() {
        for text in SERVER_TEXTS {
            assert_eq!(lost(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn another_form_of_the_same_isnt_lost() {
        let many = "X-LONG:";
        let long = "0123456789".repeat(20);
        for lines in [
        // Folding, letter case, order, quoting.
        format!("{many}{}\r\n {}\r\n", &long[..50], &long[50..]),
        "x-b;x-two=2;X-ONE=1:b\r\nsummary;language=de:Standup\r\nX-A:a\r\n".to_owned(),
        "ATTENDEE;CN=\"Anna\";MEMBER=\"mailto:a@example.org\",\"mailto:b@example.org\":mailto:c@example.org\r\n"
            .to_owned(),
        // What the writer sets fresh.
        "LAST-MODIFIED:20200101T000000Z\r\n".to_owned(),
        // Another text of the same Managed Field.
        "SUMMARY:a\\Nb\\; c\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\n\
         EXDATE:20261019T070000Z\r\nEXDATE;TZID=Europe/Berlin:20261026T090000\r\n"
            .to_owned(),
        "SUMMARY:\r\nLOCATION:\r\n".to_owned(),
        // What the tree keeps whole.
        "RRULE:FREQ=SECONDLY;X=1\r\nEXDATE:20261019T070000Z\r\n".to_owned(),
        "BEGIN:VALARM\r\nTRIGGER:-PT1M\r\nACTION:DISPLAY\r\nEND:VALARM\r\n\
         BEGIN:VALARM\r\nACTION:AUDIO\r\nTRIGGER:-PT2M\r\nEND:VALARM\r\n"
            .to_owned(),
    ] {
        assert_eq!(lost(&berlin(&lines)), [""; 0], "{lines}");
        assert_eq!(
            lost(&berlin(&lines).replace("\r\n", "\n")),
            [""; 0],
            "{lines}"
        );
    }
        // A zone under another name, a mere spelling or one its VTIMEZONE
        // locates, the end as a duration, and a whole-day Event.
        for times in [
            "DTSTART;TZID=W. Europe Standard Time:20261012T090000\r\nDURATION:PT1H\r\n",
            "DTSTART;TZID=\"/mozilla.org/1/Europe/Berlin\":20261012T090000\r\n",
            "DTSTART;VALUE=DATE:20261012\r\nDTEND;VALUE=DATE:20261013\r\n",
            "DTSTART:20261012T090000\r\nDTEND:20261012T100000\r\n",
            "DTSTART:20261012T090000Z\r\nDTEND;TZID=Europe/Berlin:20261012T120000\r\n",
        ] {
            let text = vevent(&format!("UID:a\r\n{STAMP}{times}"));
            assert_eq!(lost(&text), [""; 0], "{times}");
        }
        let located = berlin("").replace("Europe/Berlin", "Mine").replace(
            "BEGIN:VEVENT",
            "BEGIN:VTIMEZONE\r\nTZID:Mine\r\nX-LIC-LOCATION:Europe/Berlin\r\nEND:VTIMEZONE\r\n\
         BEGIN:VEVENT",
        );
        assert_eq!(lost(&located), [""; 0]);
    }

    /// The reader as it would be if it left out the Unimplemented Field `name`
    /// without a rule.
    fn without(text: &str, name: &str) -> Vec<String> {
        let mut events = taken(text);
        for event in &mut events {
            let kept = event.unimplemented.fields().iter();
            let kept: Vec<_> = kept.filter(|field| field.name != name).cloned().collect();
            assert!(kept.len() < event.unimplemented.fields().len(), "{name}");
            event.unimplemented = UnimplementedFields::new(kept);
        }
        losses_of(text, &events)
    }

    #[test]
    fn a_part_the_reader_leaves_out_without_a_rule_is_lost_by_name() {
        let text = berlin(
            "X-A:secret\r\nSUMMARY;LANGUAGE=de:Secret\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:secret@example.org\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT1M\r\nEND:VALARM\r\n",
        );
        for (name, path) in [
            ("ical:X-A", "VEVENT.X-A"),
            ("ical:SUMMARY", "VEVENT.SUMMARY;LANGUAGE"),
            ("ical:ATTENDEE", "VEVENT.ATTENDEE"),
            ("ical:VALARM", "VEVENT.VALARM"),
        ] {
            assert_eq!(without(&text, name), [path]);
        }
    }

    #[test]
    fn a_changed_part_or_order_is_lost() {
        let text = berlin(
            "ATTENDEE;PARTSTAT=ACCEPTED;CN=A:mailto:a@example.org\r\nATTENDEE:mailto:b@example.org\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nX-A;X-B=1:1\r\nEND:VALARM\r\n",
        );
        // The reader's result of another text stands for one that misread this.
        for (from, to, path) in [
            (";PARTSTAT=ACCEPTED", "", "VEVENT.ATTENDEE;PARTSTAT"),
            (
                "PARTSTAT=ACCEPTED",
                "PARTSTAT=DECLINED",
                "VEVENT.ATTENDEE;PARTSTAT",
            ),
            ("a@example.org", "c@example.org", "VEVENT.ATTENDEE"),
            ("ACTION:DISPLAY", "ACTION:AUDIO", "VEVENT.VALARM.ACTION"),
            ("X-A;X-B=1:1", "X-A:1", "VEVENT.VALARM.X-A;X-B"),
        ] {
            assert!(text.contains(from));
            assert_eq!(losses_of(&text, &taken(&text.replace(from, to))), [path]);
        }
        let (a, b) = ("ATTENDEE:mailto:a\r\n", "ATTENDEE:mailto:b\r\n");
        let swapped = taken(&berlin(&format!("{b}{a}")));
        assert_eq!(
            losses_of(&berlin(&format!("{a}{b}")), &swapped),
            ["VEVENT.ATTENDEE"]
        );
        // An Event the reader left out.
        let exception = "BEGIN:VEVENT\r\nUID:a\r\nDTSTAMP:20261001T080000Z\r\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261019T090000\r\nDTSTART:20261019T100000Z\r\nEND:VEVENT\r\n";
        let recurring = berlin("RRULE:FREQ=WEEKLY;BYDAY=MO\r\n");
        let both = recurring.replace("END:VCALENDAR", &format!("{exception}END:VCALENDAR"));
        assert_eq!(lost(&both), [""; 0]);
        assert_eq!(losses_of(&both, &taken(&recurring)), ["VEVENT"]);
    }

    #[test]
    fn what_the_rules_leave_out_isnt_lost() {
        // Each path with lines of an Event that has it, or calendar lines.
        let in_event = [
            "DTSTAMP:20200101T000000Z\r\nLAST-MODIFIED:20200101T000000Z\r\nLAST-MODIFIED:20200102T000000Z\r\n",
            "SUMMARY;X-A=1:a\r\nSUMMARY;X-B=1:b\r\nCLASS:PUBLIC\r\nCLASS:PRIVATE\r\n",
            "DURATION;X-A=1:PT1H\r\n",
            "VTIMEZONE:a\r\nBEGIN:VTIMEZONE\r\nTZID:a\r\nEND:VTIMEZONE\r\n",
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n",
            "ATTENDEE;SCHEDULE-STATUS=1.1:mailto:a\r\nORGANIZER;SCHEDULE-STATUS=1.1:mailto:b\r\n",
        ];
        for lines in in_event {
            assert_eq!(lost(&berlin(lines)), [""; 0], "{lines}");
        }
        let unreadable = vevent(&format!(
            "UID:a\r\n{STAMP}{START}DTEND;X-A=1;TZID=Nowhere:soon\r\n"
        ));
        assert_eq!(lost(&unreadable), [""; 0]);
        let calendar_level = "METHOD:PUBLISH\r\nCALSCALE:GREGORIAN\r\nX-WR-CALNAME:Work\r\n\
         BEGIN:VTODO\r\nUID:b\r\nEND:VTODO\r\n\
         BEGIN:VTIMEZONE\r\nTZID:Unused\r\nEND:VTIMEZONE\r\n\
         BEGIN:VTIMEZONE\r\nEND:VTIMEZONE\r\n";
        for lines in [calendar_level, "CALSCALE:JULIAN\r\n"] {
            let text = berlin("").replace("BEGIN:VEVENT", &format!("{lines}BEGIN:VEVENT"));
            assert_eq!(lost(&text), [""; 0], "{lines}");
        }
        // The rules the check goes by are those DROPPED lists.
        let dropped: BTreeSet<&str> = DROPPED.iter().map(|(path, _)| *path).collect();
        for path in [
            "VEVENT.DTSTAMP",
            "VEVENT.SUMMARY",
            "VEVENT.CLASS",
            "VEVENT.DURATION",
            "VEVENT.DTEND",
            "VEVENT.VTIMEZONE",
            "VEVENT.VCALENDAR",
            "VEVENT.ATTENDEE;SCHEDULE-STATUS",
            "VCALENDAR",
        ] {
            assert!(dropped.contains(path), "{path}");
        }
    }

    #[test]
    fn a_lost_time_zone_is_lost() {
        let unknown =
            "BEGIN:VTIMEZONE\r\nTZID:Nowhere\r\nX-LIC-LOCATION:Nowhere\r\nEND:VTIMEZONE\r\n";
        for (times, paths) in [
            (
                "DTSTART;TZID=Nowhere:20261012T090000\r\nDTEND;TZID=Nowhere:20261012T100000\r\n",
                &["VEVENT.DTEND;TZID", "VEVENT.DTSTART;TZID"][..],
            ),
            (
                "DTSTART;TZID=Nowhere:20261012T090000\r\nDURATION:PT1H\r\n",
                &["VEVENT.DTSTART;TZID"],
            ),
            // One time floats.
            (
                "DTSTART;TZID=Europe/Berlin:20261012T090000\r\nDTEND:20261012T100000\r\n",
                &["VEVENT.DTSTART;TZID"],
            ),
            (
                "DTSTART:20261012T090000\r\nDTEND;TZID=Europe/Berlin:20261012T100000\r\n",
                &["VEVENT.DTEND;TZID"],
            ),
            (
                "DTSTART:20261012T090000\r\nDTEND:20261012T100000Z\r\n",
                &["VEVENT.DTEND"],
            ),
            // A date has none to lose, nor what is written as one.
            ("DTSTART;VALUE=DATE;TZID=Nowhere:20261012\r\n", &[]),
            (
                "DTSTART;VALUE=DATE:20261012\r\nRRULE:FREQ=DAILY\r\n\
                 EXDATE;TZID=Nowhere:20261013T000000\r\n",
                &[],
            ),
        ] {
            let text = vevent(&format!("UID:a\r\n{STAMP}{times}"));
            assert_eq!(lost(&text), paths, "{times}");
            let defined = text.replace("BEGIN:VEVENT", &format!("{unknown}BEGIN:VEVENT"));
            assert_eq!(lost(&defined), paths, "{times}");
        }
    }

    #[test]
    fn the_vtimezone_of_an_unknown_tzid_an_event_keeps_is_compared() {
        let zone = "BEGIN:VTIMEZONE\r\nTZID:Nowhere\r\nX-A:1\r\nBEGIN:STANDARD\r\n\
         DTSTART:19700101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\n\
         END:VTIMEZONE\r\n";
        let text = berlin("X-WHEN;TZID=Nowhere:20261012T090000\r\n")
            .replace("BEGIN:VEVENT", &format!("{zone}BEGIN:VEVENT"));
        assert_eq!(lost(&text), [""; 0]);
        assert_eq!(without(&text, "ical:VTIMEZONE"), ["VCALENDAR.VTIMEZONE"]);
        assert_eq!(
            losses_of(&text, &taken(&text.replace("X-A:1", "X-A:2"))),
            ["VCALENDAR.VTIMEZONE.X-A"]
        );
        // A `TZID` is a text in a `VTIMEZONE`, escaped, and not in a property.
        let text = text
            .replace("TZID:Nowhere", "TZID:No\\, where")
            .replace("TZID=Nowhere", "TZID=\"No, where\"");
        assert_eq!(lost(&text), [""; 0]);
    }

    #[test]
    fn a_name_that_isnt_one_is_lost() {
        assert_eq!(
            lost(&berlin("X_A:1\r\nX-B;X_C=1:1\r\nSUMMARY;X_D=1:a\r\n")),
            [
                "VEVENT.(invalid name)",
                "VEVENT.SUMMARY;(invalid name)",
                "VEVENT.X-B;(invalid name)"
            ]
        );
        assert_eq!(
            lost(&berlin(
                "BEGIN:VALARM\r\nX_A:1\r\nEND:VALARM\r\nBEGIN:X_B\r\nX-A:1\r\nEND:X_B\r\n"
            )),
            ["VEVENT.(invalid name)", "VEVENT.VALARM.(invalid name)"]
        );
    }

    /// The parser takes the second line of a description, folded without its
    /// space, as a property named by the whole line.
    #[test]
    fn a_piece_of_a_value_taken_for_a_name_isnt_shown() {
        assert_eq!(
            lost(&berlin("DESCRIPTION:With\r\nMüller,Anna\r\n")),
            ["VEVENT.(invalid name)"]
        );
    }

    /// Each of these took minutes in a debug build when the check compared
    /// every copy with every other, or built a `VTIMEZONE` for each name of a
    /// zone.
    #[test]
    fn many_parts_of_one_name_take_no_quadratic_time() {
        let many = |line: &dyn Fn(usize) -> String| (0..5_000).map(line).collect::<String>();
        let day = |n: usize| {
            let first = chrono::NaiveDate::from_ymd_opt(2026, 10, 13).unwrap();
            (first + chrono::Days::new(n as u64)).format("%Y%m%d")
        };
        let excluded = many(&|n| format!("EXDATE;TZID=Europe/Berlin:{}T090000\r\n", day(n)));
        let zones = many(&|n| format!("X-A;TZID=/{n}/Europe/Berlin:00010101T000000\r\n"));
        let parameters = format!("X-A{}:1\r\n", many(&|_| ";P=1".to_owned()));
        let started = std::time::Instant::now();
        for lines in [format!("RRULE:FREQ=DAILY\r\n{excluded}"), zones, parameters] {
            assert_eq!(lost(&berlin(&lines)), [""; 0]);
        }
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(20), "{took:?}");
    }

    #[test]
    fn an_older_revision_beside_the_latest_is_lost_where_it_differs() {
        let older = "BEGIN:VEVENT\r\nUID:a\r\nDTSTAMP:20261001T080000Z\r\nSEQUENCE:1\r\n";
        let text = berlin("SEQUENCE:2\r\nSUMMARY:New\r\n").replace(
            "END:VCALENDAR",
            &format!("{older}{START}{END}SUMMARY:Old\r\nEND:VEVENT\r\nEND:VCALENDAR"),
        );
        assert_eq!(lost(&text), ["VEVENT.SEQUENCE", "VEVENT.SUMMARY"]);
    }

    #[test]
    fn a_pinned_events_floating_times_are_written_as_they_came() {
        let text = vevent(&format!(
            "UID:a\r\n{STAMP}DTSTART:20261012T090000\r\nDTEND:20261012T100000\r\n\
         RRULE:FREQ=DAILY;UNTIL=20261020T090000\r\nEXDATE:20261013T090000\r\n"
        ));
        let pinning = PinningZones::to(chrono_tz::Europe::Berlin);
        let read = read_events("a", text.as_bytes(), &pinning).unwrap();
        assert_eq!(losses_of(&text, &read.events), [""; 0]);
    }
}
