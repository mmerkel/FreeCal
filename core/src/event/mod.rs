//! Events as the core loads and changes them. An Event is loaded as one
//! value, [`Loaded`], with the other Events of its Calendar that share its
//! UID: a Recurring Event comes with its rule and its Exceptions. The
//! operations that need them all live here, so that only this module pairs
//! Exceptions with their Occurrences, putting recurrence IDs into their one
//! form beside the Event that isn't an Exception and comparing their texts
//! (ADR 0022).
//! Every change the user makes to an Event goes through it: one that
//! doesn't repeat is changed as one Occurrence alone would be (`scope.rs`).
//!
//! Loading from the Local Store serves reads; changes load from a Snapshot
//! Writer and write through it, never the Store (ADR 0023).

mod excluded_dates;
mod recurrence_id;
pub(crate) mod rule;
mod schedule;
mod scope;
mod times;

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::Meanwhile;
use crate::comparison::{EntryVersionContent, FieldGroup, UidVersions, touched_groups};
use crate::history::{SnapshotId, SnapshotWriter};
use crate::ical::managed_text;
use crate::ical::read::looks_like_html;
use crate::store::{
    CurrentVersions, DatabaseTransaction, EventEntryId, KeptUnsentChange, RangeEvent, Store,
    StoredEvent, UidEvent, WriteOrder,
};
use crate::sync::SendFailure;
use crate::{CalendarId, CoreError, ImportedEvent, Result, StructuredText};

pub use recurrence_id::RecurrenceId;
pub(crate) use rule::RepeatRule;
pub use rule::{Frequency, Repeat, RepeatEnd};
pub(crate) use schedule::EventSchedule;
pub(crate) use scope::{Edit, edit_event, edit_occurrence, exception_counts};
pub use scope::{
    ExceptionCounts, SavedEdit, Scope, ScopeChoice, ScopeExceptions, StaleChoice, TakenFields,
    WiderChoice,
};
pub(crate) use times::{EventFields, EventTimesText, StoredRange, instant};
pub use times::{EventTimes, ServerObject, ShownTimes};

/// What the user gives an Event when creating or editing it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EventDraft {
    pub calendar_id: CalendarId,
    pub title: String,
    pub shown_times: ShownTimes,
    pub location: String,
    /// The plain-text description. When it equals the plain-text form of an
    /// Event's description, the original is kept byte for byte.
    pub description: String,
    /// The repeat rule, none for an Event that doesn't repeat. When it
    /// equals an Event's `repeat`, its stored rule is kept as it is.
    pub repeat: Option<Repeat>,
}

impl EventDraft {
    /// The draft with its title, Location and description in the form the
    /// reader makes of a text ([`managed_text`]): every edit through the
    /// core interface takes its draft so.
    pub(crate) fn into_managed_text(self) -> Self {
        Self {
            title: managed_text(&self.title),
            location: managed_text(&self.location),
            description: managed_text(&self.description),
            ..self
        }
    }
}

/// An Occurrence with everything its details and editor show, read by its
/// Occurrence Identity in one read
/// ([`Core::occurrence_details`](crate::Core::occurrence_details)): an
/// Occurrence of the rule has its own times with its Recurring Event's other
/// values, an Exception and a single Event their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OccurrenceDetails {
    /// Its Occurrence Reference, from the same read. For an Occurrence an
    /// Exception changed its identity is the Exception's, also when the
    /// identity it was read by named it by its Recurring Event and
    /// recurrence ID, as when the Exception was made since. Its Occurrence Kind
    /// says whether a change to it asks the Scope Prompt: an Occurrence of
    /// the rule is the Recurring Event's.
    pub reference: OccurrenceReference,
    pub calendar_id: CalendarId,
    pub title: String,
    /// When it happens: an Occurrence of the rule's own times, else its
    /// Event's.
    pub shown_times: ShownTimes,
    pub location: StructuredText,
    pub description: StructuredText,
    /// The zone FreeCal gave the Event when it arrived with a time of day but
    /// no time zone (ADR 0007), which its details mention.
    pub pinned_zone: Option<String>,
    /// A Recurring Event's repeat rule as the editor shows it, for an
    /// Exception of the kind Exception its Recurring Event's; none for an
    /// Event that doesn't repeat, a single-kind Exception too, and for a
    /// rule the editor can't show, such as an hourly one.
    pub repeat: Option<Repeat>,
    /// Whether the repeat rule has more than `repeat` shows, such as the
    /// weekdays of a weekly rule. Those are kept while the frequency stays.
    pub custom_repeat: bool,
    /// Whether the editor may change the repeat rule: a single Event's, a
    /// Recurring Event's, and an Exception's, which is its Recurring
    /// Event's; never a single-kind Exception's, as an Exception never
    /// becomes another kind of Event Entry (ticket 277: the trigger
    /// `event_entry_never_changes` keeps its `is_exception`).
    pub repeat_editable: bool,
    /// Why it stands apart from its series, for a single-kind Exception,
    /// which its details say; none for any other Event.
    pub apart: Option<Apart>,
    /// Whether it has guests, attendees other than the user, which makes
    /// it read-only (spec: "Attendees"). For an Exception, whether its
    /// Recurring Event has, as they are one Event on the server.
    pub has_guests: bool,
    /// Its Unsent Change, for "Not yet synced: …" with its reason (spec: "Event
    /// details"); none when it has none.
    pub unsent_change: Option<UnsentChange>,
    /// The Snapshot that made it as it is now, the `begin` of its open
    /// Version Span (ADR 0023); none where that Snapshot was dropped. A
    /// shown History is read again when it changes.
    pub made_by: Option<SnapshotId>,
}

/// What kind of Occurrence an Event or an Occurrence is, which says whether
/// a change to it asks the Scope Prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum OccurrenceKind {
    /// An Event that is changed and deleted alone: one that doesn't repeat,
    /// or an Exception that is an Event of its own (without its Recurring
    /// Event) or names no Occurrence of its rule (ADR 0022). A Recurring
    /// Event whose stored rule doesn't read stops FreeCal, so its Exceptions
    /// are none of these.
    Single,
    /// An Occurrence of the rule: one of the Occurrences a Recurring
    /// Event's Repeat Rule gives, that no Exception changed.
    OfTheRule,
    /// An Exception of a Recurring Event that names one of its Occurrences.
    Exception,
}

/// Why a single-kind Exception changes alone, which its details say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Apart {
    /// An Event of its own: the UID has no Recurring Event, as it is gone,
    /// hasn't arrived or doesn't repeat.
    OfItsOwn,
    /// It names no Occurrence of its Recurring Event's rule and still
    /// belongs to it, so deleting the Recurring Event deletes it (ADR 0022).
    NamesNoOccurrence,
}

/// The Unsent Change of an Event as the window gets it: since when it
/// waits, and why the Sender's last try to send it failed. A change made
/// after that try, or a Send Failure that can't be read, has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UnsentChange {
    /// An instant, in RFC 3339 UTC.
    #[cfg_attr(test, ts(type = "string"))]
    pub since: DateTime<Utc>,
    pub send_failure: Option<SendFailure>,
}

impl UnsentChange {
    /// The Unsent Change of the Event that is the Exception `exception`,
    /// or none, for one that isn't an Exception. It is found among `kept`,
    /// the Unsent Changes of its Calendar and UID, by its recurrence ID
    /// (ADR 0022). A `since` that can't be
    /// read counts as the Unix epoch, so that the change still shows, as
    /// one that waited long.
    fn of_event(kept: &[KeptUnsentChange], exception: Option<&Exception>) -> Option<Self> {
        let key = exception.map(|exception| &exception.recurrence_id);
        let found = kept
            .iter()
            .find(|kept| kept.recurrence_id.as_ref() == key)?;
        Some(Self {
            since: found.since,
            send_failure: found.send_failure.clone(),
        })
    }
}

/// One dated appearance of an Event in the grid. A single Event has exactly
/// one; Recurring Events get one per date they fall on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Occurrence {
    /// Its Occurrence Reference, from the same read: its identity, which its
    /// details are read by, with its `event` the Event it belongs to, an
    /// Exception's own; and the Occurrence Kind of its Event, an Occurrence the
    /// rule gives the Recurring Event's.
    pub reference: OccurrenceReference,
    pub calendar_id: CalendarId,
    pub title: String,
    pub shown_times: ShownTimes,
    /// Whether its Event has guests, which makes it read-only (spec:
    /// "Attendees"), as [`OccurrenceDetails::has_guests`] says.
    pub has_guests: bool,
    /// Since when its Event has an Unsent Change, an instant in RFC 3339
    /// UTC, for the dashed outline (spec: "Event chips stay sparse"); none
    /// when it has none. It is its Event's [`OccurrenceDetails::unsent_change`]: an
    /// Occurrence that an Exception changed has the Exception's, any other
    /// Occurrence of a Recurring Event the Recurring Event's.
    #[cfg_attr(test, ts(type = "string | null"))]
    pub unsent_since: Option<DateTime<Utc>>,
}

/// An Occurrence Identity: how the core and the window identify an Occurrence,
/// which the window compares whole and reads the `event` of (held by review:
/// `src/lib/occurrenceIdentity.ts` is the one place the window turns an
/// identity into text or compares two). `event` is the Exception's ID for
/// an Occurrence an Exception changed, the Recurring Event's for any other
/// Occurrence of its rule, and the Event's own for a single Event; it stays
/// when an Exception's Occurrence Kind changes, as when its Recurring Event
/// goes. A recurrence ID, in its one form
/// (ADR 0022) and compared with the stored ones as it is, only for an
/// Occurrence no Exception changed: an Exception's can change its form, and its
/// ID already identifies it. The Occurrence Kind stands beside it, never in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OccurrenceIdentity {
    pub event: EventEntryId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub recurrence_id: Option<RecurrenceId>,
}

/// An Occurrence Reference: an Occurrence as it was read, which a change
/// to it hands back: its Occurrence Identity, the Snapshot the read was made
/// at, copied from the read's Database Transaction, and its Occurrence Kind,
/// which the window decides on the Scope Prompt by. A change to an
/// Occurrence whose parts changed since that Snapshot is a Stale Edit,
/// compared with the later change or refused
/// ([`CoreError::ChangedSinceRead`]); one no read gave, whose identity names
/// no Occurrence of that kind at its Snapshot, or of a kind the change
/// doesn't take, is a bug ([`Opened::find_as_read`], the one check). Only
/// the core interface (`Core`) takes the identity and the Snapshot out of
/// it: inside the core a change or a count takes them apart ([`Handed`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OccurrenceReference {
    pub identity: OccurrenceIdentity,
    pub snapshot: SnapshotId,
    pub kind: OccurrenceKind,
}

impl OccurrenceIdentity {
    /// The identity of an Event Entry that is itself one Occurrence, a
    /// single Event or an Exception: its ID alone.
    pub fn of_event(event: EventEntryId) -> Self {
        Self {
            event,
            recurrence_id: None,
        }
    }
}

impl Occurrence {
    /// Orders Occurrences, each given with its derived UTC start, by the
    /// date they start on in the Display Time Zone and then by when they
    /// happen, which differs from their wall time in the repeated hour, then
    /// by the order their Entry Versions were written.
    fn ordered(mut occurrences: Vec<(i64, WriteOrder, Occurrence)>) -> Vec<Occurrence> {
        occurrences.sort_by(|(a_utc, a_written, a), (b_utc, b_written, b)| {
            (
                a.shown_times.start_date(),
                a_utc,
                a_written,
                a.reference.identity.recurrence_id.as_ref(),
            )
                .cmp(&(
                    b.shown_times.start_date(),
                    b_utc,
                    b_written,
                    b.reference.identity.recurrence_id.as_ref(),
                ))
        });
        occurrences
            .into_iter()
            .map(|(_, _, occurrence)| occurrence)
            .collect()
    }
}

/// Where Events are loaded from: the Local Store for reads, a Snapshot
/// Writer for changes.
pub(crate) trait Source {
    fn events_with_uid(&self, calendar_id: CalendarId, uid: &str) -> Result<Vec<UidEvent>>;
    /// The Calendar and UID of the Event Entry `id`, none for an ID that
    /// names no Event Entry.
    fn calendar_and_uid_of(&self, id: EventEntryId) -> Result<Option<(CalendarId, String)>>;
    /// The Events of a Calendar with a UID at a Snapshot, none at one it
    /// can't tell them at ([`Store::events_with_uid_at`]).
    fn events_with_uid_at(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Option<Vec<UidEvent>>>;
}

impl Source for Store {
    fn events_with_uid(&self, calendar_id: CalendarId, uid: &str) -> Result<Vec<UidEvent>> {
        Store::events_with_uid(self, calendar_id, uid)
    }

    fn calendar_and_uid_of(&self, id: EventEntryId) -> Result<Option<(CalendarId, String)>> {
        Store::calendar_and_uid_of(self, id)
    }

    fn events_with_uid_at(
        &self,
        calendar_id: CalendarId,
        uid: &str,
        snapshot: SnapshotId,
    ) -> Result<Option<Vec<UidEvent>>> {
        Store::events_with_uid_at(self, calendar_id, uid, snapshot)
    }
}

/// A stored Exception: its Event Entry, the recurrence ID of the
/// Occurrence it changed, and its fields, which hold that recurrence ID too.
struct Exception {
    event_entry: EventEntryId,
    /// Its recurrence ID, the one `fields` holds.
    recurrence_id: RecurrenceId,
    fields: EventFields,
}

/// The Events of a Calendar with one UID, sorted as GLOSSARY has them: the
/// Event that isn't an Exception, a Recurring Event when it has a rule, and
/// the Exceptions. With a Recurring Event they are its own; an Exception
/// whose Recurring Event is gone is an Event of its own.
pub(crate) struct Loaded {
    calendar_id: CalendarId,
    uid: String,
    /// The Event that isn't an Exception, with its Event Entry, the only one
    /// with the UID in its Calendar, as the Local Store keeps it (ticket
    /// 104).
    event: Option<(EventEntryId, EventFields)>,
    /// Every Exception with the UID, in the order they were added.
    exceptions: Vec<Exception>,
    /// The current Entry Versions of them all, from the same read, which a
    /// change compares with those of its read ([`Opened::is_as_read`]).
    versions: CurrentVersions,
}

/// An incoming Event, its recurrence ID in the form [`Loaded::pair`] gave
/// it, with the stored Event it is paired with, if any, by its Event Entry
/// and fields.
type Paired<'a, 'b> = (
    &'b ImportedEvent,
    Option<RecurrenceId>,
    Option<(EventEntryId, &'a EventFields)>,
);

/// Incoming Events paired with the stored Events with their UID
/// ([`Loaded::pair`]).
struct Pairing<'a, 'b> {
    /// Each incoming Event, the latest of several for one Occurrence, with
    /// the stored Event for the same Occurrence.
    paired: Vec<Paired<'a, 'b>>,
    /// The stored Event that isn't an Exception, by its Event Entry and
    /// fields, when no incoming Event paired with it.
    event_left: Option<(EventEntryId, &'a EventFields)>,
    /// The stored Exceptions no incoming Event paired with, each with the
    /// Occurrence it names, its recurrence ID in the form [`Loaded::pair`]
    /// gave it. One whose form an earlier one took
    /// ([`Loaded::conformed_exceptions`]) names that one's Occurrence, and
    /// is never paired.
    exceptions_left: Vec<(RecurrenceId, &'a Exception)>,
}

/// The Exceptions an import of one UID loses, each counted once (ADR
/// 0021, ticket 284).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExceptionsLost {
    /// Stored Exceptions deleted whose Occurrence the file has no Exception
    /// for.
    pub removed: usize,
    /// Exceptions that go because another changes the same Occurrence:
    /// from the file, one not written, or from the Calendar, one deleted
    /// beside the one the file's replaces.
    pub left_out: usize,
}

impl Loaded {
    /// The Events of a Calendar with the UID `uid`, as an Incoming Sync or an
    /// import finds them.
    pub fn of_uid(source: &impl Source, calendar_id: CalendarId, uid: &str) -> Result<Self> {
        let events = source.events_with_uid(calendar_id, uid)?;
        Ok(Self::sorted(calendar_id, uid.to_owned(), events))
    }

    /// `events`, those of a Calendar with one UID, sorted.
    fn sorted(calendar_id: CalendarId, uid: String, events: Vec<UidEvent>) -> Self {
        let versions = CurrentVersions::of(&events);
        let mut event = None;
        let mut exceptions = Vec::new();
        for UidEvent {
            event_entry,
            fields,
            ..
        } in events
        {
            match fields.recurrence_id.clone() {
                None => {
                    debug_assert!(event.is_none(), "one Event that isn't an Exception");
                    event = Some((event_entry, fields));
                }
                Some(recurrence_id) => exceptions.push(Exception {
                    event_entry,
                    recurrence_id,
                    fields,
                }),
            }
        }
        Self {
            calendar_id,
            uid,
            event,
            exceptions,
            versions,
        }
    }

    /// Refuses with [`CoreError::ChangedSinceRead`] a change that writes
    /// Event Entries its Occurrence Reference doesn't cover, read at the
    /// Snapshot `read` (the Scope Prompt's), where any of the Event's Event
    /// Entries in its Calendar and UID differs from what it was then: made,
    /// changed or deleted since. The refusal names the Field Groups the
    /// later change touched ([`Loaded::touched_over_uid`]); a Snapshot the Local
    /// Store can't tell them at is refused as [`Meanwhile::Unknown`], `read`
    /// being untrusted. An Undo that brings back the Entry Versions read
    /// makes them as read again (ADR 0027).
    fn check_as_read(&self, source: &impl Source, read: SnapshotId) -> Result<()> {
        let then = (source.events_with_uid_at(self.calendar_id, &self.uid, read)?)
            .ok_or(CoreError::ChangedSinceRead(Meanwhile::Unknown))?;
        if self.versions.are(&then) {
            return Ok(());
        }
        let groups = self.touched_over_uid(&then);
        Err(CoreError::ChangedSinceRead(Meanwhile::Changed { groups }))
    }

    /// The Field Groups in which the Event's UID differs from `then`, its
    /// Entry Versions at a read, as [`touched_groups`] counts them over the
    /// whole UID by recurrence ID, as the Divergence compares it: one
    /// current Exception per recurrence ID at any Snapshot (the Local
    /// Store's `entry_version_span_one_current_exception`).
    fn touched_over_uid(&self, then: &[UidEvent]) -> Vec<FieldGroup> {
        let now = (self.event.iter().map(|(_, fields)| fields))
            .chain(self.exceptions.iter().map(|exception| &exception.fields));
        let then = uid_versions(then.iter().map(|version| &version.fields));
        touched_groups(&then, &uid_versions(now))
    }

    /// The Event Schedule of the Event that isn't an Exception, which gives
    /// the recurrence IDs of its UID their form (ADR 0022); none when the
    /// UID has none.
    fn schedule(&self) -> Option<&EventSchedule> {
        self.event_fields().map(|fields| &fields.schedule)
    }

    /// The fields of the Event that isn't an Exception, none when the UID
    /// has none.
    fn event_fields(&self) -> Option<&EventFields> {
        self.event.as_ref().map(|(_, fields)| fields)
    }

    /// The Event Entry of the Event that isn't an Exception, none when the
    /// UID has none.
    fn event_entry(&self) -> Option<EventEntryId> {
        self.event.as_ref().map(|(event_entry, _)| *event_entry)
    }

    /// Whether the Calendar has an Event with the UID, an Exception without
    /// its Recurring Event too.
    pub fn exists(&self) -> bool {
        self.event.is_some() || !self.exceptions.is_empty()
    }

    /// The zone a new version's floating times are read in (ADR 0007,
    /// rule 2): the Pinned Zone of the Event that isn't an Exception if it
    /// has one, otherwise of the first Exception by ID that has one; the
    /// order of [`Store::pinned_zones`].
    ///
    /// [`Store::pinned_zones`]: crate::store::Store::pinned_zones
    pub fn pinned_zone(&self) -> Option<Tz> {
        let event = self.event_fields().into_iter();
        let exceptions = self.exceptions.iter().map(|exception| &exception.fields);
        event.chain(exceptions).find_map(EventFields::pinned_zone)
    }

    /// The Recurring Event, none when the Event doesn't repeat or is gone.
    fn recurring(&self) -> Option<&EventFields> {
        self.event_fields().filter(|fields| fields.rule().is_some())
    }

    /// The time of the Event that isn't an Exception, none when it repeats
    /// or the UID has none.
    pub fn single_times(&self) -> Option<EventTimes> {
        (self
            .recurring()
            .is_none()
            .then(|| self.schedule())
            .flatten())
        .map(|schedule| *schedule.times())
    }

    /// The Event that isn't an Exception, of Events known to have one: the
    /// Recurring Event, for the changes only a Recurring Event has, or in a
    /// scope the Event its changed Occurrences became, which may not repeat
    /// any more.
    fn recurring_event(&self) -> &EventFields {
        self.event_fields()
            .expect("Events loaded with the Event that isn't an Exception")
    }

    /// The Event Entry of [`Loaded::recurring_event`], of Events known to
    /// have one.
    fn recurring_event_entry(&self) -> EventEntryId {
        self.event_entry()
            .expect("Events loaded with the Event that isn't an Exception")
    }

    /// Makes `incoming`, a new version from a file with its Exceptions, the
    /// Events with the UID, adding it if the Calendar has none (ticket 255).
    /// Exceptions are paired by Occurrence, in the form `incoming`'s start
    /// gives them ([`Loaded::pair`]): those `incoming` has replace them or
    /// are added. The others are deleted, those that name no Occurrence
    /// ([`Loaded::kind_of_exception`]) too. Returns the Exceptions lost,
    /// whether `incoming` repeats or not: each stored one deleted counts
    /// removed, or left out where `incoming` has an Exception for its
    /// Occurrence, and each of `incoming`'s not written counts left out.
    pub fn take(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        incoming: &ImportedEvent,
    ) -> Result<ExceptionsLost> {
        let start = Some(&incoming.schedule);
        let pairing = self.pair(std::iter::once(incoming).chain(&incoming.exceptions), start);
        let kept: BTreeSet<_> = (pairing.paired.iter())
            .filter_map(|(_, occurrence, _)| occurrence.as_ref())
            .collect();
        // `incoming` and its Exceptions, less those paired: the Event that
        // isn't an Exception always is, as the only one without a
        // recurrence ID.
        let mut lost = ExceptionsLost {
            removed: 0,
            left_out: 1 + incoming.exceptions.len() - pairing.paired.len(),
        };
        for (occurrence, stored) in &pairing.exceptions_left {
            snapshot_writer.delete(stored.event_entry)?;
            if kept.contains(occurrence) {
                lost.left_out += 1;
            } else {
                lost.removed += 1;
            }
        }
        // After the deletions, as one written may take the recurrence ID of
        // one deleted.
        self.write_paired(snapshot_writer, &pairing.paired)?;
        Ok(lost)
    }

    /// Makes `incoming`, the Exceptions with the UID from a file without
    /// their Recurring Event, Events with the UID: Exceptions of their
    /// Recurring Event if they have one, otherwise each an Event of its own
    /// (ticket 88). Their recurrence IDs take the form of the start of the
    /// Event that isn't an Exception, if they have one (ADR 0022), and each
    /// replaces the Exception for the same Occurrence ([`Loaded::pair`]) or
    /// is added; the others stay. Taken together, as one form may name one
    /// Occurrence for several, of which the latest is written (ticket 284).
    /// Returns the Exceptions lost: none removed, as no stored one is
    /// deleted, and each of `incoming` not written left out.
    pub fn take_exceptions(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        incoming: &[&ImportedEvent],
    ) -> Result<ExceptionsLost> {
        let pairing = self.pair(incoming.iter().copied(), self.schedule());
        self.write_paired(snapshot_writer, &pairing.paired)?;
        Ok(ExceptionsLost {
            removed: 0,
            left_out: incoming.len() - pairing.paired.len(),
        })
    }

    /// Pairs `incoming`, new versions of Events with the UID, with the
    /// stored ones by Occurrence, their recurrence IDs in the form the
    /// Event Schedule `schedule` of the Event that isn't an Exception gives
    /// them, or without one when there is none (ADR 0022): an Event that isn't an
    /// Exception with the stored one, an Exception with the stored Exception
    /// for the same Occurrence. Of several incoming for one Occurrence, the
    /// latest is kept ([`latest`]).
    fn pair<'a, 'b>(
        &'a self,
        incoming: impl IntoIterator<Item = &'b ImportedEvent>,
        schedule: Option<&EventSchedule>,
    ) -> Pairing<'a, 'b> {
        let mut event = (self.event.as_ref()).map(|(event_entry, fields)| (*event_entry, fields));
        // A list, not a map, as several may have one form: each with its
        // form, and whether it is the first of that form, the one an
        // incoming Event for its Occurrence pairs with.
        let mut exceptions: Vec<_> = (Self::conformed_exceptions(&self.exceptions, schedule)
            .into_iter())
        .map(|(stored, form, first)| (form, first, stored))
        .collect();
        let incoming: Vec<&ImportedEvent> = incoming.into_iter().collect();
        let ids: Vec<&RecurrenceId> = (incoming.iter())
            .filter_map(|incoming| incoming.recurrence_id.as_ref())
            .collect();
        let conforming = RecurrenceId::conforming_among(&ids, schedule);
        let incoming = (incoming.into_iter())
            .map(|incoming| (incoming.recurrence_id.as_ref().map(&conforming), incoming));
        let paired = latest(incoming)
            .into_iter()
            .map(|(occurrence, incoming)| {
                let stored = match &occurrence {
                    None => event.take(),
                    Some(key) => (exceptions.iter())
                        .position(|(stored, first, _)| *first && stored == key)
                        .map(|index| {
                            let stored = exceptions.remove(index).2;
                            (stored.event_entry, &stored.fields)
                        }),
                };
                (incoming, occurrence, stored)
            })
            .collect();
        Pairing {
            paired,
            event_left: event,
            exceptions_left: (exceptions.into_iter())
                .map(|(form, _, stored)| (form, stored))
                .collect(),
        }
    }

    /// Writes each of `paired`'s incoming Events over the stored Event it
    /// is paired with, or adds it. ADR 0007's rules 2 and 3 apply. An
    /// Exception's recurrence ID is the one [`Loaded::pair`] gave it, in the
    /// form of the start of the Event that isn't an Exception after the
    /// write (ADR 0022).
    fn write_paired(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        paired: &[Paired<'_, '_>],
    ) -> Result<()> {
        let event = |fields| StoredEvent {
            calendar_id: self.calendar_id,
            fields,
        };
        for (incoming, occurrence, stored) in paired {
            let fields = fields_over(incoming, occurrence.clone());
            match stored {
                Some((stored, _)) => snapshot_writer.replace(*stored, &event(fields))?,
                None => snapshot_writer.create(&self.uid, &event(fields))?,
            };
        }
        Ok(())
    }

    /// Each of `exceptions`, some of these Events' Exceptions, in the order
    /// of their recurrence IDs, with its recurrence ID in the form the Event
    /// Schedule `schedule` of the Event that isn't an Exception gives it
    /// (ADR 0022), and whether it is the first of that form: not one whose
    /// form an earlier one took, as two on one day take one date when an
    /// import or a server makes a timed start all-day. The Occurrence such
    /// a one names is the earlier one's.
    fn conformed_exceptions<'a>(
        exceptions: impl IntoIterator<Item = &'a Exception>,
        schedule: Option<&EventSchedule>,
    ) -> Vec<(&'a Exception, RecurrenceId, bool)> {
        let mut exceptions: Vec<&Exception> = exceptions.into_iter().collect();
        exceptions.sort_by(|a, b| a.recurrence_id.cmp(&b.recurrence_id));
        let ids: Vec<&RecurrenceId> = (exceptions.iter())
            .map(|exception| &exception.recurrence_id)
            .collect();
        let mut conforming = RecurrenceId::conforming_first_wins(&ids, schedule);
        (exceptions.into_iter())
            .map(|exception| {
                let (conformed, first) = conforming(&exception.recurrence_id);
                (exception, conformed, first)
            })
            .collect()
    }

    /// Writes `fields` as an Exception of `into`, these Events or those they
    /// became, in place of `previous`, one of these Exceptions. Gives back
    /// the Event Entry it wrote: `previous`'s, or a new one under `into`'s
    /// UID.
    fn write_exception(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        previous: &Exception,
        into: &Loaded,
        fields: EventFields,
    ) -> Result<EventEntryId> {
        let event = StoredEvent {
            calendar_id: into.calendar_id,
            fields,
        };
        if into.uid == self.uid {
            snapshot_writer.replace(previous.event_entry, &event)
        } else {
            snapshot_writer.delete(previous.event_entry)?;
            snapshot_writer.create(&into.uid, &event)
        }
    }

    /// The Occurrence Kind of `exception`, one of these Exceptions: single
    /// when it names no Occurrence, as an Event of its own, without their
    /// Recurring Event, or as one that names none of its Occurrences, such
    /// as one for a cancelled Occurrence (ticket 88), and still belongs to
    /// it (ADR 0022). Either way a change or a deletion reaches it alone. A
    /// Recurring Event whose rule doesn't read is its error: which
    /// Occurrence the Exception changes can't be told.
    fn kind_of_exception(&self, exception: &Exception) -> OccurrenceKind {
        self.kind_among(exception, &self.slots_of([exception]))
    }

    /// [`Loaded::kind_of_exception`] of `exception`, looked up in `slots`,
    /// those [`Loaded::slots_of`] gave for it among others.
    fn kind_among(
        &self,
        exception: &Exception,
        slots: &BTreeMap<NaiveDateTime, EventTimes>,
    ) -> OccurrenceKind {
        match self.slot_among(exception, slots) {
            Some(_) => OccurrenceKind::Exception,
            None => OccurrenceKind::Single,
        }
    }

    /// The time the rule of the Recurring Event gives the Occurrence each
    /// of `exceptions`, some of these Exceptions, changed, by the original
    /// start it names; without those that name none
    /// ([`Loaded::kind_of_exception`]). The rule is walked once for all of
    /// them (ticket 268).
    fn slots_of<'a>(
        &self,
        exceptions: impl IntoIterator<Item = &'a Exception>,
    ) -> BTreeMap<NaiveDateTime, EventTimes> {
        let Some(recurring) = self.recurring() else {
            return BTreeMap::new();
        };
        let originals = (exceptions.into_iter())
            .map(|exception| exception.recurrence_id.original_start(recurring.times()));
        rule::occurrences_at(recurring, originals)
    }

    /// The time the rule of the Recurring Event gives the Occurrence that
    /// `exception`, one of these Exceptions, changed, looked up in `slots`,
    /// those [`Loaded::slots_of`] gave for it among others.
    fn slot_among(
        &self,
        exception: &Exception,
        slots: &BTreeMap<NaiveDateTime, EventTimes>,
    ) -> Option<EventTimes> {
        let recurring = self.recurring()?;
        let original = exception.recurrence_id.original_start(recurring.times());
        slots.get(&original).copied()
    }

    /// The Exception that changed the Occurrence `recurrence_id`, if there
    /// is one.
    fn exception_at(&self, recurrence_id: &RecurrenceId) -> Option<&Exception> {
        (self.exception_index_at(recurrence_id)).map(|index| &self.exceptions[index])
    }

    /// Where [`Loaded::exception_at`]'s Exception is among `exceptions`.
    fn exception_index_at(&self, recurrence_id: &RecurrenceId) -> Option<usize> {
        (self.exceptions.iter()).position(|exception| exception.recurrence_id == *recurrence_id)
    }

    /// Cancels the Occurrence with the original start `original` of the
    /// Recurring Event, which it must have: the Occurrence becomes a
    /// cancelled Exception, and an Exception that changed it is deleted.
    fn cancel(&self, snapshot_writer: &mut SnapshotWriter, original: NaiveDateTime) -> Result<()> {
        let fields = self.recurring_event();
        let cancelled = RecurrenceId::of_start(original, fields.times());
        for exception in &self.exceptions {
            if exception.recurrence_id == cancelled {
                snapshot_writer.delete(exception.event_entry)?;
            }
        }
        snapshot_writer
            .replace(
                self.recurring_event_entry(),
                &StoredEvent {
                    calendar_id: self.calendar_id,
                    fields: EventFields {
                        schedule: fields.schedule.excluding([original]),
                        ..fields.clone()
                    },
                },
            )
            .map(drop)
    }

    /// Deletes the Events with the UID, the Event and every Exception.
    pub fn delete_all(&self, snapshot_writer: &mut SnapshotWriter) -> Result<()> {
        let exceptions = self
            .exceptions
            .iter()
            .map(|exception| exception.event_entry);
        for event_entry in self.event_entry().into_iter().chain(exceptions) {
            snapshot_writer.delete(event_entry)?;
        }
        Ok(())
    }

    /// The UID these Events share.
    pub fn uid(&self) -> &str {
        &self.uid
    }

    /// Pairs `server`, the Events of the UID's Server Object as read, with
    /// these Events by Occurrence ([`Loaded::pair`]), their recurrence IDs
    /// in the form the Recurring Event among these gives them,
    /// or else the one `server` holds (ADR 0022), as the CalDAV resource to
    /// send is built from them. An Exception keeps its original start when
    /// its Recurring Event's timing changes (ticket 259), so `server`'s
    /// pair by it in that form, as a change in a scope conforms these
    /// Events', and their `VEVENT`s keep what FreeCal doesn't show. With no
    /// Server Object, `server` is empty and each of these Events is left.
    pub fn pair_with_server<'a>(&'a self, server: &[ImportedEvent]) -> Result<ServerPairing<'a>> {
        let held = server
            .iter()
            .find(|event| event.recurrence_id.is_none() && event.rule().is_some())
            .map(|event| &event.schedule);
        let recurring = self.recurring().map(|fields| &fields.schedule).or(held);
        let pairing = self.pair(server, recurring);
        let mut paired = vec![None; server.len()];
        for (incoming, _, stored) in pairing.paired {
            let index = server
                .iter()
                .position(|event| std::ptr::eq(event, incoming));
            if let (Some(index), Some((_, fields))) = (index, stored) {
                paired[index] = Some(fields);
            }
        }
        let event_left = pairing.event_left.map(|(_, fields)| fields);
        let exceptions_left = pairing
            .exceptions_left
            .into_iter()
            .map(|(_, left)| &left.fields);
        Ok(ServerPairing {
            paired,
            left: event_left.into_iter().chain(exceptions_left).collect(),
            recurring: recurring.map(|schedule| *schedule.times()),
        })
    }
}

/// The Events of a UID's Server Object paired with its stored Events by
/// Occurrence ([`Loaded::pair_with_server`]).
pub(crate) struct ServerPairing<'a> {
    /// For each Event of the Server Object, in its order, the stored Event
    /// for its Occurrence; none when the UID holds none, or when another
    /// Event of the Server Object, a later revision of the same Occurrence
    /// ([`latest`]), took it.
    pub paired: Vec<Option<&'a EventFields>>,
    /// The stored Events no Event of the Server Object paired with: the one
    /// that isn't an Exception first, then the Exceptions in the order they
    /// were added.
    pub left: Vec<&'a EventFields>,
    /// The time of the Recurring Event they were paired against, none when
    /// neither holds one.
    pub recurring: Option<EventTimes>,
}

/// What a change handed an Occurrence Identity and the Snapshot it was
/// read at finds of its Occurrence ([`Opened::find_as_read`]).
pub(crate) enum AsRead {
    /// Its parts as they were read.
    Current(Opened),
    /// Changed since; `read`, its parts at the read.
    Changed {
        opened: Opened,
        read: Box<OccurrenceParts>,
    },
    /// Its Event Entry deleted since; `read`, the Entry Version read of it,
    /// none where it had none then, the read being untrusted.
    Deleted { read: Option<UidEvent> },
}

/// An Occurrence as a change or a count is handed it, by the Occurrence
/// Reference it was read with: its identity and the Occurrence Kind read
/// with it, and the call of the core interface it was handed to, which a
/// bug's panic names (ADR 0021, "A call the window never makes"). The
/// Snapshot the read was made at is handed beside it, to the Snapshot
/// Writer for a change ([`SnapshotWriter::read`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handed<'a> {
    pub identity: &'a OccurrenceIdentity,
    pub kind: OccurrenceKind,
    pub call: &'static str,
}

impl<'a> Handed<'a> {
    /// The identity and kind of `reference`, handed to the `Core` method
    /// named `call`.
    pub fn of(reference: &'a OccurrenceReference, call: &'static str) -> Self {
        Self {
            identity: &reference.identity,
            kind: reference.kind,
            call,
        }
    }
}

/// The Occurrence Kinds a way into the core takes in the Occurrence
/// Reference it is handed, as the window hands them ([`Opened::find_as_read`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TakenKinds {
    /// A change alone, which asks no Scope Prompt: single.
    Single,
    /// A change in a scope, its counts and the deletion of one Occurrence:
    /// an Occurrence of the rule or an Exception.
    InASeries,
    /// The deletion of an Event: any.
    Any,
}

impl TakenKinds {
    fn takes(self, kind: OccurrenceKind) -> bool {
        match self {
            Self::Single => kind == OccurrenceKind::Single,
            Self::InASeries => kind != OccurrenceKind::Single,
            Self::Any => true,
        }
    }
}

/// What an Occurrence Identity names among the Events of its UID at one
/// Snapshot ([`Opened::named`]).
enum Named {
    /// Its Event Entry, itself one Occurrence: a single Event or an
    /// Exception, of the Occurrence Kind given.
    Itself(OccurrenceKind),
    /// The Occurrence of the rule its recurrence ID names, with its times.
    OfTheRule(EventTimes),
    /// The Occurrence its recurrence ID names, which the Exception at that
    /// index of the Exceptions changed.
    Changed(usize),
    /// No Occurrence: a Recurring Event's ID alone, a recurrence ID with an
    /// Exception's ID, in another form than FreeCal gives, or one the rule
    /// doesn't give.
    Nothing,
}

/// An Occurrence's parts at one Snapshot, the Entry
/// Versions a change to it alone writes over: that of the Event Entry
/// without a recurrence ID in its Calendar and UID, and that of the
/// Exception at the Occurrence's recurrence ID, each or none.
pub(crate) struct OccurrenceParts {
    pub event: Option<UidEvent>,
    pub exception: Option<UidEvent>,
}

impl OccurrenceParts {
    /// The parts of the Occurrence `identity` among `events`, those of its
    /// Calendar and UID at one Snapshot: the Exception is the identity's own
    /// Event Entry where that is an Exception, else the first at its
    /// recurrence ID, compared as [`Loaded::exception_at`] compares.
    fn of(events: Vec<UidEvent>, identity: &OccurrenceIdentity) -> Self {
        let mut event = None;
        let mut own = None;
        let mut at_named = None;
        for part in events {
            match &part.fields.recurrence_id {
                None => event = Some(part),
                Some(_) if part.event_entry == identity.event => own = Some(part),
                Some(recurrence_id) => {
                    if at_named.is_none() && identity.recurrence_id.as_ref() == Some(recurrence_id)
                    {
                        at_named = Some(part);
                    }
                }
            }
        }
        Self {
            event,
            exception: own.or(at_named),
        }
    }

    /// Their Event Entries, that without a recurrence ID's and the
    /// Exception's.
    fn event_entries(&self) -> [Option<EventEntryId>; 2] {
        [&self.event, &self.exception].map(|part| part.as_ref().map(|part| part.event_entry))
    }

    /// Their contents, keyed as the Event Comparison keys them.
    pub(crate) fn versions(&self) -> UidVersions {
        let parts = [&self.event, &self.exception];
        uid_versions(parts.into_iter().flatten().map(|part| &part.fields))
    }
}

/// The versions of one UID of `fields`, current together at one Snapshot:
/// at most one without recurrence ID and one Exception per recurrence ID,
/// as the Local Store holds them (`event_entry_not_exception`,
/// `entry_version_span_one_current_exception`).
pub(crate) fn uid_versions<'a>(fields: impl Iterator<Item = &'a EventFields>) -> UidVersions {
    UidVersions::new(fields.map(|fields| EntryVersionContent::of_row(fields.clone())))
        .expect("one version without a recurrence ID and one per recurrence ID at most")
}

/// An Event as the window gives it, loaded: a single Event, a Recurring
/// Event or one of its Exceptions.
pub(crate) struct Opened {
    loaded: Loaded,
    /// Which of `loaded`'s Exceptions it is, by index; none when it is
    /// their Event.
    exception: Option<usize>,
}

impl Opened {
    /// The current Event of the Event Entry `id`, as the window gives it,
    /// among the Events of its Calendar and UID. An ID that names no Event
    /// Entry, or one without a current Event, deleted or dropped, is
    /// [`CoreError::EventNotFound`]: IDs aren't given out again
    /// (`AUTOINCREMENT`), and the Event is found by its ID among its UID's,
    /// so it never names another Event.
    pub fn load(source: &impl Source, id: EventEntryId) -> Result<Self> {
        let (calendar_id, uid) = source
            .calendar_and_uid_of(id)?
            .ok_or(CoreError::EventNotFound)?;
        let loaded = Loaded::of_uid(source, calendar_id, &uid)?;
        Self::among(loaded, id).ok_or(CoreError::EventNotFound)
    }

    /// The Event of the Event Entry `id` among `loaded`, none where they
    /// hold none.
    fn among(loaded: Loaded, id: EventEntryId) -> Option<Self> {
        let exception = if loaded.event_entry() == Some(id) {
            None
        } else {
            let found =
                (loaded.exceptions.iter()).position(|exception| exception.event_entry == id);
            Some(found?)
        };
        Some(Self { loaded, exception })
    }

    /// The Event the Occurrence `handed` names belongs to, as
    /// [`Opened::load`] finds it, if its parts are as they were at the
    /// Snapshot `read`; [`CoreError::ChangedSinceRead`] if not, with the
    /// Field Groups the later change touched on it
    /// ([`Opened::touched_since`]), or as deleted or unknown. `handed` is
    /// judged as [`Opened::find_as_read`] judges it, by the kinds `taken`.
    pub fn load_as_read(
        source: &impl Source,
        handed: Handed,
        read: SnapshotId,
        taken: TakenKinds,
    ) -> Result<Self> {
        let named = handed.identity.recurrence_id.as_ref();
        let meanwhile = match Self::find_as_read(source, handed, read, taken)? {
            AsRead::Current(opened) => return Ok(opened),
            AsRead::Changed { opened, read } => Meanwhile::Changed {
                groups: opened.touched_since(&read, named),
            },
            AsRead::Deleted { .. } => Meanwhile::Deleted,
        };
        Err(CoreError::ChangedSinceRead(meanwhile))
    }

    /// What a change handed the Occurrence `handed`, read at the Snapshot
    /// `read`, finds of it, the one check of every Occurrence Reference a
    /// change or a count hands back: the Event it belongs to with the
    /// Occurrence's parts ([`OccurrenceParts`]) as they were at `read`, or
    /// changed since, with its parts then; or its Event Entry deleted since,
    /// with the Entry Version read of it. An Undo that brings back the Entry
    /// Versions read makes them current again (ADR 0027). An identity that
    /// names no Event Entry is [`CoreError::EventNotFound`]; a Snapshot the
    /// Local Store can't tell the Event at, newer than the newest made or
    /// older than the History Horizon, is refused as [`Meanwhile::Unknown`],
    /// `read` being untrusted. Any other that doesn't name an Occurrence at
    /// `read`, of the Occurrence Kind handed with it and one of the kinds
    /// `taken`, is one no read gave, which the window never
    /// hands: a bug, so it panics with a fixed text naming the call
    /// ([`Handed::call`]) inside the Database Transaction, which is
    /// rolled back, and FreeCal stops (ADR 0021, "A call the window never
    /// makes").
    pub fn find_as_read(
        source: &impl Source,
        handed: Handed,
        read: SnapshotId,
        taken: TakenKinds,
    ) -> Result<AsRead> {
        let identity = handed.identity;
        let Some((calendar_id, uid)) = source.calendar_and_uid_of(identity.event)? else {
            return Err(CoreError::EventNotFound);
        };
        let events_then = (source.events_with_uid_at(calendar_id, &uid, read)?)
            .ok_or(CoreError::ChangedSinceRead(Meanwhile::Unknown))?;
        let then = Loaded::sorted(calendar_id, uid, events_then.clone());
        let kind_then =
            (Self::among(then, identity.event)).and_then(|then| then.kind_named(identity));
        if kind_then.is_none_or(|kind| kind != handed.kind || !taken.takes(kind)) {
            let call = handed.call;
            panic!("a bug: {call} was handed an Occurrence Reference no read gave");
        }
        let opened = match Self::load(source, identity.event) {
            Ok(opened) => opened,
            Err(CoreError::EventNotFound) => {
                let read =
                    (events_then.into_iter()).find(|then| then.event_entry == identity.event);
                return Ok(AsRead::Deleted { read });
            }
            Err(error) => return Err(error),
        };
        let parts = OccurrenceParts::of(events_then, identity);
        if opened.is_as_read(identity.recurrence_id.as_ref(), &parts) {
            return Ok(AsRead::Current(opened));
        }
        let read = Box::new(parts);
        Ok(AsRead::Changed { opened, read })
    }

    /// The Field Groups the change since the read `read` touched on the
    /// Occurrence `named`, or on the opened Event where none is named, as
    /// [`touched_groups`] counts them over its Entry Versions without
    /// recurrence ID and of the Exception.
    pub fn touched_since(
        &self,
        read: &OccurrenceParts,
        named: Option<&RecurrenceId>,
    ) -> Vec<FieldGroup> {
        touched_groups(&read.versions(), &self.versions_at(named))
    }

    /// The Occurrence `named`'s current versions, or the opened Event's
    /// where none is named: that of the Event that isn't an Exception and
    /// that of the Exception, each or none.
    pub(crate) fn versions_at(&self, named: Option<&RecurrenceId>) -> UidVersions {
        let parts = [
            self.loaded.event_fields(),
            self.exception_of(named).map(|exception| &exception.fields),
        ];
        uid_versions(parts.into_iter().flatten())
    }

    /// The Exception among the Occurrence `named`'s parts, or the opened
    /// Event's where none is named: the opened Exception, else the one at
    /// `named`, compared as [`Loaded::exception_at`] compares.
    fn exception_of(&self, named: Option<&RecurrenceId>) -> Option<&Exception> {
        match self.exception() {
            Some(own) => Some(own),
            None => named.and_then(|named| self.loaded.exception_at(named)),
        }
    }

    /// Whether the Occurrence `named`'s parts, or the opened Event's where
    /// none is named, are those `read` holds: the same Event Entries, each
    /// still at the Entry Version read.
    fn is_as_read(&self, named: Option<&RecurrenceId>, read: &OccurrenceParts) -> bool {
        let exception = self
            .exception_of(named)
            .map(|exception| exception.event_entry);
        let same_entries = [self.loaded.event_entry(), exception] == read.event_entries();
        let mut versions_read = [&read.event, &read.exception].into_iter().flatten();
        same_entries && versions_read.all(|part| self.loaded.versions.holds(part))
    }

    /// The Event the Occurrence of a Recurring Event `handed` belongs to,
    /// and the Occurrence's recurrence ID: an Exception's own for an
    /// Exception's ID, the identity's for an Occurrence of the rule.
    /// Refused where it changed since the Snapshot `read`, judged as an
    /// Occurrence in a series ([`Opened::load_as_read`],
    /// [`TakenKinds::InASeries`]), so that it names now what it named then.
    pub fn load_occurrence_as_read(
        source: &impl Source,
        handed: Handed,
        read: SnapshotId,
    ) -> Result<(Self, RecurrenceId)> {
        let opened = Self::load_as_read(source, handed, read, TakenKinds::InASeries)?;
        let recurrence_id = match (opened.exception(), &handed.identity.recurrence_id) {
            (Some(own), None) => own.recurrence_id.clone(),
            (None, Some(named)) => named.clone(),
            _ => unreachable!("an Occurrence in a series, as read"),
        };
        Ok((opened, recurrence_id))
    }

    /// The Occurrence Kind of the Occurrence `identity`, whose Event this
    /// is, names here ([`Opened::named`]); none where it names none of
    /// these Events' Occurrences as itself.
    fn kind_named(&self, identity: &OccurrenceIdentity) -> Option<OccurrenceKind> {
        match self.named(identity) {
            Named::Itself(kind) => Some(kind),
            Named::OfTheRule(_) => Some(OccurrenceKind::OfTheRule),
            Named::Changed(_) | Named::Nothing => None,
        }
    }

    /// What the Occurrence Identity `identity`, whose Event this is, names
    /// among these Events. An identity without a recurrence ID names its
    /// Event Entry where that is itself one Occurrence, a single Event or
    /// an Exception; a Recurring Event's ID alone names none. One with a
    /// recurrence ID names, with a Recurring Event's ID, the Occurrence the
    /// Exception standing at it changed, compared as it is, which an
    /// Exception of an Event that stopped repeating is too, else the
    /// Occurrence of the rule at it, in the form FreeCal gives it
    /// ([`RecurrenceId::original_start_named`]). The recurrence IDs are
    /// compared as text (ADR 0022, "Compared as text"): the Local Store
    /// holds each in its one form.
    fn named(&self, identity: &OccurrenceIdentity) -> Named {
        let Some(named) = &identity.recurrence_id else {
            return match self.kind() {
                OccurrenceKind::OfTheRule => Named::Nothing,
                kind => Named::Itself(kind),
            };
        };
        if self.is_exception() {
            return Named::Nothing;
        }
        if let Some(index) = self.loaded.exception_index_at(named) {
            return Named::Changed(index);
        }
        let Some(recurring) = self.loaded.recurring() else {
            return Named::Nothing;
        };
        let Ok(original) = named.original_start_named(recurring.times()) else {
            return Named::Nothing;
        };
        match rule::occurrence_at(recurring, original) {
            Some(times) => Named::OfTheRule(times),
            None => Named::Nothing,
        }
    }

    /// The details of the Occurrence `identity`, in the Display Time Zone
    /// `zone`, with whether `store` finds guests for its UID, as
    /// [`Opened::named`] names it: an Event Entry that is itself one
    /// Occurrence as it is, an Occurrence of the rule, or the Exception
    /// that changed the Occurrence since, which the details follow, with
    /// that Exception's identity. [`CoreError::EventNotFound`] where the
    /// Event is gone; [`CoreError::OccurrenceNotFound`] where the Event is
    /// current but the identity names none of its Occurrences: a Recurring
    /// Event's ID alone, as when a single Event started repeating, a
    /// recurrence ID the rule no longer gives, or one that doesn't fit its
    /// Event, as when the Recurring Event stopped repeating and no
    /// Exception stands at it. Every reference the details give is one a
    /// change takes ([`Opened::find_as_read`]).
    pub fn load_details(
        store: &DatabaseTransaction,
        zone: Tz,
        identity: &OccurrenceIdentity,
    ) -> Result<OccurrenceDetails> {
        let opened = Self::load(&**store, identity.event)?;
        match opened.named(identity) {
            Named::Itself(_) => opened.to_details(store, zone, None),
            Named::OfTheRule(times) => {
                let occurrence = (identity.clone(), times);
                opened.to_details(store, zone, Some(occurrence))
            }
            Named::Changed(index) => {
                let followed = Self {
                    exception: Some(index),
                    ..opened
                };
                followed.to_details(store, zone, None)
            }
            Named::Nothing => Err(CoreError::OccurrenceNotFound),
        }
    }

    /// The opened Exception, none when it isn't one.
    fn exception(&self) -> Option<&Exception> {
        self.exception.map(|index| &self.loaded.exceptions[index])
    }

    /// The Exception that changed the Occurrence with the recurrence ID
    /// `named`, compared as it is, none when no Exception did. An opened
    /// Exception names its own Occurrence only: another recurrence ID names
    /// no Occurrence (`OccurrenceNotFound`), as an ID that names no Event names none.
    fn exception_named(&self, named: &RecurrenceId) -> Result<Option<&Exception>> {
        match self.exception() {
            Some(own) if own.recurrence_id != *named => Err(CoreError::OccurrenceNotFound),
            Some(own) => Ok(Some(own)),
            None => Ok(self.loaded.exception_at(named)),
        }
    }

    /// Whether a change to its Event Entry changes it alone: a single Event
    /// or an Exception, not a Recurring Event, which is changed in a scope
    /// (ADR 0020, "No Recurring Event is opened whole").
    pub(crate) fn changes_alone(&self) -> bool {
        self.exception().is_some() || self.loaded.recurring().is_none()
    }

    fn is_exception(&self) -> bool {
        self.exception.is_some()
    }

    /// Its Occurrence Kind, that of each of its Occurrences for a Recurring
    /// Event: an Occurrence of the rule.
    fn kind(&self) -> OccurrenceKind {
        match self.exception() {
            Some(exception) => self.loaded.kind_of_exception(exception),
            None if self.loaded.recurring().is_some() => OccurrenceKind::OfTheRule,
            None => OccurrenceKind::Single,
        }
    }

    /// Why it stands apart from its series ([`Apart`]), given its Occurrence Kind
    /// `kind`: none unless it is a single-kind Exception, so the reason and
    /// the kind follow one rule.
    fn apart(&self, kind: OccurrenceKind) -> Option<Apart> {
        if !self.is_exception() || kind != OccurrenceKind::Single {
            None
        } else if self.loaded.recurring().is_none() {
            Some(Apart::OfItsOwn)
        } else {
            Some(Apart::NamesNoOccurrence)
        }
    }

    /// Its Calendar.
    pub fn calendar_id(&self) -> CalendarId {
        self.loaded.calendar_id
    }

    /// Its UID, which the Server Object it belongs to holds (ADR 0015).
    pub fn uid(&self) -> &str {
        self.loaded.uid()
    }

    /// Its Event Entry, the ID the window names it by and the core reads its
    /// "made by" and History by (ADR 0023, "Consequences").
    pub fn event_entry(&self) -> EventEntryId {
        match self.exception() {
            Some(exception) => exception.event_entry,
            None => self
                .loaded
                .event_entry()
                .expect("the opened Event loaded as the Event"),
        }
    }

    fn fields(&self) -> &EventFields {
        match self.exception() {
            Some(exception) => &exception.fields,
            None => self
                .loaded
                .event_fields()
                .expect("the opened Event loaded as the Event"),
        }
    }

    /// The details of the opened Event as the window shows them, in the
    /// Display Time Zone `zone`, with whether `store` finds guests for its
    /// UID; with `occurrence`, of that Occurrence of the opened Recurring
    /// Event's rule, by its identity and times. An Exception of the kind
    /// Exception repeats with its Recurring Event, which the editor can
    /// change from it.
    fn to_details(
        &self,
        store: &DatabaseTransaction,
        zone: Tz,
        occurrence: Option<(OccurrenceIdentity, EventTimes)>,
    ) -> Result<OccurrenceDetails> {
        let fields = self.fields();
        let kind = self.kind();
        let repeats = match self.loaded.recurring() {
            Some(recurring) if kind == OccurrenceKind::Exception => recurring,
            _ => fields,
        };
        let (repeat, custom_repeat) = rule::repeat_of(repeats);
        let (identity, times) = match occurrence {
            Some((identity, times)) => (identity, times),
            None => (
                OccurrenceIdentity::of_event(self.event_entry()),
                *fields.times(),
            ),
        };
        let snapshot = store.read_snapshot()?;
        Ok(OccurrenceDetails {
            reference: OccurrenceReference {
                identity,
                snapshot,
                kind,
            },
            calendar_id: self.loaded.calendar_id,
            title: fields.title.clone(),
            shown_times: times.to_shown(zone),
            location: fields.location(),
            description: fields.description(),
            pinned_zone: fields.pinned_zone().map(|zone| zone.name().to_owned()),
            repeat,
            custom_repeat,
            repeat_editable: !self.is_exception() || kind == OccurrenceKind::Exception,
            apart: self.apart(kind),
            has_guests: store.has_guests(self.loaded.calendar_id, &self.loaded.uid)?,
            unsent_change: self.unsent_change(store)?,
            made_by: store.made_by(self.event_entry())?,
        })
    }

    /// The opened Event's Unsent Change, as `store` keeps it
    /// ([`UnsentChange::of_event`]).
    pub fn unsent_change(&self, store: &Store) -> Result<Option<UnsentChange>> {
        let kept = store.unsent_changes_of(self.loaded.calendar_id, &self.loaded.uid)?;
        Ok(UnsentChange::of_event(&kept, self.exception()))
    }

    /// Deletes the Event, and with a Recurring Event or one of its
    /// Exceptions, the whole Recurring Event with all its Exceptions. An
    /// Event of the kind single, an Exception that names no Occurrence too,
    /// goes alone.
    pub fn delete(&self, snapshot_writer: &mut SnapshotWriter) -> Result<()> {
        match self.kind() {
            OccurrenceKind::OfTheRule | OccurrenceKind::Exception => {
                self.loaded.delete_all(snapshot_writer)
            }
            OccurrenceKind::Single => snapshot_writer.delete(self.event_entry()),
        }
    }
}

/// Deletes the Event of the Occurrence `handed`, of any Occurrence Kind,
/// as [`Opened::delete`] does, refused where it changed since the Snapshot
/// `snapshot_writer` was handed as read ([`Opened::load_as_read`]).
pub(crate) fn delete_event(snapshot_writer: &mut SnapshotWriter, handed: Handed) -> Result<()> {
    let read = snapshot_writer.read();
    Opened::load_as_read(snapshot_writer, handed, read, TakenKinds::Any)?.delete(snapshot_writer)
}

/// Cancels the Occurrence of a Recurring Event `handed`, an Occurrence of
/// the rule or an Exception, refused where it changed since the Snapshot
/// `snapshot_writer` was handed as read
/// ([`Opened::load_occurrence_as_read`]), and leaves the rest of the
/// Recurring Event in place: the Occurrence becomes a cancelled Exception,
/// and an Exception that changed it is deleted.
pub(crate) fn cancel_occurrence(
    snapshot_writer: &mut SnapshotWriter,
    handed: Handed,
) -> Result<()> {
    let read = snapshot_writer.read();
    let (opened, cancelled) = Opened::load_occurrence_as_read(snapshot_writer, handed, read)?;
    // As read, where the Occurrence was one of the Recurring Event's.
    let recurring = (opened.loaded.recurring())
        .expect("an Occurrence in a series, as read, with its Recurring Event");
    let original = cancelled.original_start(recurring.times());
    opened.loaded.cancel(snapshot_writer, original)
}

/// Creates an Event from the editor's `draft`, with times in the Display
/// Time Zone `zone`: a Recurring Event when the draft repeats. Returns its
/// Event Entry's ID.
pub(crate) fn create_event(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    draft: EventDraft,
) -> Result<EventEntryId> {
    let draft = draft.into_managed_text();
    let times = EventTimes::new(draft.shown_times, zone)?;
    let schedule = match draft.repeat {
        Some(repeat) => rule::schedule_for(repeat, None, &times)?,
        None => EventSchedule::once(times),
    };
    let event = StoredEvent {
        calendar_id: draft.calendar_id,
        fields: EventFields {
            title: draft.title,
            schedule,
            location: draft.location,
            // HTML when it looks like it, as the reader takes it.
            description_html: looks_like_html(&draft.description),
            description: draft.description,
            zone_pinned: false,
            recurrence_id: None,
        },
    };
    snapshot_writer.create(&new_uid(), &event)
}

/// The Occurrences of shown Calendars on the dates `from` up to `to`
/// (exclusive), in the Display Time Zone `zone` and ordered by start.
/// Recurring Events are expanded here, in wall time in their Event Time
/// Zone, and their Exceptions stand in for the Occurrences they changed:
/// of several for one Occurrence, as another program may have written, the
/// first by ID, paired by Occurrence. An Occurrence of the rule is identified
/// by its Recurring Event's ID and its original start in the form of its
/// Recurring Event's start (ADR 0022), any other by its Event's ID alone
/// ([`OccurrenceIdentity`]). Each says since when its Event has an
/// Unsent Change, if it has one.
pub(crate) fn occurrences(
    store: &DatabaseTransaction,
    from: NaiveDate,
    to: NaiveDate,
    zone: Tz,
) -> Result<Vec<Occurrence>> {
    let range = StoredRange::new(from, to, zone);
    // One read, so one Snapshot for every Occurrence.
    let snapshot = store.read_snapshot()?;
    let mut occurrences = Vec::new();
    // The Events with each UID, loaded once.
    let mut loaded = HashMap::new();
    // The Occurrences the Exceptions of each UID name, found once.
    let mut slots = HashMap::new();
    // The Unsent Changes of each UID, read once, only for the UIDs shown,
    // so that one that doesn't read fails only the ranges that show it.
    let mut unsent = HashMap::new();
    for event in store.shown_events_in(&range)? {
        let written = event.write_order;
        let kept = match unsent.entry((event.calendar_id, event.uid.clone())) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert(store.unsent_changes_of(event.calendar_id, &event.uid)?)
            }
        };
        let kept: &[KeptUnsentChange] = kept;
        let (kind, unsent_since) = if event.fields.recurrence_id.is_some() {
            let with_uid = with_uid_of(&mut loaded, store, &event)?;
            // The UID's Entries are read under the same lock on the Local
            // Store as the range (`Core::store`), and every one with a
            // recurrence ID is one of its Exceptions (`Loaded::sorted`).
            let own = (with_uid.exceptions.iter())
                .find(|exception| exception.event_entry == event.event_entry)
                .expect("the Entries of its UID read with it hold the Exception");
            let named = slots
                .entry((event.calendar_id, event.uid.clone()))
                .or_insert_with(|| with_uid.slots_of(&with_uid.exceptions));
            (
                with_uid.kind_among(own, named),
                UnsentChange::of_event(kept, Some(own)),
            )
        } else {
            (OccurrenceKind::Single, UnsentChange::of_event(kept, None))
        };
        let unsent_since = unsent_since.map(|unsent| unsent.since);
        let expanded = match event.fields.rule() {
            None => None,
            Some(_) => {
                let changed: Vec<NaiveDateTime> = with_uid_of(&mut loaded, store, &event)?
                    .exceptions
                    .iter()
                    .map(|exception| exception.recurrence_id.original_start(event.fields.times()))
                    .collect();
                rule::occurrences_in(&event.fields, &changed, &range)
            }
        };
        let occurrence = |times: &EventTimes, identity, kind| -> Result<Occurrence> {
            Ok(Occurrence {
                reference: OccurrenceReference {
                    identity,
                    snapshot,
                    kind,
                },
                calendar_id: event.calendar_id,
                title: event.fields.title.clone(),
                shown_times: times.to_shown(zone),
                has_guests: event.has_guests,
                unsent_since,
            })
        };
        match expanded {
            Some(found) => {
                for (original, times) in found {
                    let start_utc = times.instants().0;
                    // The window gets the recurrence ID in its one form
                    // (ADR 0022).
                    let identity = OccurrenceIdentity {
                        event: event.event_entry,
                        recurrence_id: Some(RecurrenceId::of_start(original, event.fields.times())),
                    };
                    occurrences.push((
                        start_utc,
                        written,
                        occurrence(&times, identity, OccurrenceKind::OfTheRule)?,
                    ));
                }
            }
            None => occurrences.push((
                event.start_utc,
                written,
                occurrence(
                    event.fields.times(),
                    OccurrenceIdentity::of_event(event.event_entry),
                    kind,
                )?,
            )),
        }
    }
    Ok(Occurrence::ordered(occurrences))
}

/// The Events with the UID of `event`, from `loaded` if they are in it,
/// otherwise loaded from `store` into it.
fn with_uid_of<'a>(
    loaded: &'a mut HashMap<(CalendarId, String), Loaded>,
    store: &Store,
    event: &RangeEvent,
) -> Result<&'a Loaded> {
    Ok(match loaded.entry((event.calendar_id, event.uid.clone())) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => entry.insert(Loaded::of_uid(store, event.calendar_id, &event.uid)?),
    })
}

/// Makes `events`, the Events of the UID `uid` that its Corresponding
/// Server Object in the Calendar `calendar_id` holds now (at least one),
/// the UID's Events, and changes no other Event (ADR 0015). Each one it
/// holds replaces the stored Event for the same Occurrence ([`Loaded::pair`]),
/// its recurrence ID in the form the Event that isn't an Exception the
/// Server Object holds gives it, or without one when it holds none (ADR
/// 0022), or is added; the UID's other Events are deleted.
pub(crate) fn propagate_to_events(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    uid: &str,
    events: &[ImportedEvent],
) -> Result<()> {
    let loaded = Loaded::of_uid(snapshot_writer, calendar_id, uid)?;
    // A Server Object holds its whole UID (RFC 4791, 4.1): the Event that
    // isn't an Exception it has, if any, gives the form.
    let start = events
        .iter()
        .find(|event| event.recurrence_id.is_none())
        .map(|event| &event.schedule);
    let pairing = loaded.pair(events, start);
    loaded.write_paired(snapshot_writer, &pairing.paired)?;
    let event_left = pairing.event_left.map(|(event_entry, _)| event_entry);
    let exceptions_left = (pairing.exceptions_left.iter()).map(|(_, stored)| stored.event_entry);
    for event_entry in event_left.into_iter().chain(exceptions_left) {
        snapshot_writer.delete(event_entry)?;
    }
    Ok(())
}

/// Of `versions`, each with the Occurrence it is for, the latest for each
/// Occurrence: the one with the highest `SEQUENCE`, the first of equals.
/// iCalendar allows several, revisions told apart by `SEQUENCE`, so this
/// keeps an Occurrence to one Exception where the schema doesn't.
pub(crate) fn latest<'a, K: PartialEq>(
    versions: impl IntoIterator<Item = (K, &'a ImportedEvent)>,
) -> Vec<(K, &'a ImportedEvent)> {
    let mut kept: Vec<(K, &ImportedEvent)> = Vec::new();
    for (key, version) in versions {
        match kept.iter_mut().find(|(known, _)| *known == key) {
            Some(known) if version.sequence > known.1.sequence => known.1 = version,
            Some(_) => {}
            None => kept.push((key, version)),
        }
    }
    kept
}

/// A new UID for an Event.
pub(crate) fn new_uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// The namespace of [`split_uid`], fixed so that the same Exception gets the
/// same UID on every import.
const SPLIT_UID_NAMESPACE: uuid::Uuid = uuid::uuid!("dc2b078d-19fe-4ed8-9f16-df22dfbaf21c");

/// The UID of the single Event split from the Exception of `uid` at
/// `recurrence_id`, whose UID's Event doesn't repeat: a name-based UUID (v5)
/// of both, so that it meets another UID no more than a random one does
/// ([`new_uid`]), and the same on every import, so that importing the file
/// again finds it. The recurrence ID's text holds no space, so the name
/// tells every pair apart.
pub(crate) fn split_uid(uid: &str, recurrence_id: &RecurrenceId) -> String {
    let name = format!("{} {uid}", recurrence_id.to_text());
    uuid::Uuid::new_v5(&SPLIT_UID_NAMESPACE, name.as_bytes()).to_string()
}

/// An incoming version's fields, as the Local Store holds them.
impl From<&ImportedEvent> for EventFields {
    fn from(incoming: &ImportedEvent) -> Self {
        Self {
            title: incoming.title.clone(),
            schedule: incoming.schedule.clone(),
            location: incoming.location.clone(),
            description: incoming.description.clone(),
            description_html: incoming.description_html,
            zone_pinned: incoming.zone_pinned,
            recurrence_id: incoming.recurrence_id.clone(),
        }
    }
}

/// An incoming version's fields as the new version of an Event, for the
/// same Occurrence, with the recurrence ID `recurrence_id`, in its one form
/// beside the Event that isn't an Exception after the write (ADR 0022). Its
/// floating times were pinned while read, to the zone they keep
/// ([`PinningZones`]).
///
/// [`PinningZones`]: crate::ical::read::PinningZones
fn fields_over(incoming: &ImportedEvent, recurrence_id: Option<RecurrenceId>) -> EventFields {
    EventFields {
        recurrence_id,
        ..EventFields::from(incoming)
    }
}

#[cfg(test)]
mod tests {
    use super::{RecurrenceId, split_uid};

    /// A split Event's UID must stay the same in every version of FreeCal,
    /// or importing the file again makes a second Event: the namespace and
    /// the name are pinned (UUID computed outside FreeCal).
    #[test]
    fn a_split_uid_is_pinned() {
        let rid = RecurrenceId::read("2026-10-06T07:00:00[UTC]").unwrap();
        assert_eq!(
            split_uid("once", &rid),
            "3bbeea68-45d1-588f-9d76-012320e3faad"
        );
    }
}
