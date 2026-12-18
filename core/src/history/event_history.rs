//! An Event's History (ADR 0018, "An Event's History"; US-148): the
//! Entry Versions of one Event Entry in the order of their `begin`,
//! newest first, each with the time and origin of the Snapshot it began
//! with and the Field Groups that differ from the version before; one that
//! differs only in the form of its recurrence ID is left out. A Snapshot
//! that ended the Event without beginning another version of it is a line
//! of its own. It has no undo (ADR 0020, "Consequences").
//! Until ticket 275 it reads the `begin` and `end` that ticket 272 moved
//! from `entry_version` to its Version Spans, so it doesn't work, and its
//! tests are switched off.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::{SnapshotId, SnapshotOrigin};
use crate::comparison::{EntryVersionContent, FieldGroup};
use crate::event::{EventFields, Repeat, ShownTimes, rule};
use crate::store::{
    CombinedEventKey, EntryVersionWithSnapshots, EventEntryId, Store, StoredSnapshot,
};
use crate::unimplemented::UnimplementedFields;
use crate::{CoreError, Result};

/// One line of an Event's History: a Snapshot that changed the Event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EventHistoryLine {
    /// When the Snapshot was made, in RFC 3339 UTC.
    #[cfg_attr(test, ts(type = "string"))]
    pub made_at: DateTime<Utc>,
    pub origin: SnapshotOrigin,
    /// Whether it is a line of the Recurring Event in the History of one
    /// of its Exceptions, from before the Exception existed.
    pub of_recurring_event: bool,
    pub change: EventHistoryChange,
}

/// What the Snapshot of an [`EventHistoryLine`] did to the Event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EventHistoryChange {
    /// It began a version with none just before: the Event's first, or
    /// the Event back after it was deleted, as by an Undo or a sync.
    Appeared { title: String },
    /// It replaced the version before, differing in `changes`; none where
    /// they differ only in what the History doesn't show yet.
    Changed { changes: Vec<FieldGroupChange> },
    /// It ended the Event's version without beginning another.
    Deleted,
}

/// A Field Group (`GLOSSARY.md`) in which a version differs from the one
/// before, with the old and the new value as the details show them. Titles,
/// Locations and descriptions are stored fields, for the window to show as
/// text only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "group", rename_all = "camelCase")]
pub enum FieldGroupChange {
    Times {
        before: ScheduleShown,
        after: ScheduleShown,
    },
    Title {
        before: String,
        after: String,
    },
    Location {
        before: String,
        after: String,
    },
    /// The descriptions in their plain-text form.
    Description {
        before: String,
        after: String,
    },
    /// A change of the Field Group `of` only in what the History doesn't
    /// show, where its old and new value would read the same: an Event
    /// Time Zone, a custom repeat rule's details, a description's
    /// formatting.
    Unshown {
        of: ShownGroup,
    },
}

/// A Field Group whose changes an Event's History shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ShownGroup {
    Times,
    Title,
    Location,
    Description,
}

/// An Event Schedule as an Event's History shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduleShown {
    /// In the Display Time Zone.
    pub shown_times: ShownTimes,
    /// The repeat rule as the editor shows it, with `custom_repeat`, as
    /// [`crate::Event`] has them; none for an Exception.
    pub repeat: Option<Repeat>,
    pub custom_repeat: bool,
    /// The dates of the Excluded Dates, in the Event's wall time.
    #[cfg_attr(test, ts(type = "Array<string>"))]
    pub excluded_dates: Vec<NaiveDate>,
}

impl ScheduleShown {
    fn of(fields: &EventFields, zone: Tz) -> Self {
        let (repeat, custom_repeat) = rule::repeat_of(fields);
        Self {
            shown_times: fields.times().to_shown(zone),
            repeat,
            custom_repeat,
            excluded_dates: fields
                .schedule
                .excluded()
                .map(|start| start.date())
                .collect(),
        }
    }
}

/// The History of the Event `key`, its Event Entry's
/// ([`Store::event_entry_of`]), its times in the Display Time Zone
/// `zone`: for an Exception its own lines, then its Recurring Event's from
/// before its oldest version began. An Exception's first version is
/// compared with its Occurrence as the Recurring Event gave it then
/// ([`rule::occurrence_fields`]), and reads "appeared" only where there was
/// none. An Occurrence that isn't an Exception has its Recurring Event's
/// key, and so its History.
pub(crate) fn event_history(
    store: &Store,
    key: &CombinedEventKey,
    zone: Tz,
) -> Result<Vec<EventHistoryLine>> {
    let versions_of = |id: Option<EventEntryId>| match id {
        Some(id) => store.entry_versions_of(id),
        None => Ok(Vec::new()),
    };
    let own = versions_of(store.event_entry_of(key)?)?;
    let Some(oldest) = own.first() else {
        return Err(CoreError::EventNotFound);
    };
    let (mut lines, occurrence) = match (&oldest.version.fields.recurrence_id, oldest.begin) {
        // The recurrence ID of the oldest version is in the form of the
        // Recurring Event it began beside.
        (Some(recurrence_id), Some(began)) => {
            let series = versions_of(store.event_entry_not_exception(key.calendar_id, &key.uid)?)?;
            let occurrence = current_at(&series, began.id)
                .and_then(|fields| rule::occurrence_fields(fields, recurrence_id));
            let lines = lines_of(&series, zone, true, Some(began.id), None);
            (lines, occurrence)
        }
        // No failure: an Exception whose oldest version's Snapshot was
        // dropped existed before every Snapshot kept, so none of its
        // Recurring Event's is from before it (ticket 185 says so).
        (Some(_), None) | (None, _) => (Vec::new(), None),
    };
    lines.extend(lines_of(&own, zone, false, None, occurrence.as_ref()));
    lines.reverse();
    Ok(lines)
}

/// The fields of the version of `versions` current just before the
/// Snapshot `snapshot`: begun before it, or by a Snapshot since dropped,
/// and not ended before it.
fn current_at(
    versions: &[EntryVersionWithSnapshots],
    snapshot: SnapshotId,
) -> Option<&EventFields> {
    versions
        .iter()
        .find(|version| {
            version.begin.is_none_or(|begin| begin.id < snapshot)
                && version.end.is_none_or(|end| end.id >= snapshot)
        })
        .map(|version| &version.version.fields)
}

/// The lines of the versions `versions` of one Event Entry, oldest first,
/// those of Snapshots before `before` where given. A version that differs from
/// the one before only in the form of its recurrence ID has none, as it names
/// the same Occurrence (ADR 0022). A version whose Snapshot was
/// dropped (`begin` empty) is the one before the first line, else
/// `earlier` where given: what the first version is compared with.
fn lines_of(
    versions: &[EntryVersionWithSnapshots],
    zone: Tz,
    of_recurring_event: bool,
    before: Option<SnapshotId>,
    earlier: Option<&EventFields>,
) -> Vec<EventHistoryLine> {
    // Each Snapshot that ended or began a version, with the one it began.
    let mut snapshots: BTreeMap<SnapshotId, (StoredSnapshot, Option<&EventFields>)> =
        BTreeMap::new();
    for version in versions {
        if let Some(end) = version.end {
            snapshots.entry(end.id).or_insert((end, None));
        }
    }
    for version in versions {
        if let Some(begin) = version.begin {
            snapshots.insert(begin.id, (begin, Some(&version.version.fields)));
        }
    }
    let mut current = versions
        .iter()
        .find(|version| version.begin.is_none())
        .map(|version| &version.version.fields)
        .or(earlier);
    let mut lines = Vec::new();
    for (id, (snapshot, begun)) in snapshots {
        if before.is_some_and(|before| id >= before) {
            break;
        }
        let previous = std::mem::replace(&mut current, begun);
        let change = match (previous, begun) {
            (Some(previous), Some(fields)) if only_re_formed(previous, fields) => continue,
            (_, None) => EventHistoryChange::Deleted,
            (None, Some(fields)) => EventHistoryChange::Appeared {
                title: fields.title.clone(),
            },
            (Some(previous), Some(fields)) => EventHistoryChange::Changed {
                changes: field_group_changes(previous, fields, zone),
            },
        };
        lines.push(EventHistoryLine {
            made_at: snapshot.made_at,
            origin: snapshot.origin,
            of_recurring_event,
            change,
        });
    }
    lines
}

/// Whether `after` differs from `before` in its recurrence ID alone: an
/// Exception's, in another form (ADR 0022). That both name one Occurrence is
/// kept by the callers of the Snapshot Writer, which change a recurrence ID
/// only to re-form it, and by review: neither a type nor the schema can
/// hold it, as whether two forms name one Occurrence depends on the
/// Recurring Event's rule and the time zone rules at the time, which no
/// later check has.
fn only_re_formed(before: &EventFields, after: &EventFields) -> bool {
    before.recurrence_id != after.recurrence_id
        && content_in_form_of(before, after).canonical()
            == content_in_form_of(after, after).canonical()
}

/// The content of `fields` with the recurrence ID in the form `other` has
/// it, a version of the same Occurrence, so that the form counts as no
/// change. Without Unimplemented Fields, as the rows hold none until
/// ticket 186.
fn content_in_form_of(fields: &EventFields, other: &EventFields) -> EntryVersionContent {
    EntryVersionContent {
        fields: EventFields {
            recurrence_id: other.recurrence_id.clone(),
            ..fields.clone()
        },
        unimplemented: UnimplementedFields::default(),
    }
}

/// The Field Groups in which `after` differs from `before`, the form of the
/// recurrence ID aside, with both values, or [`FieldGroupChange::Unshown`]
/// where they are equal.
fn field_group_changes(
    before: &EventFields,
    after: &EventFields,
    zone: Tz,
) -> Vec<FieldGroupChange> {
    content_in_form_of(before, after)
        .changed_groups(&content_in_form_of(after, after))
        .into_iter()
        .filter_map(|group| match group {
            FieldGroup::Times => Some(shown_change(
                ShownGroup::Times,
                ScheduleShown::of(before, zone),
                ScheduleShown::of(after, zone),
                |before, after| FieldGroupChange::Times { before, after },
            )),
            FieldGroup::Title => Some(shown_change(
                ShownGroup::Title,
                before.title.clone(),
                after.title.clone(),
                |before, after| FieldGroupChange::Title { before, after },
            )),
            FieldGroup::Location => Some(shown_change(
                ShownGroup::Location,
                before.location().text,
                after.location().text,
                |before, after| FieldGroupChange::Location { before, after },
            )),
            FieldGroup::Description => Some(shown_change(
                ShownGroup::Description,
                before.description().text,
                after.description().text,
                |before, after| FieldGroupChange::Description { before, after },
            )),
            // No failure: both contents hold no Unimplemented Fields, as
            // the rows don't until ticket 186, which shows their changes.
            FieldGroup::Unimplemented => None,
        })
        .collect()
}

/// The change of the Field Group `of` from `before` to `after` as `change`
/// makes it, or [`FieldGroupChange::Unshown`] where the two are equal.
fn shown_change<T: PartialEq>(
    of: ShownGroup,
    before: T,
    after: T,
    change: impl FnOnce(T, T) -> FieldGroupChange,
) -> FieldGroupChange {
    if before == after {
        FieldGroupChange::Unshown { of }
    } else {
        change(before, after)
    }
}
