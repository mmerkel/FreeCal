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

use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::rule::{EndDate, RepeatRule};
use super::{
    EventDraft, EventFields, EventTimes, Exception, ExcludedDates, Loaded, NormalForm, Opened,
    Source, Stored, new_uid, rule,
};
use crate::history::{TransactionOrigin, UserAction};
use crate::ical::read::looks_like_html;
use crate::journal::JournalTransaction;
use crate::store::{CombinedEventKey, StoredEvent};
use crate::{CalendarId, CoreError, EventId, Repeat, Result, ShownTimes};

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
    let rid = loaded
        .rid_of(recurrence_id)
        .ok_or(CoreError::OccurrenceNotFound)?;
    let changing = match opened.exception() {
        // As for a change, an Exception gives only its own Occurrence.
        Some(own) if own.rid != rid => {
            return Err(CoreError::OccurrenceNotFound);
        }
        Some(own) => Some(own.id),
        None => loaded.exception_at(&rid).map(|exception| exception.id),
    };
    let mut counts = ExceptionCounts {
        this_and_following: 0,
        all: 0,
    };
    for exception in &loaded.exceptions {
        if Some(exception.id) == changing || !loaded.has_values_of_its_own(exception) {
            continue;
        }
        counts.all += 1;
        if rule::is_from(exception.rid.as_str(), rid.as_str()) {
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
    /// The Transaction Origin of the user action that makes it, of an
    /// Event in the Calendar `from`: a move when the draft names another.
    pub(crate) fn user_action(&self, from: CalendarId) -> TransactionOrigin {
        TransactionOrigin::UserAction {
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

/// The Occurrence that the changed one is now: its Event, title, time and
/// recurrence ID, none for a single Event.
pub(crate) struct Edited {
    pub id: EventId,
    pub calendar_id: CalendarId,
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
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    key: &CombinedEventKey,
    recurrence_id: &str,
    scope: Scope,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let opened = Opened::load(journal_transaction, key)?;
    let rid = opened
        .loaded
        .rid_of(recurrence_id)
        .ok_or(CoreError::OccurrenceNotFound)?;
    edit_opened(
        journal_transaction,
        zone,
        &opened,
        rid,
        scope,
        exceptions_too,
        change,
    )
}

/// Changes the Occurrence `rid` of the Event `opened` in `scope`, as
/// [`edit_occurrence`] does.
fn edit_opened(
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    opened: &Opened,
    rid: NormalForm,
    scope: Scope,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let exception = match opened.exception() {
        Some(own) if own.rid != rid => return Err(CoreError::OccurrenceNotFound),
        Some(own) => Some(own),
        None => opened.loaded.exception_at(&rid),
    }
    .map(|exception| (exception.id, exception.fields.clone()));
    let loaded = &opened.loaded;
    let Some(recurring) = loaded.recurring() else {
        // An Exception whose Recurring Event is gone is an Event of its own.
        let (id, fields) = exception.ok_or(CoreError::OccurrenceNotFound)?;
        let changing = Changing {
            stored: Some(id),
            fields,
            slot: None,
        };
        return alone(journal_transaction, zone, loaded, &changing, None, change);
    };
    let (_, fields) = recurring;
    let slot = rule::occurrence_at(fields, rid.as_str());
    let changing = match exception {
        Some((id, fields)) => Changing {
            stored: Some(id),
            fields,
            slot,
        },
        None => {
            let times = slot.ok_or(CoreError::OccurrenceNotFound)?;
            Changing::occurrence(fields, &rid, times, slot)
        }
    };
    match scope {
        Scope::This => alone(
            journal_transaction,
            zone,
            loaded,
            &changing,
            Some((recurring, &rid)),
            change,
        ),
        Scope::ThisAndFollowing => following(
            journal_transaction,
            zone,
            loaded,
            &changing,
            &rid,
            exceptions_too,
            change,
        ),
        Scope::All => all(
            journal_transaction,
            zone,
            loaded,
            &changing,
            &rid,
            exceptions_too,
            change,
        ),
    }
}

/// Changes an Event as a whole: a single Event or an Exception alone, a
/// Recurring Event with all its Occurrences, from its first date.
pub(crate) fn edit_event(
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    key: &CombinedEventKey,
    change: Edit,
) -> Result<Edited> {
    let opened = Opened::load(journal_transaction, key)?;
    let id = opened.id();
    if let Some(own) = opened.exception() {
        return edit_opened(
            journal_transaction,
            zone,
            &opened,
            own.rid.clone(),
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
            let changing = Changing {
                stored: Some(id),
                fields: fields.clone(),
                slot: None,
            };
            return alone(
                journal_transaction,
                zone,
                &opened.loaded,
                &changing,
                None,
                change,
            );
        }
        Some(_) => {
            // A Recurring Event's start is its first Occurrence's, in the
            // Normal Form.
            let start = NormalForm::of(rule::first_original(&fields.times));
            let changing = Changing::occurrence(fields, &start, fields.times, None);
            (changing, start)
        }
    };
    all(
        journal_transaction,
        zone,
        &opened.loaded,
        &changing,
        &start,
        false,
        change,
    )
}

/// What is being changed: a stored Event, one that doesn't repeat or an
/// Exception, or an Occurrence the rule gives, as the fields an Exception
/// for it would start with.
struct Changing {
    stored: Option<EventId>,
    fields: EventFields,
    /// Its time as the rule gives it, where an Exception was before it was
    /// changed; none when the rule doesn't give it.
    slot: Option<EventTimes>,
}

impl Changing {
    /// The Occurrence `rid` of the Recurring Event `recurring`, at `times`,
    /// as the fields an Exception for it would start with.
    fn occurrence(
        recurring: &EventFields,
        rid: &NormalForm,
        times: EventTimes,
        slot: Option<EventTimes>,
    ) -> Self {
        Self {
            stored: None,
            fields: EventFields {
                times,
                rule: None,
                exdates: ExcludedDates::default(),
                // FreeCal writes the recurrence IDs it makes in the normal
                // form, zoned when timed (ADR 0012).
                recurrence_id: Some(rid.to_recurrence_id(Some(&recurring.times))),
                ..recurring.clone()
            },
            slot,
        }
    }
}

/// The Event that the changed Occurrences became, in the Calendar
/// `calendar_id` under the UID `uid`, with no Exceptions yet.
fn became(calendar_id: CalendarId, uid: String, id: EventId, fields: EventFields) -> Loaded {
    Loaded {
        calendar_id,
        uid,
        event: Some((id, fields)),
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
        let repeat = rule::repeat_of(&self.recurring_event().1).0;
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
        let (_, was) = self.recurring_event();
        // Its rule is set below, built at its new times.
        let mut new = EventFields {
            times: *first,
            rule: None,
            ..was.clone()
        };
        changes.follow(&mut new, was);
        if let Some((from, to)) = &changes.times {
            new.times = rule::shifted(first, from, to)?;
            new.zone_pinned = false;
        }
        // The days the rule names move with its first Occurrence.
        let moved = |rule: Option<&str>| {
            rule.map(|text| rule::rule_moved(text, first, &new.times, changes.end_date))
                .transpose()
        };
        new.rule = match changes.repeat {
            None => moved(rule.as_deref())?,
            Some(None) => None,
            Some(Some(repeat)) => Some(rule::rule_for(
                repeat,
                moved(was.rule.as_ref().map(RepeatRule::text))?.as_ref(),
                &new.times,
            )?),
        };
        if rule::gives_none(&new) {
            return Err(CoreError::InvalidRepeat);
        }
        Ok(new)
    }

    /// Writes `event` over `id`, one of these Events, with their UID. Moved
    /// into a Calendar that already has an Event with the UID, it arrives
    /// under a new UID instead, as a new Event, so that it joins none of
    /// that Calendar's: a Calendar has one Event per UID (ticket 104).
    /// Returns its ID and UID.
    fn write_over(
        &self,
        journal_transaction: &mut JournalTransaction,
        id: EventId,
        event: &StoredEvent,
    ) -> Result<(EventId, String)> {
        let arrives = event.calendar_id != self.calendar_id;
        if !(arrives && Loaded::of_uid(journal_transaction, event.calendar_id, &self.uid)?.exists())
        {
            let id = journal_transaction.replace(id, event)?;
            return Ok((id, self.uid.clone()));
        }
        let uid = new_uid();
        journal_transaction.delete(id)?;
        Ok((journal_transaction.create(&uid, event)?, uid))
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
    /// Returns the new ID of
    /// `changing`, if it is kept.
    fn carry_exceptions(
        &self,
        journal_transaction: &mut JournalTransaction,
        carried: impl Fn(&str) -> bool,
        changes: &Changes,
        first: &EventTimes,
        new: &Loaded,
        changing: Option<EventId>,
    ) -> Result<Option<EventId>> {
        let (_, was) = self.recurring_event();
        let (_, now) = new.recurring_event();
        let mut kept = None;
        // Rewritten from the side the Recurring Event moves to, so that no
        // two hold one recurrence ID at once: one moved by a whole period
        // takes the place of the next.
        let mut exceptions: Vec<&Exception> = self.exceptions.iter().collect();
        exceptions.sort_by(|a, b| a.rid.cmp(&b.rid));
        if now.times.first_start() > first.first_start() {
            exceptions.reverse();
        }
        for exception in exceptions {
            let Exception {
                id, rid, fields, ..
            } = exception;
            if !carried(rid.as_str()) {
                continue;
            }
            let moved = rule::moved_original(rid.as_str(), first, &now.times).map(NormalForm::of);
            // The Exception's new place, none when it is gone.
            let slot = match (&now.rule, &moved) {
                (Some(_), Some(moved)) => rule::occurrence_at(now, moved.as_str()),
                _ => None,
            };
            let (Some(moved), Some(slot)) = (moved, slot) else {
                journal_transaction.delete(*id)?;
                continue;
            };
            let mut exception = if Some(*id) == changing {
                changes.applied(fields)?
            } else {
                let at = self.slot_of(exception);
                // Only those counted take it all (see [`ExceptionCounts`]).
                let takes_all = changes.exceptions_too
                    && at
                        .as_ref()
                        .is_some_and(|(recurring, at)| differs(fields, recurring, at));
                let mut exception = fields.clone();
                changes.follow(&mut exception, if takes_all { fields } else { was });
                // One at its Occurrence's time moves with it.
                if let Some((_, at)) = &at
                    && *at == fields.times
                {
                    exception.set_times(slot)?;
                } else if takes_all && let Some((from, to)) = &changes.times {
                    exception.set_times(rule::shifted_or_moved(&fields.times, from, to)?)?;
                    exception.zone_pinned = false;
                }
                exception
            };
            // Its recurrence ID stays as obtained while it names the same
            // Occurrence of `new` in the form RFC 5545 asks for beside it;
            // one whose Occurrence moved is written in the Normal Form (ADR
            // 0012).
            let recurring = new.recurring_times();
            let as_obtained = fields
                .recurrence_id
                .clone()
                .filter(|obtained| obtained.normal_form(recurring.as_ref()) == moved);
            exception.recurrence_id = Some(match as_obtained {
                Some(as_obtained) => as_obtained.conforming_to(recurring.as_ref()),
                None => moved.to_recurrence_id(recurring.as_ref()),
            });
            let written = self.write_exception(journal_transaction, Some(*id), new, exception)?;
            if Some(*id) == changing {
                kept = Some(written);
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
        || fields.times != *slot
}

/// Changes every Occurrence: the whole Recurring Event. Its cancelled
/// Occurrences and Exceptions move with it.
fn all(
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    rid: &NormalForm,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let (id, recurring) = loaded.recurring_event();
    let changes = loaded.changes(change, changing, zone, exceptions_too)?;
    let was = &recurring.times;
    let kept = recurring.rule.as_ref().map(|rule| rule.text().to_owned());
    let mut fields = loaded.changed(&changes, was, kept)?;
    fields.exdates = match fields.rule {
        Some(_) => rule::moved_dates(&recurring.exdates, was, &fields.times),
        None => ExcludedDates::default(),
    };
    let calendar_id = changes.calendar_id.unwrap_or(loaded.calendar_id);
    let (id, uid) = loaded.write_over(
        journal_transaction,
        *id,
        &StoredEvent {
            calendar_id,
            fields: fields.clone(),
        },
    )?;
    let moved = rule::moved_original(rid.as_str(), was, &fields.times).map(NormalForm::of);
    let new = became(calendar_id, uid, id, fields);
    let kept = loaded.carry_exceptions(
        journal_transaction,
        |_| true,
        &changes,
        was,
        &new,
        changing.stored,
    )?;
    now_at(journal_transaction, &new, kept, moved)
}

/// Changes the Occurrence `rid` and every later one: the Recurring Event
/// ends before it, and they become a Recurring Event of their own, with the
/// cancelled Occurrences and Exceptions among them. From the first
/// Occurrence on, that is all of them.
fn following(
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    rid: &NormalForm,
    exceptions_too: bool,
    change: Edit,
) -> Result<Edited> {
    let (id, recurring) = loaded.recurring_event();
    let slot = changing
        .slot
        .as_ref()
        .ok_or(CoreError::OccurrenceNotFound)?;
    let Some(ended) = rule::rule_until(recurring, rid.as_str())? else {
        return all(
            journal_transaction,
            zone,
            loaded,
            changing,
            rid,
            exceptions_too,
            change,
        );
    };
    let changes = loaded.changes(change, changing, zone, exceptions_too)?;
    let carried = |id: &str| rule::is_from(id, rid.as_str());
    let mut fields = loaded.changed(&changes, slot, rule::rule_from(recurring, rid.as_str()))?;
    fields.exdates = match fields.rule {
        Some(_) => rule::moved_dates(&recurring.exdates.filter(carried), slot, &fields.times),
        None => ExcludedDates::default(),
    };
    journal_transaction
        .replace(
            *id,
            &StoredEvent {
                calendar_id: loaded.calendar_id,
                fields: EventFields {
                    rule: Some(ended),
                    exdates: recurring.exdates.filter(|id| !carried(id)),
                    ..recurring.clone()
                },
            },
        )
        .map(drop)?;
    let uid = new_uid();
    let calendar_id = changes.calendar_id.unwrap_or(loaded.calendar_id);
    let id = journal_transaction.create(
        &uid,
        &StoredEvent {
            calendar_id,
            fields: fields.clone(),
        },
    )?;
    let moved = rule::moved_original(rid.as_str(), slot, &fields.times).map(NormalForm::of);
    let new = became(calendar_id, uid, id, fields);
    let kept = loaded.carry_exceptions(
        journal_transaction,
        carried,
        &changes,
        slot,
        &new,
        changing.stored,
    )?;
    now_at(journal_transaction, &new, kept, moved)
}

/// The Occurrence that the changed one is now: the Exception `kept`, or the
/// Occurrence `rid` of `new`, or its first when it has no such Occurrence
/// any more.
fn now_at(
    journal_transaction: &JournalTransaction,
    new: &Loaded,
    kept: Option<EventId>,
    rid: Option<NormalForm>,
) -> Result<Edited> {
    if let Some(kept) = kept {
        let event = journal_transaction
            .database_transaction()
            .find_event(kept)?;
        let recurring = new.recurring_times();
        let recurrence_id =
            super::normal_form(&event.fields, recurring.as_ref()).map(NormalForm::into_string);
        return Ok(edited(kept, event, recurrence_id));
    }
    let (id, fields) = new.recurring_event();
    let slot = match (&fields.rule, &rid) {
        (Some(_), Some(rid)) => rule::occurrence_at(fields, rid.as_str()),
        _ => None,
    };
    let recurrence_id = match &slot {
        Some(_) => rid.map(NormalForm::into_string),
        None if fields.rule.is_some() => {
            let start = fields.times.start_text();
            rule::occurrence_at(fields, &start).map(|_| start)
        }
        None => None,
    };
    Ok(Edited {
        id: *id,
        calendar_id: new.calendar_id,
        title: fields.title.clone(),
        times: slot.unwrap_or(fields.times),
        recurrence_id,
    })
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
        let times = was.times.edit(draft.shown_times, zone)?;
        let from = changing.slot.as_ref().unwrap_or(&was.times);
        let changed = |was: &String, now: String| (*was != now).then_some(now);
        Ok(Self {
            title: changed(&was.title, draft.title),
            location: changed(&was.location, draft.location),
            description: changed(&description, draft.description),
            times: (times != was.times).then_some((*from, times)),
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
/// the Recurring Event with the Occurrence's recurrence ID in the Normal
/// Form, none for an Event that doesn't repeat or an Exception whose
/// Recurring Event is gone.
fn alone(
    journal_transaction: &mut JournalTransaction,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    recurring: Option<(&Stored, &NormalForm)>,
    change: Edit,
) -> Result<Edited> {
    let calendar_id = loaded.calendar_id;
    let repeat = recurring.and_then(|((_, fields), _)| rule::repeat_of(fields).0);
    let changes = Changes::of(change, changing, calendar_id, repeat, zone, false)?;
    let mut fields = changes.applied(&changing.fields)?;
    match changes.repeat {
        None => {}
        Some(Some(repeat)) if recurring.is_none() && changing.fields.recurrence_id.is_none() => {
            fields.rule = Some(rule::rule_for(repeat, None, &fields.times)?);
        }
        // An Exception can't repeat.
        Some(_) => return Err(CoreError::InvalidRepeat),
    }
    match (recurring, changes.calendar_id) {
        (Some((_, rid)), Some(target)) => {
            loaded.cancel(journal_transaction, rid)?;
            let event = StoredEvent {
                calendar_id: target,
                fields: EventFields {
                    recurrence_id: None,
                    ..fields
                },
            };
            let id = journal_transaction.create(&new_uid(), &event)?;
            Ok(edited(id, event, None))
        }
        (Some(((id, recurring), rid)), None) if changes.is_empty() && changing.stored.is_none() => {
            Ok(Edited {
                id: *id,
                calendar_id,
                title: recurring.title.clone(),
                times: changing.fields.times,
                recurrence_id: Some(rid.clone().into_string()),
            })
        }
        (_, target) => {
            let event = StoredEvent {
                calendar_id: target.unwrap_or(calendar_id),
                fields,
            };
            // Only a Recurring Event gives an Occurrence that isn't stored.
            let id = match changing.stored {
                Some(id) => loaded.write_over(journal_transaction, id, &event)?.0,
                None => journal_transaction.create(&loaded.uid, &event)?,
            };
            // One without its Recurring Event, or changing none of its
            // Occurrences, is an Event of its own.
            let recurrence_id = recurring
                .filter(|_| changing.slot.is_some())
                .map(|(_, rid)| rid.clone().into_string());
            Ok(edited(id, event, recurrence_id))
        }
    }
}

fn edited(id: EventId, event: StoredEvent, recurrence_id: Option<String>) -> Edited {
    Edited {
        id,
        calendar_id: event.calendar_id,
        title: event.fields.title,
        times: event.fields.times,
        recurrence_id,
    }
}
