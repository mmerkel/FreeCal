//! The Event Comparison (ADR 0019, "Whether the server changed"; ADR 0020,
//! "Where both changed"): two sides of one UID compared with what both are
//! compared with, per Occurrence and by Field Group, with the outcome for
//! the whole UID. Incoming Sync, Undo and a Stale Edit call
//! [`compare_event`]; it writes nothing.
//!
//! The sides are `base` (what both last agreed on, or the versions a Stale
//! Edit read), `ours` (the user's current versions, or the Stale Edit's
//! change) and `theirs` (the fetched versions, those a taken-back Snapshot
//! ended, or the current ones a Stale Edit is compared with).
//!
//! **Changed** means a different canonical form ([`EntryVersionContent`]),
//! a deletion and a creation included. Per Occurrence: changed on one side
//! only, that side's version; on both to the same result, they agree; on
//! both differently, combined by Field Group where no group changed on both
//! and the times changed against no group but the Unimplemented Fields,
//! otherwise a Conflict. A deletion against any change is a Conflict.
//!
//! **Recurring Events.** A change to the Recurring Event itself (any
//! Managed Field, its rule and excluded dates included), its creation or
//! its deletion counts for every Occurrence; an Exception's for its own.
//! So a change to the Recurring Event against a change to an Exception on
//! the other side is a Conflict of the whole UID, never combined: groups
//! combine within one Entry Version only. A Conflict on any Occurrence is a
//! Conflict of the whole UID. All this holds where the comparison reports
//! a Conflict; a side that wins decides otherwise (below).
//!
//! **A side that wins** ([`OnConflict::Win`]) decides each Occurrence that
//! would be a Conflict by the Field Groups: each group it changed is its,
//! the other side's changes to other groups stay, the times against any
//! group included; a Recurring Event against one Occurrence is decided
//! Occurrence by Occurrence; where a side has no version, the winner's
//! stands whole (ADR 0020, "Asking first").
//!
//! **Unimplemented Fields go with their Managed Field.** What they keep of a
//! managed property belongs to that field's group
//! ([`unimplemented_field_group`]), so a combination never takes a Managed
//! Field from one side and its Unimplemented Fields from the other, and a
//! change to a rule FreeCal can't expand is a change to the times.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::event::{EventFields, EventSchedule, EventTimesText, RecurrenceId, RepeatRule};
use crate::ical::{Field, ManagedField, PropertyRule};
use crate::unimplemented::{ICAL, UnimplementedField, UnimplementedFields};

/// What one Entry Version holds that the comparison reads: the Managed
/// Fields and the Unimplemented Fields, without its row ID, Calendar or
/// Snapshots. Two are equal when their canonical forms are.
#[derive(Debug, Clone)]
pub(crate) struct EntryVersionContent {
    pub(crate) fields: EventFields,
    pub(crate) unimplemented: UnimplementedFields,
}

impl EntryVersionContent {
    /// The content of an Entry Version's row holding `fields`: without
    /// Unimplemented Fields, as the rows hold none until ticket 186.
    pub(crate) fn of_row(fields: EventFields) -> Self {
        Self {
            fields,
            unimplemented: UnimplementedFields::default(),
        }
    }

    /// The canonical form: equal for two contents exactly when they are
    /// the same version. The recurrence ID counts by its text, in its one
    /// form (ADR 0022), and the tree by its canonical form.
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

    /// The Field Groups in which `after` differs from this, in the order
    /// of [`FieldGroup`], as an Event's History lists them.
    pub(crate) fn changed_groups(&self, after: &Self) -> Vec<FieldGroup> {
        let ByGroup {
            times,
            title,
            location,
            description,
            unimplemented,
        } = self.forms().changed(&after.forms());
        [
            (FieldGroup::Times, times),
            (FieldGroup::Title, title),
            (FieldGroup::Location, location),
            (FieldGroup::Description, description),
            (FieldGroup::Unimplemented, unimplemented),
        ]
        .into_iter()
        .filter_map(|(group, changed)| changed.then_some(group))
        .collect()
    }

    /// The form of each Field Group: its managed and its Unimplemented
    /// Fields.
    fn forms(&self) -> ByGroup<Value> {
        let Grouped {
            times,
            title,
            location,
            description,
        } = grouped(self.fields.clone());
        let unimplemented_fields = ByGroup::from_fn(|group| {
            UnimplementedFields::new(self.unimplemented_fields_of(group).collect()).canonical()
        });
        ByGroup {
            times: json!([times.form(), unimplemented_fields.times]),
            title: json!([title, unimplemented_fields.title]),
            location: json!([location, unimplemented_fields.location]),
            description: json!([
                description.text,
                description.html,
                unimplemented_fields.description
            ]),
            unimplemented: json!([unimplemented_fields.unimplemented]),
        }
    }

    /// The Unimplemented Fields that belong to `group`.
    fn unimplemented_fields_of(
        &self,
        group: FieldGroup,
    ) -> impl Iterator<Item = UnimplementedField> + '_ {
        self.unimplemented
            .fields()
            .iter()
            .filter(move |field| unimplemented_field_group(&field.name) == group)
            .cloned()
    }
}

/// The versions of one UID on one side, each under the Occurrence it is
/// for: none for the Event that isn't an Exception (the Recurring Event, or
/// a single Event), otherwise an Exception's recurrence ID, which names its
/// Occurrence by its text whether or not the side has the Recurring Event
/// (ADR 0022).
#[derive(Debug, Clone, Default)]
pub(crate) struct UidVersions(BTreeMap<Option<RecurrenceId>, ContentWithGroupForms>);

/// An Entry Version Content with the form of each of its Field Groups,
/// made once when it joins its [`UidVersions`], so that every comparison of
/// it reads these instead of building them again.
#[derive(Debug, Clone)]
struct ContentWithGroupForms {
    content: EntryVersionContent,
    forms: ByGroup<Value>,
}

impl UidVersions {
    /// The versions of one UID on one side; when two of them are for one
    /// Occurrence, the index of the later one instead.
    pub(crate) fn new(
        versions: impl IntoIterator<Item = EntryVersionContent>,
    ) -> Result<Self, usize> {
        let mut map = BTreeMap::new();
        for (index, version) in versions.into_iter().enumerate() {
            let key = version.fields.recurrence_id.clone();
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

    fn get(&self, key: &Option<RecurrenceId>) -> Option<&ContentWithGroupForms> {
        self.0.get(key)
    }
}

/// One side of the comparison that can win.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Ours,
    Theirs,
}

/// What to do where the comparison finds a Conflict: both sides changed
/// an Occurrence and can't be combined, or one changed the Recurring Event
/// and the other an Exception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnConflict {
    /// Report a Conflict of the UID.
    Report,
    /// Decide each Occurrence that would be a Conflict for that side: each
    /// Field Group it changed from it, the others from the other side where
    /// that changed them; its version whole where a side has none. A
    /// Recurring Event against one Occurrence is decided Occurrence by
    /// Occurrence. For "… all over the later changes" (ADR 0020, "Asking
    /// first").
    Win(Side),
}

/// The outcome of [`compare_event`] for one UID.
#[derive(Debug, Clone)]
pub(crate) enum UidOutcome {
    /// What each Occurrence any side has becomes, keyed as in
    /// [`UidVersions`].
    Decided(BTreeMap<Option<RecurrenceId>, OccurrenceOutcome>),
    /// Both sides changed the UID in ways that can't be combined.
    Conflict,
}

/// What one Occurrence becomes. Where it names a side, that side's version
/// is current, or none where that side has none.
#[derive(Debug, Clone)]
pub(crate) enum OccurrenceOutcome {
    /// Neither side changed it.
    Unchanged,
    /// Only `ours` changed it, or `ours` won where `theirs` changed no group
    /// `ours` didn't, or where a side has no version.
    Ours,
    /// As `Ours`, the other way round.
    Theirs,
    /// Both changed it to the same result: the caller keeps one of the two.
    Agreed,
    /// Both changed it in different Field Groups: each group from the side
    /// that changed it; or a side won, and the other changed a group the
    /// winner didn't.
    Combined(Box<EntryVersionContent>),
}

/// Compares `ours` and `theirs`, two sides of one UID, with `base`, what
/// both are compared with (module documentation).
pub(crate) fn compare_event(
    base: &UidVersions,
    ours: &UidVersions,
    theirs: &UidVersions,
    on_conflict: OnConflict,
) -> UidOutcome {
    let keys: BTreeSet<&Option<RecurrenceId>> = base
        .0
        .keys()
        .chain(ours.0.keys())
        .chain(theirs.0.keys())
        .collect();
    // A change one side made that the other didn't make too.
    let changed_alone = |side: &UidVersions, other: &UidVersions, key: &Option<RecurrenceId>| {
        !same(base.get(key), side.get(key)) && !same(other.get(key), side.get(key))
    };
    let recurring_changed = |side, other| changed_alone(side, other, &None);
    let an_exception_changed = |side, other| {
        keys.iter()
            .any(|key| key.is_some() && changed_alone(side, other, key))
    };
    if on_conflict == OnConflict::Report
        && ((recurring_changed(ours, theirs) && an_exception_changed(theirs, ours))
            || (recurring_changed(theirs, ours) && an_exception_changed(ours, theirs)))
    {
        return UidOutcome::Conflict;
    }
    let mut decided = BTreeMap::new();
    for key in keys.iter().copied() {
        let (base, ours, theirs) = (base.get(key), ours.get(key), theirs.get(key));
        let outcome = match (occurrence_outcome(base, ours, theirs), on_conflict) {
            (Some(outcome), _) => outcome,
            (None, OnConflict::Report) => return UidOutcome::Conflict,
            (None, OnConflict::Win(side)) => won(side, base, ours, theirs),
        };
        decided.insert(key.clone(), outcome);
    }
    UidOutcome::Decided(decided)
}

/// The Field Groups in which `after` differs from `before`, two sides of
/// one UID, over every Occurrence either has a version of, in the order of
/// [`FieldGroup`]. An Occurrence only one has a version of counts as a
/// change of the times, which hold its recurrence ID and the rule that
/// gives it.
pub(crate) fn touched_groups(before: &UidVersions, after: &UidVersions) -> Vec<FieldGroup> {
    let mut touched = BTreeSet::new();
    for key in keys_of(&[before, after]) {
        touched.extend(changed_at(before, after, key).groups());
    }
    touched.into_iter().collect()
}

/// The Field Groups that make `ours` and `theirs` a Conflict against
/// `base`, in the order of [`FieldGroup`]: per Occurrence, those both
/// changed, and the times with the shown groups where one changed the
/// times and the other a shown group (ADR 0020, "Where both changed");
/// where no Occurrence has such groups, as for a change of the Recurring
/// Event against one of an Exception, every group either changed, as
/// [`touched_groups`] counts them.
pub(crate) fn clashing_groups(
    base: &UidVersions,
    ours: &UidVersions,
    theirs: &UidVersions,
) -> Vec<FieldGroup> {
    let (mut clashing, mut either) = (BTreeSet::new(), BTreeSet::new());
    for key in keys_of(&[base, ours, theirs]) {
        if same(ours.get(key), theirs.get(key)) {
            continue;
        }
        let (by_ours, by_theirs) = (changed_at(base, ours, key), changed_at(base, theirs, key));
        let both = ByGroup::from_fn(|group| *by_ours.get(group) && *by_theirs.get(group));
        clashing.extend(both.groups());
        for (times, other) in [(&by_ours, &by_theirs), (&by_theirs, &by_ours)] {
            let shown: Vec<FieldGroup> = (other.groups().into_iter())
                .filter(|group| SHOWN.contains(group))
                .collect();
            if times.times && !shown.is_empty() {
                clashing.insert(FieldGroup::Times);
                clashing.extend(shown);
            }
        }
        either.extend(by_ours.groups().into_iter().chain(by_theirs.groups()));
    }
    match clashing.is_empty() {
        true => either.into_iter().collect(),
        false => clashing.into_iter().collect(),
    }
}

/// The Field Groups the window shows, which a change of the times can't
/// combine with (ADR 0020, "Where both changed").
const SHOWN: [FieldGroup; 3] = [
    FieldGroup::Title,
    FieldGroup::Location,
    FieldGroup::Description,
];

/// Every Occurrence any of `sides` has a version of.
fn keys_of<'a>(sides: &[&'a UidVersions]) -> BTreeSet<&'a Option<RecurrenceId>> {
    sides.iter().flat_map(|side| side.0.keys()).collect()
}

/// Which groups `after` changed at the Occurrence `key` against `before`:
/// only the times where only one has a version, as [`touched_groups`] says.
fn changed_at(
    before: &UidVersions,
    after: &UidVersions,
    key: &Option<RecurrenceId>,
) -> ByGroup<bool> {
    match (before.get(key), after.get(key)) {
        (Some(before), Some(after)) => before.forms.changed(&after.forms),
        (None, None) => ByGroup::from_fn(|_| false),
        _ => ByGroup::from_fn(|group| group == FieldGroup::Times),
    }
}

impl Side {
    fn outcome(self) -> OccurrenceOutcome {
        match self {
            Side::Ours => OccurrenceOutcome::Ours,
            Side::Theirs => OccurrenceOutcome::Theirs,
        }
    }
}

/// The outcome for one Occurrence that `side` wins: each Field Group it
/// changed from it, the others from the other side where that changed
/// them; its version whole where a side has none, as there are no groups
/// to combine (ADR 0020, "Asking first").
fn won(
    side: Side,
    base: Option<&ContentWithGroupForms>,
    ours: Option<&ContentWithGroupForms>,
    theirs: Option<&ContentWithGroupForms>,
) -> OccurrenceOutcome {
    let (Some(base), Some(ours), Some(theirs)) = (base, ours, theirs) else {
        return side.outcome();
    };
    let (winner, other) = match side {
        Side::Ours => (ours, theirs),
        Side::Theirs => (theirs, ours),
    };
    let winner_changed = base.forms.changed(&winner.forms);
    let other_changed = base.forms.changed(&other.forms);
    if !other_changed.any_with(&winner_changed, |by_other, by_winner| {
        *by_other && !*by_winner
    }) {
        return side.outcome();
    }
    OccurrenceOutcome::Combined(Box::new(by_group(base, winner, other)))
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
) -> Option<EntryVersionContent> {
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
    Some(by_group(base, ours, theirs))
}

/// One content with each Field Group from `first` where it changed it
/// against `base`, else from `second` where that changed it, else from
/// `base`.
fn by_group(
    base: &ContentWithGroupForms,
    first: &ContentWithGroupForms,
    second: &ContentWithGroupForms,
) -> EntryVersionContent {
    let first_changed = base.forms.changed(&first.forms);
    let second_changed = base.forms.changed(&second.forms);
    let from =
        ByGroup::from_fn(
            |group| match (first_changed.get(group), second_changed.get(group)) {
                (true, _) => &first.content,
                (_, true) => &second.content,
                _ => &base.content,
            },
        );
    from.combination()
}

/// The Field Groups (`GLOSSARY.md`), as the window is told which changed
/// meanwhile ([`crate::Meanwhile`], [`crate::SavedEdit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FieldGroup {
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

impl ByGroup<bool> {
    /// The groups that hold, in the order of [`FieldGroup`].
    fn groups(&self) -> Vec<FieldGroup> {
        let mut groups = Vec::new();
        ByGroup::from_fn(|group| {
            if *self.get(group) {
                groups.push(group);
            }
        });
        groups
    }
}

impl ByGroup<Value> {
    /// Which groups `other` changed against these.
    fn changed(&self, other: &Self) -> ByGroup<bool> {
        ByGroup::from_fn(|group| self.get(group) != other.get(group))
    }
}

impl ByGroup<&EntryVersionContent> {
    /// One content with each group from its source: the Managed Fields and
    /// the Unimplemented Fields that go with them.
    fn combination(&self) -> EntryVersionContent {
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
        } = ByGroup::from_fn(|group| self.get(group).unimplemented_fields_of(group));
        let unimplemented_fields = times
            .chain(title)
            .chain(location)
            .chain(description)
            .chain(unimplemented)
            .collect();
        EntryVersionContent {
            fields,
            unimplemented: UnimplementedFields::new(unimplemented_fields),
        }
    }
}

/// The Managed Fields by Field Group.
struct Grouped {
    times: Times,
    title: String,
    location: String,
    description: Description,
}

/// The Managed Fields of the times.
struct Times {
    schedule: EventSchedule,
    zone_pinned: bool,
    recurrence_id: Option<RecurrenceId>,
}

impl Times {
    fn form(&self) -> Value {
        let Self {
            schedule,
            zone_pinned,
            recurrence_id,
        } = self;
        let EventTimesText {
            all_day,
            start,
            end,
            start_zone,
            end_zone,
        } = schedule.times().columns();
        let recurrence_id = recurrence_id.as_ref().map(RecurrenceId::to_text);
        json!([
            all_day,
            start,
            end,
            start_zone,
            end_zone,
            zone_pinned,
            schedule.rule().map(RepeatRule::text),
            schedule.excluded_text(),
            recurrence_id
        ])
    }
}

/// The Managed Fields of the description.
struct Description {
    text: String,
    html: bool,
}

/// The one function that gives each Managed Field its Field Group. It
/// destructures `EventFields` without `..`, so a Managed Field added later
/// doesn't compile until it has a group here: adding `colour` to
/// `EventFields` fails with "pattern does not mention field `colour`".
/// [`ungrouped`] puts them back.
fn grouped(fields: EventFields) -> Grouped {
    let EventFields {
        title,
        schedule,
        location,
        description,
        description_html,
        zone_pinned,
        recurrence_id,
    } = fields;
    Grouped {
        times: Times {
            schedule,
            zone_pinned,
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

/// The Managed Fields of `grouped`, as [`grouped`] took them apart.
fn ungrouped(grouped: Grouped) -> EventFields {
    let Grouped {
        times:
            Times {
                schedule,
                zone_pinned,
                recurrence_id,
            },
        title,
        location,
        description: Description { text, html },
    } = grouped;
    EventFields {
        title,
        schedule,
        location,
        description: text,
        description_html: html,
        zone_pinned,
        recurrence_id,
    }
}

/// The Field Group of the Unimplemented Field named `name`: what it keeps of
/// a property with a Managed Field goes with that field's group
/// ([`PropertyRule`]); everything else, the content of what FreeCal doesn't
/// manage, is the Unimplemented Fields. The rule is read whatever the case
/// of the name, as the canonical form compares names in upper case and a
/// stored tree is read back as it is.
pub(crate) fn unimplemented_field_group(name: &str) -> FieldGroup {
    let Some(name) = name.strip_prefix(ICAL) else {
        return FieldGroup::Unimplemented;
    };
    match PropertyRule::of_unimplemented_field(name).and_then(|rule| rule.field) {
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
