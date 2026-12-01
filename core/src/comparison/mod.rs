//! The Event Comparison (ADR 0019, "Whether the server changed"; ADR 0020,
//! "Where both changed"): two sides of one UID compared with what both are
//! compared with, per Occurrence and by Field Group, with the outcome for
//! the whole UID. Incoming Sync and Undo both call [`compare_event`]; it
//! writes nothing.
//!
//! The sides are `base` (what both last agreed on), `ours` (the user's
//! current versions) and `theirs` (the fetched versions, or those a
//! taken-back Snapshot ended).
//!
//! **Changed** means a different canonical form ([`EventVersionContent`]),
//! a deletion and a creation included. Per Occurrence: changed on one side
//! only, that side's version; on both to the same result, they agree; on
//! both differently, combined by Field Group where no group changed on both
//! and the times changed against no group but the Unimplemented Fields,
//! otherwise a Conflict. A deletion against any change is a Conflict.
//!
//! **Recurring Events.** A change to the Recurring Event itself (any
//! managed field, its rule and excluded dates included), its creation or
//! its deletion counts for every Occurrence; an Exception's for its own.
//! So a change to the Recurring Event against a change to an Exception on
//! the other side is a Conflict of the whole UID, never combined: groups
//! combine within one Event Version only. A Conflict on any Occurrence is a
//! Conflict of the whole UID.
//!
//! **Entries go with their field.** What the Unimplemented Fields keep of a
//! managed property belongs to that field's group ([`entry_group`]), so a
//! combination never takes a field from one side and its entries from the
//! other, and a change to a rule FreeCal can't expand is a change to the
//! times.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::event::{
    EventFields, EventTimes, EventTimesText, ExcludedDates, NormalForm, RecurrenceId, RepeatRule,
    normal_form,
};
use crate::ical::{Field, ManagedField, PropertyRule};
use crate::unimplemented::{Entry, ICAL, UnimplementedFields};

/// What one Event Version holds that the comparison reads: the managed
/// fields and the Unimplemented Fields, without its row ID, Calendar or
/// Snapshots. Two are equal when their canonical forms are.
#[derive(Debug, Clone)]
pub(crate) struct EventVersionContent {
    pub(crate) fields: EventFields,
    pub(crate) unimplemented: UnimplementedFields,
}

impl EventVersionContent {
    /// The canonical form: equal for two contents exactly when they are
    /// the same version. The recurrence ID counts by its Normal Form, as
    /// obtained, and the tree by its canonical form.
    pub(crate) fn canonical(&self) -> String {
        let by_group = self.forms();
        let ByGroup {
            times,
            title,
            location,
            description,
            unimplemented,
        } = by_group;
        json!([times, title, location, description, unimplemented]).to_string()
    }

    /// The form of each Field Group: its managed fields and its entries.
    fn forms(&self) -> ByGroup<Value> {
        let Grouped {
            times,
            title,
            location,
            description,
        } = grouped(self.fields.clone());
        let entries = ByGroup::from_fn(|group| {
            UnimplementedFields::new(self.entries_of(group).collect()).canonical()
        });
        ByGroup {
            times: json!([times.form(), entries.times]),
            title: json!([title, entries.title]),
            location: json!([location, entries.location]),
            description: json!([description.text, description.html, entries.description]),
            unimplemented: json!([entries.unimplemented]),
        }
    }

    /// The entries of the Unimplemented Fields that belong to `group`.
    fn entries_of(&self, group: FieldGroup) -> impl Iterator<Item = Entry> + '_ {
        self.unimplemented
            .entries()
            .iter()
            .filter(move |entry| entry_group(&entry.name) == group)
            .cloned()
    }
}

/// The versions of one UID on one side, each under the Occurrence it is
/// for: none for the Event that isn't an Exception (the Recurring Event, or
/// a single Event), an Exception's recurrence ID in its Normal Form against
/// that side's Recurring Event otherwise.
#[derive(Debug, Clone, Default)]
pub(crate) struct UidVersions(BTreeMap<Option<NormalForm>, ContentWithGroupForms>);

/// An Event Version Content with the form of each of its Field Groups,
/// made once when it joins its [`UidVersions`], so that every comparison of
/// it reads these instead of building them again.
#[derive(Debug, Clone)]
struct ContentWithGroupForms {
    content: EventVersionContent,
    forms: ByGroup<Value>,
}

impl UidVersions {
    /// The versions of one UID on one side; when two of them are for one
    /// Occurrence, the index of the later one instead. Its Exceptions are
    /// paired by Occurrence against the Recurring Event's time.
    pub(crate) fn new(
        versions: impl IntoIterator<Item = EventVersionContent>,
    ) -> Result<Self, usize> {
        let versions: Vec<EventVersionContent> = versions.into_iter().collect();
        let keys = occurrence_keys(versions.iter().map(|version| &version.fields));
        let mut map = BTreeMap::new();
        for (index, (key, version)) in keys.into_iter().zip(versions).enumerate() {
            let forms = version.forms();
            let version = ContentWithGroupForms {
                content: version,
                forms,
            };
            if map.insert(key, version).is_some() {
                return Err(index);
            }
        }
        Ok(Self(map))
    }

    fn get(&self, key: &Option<NormalForm>) -> Option<&ContentWithGroupForms> {
        self.0.get(key)
    }
}

/// The Occurrence each of one side's versions of one UID, `fields`, is
/// for, keyed as in [`UidVersions`], in their order: a caller pairs the
/// outcome's keys with its own versions by it.
pub(crate) fn occurrence_keys<'a>(
    fields: impl IntoIterator<Item = &'a EventFields> + Clone,
) -> Vec<Option<NormalForm>> {
    let recurring = fields
        .clone()
        .into_iter()
        .find(|fields| fields.recurrence_id.is_none() && fields.rule.is_some())
        .map(|fields| fields.times);
    fields
        .into_iter()
        .map(|fields| normal_form(fields, recurring.as_ref()))
        .collect()
}

/// One side of the comparison that can win.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Ours,
    Theirs,
}

/// What to do where both sides changed an Occurrence and can't be
/// combined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnConflict {
    /// Report a Conflict of the UID.
    Report,
    /// Take that side's version, whole, wherever the comparison finds a
    /// Conflict; for "… all over the later changes" (ADR 0020).
    Win(Side),
}

/// The outcome of [`compare_event`] for one UID.
#[derive(Debug, Clone)]
pub(crate) enum UidOutcome {
    /// What each Occurrence any side has becomes, keyed as in
    /// [`UidVersions`].
    Decided(BTreeMap<Option<NormalForm>, OccurrenceOutcome>),
    /// Both sides changed the UID in ways that can't be combined.
    Conflict,
}

/// What one Occurrence becomes. Where it names a side, that side's version
/// is current, or none where that side has none.
#[derive(Debug, Clone)]
pub(crate) enum OccurrenceOutcome {
    /// Neither side changed it.
    Unchanged,
    /// Only `ours` changed it, or `ours` won.
    Ours,
    /// Only `theirs` changed it, or `theirs` won.
    Theirs,
    /// Both changed it to the same result: the caller keeps one of the two.
    Agreed,
    /// Both changed it in different Field Groups: each group from the side
    /// that changed it.
    Combined(Box<EventVersionContent>),
}

/// Compares `ours` and `theirs`, two sides of one UID, with `base`, what
/// both are compared with (module documentation).
pub(crate) fn compare_event(
    base: &UidVersions,
    ours: &UidVersions,
    theirs: &UidVersions,
    on_conflict: OnConflict,
) -> UidOutcome {
    let keys: BTreeSet<&Option<NormalForm>> = base
        .0
        .keys()
        .chain(ours.0.keys())
        .chain(theirs.0.keys())
        .collect();
    // A change one side made that the other didn't make too.
    let changed_alone = |side: &UidVersions, other: &UidVersions, key: &Option<NormalForm>| {
        !same(base.get(key), side.get(key)) && !same(other.get(key), side.get(key))
    };
    let recurring_changed = |side, other| changed_alone(side, other, &None);
    let an_exception_changed = |side, other| {
        keys.iter()
            .any(|key| key.is_some() && changed_alone(side, other, key))
    };
    if (recurring_changed(ours, theirs) && an_exception_changed(theirs, ours))
        || (recurring_changed(theirs, ours) && an_exception_changed(ours, theirs))
    {
        return conflict(&keys, on_conflict);
    }
    let mut decided = BTreeMap::new();
    for key in keys.iter().copied() {
        let outcome = occurrence_outcome(base.get(key), ours.get(key), theirs.get(key));
        let outcome = match (outcome, on_conflict) {
            (Some(outcome), _) => outcome,
            (None, OnConflict::Report) => return UidOutcome::Conflict,
            (None, OnConflict::Win(side)) => side.outcome(),
        };
        decided.insert(key.clone(), outcome);
    }
    UidOutcome::Decided(decided)
}

impl Side {
    fn outcome(self) -> OccurrenceOutcome {
        match self {
            Side::Ours => OccurrenceOutcome::Ours,
            Side::Theirs => OccurrenceOutcome::Theirs,
        }
    }
}

/// A Conflict of the whole UID: reported, or the winner's versions of
/// every Occurrence.
fn conflict(keys: &BTreeSet<&Option<NormalForm>>, on_conflict: OnConflict) -> UidOutcome {
    match on_conflict {
        OnConflict::Report => UidOutcome::Conflict,
        OnConflict::Win(side) => UidOutcome::Decided(
            keys.iter()
                .map(|key| ((*key).clone(), side.outcome()))
                .collect(),
        ),
    }
}

/// The outcome for one Occurrence; none for a Conflict.
fn occurrence_outcome(
    base: Option<&ContentWithGroupForms>,
    ours: Option<&ContentWithGroupForms>,
    theirs: Option<&ContentWithGroupForms>,
) -> Option<OccurrenceOutcome> {
    if same(ours, theirs) {
        return Some(match same(base, ours) {
            true => OccurrenceOutcome::Unchanged,
            false => OccurrenceOutcome::Agreed,
        });
    }
    if same(base, ours) {
        return Some(OccurrenceOutcome::Theirs);
    }
    if same(base, theirs) {
        return Some(OccurrenceOutcome::Ours);
    }
    // Changed differently on both sides; a deletion against any change, or
    // two different creations, is a Conflict.
    combined(base?, ours?, theirs?).map(|combined| OccurrenceOutcome::Combined(Box::new(combined)))
}

/// Whether `one` and `other` are the same version: equal forms, as their
/// canonical forms are equal.
fn same(one: Option<&ContentWithGroupForms>, other: Option<&ContentWithGroupForms>) -> bool {
    one.map(|version| &version.forms) == other.map(|version| &version.forms)
}

/// The combination of `ours` and `theirs`, each Field Group from the side
/// that changed it; none where both changed one group, or one the times
/// and the other another group but the Unimplemented Fields.
fn combined(
    base: &ContentWithGroupForms,
    ours: &ContentWithGroupForms,
    theirs: &ContentWithGroupForms,
) -> Option<EventVersionContent> {
    let ours_changed = base.forms.changed(&ours.forms);
    let theirs_changed = base.forms.changed(&theirs.forms);
    let times_against_shown = |times: &ByGroup<bool>, other: &ByGroup<bool>| {
        times.times && (other.title || other.location || other.description)
    };
    if ours_changed.any_with(&theirs_changed, |one, other| *one && *other)
        || times_against_shown(&ours_changed, &theirs_changed)
        || times_against_shown(&theirs_changed, &ours_changed)
    {
        return None;
    }
    let from =
        ByGroup::from_fn(
            |group| match (ours_changed.get(group), theirs_changed.get(group)) {
                (true, _) => &ours.content,
                (_, true) => &theirs.content,
                _ => &base.content,
            },
        );
    Some(from.combination())
}

/// The Field Groups (`GLOSSARY.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldGroup {
    /// The start and end with their time zones, the repeat rule, the
    /// excluded dates and the recurrence ID.
    Times,
    Title,
    Location,
    Description,
    Unimplemented,
}

/// One value per Field Group. Built and read field by field, never with
/// `..`, so a group added to [`FieldGroup`] doesn't compile until each use
/// handles it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ByGroup<T> {
    times: T,
    title: T,
    location: T,
    description: T,
    unimplemented: T,
}

impl<T> ByGroup<T> {
    fn from_fn(mut value: impl FnMut(FieldGroup) -> T) -> Self {
        Self {
            times: value(FieldGroup::Times),
            title: value(FieldGroup::Title),
            location: value(FieldGroup::Location),
            description: value(FieldGroup::Description),
            unimplemented: value(FieldGroup::Unimplemented),
        }
    }

    fn get(&self, group: FieldGroup) -> &T {
        match group {
            FieldGroup::Times => &self.times,
            FieldGroup::Title => &self.title,
            FieldGroup::Location => &self.location,
            FieldGroup::Description => &self.description,
            FieldGroup::Unimplemented => &self.unimplemented,
        }
    }

    /// Whether `test` holds for any group's pair of values.
    fn any_with<U>(&self, other: &ByGroup<U>, test: impl Fn(&T, &U) -> bool) -> bool {
        let pairs = ByGroup::from_fn(|group| test(self.get(group), other.get(group)));
        let ByGroup {
            times,
            title,
            location,
            description,
            unimplemented,
        } = pairs;
        times || title || location || description || unimplemented
    }
}

impl ByGroup<Value> {
    /// Which groups `other` changed against these.
    fn changed(&self, other: &Self) -> ByGroup<bool> {
        ByGroup::from_fn(|group| self.get(group) != other.get(group))
    }
}

impl ByGroup<&EventVersionContent> {
    /// One content with each group from its source: the managed fields and
    /// the entries that go with them.
    fn combination(&self) -> EventVersionContent {
        let fields = ungrouped(Grouped {
            times: grouped(self.times.fields.clone()).times,
            title: grouped(self.title.fields.clone()).title,
            location: grouped(self.location.fields.clone()).location,
            description: grouped(self.description.fields.clone()).description,
        });
        let ByGroup {
            times,
            title,
            location,
            description,
            unimplemented,
        } = ByGroup::from_fn(|group| self.get(group).entries_of(group));
        let entries = times
            .chain(title)
            .chain(location)
            .chain(description)
            .chain(unimplemented)
            .collect();
        EventVersionContent {
            fields,
            unimplemented: UnimplementedFields::new(entries),
        }
    }
}

/// The managed fields by Field Group.
struct Grouped {
    times: Times,
    title: String,
    location: String,
    description: Description,
}

/// The managed fields of the times.
struct Times {
    times: EventTimes,
    zone_pinned: bool,
    rule: Option<RepeatRule>,
    exdates: ExcludedDates,
    recurrence_id: Option<RecurrenceId>,
}

impl Times {
    fn form(&self) -> Value {
        let Self {
            times,
            zone_pinned,
            rule,
            exdates,
            recurrence_id,
        } = self;
        let EventTimesText {
            all_day,
            start,
            end,
            start_zone,
            end_zone,
        } = times.columns();
        let recurrence_id = recurrence_id
            .as_ref()
            .map(|id| id.normal_form(None).into_string());
        let exdates: Vec<&str> = exdates.ids().collect();
        json!([
            all_day,
            start,
            end,
            start_zone,
            end_zone,
            zone_pinned,
            rule.as_ref().map(RepeatRule::text),
            exdates,
            recurrence_id
        ])
    }
}

/// The managed fields of the description.
struct Description {
    text: String,
    html: bool,
}

/// The one function that gives each managed field its Field Group. It
/// destructures `EventFields` without `..`, so a managed field added later
/// doesn't compile until it has a group here: adding `colour` to
/// `EventFields` fails with "pattern does not mention field `colour`".
/// [`ungrouped`] puts them back.
fn grouped(fields: EventFields) -> Grouped {
    let EventFields {
        title,
        times,
        location,
        description,
        description_html,
        zone_pinned,
        rule,
        exdates,
        recurrence_id,
    } = fields;
    Grouped {
        times: Times {
            times,
            zone_pinned,
            rule,
            exdates,
            recurrence_id,
        },
        title,
        location,
        description: Description {
            text: description,
            html: description_html,
        },
    }
}

/// The managed fields of `grouped`, as [`grouped`] took them apart.
fn ungrouped(grouped: Grouped) -> EventFields {
    let Grouped {
        times:
            Times {
                times,
                zone_pinned,
                rule,
                exdates,
                recurrence_id,
            },
        title,
        location,
        description: Description { text, html },
    } = grouped;
    EventFields {
        title,
        times,
        location,
        description: text,
        description_html: html,
        zone_pinned,
        rule,
        exdates,
        recurrence_id,
    }
}

/// The Field Group of the entry of the Unimplemented Fields named `name`:
/// what they keep of a property with a Managed Field goes with that
/// field's group ([`PropertyRule`]); everything else, the content of what
/// FreeCal doesn't manage, is the Unimplemented Fields. The rule is read
/// whatever the case of the name, as the canonical form compares names in
/// upper case and a stored tree is read back as it is.
pub(crate) fn entry_group(name: &str) -> FieldGroup {
    let Some(name) = name.strip_prefix(ICAL) else {
        return FieldGroup::Unimplemented;
    };
    match PropertyRule::of_entry(name).and_then(|rule| rule.field) {
        Some(Field::Read(field) | Field::KeptWith(field)) => field_group(field),
        None => FieldGroup::Unimplemented,
    }
}

/// The Field Group of the Managed Field `field`.
fn field_group(field: ManagedField) -> FieldGroup {
    match field {
        // A rule FreeCal can't expand stays whole in the tree with its
        // excluded dates, so a change to it is a change to the times.
        ManagedField::Times
        | ManagedField::Rule
        | ManagedField::ExcludedDates
        | ManagedField::RecurrenceId => FieldGroup::Times,
        ManagedField::Title => FieldGroup::Title,
        ManagedField::Location => FieldGroup::Location,
        ManagedField::Description => FieldGroup::Description,
        // The Event Comparison compares the Events of one UID: what the
        // tree keeps of it is content like any other.
        ManagedField::Uid => FieldGroup::Unimplemented,
    }
}

#[cfg(test)]
mod tests;
