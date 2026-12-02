//! Events as the core loads and changes them. An Event is loaded as one
//! value, [`Loaded`], with the other Events of its Calendar that share its
//! UID: a Recurring Event comes with its rule and its Exceptions. The
//! operations that need them all live here, so that only this module pairs
//! Exceptions with their Occurrences, comparing recurrence IDs by Occurrence
//! against the Recurring Event (ADR 0012).
//! Every change the user makes to an Event goes through it: one that
//! doesn't repeat is changed as one Occurrence alone would be (`scope.rs`).
//!
//! Loading from the Local Store serves reads; changes load from a Snapshot
//! Writer and write through it, never the Store (ADR 0018).

mod excluded_dates;
mod recurrence_id;
pub(crate) mod rule;
mod schedule;
mod scope;
mod times;

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use crate::history::SnapshotWriter;
use crate::ical::managed_text;
use crate::ical::read::looks_like_html;
use crate::store::{
    CombinedEventKey, KeptUnsentChange, RangeEvent, Store, StoredEvent, Uid, UidEvent,
};
use crate::sync::SendFailure;
use crate::{CalendarId, CoreError, ImportedEvent, Result, StructuredText};

pub(crate) use excluded_dates::ExcludedDates;
pub(crate) use recurrence_id::{NormalForm, OccurrenceKey, RecurrenceId, in_normal_form};
pub(crate) use rule::RepeatRule;
pub use rule::{Frequency, Repeat, RepeatEnd};
pub(crate) use schedule::EventSchedule;
pub(crate) use scope::{Edit, edit_event, edit_occurrence, exception_counts};
pub use scope::{ExceptionCounts, Scope};
pub(crate) use times::EventId;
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

/// An Event with everything its details and editor show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub combined_event_key: CombinedEventKey,
    pub calendar_id: CalendarId,
    pub title: String,
    pub shown_times: ShownTimes,
    pub location: StructuredText,
    pub description: StructuredText,
    /// The zone FreeCal gave the Event when it arrived with a time of day but
    /// no time zone (ADR 0007), which its details mention.
    pub pinned_zone: Option<String>,
    /// A Recurring Event's repeat rule as the editor shows it, for an
    /// Exception its Recurring Event's; none for an Event that doesn't
    /// repeat, and for a rule the editor can't show, such as an hourly one.
    pub repeat: Option<Repeat>,
    /// Whether the repeat rule has more than `repeat` shows, such as the
    /// weekdays of a weekly rule. Those are kept while the frequency stays.
    pub custom_repeat: bool,
    /// For an Exception, the recurrence ID of the Occurrence of its Recurring
    /// Event that it changed, in the Normal Form, or as obtained without its
    /// Recurring Event; none for every other Event.
    pub recurrence_id: Option<String>,
    /// Whether it has guests, attendees other than the user, which makes
    /// it read-only (spec: "Attendees"). For an Exception, whether its
    /// Recurring Event has, as they are one Event on the server.
    pub has_guests: bool,
    /// Its Unsent Change, for "Not yet synced: <reason>" (spec: "Event
    /// details"); none when it has none.
    pub unsent_change: Option<UnsentChange>,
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
    /// The Unsent Change of the Event Row that is the Exception `exception`,
    /// or none, for one that isn't an Exception. It is found among `kept`,
    /// the Unsent Changes
    /// of its Calendar and UID, comparing by Occurrence against the
    /// Recurring Event at `recurring` (ADR 0012). A `since` that can't be
    /// read counts as the Unix epoch, so that the change still shows, as
    /// one that waited long.
    fn of_event_row(
        kept: &[KeptUnsentChange],
        exception: Option<&Exception>,
        recurring: Option<&EventTimes>,
    ) -> Option<Self> {
        let key = exception.map(|exception| &exception.occurrence_key);
        let found = kept.iter().find(|kept| {
            let rid = kept.recurrence_id.as_ref();
            rid.map(|rid| rid.occurrence_key(recurring)).as_ref() == key
        })?;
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
    /// The key of the Event it belongs to: its Recurring Event, or the
    /// Exception that changed it.
    pub combined_event_key: CombinedEventKey,
    pub calendar_id: CalendarId,
    pub title: String,
    pub shown_times: ShownTimes,
    /// Which Occurrence of a Recurring Event this is: its original start in
    /// the Normal Form (ADR 0012), as text that only the core reads. The
    /// commands that take it find the Occurrence's Exception by comparing
    /// by Occurrence. None for a single Event, and for an
    /// Exception that is an Event of its own: without its Recurring Event,
    /// or changing none of its Occurrences.
    pub recurrence_id: Option<String>,
    /// Whether its Event has guests, which makes it read-only (spec:
    /// "Attendees"), as [`Event::has_guests`] says.
    pub has_guests: bool,
    /// Since when its Event has an Unsent Change, an instant in RFC 3339
    /// UTC, for the dashed outline (spec: "Event chips stay sparse"); none
    /// when it has none. It is its Event's [`Event::unsent_change`]: an
    /// Occurrence that an Exception changed has the Exception's, any other
    /// Occurrence of a Recurring Event the Recurring Event's.
    #[cfg_attr(test, ts(type = "string | null"))]
    pub unsent_since: Option<DateTime<Utc>>,
}

impl Occurrence {
    /// Orders Occurrences, each given with its derived UTC start, by the
    /// date they start on in the Display Time Zone and then by when they
    /// happen, which differs from their wall time in the repeated hour, then
    /// by their Event Row's ID, given with each.
    fn ordered(mut occurrences: Vec<(i64, EventId, Occurrence)>) -> Vec<Occurrence> {
        occurrences.sort_by(|(a_utc, a_id, a), (b_utc, b_id, b)| {
            (a.shown_times.start_date(), a_utc, a_id, &a.recurrence_id).cmp(&(
                b.shown_times.start_date(),
                b_utc,
                b_id,
                &b.recurrence_id,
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
    fn events_with_uid(&self, uid: Uid) -> Result<Vec<UidEvent>>;
}

impl Source for Store {
    fn events_with_uid(&self, uid: Uid) -> Result<Vec<UidEvent>> {
        Store::events_with_uid(self, uid)
    }
}

/// A stored Event: its ID and fields.
type Stored = (EventId, EventFields);

/// A stored Exception: its ID, the Occurrence Key of the Occurrence it
/// changed, computed once against the Recurring Event it is loaded with, if
/// there is one (ADR 0012), and its fields, which hold the recurrence ID as
/// obtained.
struct Exception {
    id: EventId,
    /// Its recurrence ID as obtained, the one `fields` holds.
    obtained: RecurrenceId,
    /// The Occurrence Key of `obtained` against the Recurring Event loaded
    /// with it, if there is one.
    occurrence_key: OccurrenceKey,
    fields: EventFields,
}

/// The Events of a Calendar with one UID, sorted as GLOSSARY has them: the
/// Event that isn't an Exception, a Recurring Event when it has a rule, and
/// the Exceptions. With a Recurring Event they are its own; an Exception
/// whose Recurring Event is gone is an Event of its own.
pub(crate) struct Loaded {
    calendar_id: CalendarId,
    uid: String,
    /// The Event that isn't an Exception, the only one with the UID in its
    /// Calendar, as the Local Store keeps it (ticket 104).
    event: Option<Stored>,
    /// Every Exception with the UID, in the order they were added.
    exceptions: Vec<Exception>,
}

/// An incoming Event with the stored Event it is paired with, if any: its
/// ID and fields.
type Paired<'a, 'b> = (&'b ImportedEvent, Option<(EventId, &'a EventFields)>);

/// Incoming Events paired with the stored Events with their UID
/// ([`Loaded::pair`]).
struct Pairing<'a, 'b> {
    /// Each incoming Event, the latest of several for one Occurrence, with
    /// the stored Event for the same Occurrence.
    paired: Vec<Paired<'a, 'b>>,
    /// The stored Event that isn't an Exception, when no incoming Event
    /// paired with it.
    event_left: Option<EventId>,
    /// The stored Exceptions no incoming Event paired with.
    exceptions_left: Vec<&'a Exception>,
}

/// Which recurrence ID an incoming Event written over a stored one keeps:
/// the form its Server Object holds (ADR 0012). An import keeps the stored
/// one, so that a file giving it in another form leaves no Unsent Change in
/// a form the Server Object doesn't hold; Propagate takes the Server
/// Object's, the incoming one.
#[derive(Clone, Copy)]
enum Kept {
    Stored,
    Incoming,
}

impl Loaded {
    /// The Events of a Calendar with the UID `uid`, as an Incoming Sync or an
    /// import finds them.
    pub fn of_uid(source: &impl Source, calendar_id: CalendarId, uid: &str) -> Result<Self> {
        let events = source.events_with_uid(Uid::In(calendar_id, uid))?;
        Ok(Self::sorted(calendar_id, uid.to_owned(), events))
    }

    /// `events`, those of a Calendar with one UID, sorted; Exceptions are
    /// paired by Occurrence against their Recurring Event's time.
    fn sorted(calendar_id: CalendarId, uid: String, events: Vec<UidEvent>) -> Self {
        let mut event = None;
        let mut exceptions = Vec::new();
        for UidEvent { id, fields, .. } in events {
            match fields.recurrence_id.clone() {
                None => {
                    debug_assert!(event.is_none(), "one Event that isn't an Exception");
                    event = Some((id, fields));
                }
                Some(obtained) => exceptions.push((id, obtained, fields)),
            }
        }
        let mut loaded = Self {
            calendar_id,
            uid,
            event,
            exceptions: Vec::new(),
        };
        let recurring = if exceptions.is_empty() {
            None
        } else {
            loaded.recurring_times()
        };
        loaded.exceptions = exceptions
            .into_iter()
            .map(|(id, obtained, fields)| Exception {
                occurrence_key: obtained.occurrence_key(recurring.as_ref()),
                id,
                obtained,
                fields,
            })
            .collect();
        loaded
    }

    /// The Occurrence Key of the recurrence ID `named`, as the window gives
    /// an Occurrence's, against the Recurring Event, if there is one.
    fn occurrence_key(&self, named: &RecurrenceId) -> OccurrenceKey {
        named.occurrence_key(self.recurring_times().as_ref())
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
        let event = self.event.iter().map(|(_, fields)| fields);
        let exceptions = self.exceptions.iter().map(|exception| &exception.fields);
        event.chain(exceptions).find_map(EventFields::pinned_zone)
    }

    /// The Recurring Event, none when the Event doesn't repeat or is gone.
    fn recurring(&self) -> Option<&Stored> {
        self.event
            .as_ref()
            .filter(|(_, fields)| fields.rule().is_some())
    }

    /// The Event that isn't an Exception, of Events known to have one: the
    /// Recurring Event, for the changes only a Recurring Event has, or in a
    /// scope the Event its changed Occurrences became, which may not repeat
    /// any more.
    fn recurring_event(&self) -> &Stored {
        self.event
            .as_ref()
            .expect("Events loaded with the Event that isn't an Exception")
    }

    /// Makes `incoming`, a new version from a file with its Exceptions, the
    /// Events with the UID, adding it if the Calendar has none. Exceptions
    /// are paired by Occurrence, against `incoming`'s Recurring Event
    /// ([`Loaded::pair`]): those `incoming` has replace them, keeping their
    /// recurrence IDs as stored, or are added. The others are deleted, but
    /// for Events of their own ([`Loaded::of_its_own`]), which stay and join
    /// `incoming`, rewritten only when their recurrence IDs take the form of
    /// its start (ADR 0012).
    pub fn take(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        incoming: &ImportedEvent,
    ) -> Result<()> {
        let recurring = incoming.rule().map(|_| incoming.times());
        let pairing = self.pair(
            std::iter::once(incoming).chain(&incoming.exceptions),
            recurring,
        );
        self.write_paired(snapshot_writer, &pairing.paired, Kept::Stored)?;
        let start = Some(*incoming.times());
        for stored in pairing.exceptions_left {
            if !self.of_its_own(stored) {
                snapshot_writer.delete(stored.id)?;
                continue;
            }
            let conforming = stored.obtained.clone().conforming_to(start.as_ref());
            if conforming.as_obtained() != stored.obtained.as_obtained() {
                let fields = EventFields {
                    recurrence_id: Some(conforming),
                    ..stored.fields.clone()
                };
                let event = StoredEvent {
                    calendar_id: self.calendar_id,
                    fields,
                };
                snapshot_writer.replace(stored.id, &event)?;
            }
        }
        Ok(())
    }

    /// Makes `incoming`, an Exception from a file without its Recurring
    /// Event, one of the Events with the UID: an Exception of their
    /// Recurring Event if they have one, otherwise an Event of its own
    /// (ticket 88). It replaces the Exception for the same Occurrence
    /// ([`Loaded::pair`]), keeping its recurrence ID as stored, or is added,
    /// its recurrence ID in the form of the start of the Event that isn't
    /// an Exception, if they have one ([`Loaded::write_paired`]); the others
    /// stay.
    pub fn take_exception(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        incoming: &ImportedEvent,
    ) -> Result<()> {
        let pairing = self.pair([incoming], self.recurring_times().as_ref());
        self.write_paired(snapshot_writer, &pairing.paired, Kept::Stored)
    }

    /// Pairs `incoming`, new versions of Events with the UID, with the
    /// stored ones by Occurrence, against the Recurring Event at `recurring`
    /// (ADR 0012): an Event that isn't an Exception with the stored one, an
    /// Exception with the stored Exception for the same Occurrence, the
    /// first by ID of several. Of several incoming for one Occurrence, the
    /// latest is kept ([`latest`]). Each Occurrence Key is computed once.
    fn pair<'a, 'b>(
        &'a self,
        incoming: impl IntoIterator<Item = &'b ImportedEvent>,
        recurring: Option<&EventTimes>,
    ) -> Pairing<'a, 'b> {
        let mut event = self.event.as_ref();
        let mut exceptions: Vec<_> = self
            .exceptions
            .iter()
            .map(|stored| (stored.obtained.occurrence_key(recurring), stored))
            .collect();
        let incoming = incoming.into_iter().map(|incoming| {
            let rid = incoming.recurrence_id.as_ref();
            (rid.map(|rid| rid.occurrence_key(recurring)), incoming)
        });
        let paired = latest(incoming)
            .into_iter()
            .map(|(occurrence, incoming)| {
                let stored = match occurrence {
                    None => event.take().map(|(id, fields)| (*id, fields)),
                    Some(key) => exceptions
                        .iter()
                        .position(|(stored, _)| *stored == key)
                        .map(|index| exceptions.remove(index).1)
                        .map(|stored| (stored.id, &stored.fields)),
                };
                (incoming, stored)
            })
            .collect();
        Pairing {
            paired,
            event_left: event.map(|(id, _)| *id),
            exceptions_left: exceptions.into_iter().map(|(_, stored)| stored).collect(),
        }
    }

    /// Writes each of `paired`'s incoming Events over the stored Event it
    /// is paired with, keeping the recurrence ID `kept` (ADR 0012), or adds
    /// it. ADR 0007's rules 2 and 3 apply. An Exception's recurrence ID
    /// takes the form of the start of the Event that isn't an Exception
    /// after the write ([`Loaded::start_after`], ADR 0012), as the reader
    /// gives one beside it.
    fn write_paired(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        paired: &[Paired<'_, '_>],
        kept: Kept,
    ) -> Result<()> {
        let start = self.start_after(paired.iter().map(|(incoming, _)| *incoming));
        let event = |fields| StoredEvent {
            calendar_id: self.calendar_id,
            fields,
        };
        for (incoming, stored) in paired {
            let rid = match (kept, stored) {
                (Kept::Stored, Some((_, stored))) => stored.recurrence_id.clone(),
                _ => incoming.recurrence_id.clone(),
            };
            let fields = fields_over(incoming, rid.map(|rid| rid.conforming_to(start.as_ref())));
            match stored {
                Some((id, _)) => snapshot_writer.replace(*id, &event(fields)).map(drop)?,
                None => _ = snapshot_writer.create(&self.uid, &event(fields))?,
            }
        }
        Ok(())
    }

    /// The start of the Event that isn't an Exception once `incoming` is
    /// written: the incoming one's if `incoming` has one, otherwise the
    /// stored one's; none when there is neither. The writer and the reader
    /// take an Exception's recurrence ID in its form.
    fn start_after<'b>(
        &self,
        mut incoming: impl Iterator<Item = &'b ImportedEvent>,
    ) -> Option<EventTimes> {
        incoming
            .find(|incoming| incoming.recurrence_id.is_none())
            .map(|incoming| *incoming.times())
            .or_else(|| self.event.as_ref().map(|(_, fields)| *fields.times()))
    }

    /// The Recurring Event's time, none when the Event doesn't repeat or is
    /// gone.
    pub fn recurring_times(&self) -> Option<EventTimes> {
        self.recurring().map(|(_, fields)| *fields.times())
    }

    /// Writes `fields` as an Exception of `into`, these Events or those they
    /// became, in place of `previous`, one of their stored Exceptions, if
    /// given. Returns its ID.
    fn write_exception(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        previous: Option<EventId>,
        into: &Loaded,
        fields: EventFields,
    ) -> Result<EventId> {
        let event = StoredEvent {
            calendar_id: into.calendar_id,
            fields,
        };
        match previous {
            Some(id) if into.uid == self.uid => snapshot_writer.replace(id, &event),
            Some(id) => {
                snapshot_writer.delete(id)?;
                snapshot_writer.create(&into.uid, &event)
            }
            None => snapshot_writer.create(&into.uid, &event),
        }
    }

    /// Whether `exception`, one of these Exceptions, is an Event of its own:
    /// without their Recurring Event, or changing none of its Occurrences,
    /// such as one for a cancelled Occurrence (ticket 88). A Recurring
    /// Event whose rule doesn't read is its error: which Occurrence
    /// the Exception changes can't be told.
    fn of_its_own(&self, exception: &Exception) -> bool {
        self.slot_of(exception).is_none()
    }

    /// The Recurring Event, with the time its rule gives the Occurrence that
    /// `exception`, one of these Exceptions, changed; none when it is an
    /// Event of its own ([`Loaded::of_its_own`]).
    fn slot_of(&self, exception: &Exception) -> Option<(&EventFields, EventTimes)> {
        let (_, recurring) = self.recurring()?;
        let rid = exception.obtained.normal_form(recurring.times());
        rule::occurrence_at(recurring, rid).map(|slot| (recurring, slot))
    }

    /// The Exception that changed the Occurrence `occurrence_key`, if there
    /// is one: of several, the first by ID.
    fn exception_at(&self, occurrence_key: &OccurrenceKey) -> Option<&Exception> {
        self.exceptions
            .iter()
            .find(|exception| exception.occurrence_key == *occurrence_key)
    }

    /// Cancels the Occurrence `rid` of the Recurring Event, which it must
    /// have: the Occurrence becomes a cancelled Exception, and an Exception
    /// that changed it is deleted.
    fn cancel(&self, snapshot_writer: &mut SnapshotWriter, rid: NormalForm) -> Result<()> {
        let (id, fields) = self.recurring_event();
        let cancelled = rid.occurrence_key();
        for exception in &self.exceptions {
            if exception.occurrence_key == cancelled {
                snapshot_writer.delete(exception.id)?;
            }
        }
        snapshot_writer
            .replace(
                *id,
                &StoredEvent {
                    calendar_id: self.calendar_id,
                    fields: EventFields {
                        exdates: fields.exdates.with(rid),
                        ..fields.clone()
                    },
                },
            )
            .map(drop)
    }

    /// Deletes the Events with the UID, the Event and every Exception.
    pub fn delete_all(&self, snapshot_writer: &mut SnapshotWriter) -> Result<()> {
        let exceptions = self.exceptions.iter().map(|exception| exception.id);
        for id in self.event.iter().map(|(id, _)| *id).chain(exceptions) {
            snapshot_writer.delete(id)?;
        }
        Ok(())
    }

    /// The UID these Events share.
    pub fn uid(&self) -> &str {
        &self.uid
    }

    /// Pairs `server`, the Events of the UID's Server Object as read, with
    /// these Event Rows by Occurrence ([`Loaded::pair`]), against the
    /// Recurring Event the Event Rows hold, or else the one `server` holds
    /// (ADR 0012), as the CalDAV resource to send is built from them. When
    /// the Event Rows' Recurring Event moved from the time `server` holds,
    /// its Exceptions' Occurrences moved by as much, so `server`'s are
    /// paired where they moved to ([`moved_with`]) and their `VEVENT`s keep
    /// what FreeCal doesn't show. With no Server Object, `server` is empty
    /// and every Event Row is left.
    pub fn pair_with_server<'a>(&'a self, server: &[ImportedEvent]) -> Result<ServerPairing<'a>> {
        let held = server
            .iter()
            .find(|event| event.recurrence_id.is_none() && event.rule().is_some())
            .map(|event| *event.times());
        let recurring = self.recurring_times().or(held);
        let moved: Option<Vec<ImportedEvent>> = match (&held, self.recurring()) {
            (Some(from), Some((_, to))) if Some(*from) != recurring => Some(
                server
                    .iter()
                    .map(|event| moved_with(event, from, to.times()))
                    .collect(),
            ),
            _ => None,
        };
        let server = moved.as_deref().unwrap_or(server);
        let pairing = self.pair(server, recurring.as_ref());
        let mut paired = vec![None; server.len()];
        for (incoming, stored) in pairing.paired {
            let index = server
                .iter()
                .position(|event| std::ptr::eq(event, incoming));
            if let (Some(index), Some((_, fields))) = (index, stored) {
                paired[index] = Some(fields);
            }
        }
        let event_left = pairing
            .event_left
            .and_then(|_| self.event.as_ref().map(|(_, fields)| fields));
        let exceptions_left = pairing.exceptions_left.into_iter().map(|left| &left.fields);
        Ok(ServerPairing {
            paired,
            left: event_left.into_iter().chain(exceptions_left).collect(),
            recurring,
        })
    }
}

/// `event`, an Event of a Server Object whose Recurring Event is at `from`,
/// with its recurrence ID moved as the Recurring Event moved to `to`, as
/// moving a Recurring Event's time moves its Exceptions' (ADR 0012); as it
/// is when it isn't an Exception.
fn moved_with(event: &ImportedEvent, from: &EventTimes, to: &EventTimes) -> ImportedEvent {
    let moved = match &event.recurrence_id {
        Some(was) => {
            let moved = rule::moved_normal_form(was.normal_form(from), from, to);
            Some(moved.to_recurrence_id(to))
        }
        None => None,
    };
    ImportedEvent {
        recurrence_id: moved,
        ..event.clone()
    }
}

/// The Events of a UID's Server Object paired with its Event Rows by
/// Occurrence ([`Loaded::pair_with_server`]).
pub(crate) struct ServerPairing<'a> {
    /// For each Event of the Server Object, in its order, the Event Row for
    /// its Occurrence; none when the Event Rows hold none, or when another
    /// Event of the Server Object, a later revision of the same Occurrence
    /// ([`latest`]), took it.
    pub paired: Vec<Option<&'a EventFields>>,
    /// The Event Rows no Event of the Server Object paired with: the Event
    /// that isn't an Exception first, then the Exceptions in the order they
    /// were added.
    pub left: Vec<&'a EventFields>,
    /// The time of the Recurring Event they were paired against, none when
    /// neither holds one.
    pub recurring: Option<EventTimes>,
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
    /// The Event `key` names, as the window gives it: among the Events of its
    /// Calendar and UID, the one that isn't an Exception, or the Exception
    /// for the Occurrence its recurrence ID names, compared by Occurrence
    /// against their Recurring Event (ADR 0012), the first by ID of several.
    /// An Event deleted and created again under the key is the new one.
    pub fn load(source: &impl Source, key: &CombinedEventKey) -> Result<Self> {
        let events = source.events_with_uid(Uid::In(key.calendar_id, &key.uid))?;
        let loaded = Loaded::sorted(key.calendar_id, key.uid.clone(), events);
        let exception = match &key.recurrence_id {
            None => {
                loaded.event.as_ref().ok_or(CoreError::EventNotFound)?;
                None
            }
            Some(named) => {
                let named_key = loaded.occurrence_key(named);
                let found = loaded
                    .exceptions
                    .iter()
                    .position(|exception| exception.occurrence_key == named_key);
                Some(found.ok_or(CoreError::EventNotFound)?)
            }
        };
        Ok(Self { loaded, exception })
    }

    /// The Event Row `id`, as the core finds an Event it has just written.
    pub fn load_row(source: &impl Source, id: EventId) -> Result<Self> {
        Self::among(source.events_with_uid(Uid::Of(id))?, id)
    }

    /// The Event `id` of `events`, those with its UID.
    fn among(events: Vec<UidEvent>, id: EventId) -> Result<Self> {
        let opened = events
            .iter()
            .find(|event| event.id == id)
            .ok_or(CoreError::EventNotFound)?;
        let (calendar_id, uid) = (opened.calendar_id, opened.uid.clone());
        let loaded = Loaded::sorted(calendar_id, uid, events);
        let exception = loaded
            .exceptions
            .iter()
            .position(|exception| exception.id == id);
        Ok(Self { loaded, exception })
    }

    /// The opened Exception, none when it isn't one.
    fn exception(&self) -> Option<&Exception> {
        self.exception.map(|index| &self.loaded.exceptions[index])
    }

    fn is_exception(&self) -> bool {
        self.exception.is_some()
    }

    /// Whether it is an Exception that is an Event of its own
    /// ([`Loaded::of_its_own`]).
    fn is_of_its_own(&self) -> bool {
        match self.exception() {
            Some(exception) => self.loaded.of_its_own(exception),
            None => false,
        }
    }

    /// The Combined Event Key the window names it by.
    pub fn combined_event_key(&self) -> CombinedEventKey {
        CombinedEventKey::of(self.loaded.calendar_id, &self.loaded.uid, self.fields())
    }

    /// Its Event Row's ID, which stays inside the core.
    pub fn id(&self) -> EventId {
        match self.exception() {
            Some(exception) => exception.id,
            None => self.event().0,
        }
    }

    fn fields(&self) -> &EventFields {
        match self.exception() {
            Some(exception) => &exception.fields,
            None => &self.event().1,
        }
    }

    /// The opened Event, of one that isn't an Exception: `loaded`'s Event,
    /// as it is loaded with it.
    fn event(&self) -> &Stored {
        self.loaded
            .event
            .as_ref()
            .expect("the opened Event loaded as the Event")
    }

    /// The Event as the window shows it, in the Display Time Zone `zone`,
    /// with whether `store` finds guests for its UID. An Exception repeats
    /// with its Recurring Event, which the editor can change from it, unless
    /// it is an Event of its own.
    pub fn to_event(&self, store: &Store, zone: Tz) -> Result<Event> {
        let fields = self.fields();
        let repeats = match &self.loaded.event {
            Some((_, recurring)) if self.is_exception() && !self.is_of_its_own() => recurring,
            _ => fields,
        };
        let (repeat, custom_repeat) = rule::repeat_of(repeats);
        Ok(Event {
            combined_event_key: self.combined_event_key(),
            calendar_id: self.loaded.calendar_id,
            title: fields.title.clone(),
            shown_times: fields.times().to_shown(zone),
            location: StructuredText::from_plain_text(&fields.location),
            description: fields.description(),
            pinned_zone: fields.pinned_zone().map(|zone| zone.name().to_owned()),
            repeat,
            custom_repeat,
            recurrence_id: self
                .exception()
                .map(|exception| exception.occurrence_key.clone().into_string()),
            has_guests: store.has_guests(self.loaded.calendar_id, &self.loaded.uid)?,
            unsent_change: self.unsent_change(store)?,
        })
    }

    /// The opened Event's Unsent Change, as `store` keeps it
    /// ([`UnsentChange::of_event_row`]).
    pub fn unsent_change(&self, store: &Store) -> Result<Option<UnsentChange>> {
        let kept = store.unsent_changes_of(self.loaded.calendar_id, &self.loaded.uid)?;
        Ok(UnsentChange::of_event_row(
            &kept,
            self.exception(),
            self.loaded.recurring_times().as_ref(),
        ))
    }

    /// Deletes the Event, and with a Recurring Event or one of its
    /// Exceptions, the whole Recurring Event with all its Exceptions. An
    /// Exception that is an Event of its own goes alone.
    pub fn delete(&self, snapshot_writer: &mut SnapshotWriter) -> Result<()> {
        match self.loaded.recurring() {
            Some(_) if !self.is_of_its_own() => self.loaded.delete_all(snapshot_writer),
            _ => snapshot_writer.delete(self.id()),
        }
    }
}

/// Cancels the Occurrence of the Event `id` with the recurrence ID
/// `recurrence_id`, as its [`Occurrence`] has them, and leaves the rest of
/// the Recurring Event in place: the Occurrence becomes a cancelled
/// Exception, and an Exception that changed it is deleted. The only
/// Occurrence of a single Event, or of an Exception whose Recurring Event is
/// gone, is the Event.
pub(crate) fn cancel_occurrence(
    snapshot_writer: &mut SnapshotWriter,
    key: &CombinedEventKey,
    recurrence_id: &str,
) -> Result<()> {
    let opened = Opened::load(snapshot_writer, key)?;
    let id = opened.id();
    let cancelled = RecurrenceId::read(recurrence_id).ok_or(CoreError::OccurrenceNotFound)?;
    match opened.loaded.recurring_times() {
        Some(recurring) => {
            let rid = cancelled.normal_form(&recurring);
            opened.loaded.cancel(snapshot_writer, rid)
        }
        None => snapshot_writer.delete(id),
    }
}

/// Creates an Event from the editor's `draft`, with times in the Display
/// Time Zone `zone`: a Recurring Event when the draft repeats.
pub(crate) fn create_event(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    draft: EventDraft,
) -> Result<EventId> {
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
            exdates: ExcludedDates::default(),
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
/// first by ID, paired by Occurrence. An Occurrence's recurrence ID is in the
/// Normal Form; an Exception that is an Event of its own
/// ([`Loaded::of_its_own`]) has none. Each says since when its Event has an
/// Unsent Change, if it has one.
pub(crate) fn occurrences(
    store: &Store,
    from: NaiveDate,
    to: NaiveDate,
    zone: Tz,
) -> Result<Vec<Occurrence>> {
    let range = StoredRange::new(from, to, zone);
    let mut occurrences = Vec::new();
    // The Events with each UID, loaded once.
    let mut loaded = HashMap::new();
    // The Unsent Changes of each UID, read once, only for the UIDs shown,
    // so that one that doesn't read fails only the ranges that show it.
    let mut unsent = HashMap::new();
    for event in store.shown_events_in(&range)? {
        let mut recurrence_id = None;
        let kept = match unsent.entry((event.calendar_id, event.uid.clone())) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert(store.unsent_changes_of(event.calendar_id, &event.uid)?)
            }
        };
        let kept: &[KeptUnsentChange] = kept;
        let mut unsent_since = None;
        if event.fields.recurrence_id.is_some() {
            let with_uid = with_uid_of(&mut loaded, store, &event)?;
            let own = with_uid
                .exceptions
                .iter()
                .find(|exception| exception.id == event.id);
            if let Some(own) = own {
                let recurring = with_uid.recurring_times();
                unsent_since = UnsentChange::of_event_row(kept, Some(own), recurring.as_ref());
                let first = with_uid.exception_at(&own.occurrence_key);
                if first.is_some_and(|first| first.id != own.id) {
                    continue;
                }
                if !with_uid.of_its_own(own) {
                    recurrence_id = Some(own.occurrence_key.clone().into_string());
                }
            }
        } else {
            unsent_since = UnsentChange::of_event_row(kept, None, None);
        }
        let unsent_since = unsent_since.map(|unsent| unsent.since);
        let expanded = match event.fields.rule() {
            None => None,
            Some(_) => {
                let changed: Vec<NormalForm> = with_uid_of(&mut loaded, store, &event)?
                    .exceptions
                    .iter()
                    .map(|exception| exception.obtained.normal_form(event.fields.times()))
                    .collect();
                rule::occurrences_in(&event.fields, &changed, &range)
            }
        };
        let occurrence = |times: &EventTimes, recurrence_id| -> Result<Occurrence> {
            Ok(Occurrence {
                combined_event_key: CombinedEventKey::of(
                    event.calendar_id,
                    &event.uid,
                    &event.fields,
                ),
                calendar_id: event.calendar_id,
                title: event.fields.title.clone(),
                shown_times: times.to_shown(zone),
                recurrence_id,
                has_guests: event.has_guests,
                unsent_since,
            })
        };
        match expanded {
            Some(found) => {
                for (recurrence_id, times) in found {
                    let start_utc = times.instants().0;
                    occurrences.push((
                        start_utc,
                        event.id,
                        occurrence(&times, Some(recurrence_id.to_text()))?,
                    ));
                }
            }
            None => occurrences.push((
                event.start_utc,
                event.id,
                occurrence(event.fields.times(), recurrence_id)?,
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
/// the UID's Event Rows, and changes no other Event Row (ADR 0015). Each
/// Event replaces the Event Row for the same Occurrence ([`Loaded::pair`]),
/// against the Recurring Event the Server Object holds, or else the one the
/// Event Rows hold (ADR 0012), taking its recurrence ID as the Server Object
/// gives it, or is added; the UID's other Event Rows are deleted.
pub(crate) fn propagate_to_event_rows(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    uid: &str,
    events: &[ImportedEvent],
) -> Result<()> {
    let loaded = Loaded::of_uid(snapshot_writer, calendar_id, uid)?;
    let held = events
        .iter()
        .find(|event| event.recurrence_id.is_none() && event.rule().is_some())
        .map(|event| *event.times());
    let recurring = match held {
        Some(held) => Some(held),
        None => loaded.recurring_times(),
    };
    let pairing = loaded.pair(events, recurring.as_ref());
    loaded.write_paired(snapshot_writer, &pairing.paired, Kept::Incoming)?;
    let exceptions_left = pairing.exceptions_left.iter().map(|stored| stored.id);
    for id in pairing.event_left.into_iter().chain(exceptions_left) {
        snapshot_writer.delete(id)?;
    }
    Ok(())
}

/// The Occurrence Key of an Exception with `fields` against the Recurring
/// Event at `recurring`, if there is one; none for an Event that isn't an
/// Exception.
pub(crate) fn occurrence_key(
    fields: &EventFields,
    recurring: Option<&EventTimes>,
) -> Option<OccurrenceKey> {
    let obtained = fields.recurrence_id.as_ref();
    obtained.map(|obtained| obtained.occurrence_key(recurring))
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
            exdates: incoming.exdates.clone(),
            recurrence_id: incoming.recurrence_id.clone(),
        }
    }
}

/// An incoming version's fields as the new version of an Event, for the
/// same Occurrence, with the recurrence ID `recurrence_id`: the form its
/// Server Object holds (ADR 0012). An import passes the stored one, so that
/// a file giving it in another form leaves no Unsent Change in a form the
/// Server Object doesn't hold; Propagate ([`propagate_to_event_rows`])
/// passes the Server Object's. Its floating times were pinned while read, to
/// the zone they keep ([`PinningZones`]).
///
/// [`PinningZones`]: crate::ical::read::PinningZones
fn fields_over(incoming: &ImportedEvent, recurrence_id: Option<RecurrenceId>) -> EventFields {
    EventFields {
        recurrence_id,
        ..EventFields::from(incoming)
    }
}
