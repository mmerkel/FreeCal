//! The Unimplemented Fields of one Entry Version (ADR 0017): a tree, stored
//! through serde in its canonical form.
//!
//! An Unimplemented Field's name starts with the prefix of the format that
//! understands it: `ical:` for everything read from iCalendar text
//! ([`ICAL`]); `caldav:` ([`CALDAV`]) is reserved and holds nothing yet.
//! Neutral names come with Google's reader (ticket 210). Each Provider holds
//! the prefixes [`prefixes`] names; an Event added to a Calendar keeps only
//! those of its Provider ([`UnimplementedFields::held_by`]).
//!
//! An Unimplemented Field holds an iCalendar property whole, the parameters
//! FreeCal doesn't know of a managed property without its value, or a
//! component whole, with its own properties and components. Values are kept
//! as written, escapes and all (`a\,b,c` is not `a,b,c`), whatever the case
//! of their names.
//!
//! **Canonical form.** Two trees are equal exactly when their serialised
//! forms ([`UnimplementedFields::canonical`]) are. Every tree is canonical
//! from its making ([`UnimplementedFields::new`], deserialising too):
//! - names of Unimplemented Fields, properties, parameters and components
//!   are in upper case after the prefix, as iCalendar's names don't depend
//!   on case;
//! - a parameter's values are unquoted and kept in their order;
//! - order doesn't carry meaning between different names, so Unimplemented
//!   Fields, properties, parameters and components are sorted by name;
//! - order does carry meaning among several of one name (two `VALARM`s, two
//!   `ATTENDEE`s), so those keep the order they were read in.
//!
//! Folding and line endings are gone before the tree is made: the reader
//! builds it from unfolded content lines.
//!
//! The tree is untrusted content read from a server or a file (spec:
//! "Untrusted content"): it is never shown and never crosses the core
//! interface.

use serde::{Deserialize, Serialize};

use crate::Provider;

/// The prefix of what is read from iCalendar text.
pub(crate) const ICAL: &str = "ical:";

/// The prefix of what only CalDAV holds; assigned to nothing yet.
#[allow(dead_code, reason = "reserved by ADR 0017; nothing holds it yet")]
pub(crate) const CALDAV: &str = "caldav:";

/// The prefixes of the Unimplemented Fields Calendars of `provider` hold.
fn prefixes(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Local => &[ICAL],
        Provider::CalDav => &[ICAL, CALDAV],
    }
}

/// The Unimplemented Fields of one Entry Version, in canonical form.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "Vec<UnimplementedField>")]
pub(crate) struct UnimplementedFields {
    fields: Vec<UnimplementedField>,
}

/// One node at the top of the tree of [`UnimplementedFields`]; those below
/// it are each a [`Property`] or a [`Component`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UnimplementedField {
    /// With its format's prefix, such as `ical:X-MOZ-GENERATION`.
    pub(crate) name: String,
    pub(crate) value: UnimplementedValue,
}

impl UnimplementedField {
    /// (new term, code only) The name iCalendar gives it; none for one of
    /// another format.
    pub(crate) fn ical_name(&self) -> Option<&str> {
        self.name.strip_prefix(ICAL)
    }
}

/// What an [`UnimplementedField`] holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum UnimplementedValue {
    /// A property whole: one FreeCal doesn't manage, or one of a managed
    /// property that the reader can't represent exactly.
    Property {
        parameters: Vec<Parameter>,
        value: String,
    },
    /// The parameters FreeCal doesn't know of a managed property, without
    /// its value, which the Managed Field holds.
    Parameters(Vec<Parameter>),
    /// A component whole, such as an alarm, named as its Unimplemented Field
    /// is without the format's prefix. The name is held twice, so that the
    /// reader and the writer pass the component as it is rather than copying
    /// its parts; the canonical form, which every tree gets as it is made or
    /// read, keeps the two equal, rather than the type.
    Component(Component),
}

/// An iCalendar property inside a component of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Property {
    pub(crate) name: String,
    pub(crate) parameters: Vec<Parameter>,
    pub(crate) value: String,
}

/// An iCalendar component inside a component of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Component {
    pub(crate) name: String,
    pub(crate) properties: Vec<Property>,
    pub(crate) components: Vec<Component>,
}

/// An iCalendar parameter, with its values unquoted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Parameter {
    pub(crate) name: String,
    pub(crate) values: Vec<String>,
}

impl UnimplementedFields {
    /// The tree of `fields`, in canonical form.
    pub(crate) fn new(fields: Vec<UnimplementedField>) -> Self {
        let mut fields: Vec<UnimplementedField> = fields
            .into_iter()
            .map(UnimplementedField::canonical)
            .collect();
        fields.sort_by(|a, b| a.name.cmp(&b.name));
        Self { fields }
    }

    pub(crate) fn fields(&self) -> &[UnimplementedField] {
        &self.fields
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// (new term) What of this a Calendar of `provider` holds, as an Event is added to
    /// one (spec, "Moves across Accounts"): the Unimplemented Fields
    /// with a prefix of its own ([`prefixes`]) and the neutral ones, which
    /// have none.
    pub(crate) fn held_by(&self, provider: Provider) -> Self {
        let held = |field: &&UnimplementedField| {
            let prefixes = prefixes(provider);
            !field.name.contains(':')
                || prefixes.iter().any(|prefix| field.name.starts_with(prefix))
        };
        Self::new(self.fields.iter().filter(held).cloned().collect())
    }

    /// Adds `field`, after any of the same name.
    pub(crate) fn push(&mut self, field: UnimplementedField) {
        let field = field.canonical();
        let at = self
            .fields
            .partition_point(|known| known.name <= field.name);
        self.fields.insert(at, field);
    }

    /// The serialised form, which the Local Store holds; equal for two
    /// trees exactly when they are equal.
    pub(crate) fn canonical(&self) -> String {
        serde_json::to_string(self).expect("a tree of strings serialises")
    }
}

impl From<Vec<UnimplementedField>> for UnimplementedFields {
    fn from(fields: Vec<UnimplementedField>) -> Self {
        Self::new(fields)
    }
}

/// As its list of Unimplemented Fields, without the copy `#[serde(into)]`
/// would make.
impl Serialize for UnimplementedFields {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.fields.serialize(serializer)
    }
}

impl UnimplementedField {
    /// Its canonical form. A component's name is its Unimplemented Field's
    /// without the format's prefix, so that the two can't differ.
    fn canonical(self) -> Self {
        let (name, bare) = match self.name.split_once(':') {
            Some((prefix, bare)) => {
                let bare = bare.to_ascii_uppercase();
                (format!("{prefix}:{bare}"), bare)
            }
            None => {
                let bare = self.name.to_ascii_uppercase();
                (bare.clone(), bare)
            }
        };
        let value = match self.value {
            UnimplementedValue::Property { parameters, value } => UnimplementedValue::Property {
                parameters: canonical_parameters(parameters),
                value,
            },
            UnimplementedValue::Parameters(parameters) => {
                UnimplementedValue::Parameters(canonical_parameters(parameters))
            }
            UnimplementedValue::Component(component) => {
                UnimplementedValue::Component(component.canonical_as(bare))
            }
        };
        Self { name, value }
    }
}

fn canonical_parameters(parameters: Vec<Parameter>) -> Vec<Parameter> {
    sorted(parameters.into_iter().map(|parameter| {
        Parameter {
            name: parameter.name.to_ascii_uppercase(),
            values: parameter
                .values
                .into_iter()
                .map(|value| match value.strip_prefix('"') {
                    Some(quoted) => quoted.strip_suffix('"').unwrap_or(quoted).to_owned(),
                    None => value,
                })
                .collect(),
        }
    }))
}

fn canonical_properties(properties: Vec<Property>) -> Vec<Property> {
    sorted(properties.into_iter().map(|property| Property {
        name: property.name.to_ascii_uppercase(),
        parameters: canonical_parameters(property.parameters),
        value: property.value,
    }))
}

impl Component {
    fn canonical(self) -> Self {
        let name = self.name.to_ascii_uppercase();
        self.canonical_as(name)
    }

    /// Its canonical form, named `name`.
    fn canonical_as(self, name: String) -> Self {
        Self {
            name,
            properties: canonical_properties(self.properties),
            components: sorted(self.components.into_iter().map(Self::canonical)),
        }
    }
}

/// Sorted by name; several of one name keep their order (a stable sort).
fn sorted<T: Named>(items: impl Iterator<Item = T>) -> Vec<T> {
    let mut items: Vec<T> = items.collect();
    items.sort_by(|a, b| a.name().cmp(b.name()));
    items
}

trait Named {
    fn name(&self) -> &str;
}

impl Named for Parameter {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Named for Property {
    fn name(&self) -> &str {
        &self.name
    }
}

impl Named for Component {
    fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn parameter(name: &str, values: &[&str]) -> Parameter {
        Parameter {
            name: name.to_owned(),
            values: values.iter().map(|value| (*value).to_owned()).collect(),
        }
    }

    pub(crate) fn property(name: &str, parameters: Vec<Parameter>, value: &str) -> Property {
        Property {
            name: name.to_owned(),
            parameters,
            value: value.to_owned(),
        }
    }

    fn alarm(properties: Vec<Property>) -> Component {
        Component {
            name: "valarm".to_owned(),
            properties,
            components: Vec::new(),
        }
    }

    pub(crate) fn unimplemented_field(name: &str, value: UnimplementedValue) -> UnimplementedField {
        UnimplementedField {
            name: name.to_owned(),
            value,
        }
    }

    fn x_property(name: &str, value: &str) -> UnimplementedField {
        unimplemented_field(
            name,
            UnimplementedValue::Property {
                parameters: vec![
                    parameter("x-b", &["\"one\"", "two"]),
                    parameter("X-A", &["a"]),
                ],
                value: value.to_owned(),
            },
        )
    }

    fn alarms(first: &str, second: &str) -> UnimplementedField {
        let action = |name: &str| property(name, Vec::new(), "DISPLAY");
        unimplemented_field(
            "ical:VEVENT-ALARMS",
            UnimplementedValue::Component(Component {
                name: "VEVENT-ALARMS".to_owned(),
                properties: vec![property("x-z", Vec::new(), "z"), action("Action")],
                components: vec![
                    alarm(vec![
                        property("TRIGGER", Vec::new(), first),
                        action("ACTION"),
                    ]),
                    alarm(vec![
                        action("action"),
                        property("trigger", Vec::new(), second),
                    ]),
                ],
            }),
        )
    }

    #[test]
    fn a_component_is_named_as_its_unimplemented_field_is_without_the_prefix() {
        let tree = UnimplementedFields::new(vec![unimplemented_field(
            "ical:valarm",
            UnimplementedValue::Component(Component {
                name: "VEVENT".to_owned(),
                properties: Vec::new(),
                components: Vec::new(),
            }),
        )]);

        let UnimplementedValue::Component(component) = &tree.fields()[0].value else {
            panic!("a component");
        };
        assert_eq!(tree.fields()[0].name, "ical:VALARM");
        assert_eq!(component.name, "VALARM");
    }

    #[test]
    fn order_between_names_and_letter_case_of_names_make_no_difference() {
        let one = UnimplementedFields::new(vec![
            x_property("ical:X-ONE", "1"),
            alarms("-PT5M", "-PT1H"),
            unimplemented_field(
                "ical:summary",
                UnimplementedValue::Parameters(vec![parameter("language", &["de"])]),
            ),
        ]);
        let mut other = UnimplementedFields::new(vec![unimplemented_field(
            "ical:SUMMARY",
            UnimplementedValue::Parameters(vec![parameter("LANGUAGE", &["\"de\""])]),
        )]);
        other.push(alarms("-PT5M", "-PT1H"));
        other.push(x_property("ical:x-one", "1"));

        assert_eq!(one, other);
        assert_eq!(one.canonical(), other.canonical());
    }

    /// Spec, "Moves across Accounts": a move keeps what the target's
    /// Provider has under its prefixes, and what every format names alike.
    #[test]
    fn a_calendar_holds_the_prefixes_of_its_provider_and_the_neutral_names() {
        let names = ["SUMMARY", "caldav:X", "google:COLORID", "ical:X-A"];
        let tree = UnimplementedFields::new(
            names
                .map(|name| x_property(name, "1"))
                .into_iter()
                .collect(),
        );

        let held = |provider| {
            let held = tree.held_by(provider);
            let names: Vec<String> = (held.fields().iter())
                .map(|field| field.name.clone())
                .collect();
            names
        };
        assert_eq!(held(Provider::Local), ["SUMMARY", "ical:X-A"]);
        assert_eq!(held(Provider::CalDav), ["SUMMARY", "caldav:X", "ical:X-A"]);
    }

    #[test]
    fn several_of_one_name_keep_their_order() {
        let ab = UnimplementedFields::new(vec![
            x_property("ical:X-A", "a"),
            x_property("ical:X-A", "b"),
        ]);
        let ba = UnimplementedFields::new(vec![
            x_property("ical:X-A", "b"),
            x_property("ical:X-A", "a"),
        ]);
        assert_ne!(ab.canonical(), ba.canonical());
        assert_ne!(
            UnimplementedFields::new(vec![alarms("-PT5M", "-PT1H")]).canonical(),
            UnimplementedFields::new(vec![alarms("-PT1H", "-PT5M")]).canonical(),
        );
    }

    #[test]
    fn different_content_gives_different_forms() {
        let base = UnimplementedFields::new(vec![x_property("ical:X-A", "a")]);
        for other in [
            vec![x_property("ical:X-A", "A")],
            vec![x_property("ical:X-B", "a")],
            vec![x_property("ical:X-A", "a"), x_property("ical:X-A", "a")],
            vec![unimplemented_field(
                "ical:X-A",
                UnimplementedValue::Parameters(vec![parameter("X-A", &["a"])]),
            )],
            vec![],
        ] {
            assert_ne!(
                base.canonical(),
                UnimplementedFields::new(other).canonical()
            );
        }
    }

    #[test]
    fn the_stored_form_reads_back_canonical() {
        let fields = UnimplementedFields::new(vec![x_property("ical:X-A", "a"), alarms("a", "b")]);
        let stored = fields.canonical();
        let read: UnimplementedFields = serde_json::from_str(&stored).unwrap();
        assert_eq!(read, fields);

        let shuffled = r#"[{"name":"ical:x-b","value":{"property":{"parameters":[],"value":"b"}}},
            {"name":"ical:X-A","value":{"property":{"parameters":[],"value":"a"}}}]"#;
        let read: UnimplementedFields = serde_json::from_str(shuffled).unwrap();
        assert_eq!(read.fields()[0].name, "ical:X-A");
        assert_eq!(read.fields()[1].name, "ical:X-B");
    }

    #[test]
    fn each_provider_holds_ical() {
        assert_eq!(prefixes(Provider::Local), [ICAL]);
        assert_eq!(prefixes(Provider::CalDav), [ICAL, CALDAV]);
    }
}
