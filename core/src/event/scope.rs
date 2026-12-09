//! Recurrence scopes: a change to one Occurrence of a Recurring Event made
//! to that Occurrence alone, which makes it an Exception, to it and the
//! Occurrences after it, which splits the Recurring Event in two, or to all
//! of them. An Event that doesn't repeat is changed as one Occurrence alone
//! would be.
//!
//! A change is what differs between the Occurrence as it was and what the
//! user saved. Applied to the other Occurrences, it changes only the fields
//! the user changed, so that a new title leaves the times alone, and an
//! Exception keeps what was changed in it on its own: a field it shares with
//! its Recurring Event follows the change, one it changed stays, unless the
//! user asks for the Exceptions to take the change too.

use chrono::NaiveDateTime;
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::rule::{EndDate, RepeatRule};
use super::{
    EventDraft, EventFields, EventSchedule, EventTimes, Exception, Loaded, Opened, RecurrenceId,
    Source, new_uid, rule,
};
use crate::history::SnapshotWriter;
use crate::history::{SnapshotOrigin, UserAction};
use crate::ical::read::looks_like_html;
use crate::store::{CombinedEventKey, StoredEvent};
use crate::{CalendarId, CoreError, Repeat, Result, ShownTimes};

/// Which Occurrences of a Recurring Event a change to one of them changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    /// Only this Occurrence, which becomes an Exception.
    This,
    /// This Occurrence and every later one, which become a Recurring Event
    /// of their own.
    ThisAndFollowing,
    /// Every Occurrence: the whole Recurring Event.
    All,
}

/// How many Exceptions with values of their own a change to an Occurrence
/// in each scope reaches, besides the one changed: those whose title,
/// location, description or time differs from what their Recurring Event
/// gives them. They keep those values unless the user asks for them to take
/// the change too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExceptionCounts {
    pub this_and_following: u32,
    pub all: u32,
}

/// The [`ExceptionCounts`] of the Occurrence of the Event `key` with the
/// recurrence ID `recurrence_id`, as its [`crate::Occurrence`] has them.
pub(crate) fn exception_counts(
    source: &impl Source,
    key: &CombinedEventKey,
    recurrence_id: &str,
) -> Result<ExceptionCounts> {
    let opened = Opened::load(source, key)?;
    let loaded = &opened.loaded;
    let named = loaded.named(recurrence_id)?;
    let changing = match opened.exception() {
        // As for a change, an Exception gives only its own Occurrence.
        Some(own) if own.recurrence_id != named => {
            return Err(CoreError::OccurrenceNotFound);
        }
        Some(own) => Some(&own.recurrence_id),
        None => loaded
            .exception_at(&named)
            .map(|exception| &exception.recurrence_id),
    };
    let mut counts = ExceptionCounts {
        this_and_following: 0,
        all: 0,
    };
    let Some(recurring) = loaded.recurring_times() else {
        // No failure: without a Recurring Event, its Exceptions are Events
        // of their own, and a change to one reaches no other.
        return Ok(counts);
    };
    let split = named.original_start(&recurring);
    for exception in &loaded.exceptions {
        if Some(&exception.recurrence_id) == changing || !loaded.has_values_of_its_own(exception) {
            continue;
        }
        counts.all += 1;
        if rule::is_from(exception.recurrence_id.original_start(&recurring), split) {
            counts.this_and_following += 1;
        }
    }
    Ok(counts)
}

/// What the user changed an Occurrence to: a draft from the editor, or a new
/// time from a drag or a resize, with everything else as it was.
pub(crate) enum Edit {
    Draft(EventDraft),
    Reschedule(ShownTimes),
}

impl Edit {
    /// The Snapshot's origin of the user action that makes it, of an
    /// Event in the Calendar `from`: a move when the draft names another.
    pub(crate) fn user_action(&self, from: CalendarId) -> SnapshotOrigin {
        SnapshotOrigin::UserAction {
            action: match self {
                Edit::Draft(draft) if draft.calendar_id != from => {
                    UserAction::MovedBetweenCalendars
                }
                Edit::Draft(_) => UserAction::Edited,
                Edit::Reschedule(_) => UserAction::Rescheduled,
            },
        }
    }
}

/// The Occurrence that the changed one is now: its Event's Combined Event
/// Key, title, time and recurrence ID, none for a single Event.
pub(crate) struct Edited {
    pub combined_event_key: CombinedEventKey,
    pub title: String,
    pub times: EventTimes,
    pub recurrence_id: Option<String>,
}

/// Changes the Occurrence of the Event `key` with the recurrence ID
/// `recurrence_id`, as its [`crate::Occurrence`] has them, in `scope`, and
/// with `exceptions_too` the Exceptions with values of their own in it too
/// (see [`ExceptionCounts`]). Times in `change` are in the Display Time Zone
/// `zone`.
pub(crate) fn edit_occurrence(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    key: &CombinedEventKey,
    recurrence_id: &str,
    scope: Scope,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let opened = Opened::load(snapshot_writer, key)?;
    let named = opened.loaded.named(recurrence_id)?;
    edit_opened(
        snapshot_writer,
        zone,
        &opened,
        &named,
        scope,
        exceptions_too,
        change,
    )
}

/// Changes the Occurrence `named` of the Event `opened` in `scope`, as
/// [`edit_occurrence`] does.
fn edit_opened(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    opened: &Opened,
    named: &RecurrenceId,
    scope: Scope,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let exception = match opened.exception() {
        Some(own) if own.recurrence_id != *named => return Err(CoreError::OccurrenceNotFound),
        Some(own) => Some(own),
        None => opened.loaded.exception_at(named),
    }
    .map(|exception| exception.fields.clone());
    let loaded = &opened.loaded;
    let Some(recurring) = loaded.recurring() else {
        // An Exception whose Recurring Event is gone is an Event of its own.
        let fields = exception.ok_or(CoreError::OccurrenceNotFound)?;
        let changing = Changing::stored(loaded, fields, None);
        return alone(snapshot_writer, zone, loaded, &changing, None, change);
    };
    let original = named.original_start(recurring.times());
    let slot = rule::occurrence_at(recurring, original);
    let changing = match exception {
        Some(fields) => Changing::stored(loaded, fields, slot),
        None => {
            let times = slot.ok_or(CoreError::OccurrenceNotFound)?;
            Changing::occurrence(recurring, original, times, slot)
        }
    };
    match scope {
        Scope::This => alone(
            snapshot_writer,
            zone,
            loaded,
            &changing,
            Some((recurring, original)),
            change,
        ),
        Scope::ThisAndFollowing => following(
            snapshot_writer,
            zone,
            loaded,
            &changing,
            original,
            exceptions_too,
            change,
        ),
        Scope::All => all(
            snapshot_writer,
            zone,
            loaded,
            &changing,
            original,
            exceptions_too,
            change,
        ),
    }
}

/// Changes an Event as a whole: a single Event or an Exception alone, a
/// Recurring Event with all its Occurrences, from its first date.
pub(crate) fn edit_event(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    key: &CombinedEventKey,
    change: Edit,
) -> Result<Edited> {
    let opened = Opened::load(snapshot_writer, key)?;
    if let Some(own) = opened.exception() {
        return edit_opened(
            snapshot_writer,
            zone,
            &opened,
            &own.recurrence_id,
            Scope::This,
            false,
            change,
        );
    }
    let fields = opened.fields();
    let (changing, start) = match opened.loaded.recurring() {
        // An Event that doesn't repeat is changed as its start's Occurrence
        // alone would be.
        None => {
            let changing = Changing::stored(&opened.loaded, fields.clone(), None);
            return alone(
                snapshot_writer,
                zone,
                &opened.loaded,
                &changing,
                None,
                change,
            );
        }
        Some(_) => {
            // A Recurring Event's start is its first Occurrence's original
            // start.
            let start = fields.times().first_start();
            let changing = Changing::occurrence(fields, start, *fields.times(), None);
            (changing, start)
        }
    };
    all(
        snapshot_writer,
        zone,
        &opened.loaded,
        &changing,
        start,
        false,
        change,
    )
}

/// What is being changed: a stored Event, one that doesn't repeat or an
/// Exception, or an Occurrence the rule gives, as the fields an Exception
/// for it would start with.
struct Changing {
    /// The Combined Event Key of the stored Event, none for an Occurrence
    /// the rule gives.
    stored: Option<CombinedEventKey>,
    fields: EventFields,
    /// Its time as the rule gives it, where an Exception was before it was
    /// changed; none when the rule doesn't give it.
    slot: Option<EventTimes>,
}

impl Changing {
    /// The stored Event of `loaded` with `fields`, at `slot`.
    fn stored(loaded: &Loaded, fields: EventFields, slot: Option<EventTimes>) -> Self {
        Self {
            stored: Some(loaded.key_of(&fields)),
            fields,
            slot,
        }
    }

    /// The Occurrence with the original start `original` of the Recurring
    /// Event `recurring`, at `times`, as the fields an Exception for it would
    /// start with.
    fn occurrence(
        recurring: &EventFields,
        original: NaiveDateTime,
        times: EventTimes,
        slot: Option<EventTimes>,
    ) -> Self {
        Self {
            stored: None,
            fields: EventFields {
                schedule: EventSchedule::once(times),
                // A recurrence ID FreeCal makes is in its one form beside
                // its Recurring Event, zoned when timed (ADR 0022).
                recurrence_id: Some(RecurrenceId::of_start(original, recurring.times())),
                ..recurring.clone()
            },
            slot,
        }
    }
}

/// The Event that the changed Occurrences became, in the Calendar
/// `calendar_id` under the UID `uid`, with no Exceptions yet.
fn became(calendar_id: CalendarId, uid: String, fields: EventFields) -> Loaded {
    Loaded {
        calendar_id,
        uid,
        event: Some(fields),
        exceptions: Vec::new(),
    }
}

/// The changes in a scope, on Events loaded with a Recurring Event, or on
/// the Recurring Event the changed Occurrences became.
impl Loaded {
    fn changes(
        &self,
        change: Edit,
        changing: &Changing,
        zone: Tz,
        exceptions_too: bool,
    ) -> Result<Changes> {
        let repeat = rule::repeat_of(self.recurring_event()).0;
        Changes::of(
            change,
            changing,
            self.calendar_id,
            repeat,
            zone,
            exceptions_too,
        )
    }

    /// The Recurring Event that the Occurrences from `first`, the time of
    /// one of them, on become with `changes`; `rule` is their rule.
    fn changed(
        &self,
        changes: &Changes,
        first: &EventTimes,
        rule: Option<String>,
    ) -> Result<EventFields> {
        let was = self.recurring_event();
        let mut new = was.clone();
        changes.follow(&mut new, was);
        let mut times = *first;
        if let Some((from, to)) = &changes.times {
            times = rule::shifted(first, from, to)?;
            new.zone_pinned = false;
        }
        // The days the rule names move with its first Occurrence.
        let moved = |rule: Option<&str>| {
            rule.map(|text| rule::schedule_moved(text, first, &times, changes.end_date))
                .transpose()
        };
        let repeating = match changes.repeat {
            None => moved(rule.as_deref())?,
            Some(None) => None,
            Some(Some(repeat)) => {
                let kept = moved(was.rule().map(RepeatRule::text))?;
                let kept = kept.as_ref().and_then(EventSchedule::rule);
                Some(rule::schedule_for(repeat, kept, &times)?)
            }
        };
        new.schedule = repeating.unwrap_or_else(|| EventSchedule::once(times));
        if rule::gives_none(&new) {
            return Err(CoreError::InvalidRepeat);
        }
        Ok(new)
    }

    /// Writes `event` over `key`, one of these Events, with their UID. Moved
    /// into a Calendar that already has an Event with the UID, it arrives
    /// under a new UID instead, as a new Event, so that it joins none of
    /// that Calendar's: a Calendar has one Event per UID (ticket 104).
    /// Returns its Combined Event Key.
    fn write_over(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        key: &CombinedEventKey,
        event: &StoredEvent,
    ) -> Result<CombinedEventKey> {
        let arrives = event.calendar_id != self.calendar_id;
        let uid =
            if arrives && Loaded::of_uid(snapshot_writer, event.calendar_id, &self.uid)?.exists() {
                let uid = new_uid();
                snapshot_writer.delete(key)?;
                snapshot_writer.create(&uid, event)?;
                uid
            } else {
                snapshot_writer.replace(key, event)?;
                self.uid.clone()
            };
        Ok(CombinedEventKey::of(event.calendar_id, &uid, &event.fields))
    }

    /// Whether `exception`, one of these Exceptions, is an Occurrence of the
    /// Recurring Event whose title, location, description or time differs
    /// from what the Recurring Event gives it.
    fn has_values_of_its_own(&self, exception: &Exception) -> bool {
        self.slot_of(exception)
            .is_some_and(|(recurring, slot)| differs(&exception.fields, recurring, &slot))
    }

    /// Writes the Exceptions whose recurrence IDs `carried` says as the
    /// Exceptions of `new`, the Recurring Event that this one became from
    /// the Occurrence `first` on. Each keeps what it changed on its own and
    /// follows `changes` in the rest; the one that was changed, `changing`,
    /// takes them all. With `changes.exceptions_too`, each with values of
    /// its own takes them all, its time shifted by as much as the changed
    /// Occurrence's. One whose Occurrence `new` doesn't have is deleted.
    /// Returns `changing`, the key of the Exception that was changed, if
    /// any, as it is now, if it is kept.
    fn carry_exceptions(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        carried: impl Fn(NaiveDateTime) -> bool,
        changes: &Changes,
        first: &EventTimes,
        new: &Loaded,
        changing: Option<&CombinedEventKey>,
    ) -> Result<Option<Edited>> {
        let was = self.recurring_event();
        let now = new.recurring_event();
        let mut kept = None;
        // Rewritten from the side the Recurring Event moves to, so that no
        // two hold one recurrence ID at once: one moved by a whole period
        // takes the place of the next.
        let mut exceptions: Vec<(NaiveDateTime, &Exception)> = (self.exceptions.iter())
            .map(|exception| {
                (
                    exception.recurrence_id.original_start(was.times()),
                    exception,
                )
            })
            .collect();
        exceptions.sort_by_key(|(original, _)| *original);
        if now.times().first_start() > first.first_start() {
            exceptions.reverse();
        }
        for (original, stored) in exceptions {
            let fields = &stored.fields;
            if !carried(original) {
                continue;
            }
            let moved = rule::moved_start(original, first, now.times());
            // The Exception's new place, none when it is gone.
            let Some(slot) = rule::occurrence_at(now, moved) else {
                snapshot_writer.delete(&self.key_of(fields))?;
                continue;
            };
            let is_changing = changing == Some(&self.key_of(fields));
            let mut exception = if is_changing {
                changes.applied(fields)?
            } else {
                let at = self.slot_of(stored);
                // Only those counted take it all (see [`ExceptionCounts`]).
                let takes_all = changes.exceptions_too
                    && at
                        .as_ref()
                        .is_some_and(|(recurring, at)| differs(fields, recurring, at));
                let mut exception = fields.clone();
                changes.follow(&mut exception, if takes_all { fields } else { was });
                // One at its Occurrence's time moves with it.
                if let Some((_, at)) = &at
                    && at == fields.times()
                {
                    exception.set_times(slot)?;
                } else if takes_all && let Some((from, to)) = &changes.times {
                    exception.set_times(rule::shifted_or_moved(fields.times(), from, to)?)?;
                    exception.zone_pinned = false;
                }
                exception
            };
            // Its recurrence ID in the form `new`'s start gives it, its zone
            // or its kind (ADR 0022).
            let recurrence_id = RecurrenceId::of_start(moved, now.times());
            let text = recurrence_id.to_text();
            exception.recurrence_id = Some(recurrence_id);
            let now_is = is_changing.then(|| exception.clone());
            let written = self.write_exception(snapshot_writer, stored, new, exception)?;
            if let Some(fields) = now_is {
                kept = Some(edited(written, fields, Some(text)));
            }
        }
        Ok(kept)
    }
}

/// Whether an Exception with `fields` differs in its title, location,
/// description or time from what the Recurring Event `recurring` gives it,
/// at `slot`.
fn differs(fields: &EventFields, recurring: &EventFields, slot: &EventTimes) -> bool {
    fields.title != recurring.title
        || fields.location != recurring.location
        || (&fields.description, fields.description_html)
            != (&recurring.description, recurring.description_html)
        || fields.times() != slot
}

/// Changes every Occurrence: the whole Recurring Event. Its cancelled
/// Occurrences and Exceptions move with it.
fn all(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    original: NaiveDateTime,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let recurring = loaded.recurring_event();
    let changes = loaded.changes(change, changing, zone, exceptions_too)?;
    let was = recurring.times();
    let kept = recurring.rule().map(|rule| rule.text().to_owned());
    let mut fields = loaded.changed(&changes, was, kept)?;
    if fields.rule().is_some() {
        let cancelled = recurring.schedule.excluded();
        let moved = cancelled.map(|start| rule::moved_start(start, was, fields.times()));
        fields.schedule = fields.schedule.excluding(moved);
    }
    let calendar_id = changes.calendar_id.unwrap_or(loaded.calendar_id);
    let written = loaded.write_over(
        snapshot_writer,
        &loaded.key_of(recurring),
        &StoredEvent {
            calendar_id,
            fields: fields.clone(),
        },
    )?;
    let moved = rule::moved_start(original, was, fields.times());
    let new = became(calendar_id, written.uid, fields);
    let kept = loaded.carry_exceptions(
        snapshot_writer,
        |_| true,
        &changes,
        was,
        &new,
        changing.stored.as_ref(),
    )?;
    Ok(kept.unwrap_or_else(|| now_at(&new, moved)))
}

/// Changes the Occurrence with the original start `original` and every
/// later one: the Recurring Event ends before it, and they become a
/// Recurring Event of their own, with the cancelled Occurrences and
/// Exceptions among them. From the first Occurrence on, that is all of
/// them.
fn following(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    original: NaiveDateTime,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let recurring = loaded.recurring_event();
    let slot = changing
        .slot
        .as_ref()
        .ok_or(CoreError::OccurrenceNotFound)?;
    let Some(ended) = rule::schedule_until(recurring, original)? else {
        return all(
            snapshot_writer,
            zone,
            loaded,
            changing,
            original,
            exceptions_too,
            change,
        );
    };
    let changes = loaded.changes(change, changing, zone, exceptions_too)?;
    let carried = |start| rule::is_from(start, original);
    let mut fields = loaded.changed(&changes, slot, rule::rule_from(recurring, original))?;
    if fields.rule().is_some() {
        let cancelled = recurring
            .schedule
            .excluded()
            .filter(|start| carried(*start));
        let moved = cancelled.map(|start| rule::moved_start(start, slot, fields.times()));
        fields.schedule = fields.schedule.excluding(moved);
    }
    snapshot_writer.replace(
        &loaded.key_of(recurring),
        &StoredEvent {
            calendar_id: loaded.calendar_id,
            fields: EventFields {
                schedule: ended
                    .excluding((recurring.schedule.excluded()).filter(|start| !carried(*start))),
                ..recurring.clone()
            },
        },
    )?;
    let uid = new_uid();
    let calendar_id = changes.calendar_id.unwrap_or(loaded.calendar_id);
    snapshot_writer.create(
        &uid,
        &StoredEvent {
            calendar_id,
            fields: fields.clone(),
        },
    )?;
    let moved = rule::moved_start(original, slot, fields.times());
    let new = became(calendar_id, uid, fields);
    let kept = loaded.carry_exceptions(
        snapshot_writer,
        carried,
        &changes,
        slot,
        &new,
        changing.stored.as_ref(),
    )?;
    Ok(kept.unwrap_or_else(|| now_at(&new, moved)))
}

/// The Occurrence that the changed one is now, when no Exception was
/// changed: the Occurrence of `new` with the original start `original`, or
/// its first when it has no such Occurrence any more.
fn now_at(new: &Loaded, original: NaiveDateTime) -> Edited {
    let fields = new.recurring_event();
    let slot = rule::occurrence_at(fields, original);
    let recurrence_id = match &slot {
        Some(_) => Some(RecurrenceId::of_start(original, fields.times()).to_text()),
        None => {
            let first = fields.times().first_start();
            rule::occurrence_at(fields, first)
                .map(|_| RecurrenceId::of_start(first, fields.times()).to_text())
        }
    };
    Edited {
        combined_event_key: new.key_of(fields),
        title: fields.title.clone(),
        times: slot.unwrap_or(*fields.times()),
        recurrence_id,
    }
}

/// What the user changed: each field that differs from the Occurrence as it
/// was, none for one left as it was.
struct Changes {
    title: Option<String>,
    location: Option<String>,
    description: Option<String>,
    /// The Occurrence's time before, as its rule gives it, and after. An
    /// Exception moved to 20:00 and changed to 19:00 for all Occurrences
    /// moves them all to 19:00.
    times: Option<(EventTimes, EventTimes)>,
    calendar_id: Option<CalendarId>,
    /// The new repeat rule of the Recurring Event, none for an Event that
    /// doesn't repeat any more.
    repeat: Option<Option<Repeat>>,
    /// What a move does to the end date of the rule: the editor shows it, so
    /// an edit keeps it; a move in the grid moves it with the start.
    end_date: EndDate,
    /// Whether the Exceptions in the scope take the changes in what they
    /// changed on their own too, and shift their own times by as much.
    exceptions_too: bool,
}

impl Changes {
    /// What `change` changes about the Occurrence `changing` of the Event in
    /// `calendar_id`, whose Recurring Event repeats by `repeat`.
    fn of(
        change: Edit,
        changing: &Changing,
        calendar_id: CalendarId,
        repeat: Option<Repeat>,
        zone: Tz,
        exceptions_too: bool,
    ) -> Result<Self> {
        let was = &changing.fields;
        let description = was.description().text;
        let (draft, end_date) = match change {
            Edit::Draft(draft) => (draft.into_managed_text(), EndDate::Stays),
            Edit::Reschedule(shown_times) => (
                EventDraft {
                    calendar_id,
                    title: was.title.clone(),
                    shown_times,
                    location: was.location.clone(),
                    description: description.clone(),
                    repeat,
                },
                EndDate::MovesWithStart,
            ),
        };
        let times = was.times().edit(draft.shown_times, zone)?;
        let from = changing.slot.as_ref().unwrap_or(was.times());
        let changed = |was: &String, now: String| (*was != now).then_some(now);
        Ok(Self {
            title: changed(&was.title, draft.title),
            location: changed(&was.location, draft.location),
            description: changed(&description, draft.description),
            times: (times != *was.times()).then_some((*from, times)),
            calendar_id: (draft.calendar_id != calendar_id).then_some(draft.calendar_id),
            repeat: (draft.repeat != repeat).then_some(draft.repeat),
            end_date,
            exceptions_too,
        })
    }

    fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.location.is_none()
            && self.description.is_none()
            && self.times.is_none()
            && self.calendar_id.is_none()
            && self.repeat.is_none()
    }

    /// Changes the fields `fields` shares with `was`, the Event as it was
    /// before; with `was` the Occurrence that was changed itself, all of
    /// them. Leaves the time alone.
    fn follow(&self, fields: &mut EventFields, was: &EventFields) {
        if let Some(title) = &self.title
            && fields.title == was.title
        {
            fields.title.clone_from(title);
        }
        if let Some(location) = &self.location
            && fields.location == was.location
        {
            fields.location.clone_from(location);
        }
        if let Some(description) = &self.description
            && (&fields.description, fields.description_html)
                == (&was.description, was.description_html)
        {
            fields.description.clone_from(description);
            // HTML when it looks like it, as the reader takes it.
            fields.description_html = looks_like_html(description);
        }
    }

    /// The Occurrence that was changed, as it is now.
    fn applied(&self, changing: &EventFields) -> Result<EventFields> {
        let mut fields = changing.clone();
        self.follow(&mut fields, changing);
        if let Some((_, times)) = &self.times {
            fields.set_times(*times)?;
            // A time the user changed is theirs, no longer a pinned one.
            fields.zone_pinned = false;
        }
        Ok(fields)
    }
}

/// Changes `changing` of `loaded` alone: an Event that doesn't repeat,
/// which becomes a Recurring Event when the user gives it a repeat rule, or
/// an Occurrence of the Recurring Event if there is one, which becomes an
/// Exception, or an Event of its own when it moves to another Calendar, as
/// an Exception lives in its Recurring Event's Calendar. `recurring` is
/// the Recurring Event with the Occurrence's original start, none for an
/// Event that doesn't repeat or an Exception whose Recurring Event is gone.
fn alone(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    recurring: Option<(&EventFields, NaiveDateTime)>,
    change: Edit,
) -> Result<Edited> {
    let calendar_id = loaded.calendar_id;
    let repeat = recurring.and_then(|(fields, _)| rule::repeat_of(fields).0);
    let changes = Changes::of(change, changing, calendar_id, repeat, zone, false)?;
    let mut fields = changes.applied(&changing.fields)?;
    match changes.repeat {
        None => {}
        Some(Some(repeat)) if recurring.is_none() && changing.fields.recurrence_id.is_none() => {
            fields.schedule = rule::schedule_for(repeat, None, fields.times())?;
        }
        // An Exception can't repeat.
        Some(_) => return Err(CoreError::InvalidRepeat),
    }
    match (recurring, changes.calendar_id) {
        (Some((_, original)), Some(target)) => {
            loaded.cancel(snapshot_writer, original)?;
            let event = StoredEvent {
                calendar_id: target,
                fields: EventFields {
                    recurrence_id: None,
                    ..fields
                },
            };
            let uid = new_uid();
            snapshot_writer.create(&uid, &event)?;
            let key = CombinedEventKey::of(target, &uid, &event.fields);
            Ok(edited(key, event.fields, None))
        }
        (Some((recurring, original)), None) if changes.is_empty() && changing.stored.is_none() => {
            Ok(Edited {
                combined_event_key: loaded.key_of(recurring),
                title: recurring.title.clone(),
                times: *changing.fields.times(),
                recurrence_id: Some(RecurrenceId::of_start(original, recurring.times()).to_text()),
            })
        }
        (_, target) => {
            let event = StoredEvent {
                calendar_id: target.unwrap_or(calendar_id),
                fields,
            };
            // Only a Recurring Event gives an Occurrence that isn't stored.
            let key = match &changing.stored {
                Some(key) => loaded.write_over(snapshot_writer, key, &event)?,
                None => {
                    snapshot_writer.create(&loaded.uid, &event)?;
                    loaded.key_of(&event.fields)
                }
            };
            // One without its Recurring Event, or changing none of its
            // Occurrences, is an Event of its own.
            let recurrence_id =
                recurring
                    .filter(|_| changing.slot.is_some())
                    .map(|(recurring, original)| {
                        RecurrenceId::of_start(original, recurring.times()).to_text()
                    });
            Ok(edited(key, event.fields, recurrence_id))
        }
    }
}

/// The Occurrence that the changed one is now, of the Event `key` with
/// `fields`.
fn edited(key: CombinedEventKey, fields: EventFields, recurrence_id: Option<String>) -> Edited {
    Edited {
        combined_event_key: key,
        times: *fields.times(),
        title: fields.title,
        recurrence_id,
    }
}
