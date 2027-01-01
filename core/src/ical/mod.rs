//! iCalendar text: the reader and the writer of one CalDAV resource
//! (ADR 0017), and the round-trip check, which compares the two.

pub(crate) mod read;
pub(crate) mod roundtrip;
#[cfg(test)]
pub(crate) mod server_texts;
mod windows_zones;
pub(crate) mod write;

use std::collections::HashSet;

use chrono::NaiveDateTime;

use crate::unimplemented::{Component, Parameter, UnimplementedField, UnimplementedValue};

/// A field FreeCal manages, as the reader reads it from a property (a
/// Managed Field). The names are those of [`crate::event::EventFields`],
/// with the UID, which names the Event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManagedField {
    Uid,
    /// The start and end with their time zones.
    Times,
    Rule,
    ExcludedDates,
    RecurrenceId,
    Title,
    Location,
    Description,
}

/// What a [`PropertyRule`] says of a Managed Field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    /// The reader reads the property into the Managed Field.
    Read(ManagedField),
    /// The tree keeps it, and the Event Comparison takes it with the
    /// Managed Field. An edit that changes the Managed Field drops it, but
    /// for a component (`event/carry`).
    KeptWith(ManagedField),
}

/// What the reader leaves out on purpose, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dropped {
    pub(crate) why: &'static str,
    /// The only value left out on purpose, in any case; every value if
    /// none.
    pub(crate) value: Option<&'static str>,
}

/// What FreeCal does with a property, parameter or component of one name
/// where it is (a Property Rule). What of a `VEVENT` has no rule goes to
/// the Unimplemented Fields whole, and the writer writes it back; what of
/// the calendar level has none is left out (`VCALENDAR`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PropertyRule {
    /// Where: `COMPONENT.PROPERTY` or `COMPONENT.PROPERTY;PARAMETER`, a
    /// component as `VCALENDAR.COMPONENT` or `VEVENT.COMPONENT`, all else
    /// at the calendar level as `VCALENDAR`, or `*` for a component outside
    /// every `VCALENDAR`.
    pub(crate) path: &'static str,
    /// Whether the rule is for a component, not a property or parameter:
    /// a property and a component can share a name.
    pub(crate) component: bool,
    /// Its Managed Field, if any.
    pub(crate) field: Option<Field>,
    /// The writer writes it itself, fresh or from a Managed Field, and
    /// leaves out an Unimplemented Field that would give it again.
    pub(crate) set_by_writer: bool,
    /// RFC 5545 allows it once in its component: the reader leaves out
    /// every copy after the first, and the writer writes no second one.
    pub(crate) once: bool,
    /// The reader can leave this managed property whole in the tree, as a
    /// value form FreeCal doesn't model (a rule it can't expand, with its
    /// excluded dates). The reader leaves out a copy of any other managed
    /// property that doesn't read ([`UNREADABLE_RULE`]), and the writer any
    /// Unimplemented Field that holds one whole.
    pub(crate) kept_whole: bool,
    pub(crate) dropped: Option<Dropped>,
}

impl PropertyRule {
    /// The rule of `path`, if it has one.
    pub(crate) fn of(path: &str) -> Option<&'static PropertyRule> {
        PROPERTIES.iter().find(|rule| rule.path == path)
    }

    /// The rule of the property `name` of a `VEVENT`.
    pub(crate) fn of_event(name: &str) -> Option<&'static PropertyRule> {
        Self::of(&format!("VEVENT.{name}"))
    }

    /// The rule of the parameter `parameter` of the property `name` of a
    /// `VEVENT`.
    pub(crate) fn of_parameter(name: &str, parameter: &str) -> Option<&'static PropertyRule> {
        Self::of(&format!("VEVENT.{name};{parameter}"))
    }

    /// Whether the reader leaves the parameter `parameter` out of the property
    /// `name` of a `VEVENT` also where it keeps the property whole. A time's
    /// parameters stay there, as its value means nothing without them.
    pub(crate) fn drops_from_whole(name: &str, parameter: &str) -> bool {
        Self::of_parameter(name, parameter)
            .is_some_and(|rule| rule.drops_all() && !rule.set_by_writer)
    }

    /// The rule of the property `name` at the calendar level.
    pub(crate) fn of_calendar_property(name: &str) -> Option<&'static PropertyRule> {
        Self::of(&format!("VCALENDAR.{name}")).filter(|rule| !rule.component)
    }

    /// The rule of the component `name` at the calendar level, in any case.
    pub(crate) fn of_calendar_component(name: &str) -> Option<&'static PropertyRule> {
        let name = name.to_ascii_uppercase();
        Self::of(&format!("VCALENDAR.{name}")).filter(|rule| rule.component)
    }

    /// The rule of `name`, in any case, if it names a component that the
    /// reader leaves out of a `VEVENT`. It leaves out a property of that
    /// name too, as in the tree it would read as the component.
    pub(crate) fn never_in_event(name: &str) -> Option<&'static PropertyRule> {
        Self::of_event(&name.to_ascii_uppercase()).filter(|rule| rule.component)
    }

    /// The rule of the Unimplemented Field named `name` without its prefix,
    /// in any case: what the reader keeps of a `VEVENT`, or a `VTIMEZONE`,
    /// which it keeps from the calendar level.
    pub(crate) fn of_unimplemented_field(name: &str) -> Option<&'static PropertyRule> {
        let name = name.to_ascii_uppercase();
        match name.as_str() {
            "VTIMEZONE" => Self::of_calendar_component(&name),
            _ => Self::of_event(&name),
        }
    }

    /// The name of what the rule is for, its path without the component.
    pub(crate) fn name(&self) -> &'static str {
        let path = self.path;
        path.rsplit_once('.').map_or(path, |(_, name)| name)
    }

    /// Whether the reader reads it into a Managed Field and never leaves it
    /// whole in the tree.
    pub(crate) fn never_whole(&self) -> bool {
        matches!(self.field, Some(Field::Read(_))) && !self.kept_whole
    }

    /// Whether the reader leaves out every value of this name.
    pub(crate) fn drops_all(&self) -> bool {
        self.dropped.is_some_and(|dropped| dropped.value.is_none())
    }

    /// Whether the reader leaves out `value` of this name.
    pub(crate) fn drops(&self, value: &str) -> bool {
        self.dropped.is_some_and(|dropped| {
            dropped
                .value
                .is_none_or(|only| only.eq_ignore_ascii_case(value))
        })
    }
}

/// What each column of a rule is unless the row says otherwise: a property
/// with no Managed Field, which the reader keeps, if it is one of a
/// `VEVENT`, and the writer doesn't set.
const ROW: PropertyRule = PropertyRule {
    path: "",
    component: false,
    field: None,
    set_by_writer: false,
    once: false,
    kept_whole: false,
    dropped: None,
};

/// Why the reader leaves out a second copy of a property RFC 5545 allows
/// once in its component.
pub(crate) const ONCE_RULE: &str = "a second copy: RFC 5545 allows it once in its component";

/// Why the reader leaves out a managed property it can't read, but for
/// those it keeps whole ([`PropertyRule::kept_whole`]).
pub(crate) const UNREADABLE_RULE: &str =
    "one that doesn't read, which breaks RFC 5545's value form; the Event keeps what it read";

const fn dropped(why: &'static str) -> Option<Dropped> {
    Some(Dropped { why, value: None })
}

/// What the writer sets fresh, and the reader leaves out therefore.
const fn fresh(path: &'static str) -> PropertyRule {
    PropertyRule {
        path,
        set_by_writer: true,
        once: true,
        dropped: dropped("the writer sets it fresh"),
        ..ROW
    }
}

/// A property the reader reads into `field`, which RFC 5545 allows once.
const fn managed(path: &'static str, field: ManagedField) -> PropertyRule {
    PropertyRule {
        path,
        field: Some(Field::Read(field)),
        once: true,
        ..ROW
    }
}

/// A property FreeCal doesn't manage that RFC 5545 allows once in its
/// component: the tree keeps its first copy.
const fn once(path: &'static str) -> PropertyRule {
    PropertyRule {
        path,
        once: true,
        ..ROW
    }
}

/// A parameter of a time, which the managed time holds: the reader reads
/// it into it, and the writer writes it from it, never from the tree.
const fn time_parameter(path: &'static str) -> PropertyRule {
    PropertyRule {
        path,
        set_by_writer: true,
        dropped: dropped(TIME_RULE),
        ..ROW
    }
}

/// (new term, code only) A parameter a server manages itself, so that a
/// write it stored as sent reads back as sent (ADR 0017).
const fn server_parameter(path: &'static str) -> PropertyRule {
    PropertyRule {
        path,
        dropped: dropped("the server sets it itself, when it delivers an invitation (RFC 6638)"),
        ..ROW
    }
}

/// Why the reader leaves out the parameters of a time.
const TIME_RULE: &str = "the managed time holds its zone and whether it is a date; a TZID \
     FreeCal doesn't know reads as floating and is pinned (ADR 0007)";

/// A `VCALENDAR` or `VTIMEZONE` in a `VEVENT`, where it has no place: in the
/// tree, its name stands for the one outside the `VEVENT`s.
const fn calendar_level_only(path: &'static str) -> PropertyRule {
    PropertyRule {
        path,
        component: true,
        dropped: dropped("RFC 5545 allows the component only outside a VEVENT"),
        ..ROW
    }
}

/// The Property Rules, one per path. The reader, the writer and the Event
/// Comparison read them, and match on no name for what they say.
pub(crate) const PROPERTIES: &[PropertyRule] = &[
    PropertyRule {
        path: "*",
        component: true,
        dropped: dropped("a component outside every VCALENDAR, which holds no Event"),
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR",
        component: true,
        dropped: dropped(
            "the calendar level describes the calendar the text came from, not its Events; \
             the reader returns the names of what it left out there",
        ),
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR.VERSION",
        set_by_writer: true,
        dropped: dropped("the writer sets it"),
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR.PRODID",
        set_by_writer: true,
        dropped: dropped("the writer sets it"),
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR.METHOD",
        dropped: dropped(
            "how a text was sent, not what its Events are; RFC 4791 forbids it in a \
             CalDAV resource",
        ),
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR.CALSCALE",
        dropped: Some(Dropped {
            why: "GREGORIAN is the default, which a text without CALSCALE has too; \
                  any other is an RFC violation",
            value: Some("GREGORIAN"),
        }),
        once: true,
        ..ROW
    },
    PropertyRule {
        path: "VCALENDAR.VTIMEZONE",
        component: true,
        // A kept `VTIMEZONE` gives the times' zones.
        field: Some(Field::KeptWith(ManagedField::Times)),
        set_by_writer: true,
        dropped: dropped(
            "time zone definitions: the writer writes those its times need; one whose \
             TZID FreeCal doesn't know is kept on each Event whose tree uses it",
        ),
        ..ROW
    },
    calendar_level_only("VEVENT.VCALENDAR"),
    calendar_level_only("VEVENT.VTIMEZONE"),
    managed("VEVENT.UID", ManagedField::Uid),
    managed("VEVENT.DTSTART", ManagedField::Times),
    managed("VEVENT.DTEND", ManagedField::Times),
    PropertyRule {
        set_by_writer: true,
        dropped: dropped(
            "read as the end, which the writer writes as DTEND; its parameters, \
             a second one, one FreeCal can't read and one beside a DTEND are left out",
        ),
        ..managed("VEVENT.DURATION", ManagedField::Times)
    },
    // A rule FreeCal can't expand stays whole in the tree with its
    // excluded dates.
    PropertyRule {
        kept_whole: true,
        ..managed("VEVENT.RRULE", ManagedField::Rule)
    },
    PropertyRule {
        once: false,
        kept_whole: true,
        ..managed("VEVENT.EXDATE", ManagedField::ExcludedDates)
    },
    managed("VEVENT.RECURRENCE-ID", ManagedField::RecurrenceId),
    managed("VEVENT.SUMMARY", ManagedField::Title),
    managed("VEVENT.LOCATION", ManagedField::Location),
    managed("VEVENT.DESCRIPTION", ManagedField::Description),
    // The description as HTML, which Outlook and Thunderbird show in its
    // place.
    PropertyRule {
        path: "VEVENT.X-ALT-DESC",
        field: Some(Field::KeptWith(ManagedField::Description)),
        ..ROW
    },
    once("VEVENT.CLASS"),
    once("VEVENT.CREATED"),
    once("VEVENT.GEO"),
    once("VEVENT.ORGANIZER"),
    once("VEVENT.PRIORITY"),
    once("VEVENT.SEQUENCE"),
    once("VEVENT.STATUS"),
    once("VEVENT.TRANSP"),
    once("VEVENT.URL"),
    fresh("VEVENT.DTSTAMP"),
    fresh("VEVENT.LAST-MODIFIED"),
    time_parameter("VEVENT.DTSTART;TZID"),
    time_parameter("VEVENT.DTSTART;VALUE"),
    time_parameter("VEVENT.DTEND;TZID"),
    time_parameter("VEVENT.DTEND;VALUE"),
    time_parameter("VEVENT.RECURRENCE-ID;TZID"),
    time_parameter("VEVENT.RECURRENCE-ID;VALUE"),
    time_parameter("VEVENT.EXDATE;TZID"),
    time_parameter("VEVENT.EXDATE;VALUE"),
    server_parameter("VEVENT.ATTENDEE;SCHEDULE-STATUS"),
    server_parameter("VEVENT.ORGANIZER;SCHEDULE-STATUS"),
];

/// Whether `c` is a control character no content line holds, and no
/// managed text either: any but a tab and the line ends. The reader leaves
/// them out of a text, an edit out of what it brings
/// ([`without_stray_controls`]), and the Store Check finds any stored.
pub(crate) fn stray_control(c: char) -> bool {
    c.is_control() && !matches!(c, '\t' | '\r' | '\n')
}

/// `text` without the control characters [`stray_control`] names.
pub(crate) fn without_stray_controls(text: &str) -> String {
    text.chars().filter(|&c| !stray_control(c)).collect()
}

/// `text`, a title, Location or description, in the form the reader makes
/// of one, an edit stores and the writer writes: without the control
/// characters [`stray_control`] names, and with each line break a line feed,
/// as a TEXT value holds it (RFC 5545, 3.3.11), so that no text can end its
/// content line.
pub(crate) fn managed_text(text: &str) -> String {
    without_stray_controls(&text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Whether `name` can name a property, parameter or component: an
/// iCalendar name of letters, digits and dashes.
pub(crate) fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The `TZID` of the time zone the Unimplemented Field `field` holds, where
/// it is a `VTIMEZONE` with one, unescaped and unquoted, as the properties
/// that use it give it.
pub(crate) fn tzid_of_kept_zone(field: &UnimplementedField) -> Option<String> {
    let UnimplementedValue::Component(zone) = &field.value else {
        return None;
    };
    (zone.name.eq_ignore_ascii_case("VTIMEZONE"))
        .then(|| {
            (zone.properties.iter())
                .find(|property| property.name.eq_ignore_ascii_case("TZID"))
                .map(|property| read::unquoted(&read::unescaped(&property.value)).to_owned())
        })
        .flatten()
}

/// Each `TZID` a property of `fields` gives, nested ones too, unquoted,
/// with the wall times of that property's value FreeCal can read.
pub(crate) fn tree_tzids<'a>(
    fields: impl IntoIterator<Item = &'a UnimplementedField>,
) -> Vec<(String, Vec<NaiveDateTime>)> {
    let mut properties: Vec<(&[Parameter], &str)> = Vec::new();
    let mut components: Vec<&Component> = Vec::new();
    for field in fields {
        match &field.value {
            UnimplementedValue::Property { parameters, value } => {
                properties.push((parameters, value))
            }
            UnimplementedValue::Parameters(_) => {}
            UnimplementedValue::Component(component) => components.push(component),
        }
    }
    while let Some(component) = components.pop() {
        let p = component.properties.iter();
        properties.extend(p.map(|p| (p.parameters.as_slice(), p.value.as_str())));
        components.extend(&component.components);
    }
    let mut tzids = Vec::new();
    for (parameters, value) in properties {
        let mut named = parameters
            .iter()
            .filter(|p| p.name.eq_ignore_ascii_case("TZID"))
            .flat_map(|p| &p.values)
            .peekable();
        if named.peek().is_none() {
            continue;
        }
        let times: Vec<NaiveDateTime> = value
            .split(',')
            .filter_map(|time| wall_time(time.trim()))
            .collect();
        for tzid in named {
            tzids.push((read::unquoted(tzid).to_owned(), times.clone()));
        }
    }
    tzids
}

/// (new term, code only) Each `TZID` of [`tree_tzids`], once.
pub(crate) fn used_tzids<'a>(
    fields: impl IntoIterator<Item = &'a UnimplementedField>,
) -> HashSet<String> {
    (tree_tzids(fields).into_iter())
        .map(|(tzid, _)| tzid)
        .collect()
}

/// The wall time `text` names as iCalendar writes one, without a zone or `Z`.
pub(crate) fn wall_time(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%S").ok()
}
