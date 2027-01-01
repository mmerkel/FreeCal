//! An Event's History (ADR 0023, "An Event's History"; US-148): one line
//! per Version Span of one Event Entry in the order of their `begin`,
//! newest first, each with the time and origin of the Snapshot it began
//! with and the Field Groups in which its Entry Version differs from the
//! one before; one that differs only in the form of its recurrence ID is
//! left out. A Snapshot that ended the Event's Version Span without
//! beginning another is a line of its own. It has no undo (ADR 0020,
//! "Consequences").

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::{SnapshotId, SnapshotOrigin};
use crate::comparison::{EntryVersionContent, FieldGroup};
use crate::event::{EventFields, Repeat, ShownTimes, rule};
use crate::store::{EventEntryId, Store, StoredSnapshot, StoredVersionSpan};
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
    /// A change of the Unimplemented Fields that go with no Managed Field,
    /// without their content, which never crosses the core interface (ADR
    /// 0017).
    Unimplemented,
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
    /// [`crate::OccurrenceDetails`] has them; none for an Exception.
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

/// The History of the Event of the Event Entry `id`, its times in the
/// Display Time Zone `zone`: for an Exception its own lines, then its
/// Recurring Event's from before its oldest Version Span began. An
/// Exception's first version is compared with its Occurrence as the
/// Recurring Event gave it then ([`rule::occurrence_content`]), and reads
/// "appeared" only where there was none. An Occurrence that isn't an
/// Exception is its Recurring Event's, and so has its History.
/// `EventNotFound` for an Event Entry with no Version Spans.
pub(crate) fn event_history(
    store: &Store,
    id: EventEntryId,
    zone: Tz,
) -> Result<Vec<EventHistoryLine>> {
    let spans_of = |id: Option<EventEntryId>| match id {
        Some(id) => store.version_spans_of(id),
        None => Ok(Vec::new()),
    };
    let own = spans_of(Some(id))?;
    let Some(oldest) = own.first() else {
        return Err(CoreError::EventNotFound);
    };
    let (mut lines, occurrence) = match (&oldest.version.content.fields.recurrence_id, oldest.begin)
    {
        // The recurrence ID of the oldest Version Span's Entry Version is
        // in the form of the Recurring Event it began beside.
        (Some(recurrence_id), Some(began)) => {
            let (calendar_id, uid) = (oldest.version.calendar_id, &oldest.version.uid);
            let series = spans_of(store.event_entry_not_exception(calendar_id, uid)?)?;
            let occurrence = current_at(&series, began.id)
                .and_then(|content| rule::occurrence_content(content, recurrence_id));
            let lines = lines_of(&series, zone, true, Some(began.id), None);
            (lines, occurrence)
        }
        // No failure: an Exception whose oldest Version Span's Snapshot was
        // dropped existed before every Snapshot kept, so none of its
        // Recurring Event's is from before it (ticket 185 says so).
        (Some(_), None) | (None, _) => (Vec::new(), None),
    };
    lines.extend(lines_of(&own, zone, false, None, occurrence.as_ref()));
    lines.reverse();
    Ok(lines)
}

/// The content of the Entry Version whose Version Span of `spans` was open
/// just before the Snapshot `snapshot`: begun before it, or by a Snapshot
/// since dropped, and not ended before it.
fn current_at(spans: &[StoredVersionSpan], snapshot: SnapshotId) -> Option<&EntryVersionContent> {
    spans
        .iter()
        .find(|span| {
            span.begin.is_none_or(|begin| begin.id < snapshot)
                && span.end.is_none_or(|end| end.id >= snapshot)
        })
        .map(|span| &span.version.content)
}

/// The lines of the Version Spans `spans` of one Event Entry, oldest first,
/// those of Snapshots before `before` where given. One whose Entry Version
/// differs from the one before only in the form of its recurrence ID has
/// none, as it names the same Occurrence (ADR 0022). The Entry Version of
/// one whose Snapshot was dropped (`begin` empty) is the one before the
/// first line, else `earlier` where given: what the first line compares with.
fn lines_of(
    spans: &[StoredVersionSpan],
    zone: Tz,
    of_recurring_event: bool,
    before: Option<SnapshotId>,
    earlier: Option<&EntryVersionContent>,
) -> Vec<EventHistoryLine> {
    // Each Snapshot that ended or began a Version Span, with the Entry
    // Version of the one it began.
    let mut snapshots: BTreeMap<SnapshotId, (StoredSnapshot, Option<&EntryVersionContent>)> =
        BTreeMap::new();
    for span in spans {
        if let Some(end) = span.end {
            snapshots.entry(end.id).or_insert((end, None));
        }
    }
    for span in spans {
        if let Some(begin) = span.begin {
            snapshots.insert(begin.id, (begin, Some(&span.version.content)));
        }
    }
    let mut current = spans
        .iter()
        .find(|span| span.begin.is_none())
        .map(|span| &span.version.content)
        .or(earlier);
    let mut lines = Vec::new();
    for (id, (snapshot, begun)) in snapshots {
        if before.is_some_and(|before| id >= before) {
            break;
        }
        let previous = std::mem::replace(&mut current, begun);
        let change = match (previous, begun) {
            (Some(previous), Some(content)) if only_re_formed(previous, content) => continue,
            (_, None) => EventHistoryChange::Deleted,
            (None, Some(content)) => EventHistoryChange::Appeared {
                title: content.fields.title.clone(),
            },
            (Some(previous), Some(content)) => EventHistoryChange::Changed {
                changes: field_group_changes(previous, content, zone),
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
fn only_re_formed(before: &EntryVersionContent, after: &EntryVersionContent) -> bool {
    before.fields.recurrence_id != after.fields.recurrence_id
        && content_in_form_of(before, after).canonical()
            == content_in_form_of(after, after).canonical()
}

/// `content` with the recurrence ID in the form `other` has it, a version of
/// the same Occurrence, so that the form counts as no change.
fn content_in_form_of(
    content: &EntryVersionContent,
    other: &EntryVersionContent,
) -> EntryVersionContent {
    EntryVersionContent {
        fields: EventFields {
            recurrence_id: other.fields.recurrence_id.clone(),
            ..content.fields.clone()
        },
        unimplemented: content.unimplemented.clone(),
    }
}

/// The Field Groups in which `after` differs from `before`, the form of the
/// recurrence ID aside, with both values, or [`FieldGroupChange::Unshown`]
/// where they are equal.
fn field_group_changes(
    before: &EntryVersionContent,
    after: &EntryVersionContent,
    zone: Tz,
) -> Vec<FieldGroupChange> {
    let groups =
        content_in_form_of(before, after).changed_groups(&content_in_form_of(after, after));
    let (before, after) = (&before.fields, &after.fields);
    groups
        .into_iter()
        .map(|group| match group {
            FieldGroup::Times => shown_change(
                ShownGroup::Times,
                ScheduleShown::of(before, zone),
                ScheduleShown::of(after, zone),
                |before, after| FieldGroupChange::Times { before, after },
            ),
            FieldGroup::Title => shown_change(
                ShownGroup::Title,
                before.title.clone(),
                after.title.clone(),
                |before, after| FieldGroupChange::Title { before, after },
            ),
            FieldGroup::Location => shown_change(
                ShownGroup::Location,
                before.location().text,
                after.location().text,
                |before, after| FieldGroupChange::Location { before, after },
            ),
            FieldGroup::Description => shown_change(
                ShownGroup::Description,
                before.description().text,
                after.description().text,
                |before, after| FieldGroupChange::Description { before, after },
            ),
            FieldGroup::Unimplemented => FieldGroupChange::Unimplemented,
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
