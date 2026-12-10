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

/// What the user chose in the Scope Prompt: the scope, whether the
/// Exceptions with values of their own that stay take the change too, and
/// whether those whose Occurrence the change drops are removed, else kept as
/// single Events (see [`ExceptionCounts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScopeChoice {
    pub scope: Scope,
    pub exceptions_too: bool,
    pub remove_dropped: bool,
}

impl ScopeChoice {
    /// The Occurrence alone, which reaches no other Exception.
    const ALONE: Self = Self {
        scope: Scope::This,
        exceptions_too: false,
        remove_dropped: true,
    };
}

/// The Exceptions with values of their own that a change to an Occurrence
/// reaches in each scope, besides the one changed (see [`ScopeExceptions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExceptionCounts {
    pub this_and_following: ScopeExceptions,
    pub all: ScopeExceptions,
}

/// The Exceptions with values of their own a change in one scope reaches:
/// those whose title, location, description or time differs from what their
/// Recurring Event gives them, and those that name no Occurrence of its
/// rule (ADR 0022). Those that `stay` keep their values unless the user
/// asks for them to take the change too; those whose Occurrence the change
/// drops, or that name none when it changes the timing, are `dropped`, and
/// the user removes them or keeps them as single Events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScopeExceptions {
    pub stay: u32,
    pub dropped: u32,
}

/// The [`ExceptionCounts`] of `change` to the Occurrence of the Event `key`
/// with the recurrence ID `named`, as [`edit_occurrence`] would make it,
/// counted by the step that carries the Exceptions over. None when the
/// change can only be to that Occurrence alone, with no question: an
/// Exception that names no Occurrence of its rule, or whose Recurring Event
/// is gone (ADR 0022). A scope in which the change gives no Occurrence
/// counts none, and the change is refused only where it gives none in
/// either.
pub(crate) fn exception_counts(
    source: &impl Source,
    zone: Tz,
    key: &CombinedEventKey,
    named: &RecurrenceId,
    change: &Edit,
) -> Result<Option<ExceptionCounts>> {
    let opened = Opened::load(source, key)?;
    let loaded = &opened.loaded;
    let Target::InSeries { original, changing } = Target::of(&opened, named)? else {
        return Ok(None);
    };
    let count = |scope| -> Result<ScopeExceptions> {
        let choice = ScopeChoice {
            scope,
            ..ScopeChoice::ALONE
        };
        let reshape = loaded.reshape(&changing, original, change.clone(), zone, choice)?;
        let mut counted = ScopeExceptions {
            stay: 0,
            dropped: 0,
        };
        for (exception, fate) in loaded.fates(&reshape) {
            if changing.stored == Some(loaded.key_of(&exception.fields)) {
                continue;
            }
            match fate {
                Fate::Stays { .. } if loaded.has_values_of_its_own(exception) => counted.stay += 1,
                Fate::Dropped => counted.dropped += 1,
                Fate::Stays { .. } | Fate::Goes => {}
            }
        }
        Ok(counted)
    };
    let following = count(Scope::ThisAndFollowing);
    let all = count(Scope::All);
    // A change that gives no Occurrence in one scope, such as an end before
    // the changed Occurrence, can still be made in the other: that one
    // counts none, and saving in it is refused as the error.
    let refused = following.is_err() && all.is_err();
    let or_none = |counted| match counted {
        Err(CoreError::InvalidRepeat) if !refused => Ok(ScopeExceptions {
            stay: 0,
            dropped: 0,
        }),
        counted => counted,
    };
    Ok(Some(ExceptionCounts {
        this_and_following: or_none(following)?,
        all: or_none(all)?,
    }))
}

/// What the user changed an Occurrence to: a draft from the editor, or a new
/// time from a drag or a resize, with everything else as it was.
#[derive(Clone)]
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
    pub recurrence_id: Option<RecurrenceId>,
}

/// Changes the Occurrence of the Event `key` with the recurrence ID
/// `recurrence_id`, as its [`crate::Occurrence`] has them, in the scope and
/// with the Exceptions as `choice` says (see [`ExceptionCounts`]): compared
/// with the stored ones as it is, so one in another form than the stored
/// one names no Occurrence (`OccurrenceNotFound`), as a stale key names no
/// Event. Times in `change` are in the Display Time Zone `zone`.
pub(crate) fn edit_occurrence(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    key: &CombinedEventKey,
    recurrence_id: &RecurrenceId,
    choice: ScopeChoice,
    change: Edit,
) -> Result<Edited> {
    let opened = Opened::load(snapshot_writer, key)?;
    edit_opened(
        snapshot_writer,
        zone,
        &opened,
        recurrence_id,
        choice,
        change,
    )
}

/// Changes the Occurrence `named` of the Event `opened` as
/// [`edit_occurrence`] does.
fn edit_opened(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    opened: &Opened,
    named: &RecurrenceId,
    choice: ScopeChoice,
    change: Edit,
) -> Result<Edited> {
    let loaded = &opened.loaded;
    let (original, changing) = match Target::of(opened, named)? {
        Target::Alone { changing, original } => {
            let recurring = loaded.recurring().zip(original);
            return alone(snapshot_writer, zone, loaded, &changing, recurring, change);
        }
        Target::InSeries { original, changing } => (original, changing),
    };
    if choice.scope == Scope::This {
        let recurring = Some((loaded.recurring_event(), original));
        return alone(snapshot_writer, zone, loaded, &changing, recurring, change);
    }
    let reshape = loaded.reshape(&changing, original, change, zone, choice)?;
    in_scope(snapshot_writer, loaded, &changing, original, &reshape)
}

/// The Occurrence a change in a scope is to.
enum Target {
    /// An Exception a change is to alone: one whose Recurring Event is gone,
    /// an Event of its own, or one that names no Occurrence of its rule,
    /// with its original start then, as no Occurrence gives a change of its
    /// time a reference (ADR 0022).
    Alone {
        changing: Changing,
        original: Option<NaiveDateTime>,
    },
    /// An Occurrence of the Recurring Event, with its original start.
    InSeries {
        original: NaiveDateTime,
        changing: Changing,
    },
}

impl Target {
    /// The Occurrence `named` of `opened`, compared as
    /// [`Opened::exception_named`] compares it.
    fn of(opened: &Opened, named: &RecurrenceId) -> Result<Self> {
        let exception = opened
            .exception_named(named)?
            .map(|exception| exception.fields.clone());
        let loaded = &opened.loaded;
        let Some(recurring) = loaded.recurring() else {
            let fields = exception.ok_or(CoreError::OccurrenceNotFound)?;
            return Ok(Self::Alone {
                changing: Changing::stored(loaded, fields, None),
                original: None,
            });
        };
        let original = named.original_start_named(recurring.times())?;
        let slot = rule::occurrence_at(recurring, original);
        let changing = match (exception, slot) {
            (Some(fields), None) => {
                return Ok(Self::Alone {
                    changing: Changing::stored(loaded, fields, None),
                    original: Some(original),
                });
            }
            (Some(fields), Some(_)) => Changing::stored(loaded, fields, slot),
            (None, Some(times)) => Changing::occurrence(recurring, original, times, slot),
            (None, None) => return Err(CoreError::OccurrenceNotFound),
        };
        Ok(Self::InSeries { original, changing })
    }
}

/// Changes an Event as a whole: a single Event or an Exception alone, a
/// Recurring Event with all its Occurrences, from its first date, removing
/// the Exceptions whose Occurrence the change drops.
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
            ScopeChoice::ALONE,
            change,
        );
    }
    let fields = opened.fields();
    let loaded = &opened.loaded;
    if loaded.recurring().is_none() {
        // An Event that doesn't repeat is changed as its start's Occurrence
        // alone would be.
        let changing = Changing::stored(loaded, fields.clone(), None);
        return alone(snapshot_writer, zone, loaded, &changing, None, change);
    }
    // A Recurring Event's start is its first Occurrence's original start.
    let start = fields.times().first_start();
    let changing = Changing::occurrence(fields, start, *fields.times(), None);
    let choice = ScopeChoice {
        scope: Scope::All,
        ..ScopeChoice::ALONE
    };
    let reshape = loaded.reshape(&changing, start, change, zone, choice)?;
    in_scope(snapshot_writer, loaded, &changing, start, &reshape)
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

/// The Event that the changed Occurrences became, with `fields`, written
/// as `written`, the key its write gave back; no Exceptions yet.
fn became(written: CombinedEventKey, fields: EventFields) -> Loaded {
    Loaded {
        calendar_id: written.calendar_id,
        uid: written.uid,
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
        choice: ScopeChoice,
    ) -> Result<Changes> {
        let repeat = rule::repeat_of(self.recurring_event()).0;
        Changes::of(change, changing, self.calendar_id, repeat, zone, choice)
    }

    /// What `change` to the Occurrence `changing`, with the original start
    /// `original`, makes of the Recurring Event in the scope `choice` names:
    /// for "this and following events", the Occurrences from it on become a
    /// Recurring Event of their own; for all events, all of them change. From the first Occurrence on, that is all of
    /// them. Their cancelled Occurrences move with them.
    fn reshape(
        &self,
        changing: &Changing,
        original: NaiveDateTime,
        change: Edit,
        zone: Tz,
        choice: ScopeChoice,
    ) -> Result<Reshape> {
        let recurring = self.recurring_event();
        let split = if choice.scope == Scope::ThisAndFollowing {
            let slot = changing
                .slot
                .as_ref()
                .ok_or(CoreError::OccurrenceNotFound)?;
            rule::schedule_until(recurring, original)?.map(|ended| (original, ended, *slot))
        } else {
            None
        };
        let changes = self.changes(change, changing, zone, choice)?;
        let (first, rule) = match &split {
            Some((from, _, slot)) => (*slot, rule::rule_from(recurring, *from)),
            None => (
                *recurring.times(),
                recurring.rule().map(|rule| rule.text().to_owned()),
            ),
        };
        let fields = self.changed(&changes, &first, rule)?;
        let mut reshape = Reshape {
            changes,
            first,
            fields,
            split: split.map(|(from, ended, _)| (from, ended)),
        };
        if reshape.fields.rule().is_some() {
            let moved: Vec<_> = (recurring.schedule.excluded())
                .filter(|start| reshape.carries(*start))
                .map(|start| rule::moved_start(start, &first, reshape.fields.times()))
                .collect();
            reshape.fields.schedule = reshape.fields.schedule.excluding(moved);
        }
        Ok(reshape)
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
        if !(arrives && Loaded::of_uid(snapshot_writer, event.calendar_id, &self.uid)?.exists()) {
            return snapshot_writer.replace(key, event);
        }
        snapshot_writer.delete(key)?;
        snapshot_writer.create(&new_uid(), event)
    }

    /// Whether `exception`, one of these Exceptions, of a Recurring Event,
    /// names no Occurrence of its rule (ADR 0022), or is one whose title,
    /// location, description or time differs from what the Recurring Event
    /// gives it.
    fn has_values_of_its_own(&self, exception: &Exception) -> bool {
        self.recurring().is_some()
            && self
                .slot_of(exception)
                .is_none_or(|(recurring, slot)| differs(&exception.fields, recurring, &slot))
    }

    /// What becomes of each of these Exceptions that `reshape` carries, in
    /// the order to write them: from the side the Recurring Event moves to,
    /// so that no two hold one recurrence ID at once, as one moved by a
    /// whole period takes the place of the next.
    fn fates(&self, reshape: &Reshape) -> Vec<(&Exception, Fate)> {
        let was = self.recurring_event();
        let now = &reshape.fields;
        let mut exceptions: Vec<(NaiveDateTime, &Exception)> = (self.exceptions.iter())
            .map(|exception| {
                (
                    exception.recurrence_id.original_start(was.times()),
                    exception,
                )
            })
            .filter(|(original, _)| reshape.carries(*original))
            .collect();
        exceptions.sort_by_key(|(original, _)| *original);
        if now.times().first_start() > reshape.first.first_start() {
            exceptions.reverse();
        }
        let timing = reshape.changes.changes_timing();
        (exceptions.into_iter())
            .map(|(original, exception)| {
                let moved = rule::moved_start(original, &reshape.first, now.times());
                let fate = match rule::occurrence_at(now, moved) {
                    Some(slot) => Fate::Stays {
                        moved,
                        slot: Some(slot),
                    },
                    // One naming no Occurrence stays until a change of
                    // timing (ADR 0022).
                    None if !timing && self.slot_of(exception).is_none() => {
                        Fate::Stays { moved, slot: None }
                    }
                    None if self.has_values_of_its_own(exception) => Fate::Dropped,
                    None => Fate::Goes,
                };
                (exception, fate)
            })
            .collect()
    }

    /// Writes these Exceptions as the Exceptions of `new`, the Recurring
    /// Event that this one became as `reshape` says, each as its
    /// [`Fate`] says. Each that stays keeps what it changed on its own and
    /// follows the changes in the rest; the one that was changed,
    /// `changing`, takes them all. With `exceptions_too`, each with values
    /// of its own takes them all, its time shifted by as much as the changed
    /// Occurrence's. One dropped is deleted with `remove_dropped`, else kept
    /// as a single Event with a new UID; the one changed is deleted either
    /// way. Returns the Occurrence the Exception `changing` names is now, if
    /// one was changed and is kept.
    fn carry_exceptions(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        reshape: &Reshape,
        new: &Loaded,
        changing: Option<&CombinedEventKey>,
    ) -> Result<Option<Edited>> {
        let was = self.recurring_event();
        let now = new.recurring_event();
        let changes = &reshape.changes;
        let mut kept = None;
        for (stored, fate) in self.fates(reshape) {
            let fields = &stored.fields;
            let key = self.key_of(fields);
            let is_changing = changing == Some(&key);
            let (moved, slot) = match fate {
                Fate::Stays { moved, slot } => (moved, slot),
                Fate::Dropped if !is_changing && !changes.remove_dropped => {
                    snapshot_writer.delete(&key)?;
                    // In the Calendar the change moves the series to, as
                    // it was among the events the user changed.
                    let single = StoredEvent {
                        calendar_id: changes.calendar_id.unwrap_or(self.calendar_id),
                        fields: EventFields {
                            recurrence_id: None,
                            ..fields.clone()
                        },
                    };
                    snapshot_writer.create(&new_uid(), &single)?;
                    continue;
                }
                Fate::Dropped | Fate::Goes => {
                    snapshot_writer.delete(&key)?;
                    continue;
                }
            };
            let mut exception = if is_changing {
                changes.applied(fields)?
            } else {
                let at = self.slot_of(stored);
                // Only those counted take it all (see [`ExceptionCounts`]).
                let takes_all = changes.exceptions_too && self.has_values_of_its_own(stored);
                let mut exception = fields.clone();
                changes.follow(&mut exception, if takes_all { fields } else { was });
                // One at its Occurrence's time moves with it.
                if let (Some((_, at)), Some(slot)) = (&at, slot)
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
            exception.recurrence_id = Some(recurrence_id.clone());
            let now_is = is_changing.then(|| exception.clone());
            let written = self.write_exception(snapshot_writer, stored, new, exception)?;
            if let Some(fields) = now_is {
                kept = Some(edited(written, fields, Some(recurrence_id)));
            }
        }
        Ok(kept)
    }
}

/// What the Occurrences in a scope become (Reshape, new term, code only):
/// the changes, and the Recurring Event they make.
struct Reshape {
    changes: Changes,
    /// The time of the first Occurrence changed, as the rule gave it.
    first: EventTimes,
    /// The Recurring Event the Occurrences become.
    fields: EventFields,
    /// For "this and following events", the original start they are
    /// changed from, with the schedule of the Recurring Event ended before
    /// it; none for all events.
    split: Option<(NaiveDateTime, EventSchedule)>,
}

impl Reshape {
    /// Whether the Occurrence with the original start `original` is among
    /// those changed.
    fn carries(&self, original: NaiveDateTime) -> bool {
        (self.split.as_ref()).is_none_or(|(from, _)| rule::is_from(original, *from))
    }
}

/// What a change in a scope makes of an Exception it carries.
enum Fate {
    /// It stays, an Exception for the Occurrence with the original start
    /// `moved`, whose time the rule gives as `slot`; none for one that
    /// names no Occurrence of its rule.
    Stays {
        moved: NaiveDateTime,
        slot: Option<EventTimes>,
    },
    /// It has values of its own and its Occurrence goes, or it names none
    /// and the change is to the timing: the user removes it or keeps it.
    Dropped,
    /// Its Occurrence goes, and it has no values of its own: kept, it would
    /// only be the Occurrence the user removed. It is deleted.
    Goes,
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

/// Changes the Occurrences of `loaded` as `reshape` says, the changed one,
/// `changing`, with the original start `original`: every Occurrence, the
/// whole Recurring Event, or with a split the Occurrences from it on, which
/// become a Recurring Event of their own while the Recurring Event ends
/// before them. Its cancelled Occurrences and Exceptions move with them.
fn in_scope(
    snapshot_writer: &mut SnapshotWriter,
    loaded: &Loaded,
    changing: &Changing,
    original: NaiveDateTime,
    reshape: &Reshape,
) -> Result<Edited> {
    let recurring = loaded.recurring_event();
    let calendar_id = reshape.changes.calendar_id.unwrap_or(loaded.calendar_id);
    let became_event = StoredEvent {
        calendar_id,
        fields: reshape.fields.clone(),
    };
    let written = match &reshape.split {
        None => loaded.write_over(snapshot_writer, &loaded.key_of(recurring), &became_event)?,
        Some((from, ended)) => {
            let before = recurring.schedule.excluded();
            let ended = StoredEvent {
                calendar_id: loaded.calendar_id,
                fields: EventFields {
                    schedule: ended.excluding(before.filter(|start| !rule::is_from(*start, *from))),
                    ..recurring.clone()
                },
            };
            snapshot_writer.replace(&loaded.key_of(recurring), &ended)?;
            snapshot_writer.create(&new_uid(), &became_event)?
        }
    };
    let moved = rule::moved_start(original, &reshape.first, reshape.fields.times());
    let new = became(written, reshape.fields.clone());
    let kept = loaded.carry_exceptions(snapshot_writer, reshape, &new, changing.stored.as_ref())?;
    Ok(kept.unwrap_or_else(|| now_at(&new, moved)))
}

/// The Occurrence that the changed one is now, when no Exception was
/// changed: the Occurrence of `new` with the original start `original`, or
/// its first when it has no such Occurrence any more.
fn now_at(new: &Loaded, original: NaiveDateTime) -> Edited {
    let fields = new.recurring_event();
    let slot = rule::occurrence_at(fields, original);
    let recurrence_id = match &slot {
        Some(_) => Some(RecurrenceId::of_start(original, fields.times())),
        None => {
            let first = fields.times().first_start();
            rule::occurrence_at(fields, first)
                .map(|_| RecurrenceId::of_start(first, fields.times()))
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
    /// Whether the Exceptions with values of their own that the change
    /// drops are deleted, else kept as single Events.
    remove_dropped: bool,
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
        choice: ScopeChoice,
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
            exceptions_too: choice.exceptions_too,
            remove_dropped: choice.remove_dropped,
        })
    }

    /// Whether it changes the timing of the Occurrences: their start, time
    /// zone or repeat rule.
    fn changes_timing(&self) -> bool {
        self.repeat.is_some()
            || (self.times.as_ref()).is_some_and(|(from, to)| {
                (from.first_start(), from.start_zone(), from.is_all_day())
                    != (to.first_start(), to.start_zone(), to.is_all_day())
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
    // One naming no Occurrence shows no repeat rule, as an Event of its own
    // does (`Opened::to_event`).
    let repeat = (recurring.filter(|_| changing.slot.is_some()))
        .and_then(|(fields, _)| rule::repeat_of(fields).0);
    let changes = Changes::of(
        change,
        changing,
        calendar_id,
        repeat,
        zone,
        ScopeChoice::ALONE,
    )?;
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
            match &changing.stored {
                // One naming no Occurrence leaves none to cancel (ADR 0022).
                Some(key) if changing.slot.is_none() => snapshot_writer.delete(key)?,
                _ => loaded.cancel(snapshot_writer, original)?,
            }
            let event = StoredEvent {
                calendar_id: target,
                fields: EventFields {
                    recurrence_id: None,
                    ..fields
                },
            };
            let key = snapshot_writer.create(&new_uid(), &event)?;
            Ok(edited(key, event.fields, None))
        }
        (Some((recurring, original)), None) if changes.is_empty() && changing.stored.is_none() => {
            Ok(Edited {
                combined_event_key: loaded.key_of(recurring),
                title: recurring.title.clone(),
                times: *changing.fields.times(),
                recurrence_id: Some(RecurrenceId::of_start(original, recurring.times())),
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
                None => snapshot_writer.create(&loaded.uid, &event)?,
            };
            // One without its Recurring Event is an Event of its own; one
            // naming no Occurrence keeps its recurrence ID (ADR 0022).
            let recurrence_id = match recurring {
                None => None,
                Some(_) if changing.slot.is_none() => event.fields.recurrence_id.clone(),
                Some((recurring, original)) => {
                    Some(RecurrenceId::of_start(original, recurring.times()))
                }
            };
            Ok(edited(key, event.fields, recurrence_id))
        }
    }
}

/// The Occurrence that the changed one is now, of the Event `key` with
/// `fields`.
fn edited(
    key: CombinedEventKey,
    fields: EventFields,
    recurrence_id: Option<RecurrenceId>,
) -> Edited {
    Edited {
        combined_event_key: key,
        times: *fields.times(),
        title: fields.title,
        recurrence_id,
    }
}
