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

use std::collections::BTreeMap;

use chrono::NaiveDateTime;
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::rule::{EndDate, RepeatRule};
use super::{
    EventDraft, EventFields, EventSchedule, EventTimes, Exception, Handed, Loaded, OccurrenceKind,
    Opened, RecurrenceId, Source, TakenKinds, new_uid, rule,
};
use crate::comparison::EntryVersionContent;
use crate::history::{SnapshotId, SnapshotWriter};
use crate::history::{SnapshotOrigin, UserAction};
use crate::ical::read::{Time, looks_like_html};
use crate::store::{CurrentVersions, DatabaseTransaction, EventEntryId, StoredEvent};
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

/// What the user chose in the Scope Prompt: the scope, and for "this and
/// following events" and "all events", which write Exceptions the window
/// never read, what becomes of them with the Snapshot of the counts the
/// user chose by ([`WiderChoice`]). "This" carries none, by its type: the
/// Occurrence Reference covers what it writes, and the counts' Snapshot
/// would refuse it over another Exception's change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "scope", rename_all = "camelCase")]
pub enum ScopeChoice {
    This,
    ThisAndFollowing(WiderChoice),
    All(WiderChoice),
}

/// The choice of "this and following events" or "all events": the Snapshot
/// of the [`ExceptionCounts`] it was made by, the Scope Prompt's, which the
/// change is refused by when any of the Event's Event Entries changed since
/// ([`CoreError::ChangedSinceRead`]), whether the Exceptions that stay take
/// the change of the [`TakenFields`] too, and whether those whose
/// Occurrence the change drops are removed, else kept as single Events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WiderChoice {
    pub snapshot: SnapshotId,
    pub exceptions_too: bool,
    pub remove_dropped: bool,
}

/// The scope a change is made in and what becomes of the Exceptions in it,
/// as the steps of a change take it once the Snapshot of its counts, if
/// any, was checked.
#[derive(Debug, Clone, Copy)]
struct Chosen {
    scope: Scope,
    exceptions_too: bool,
    remove_dropped: bool,
}

impl Chosen {
    /// The Occurrence alone, which reaches no other Exception.
    const ALONE: Self = Self {
        scope: Scope::This,
        exceptions_too: false,
        remove_dropped: true,
    };

    /// `scope` with what `wider` says of the Exceptions.
    fn wider(scope: Scope, wider: &WiderChoice) -> Self {
        Self {
            scope,
            exceptions_too: wider.exceptions_too,
            remove_dropped: wider.remove_dropped,
        }
    }
}

impl ScopeChoice {
    /// The choice as the steps of a change take it, refused with
    /// [`CoreError::ChangedSinceRead`] where it carries the Snapshot of
    /// counts after which any of `loaded`'s Event Entries, read from
    /// `source` in the change's Database Transaction, changed
    /// ([`Loaded::check_as_read`]).
    fn checked(&self, source: &impl Source, loaded: &Loaded) -> Result<Chosen> {
        let (scope, wider) = match self {
            Self::This => return Ok(Chosen::ALONE),
            Self::ThisAndFollowing(wider) => (Scope::ThisAndFollowing, wider),
            Self::All(wider) => (Scope::All, wider),
        };
        loaded.check_as_read(source, wider.snapshot)?;
        Ok(Chosen::wider(scope, wider))
    }
}

/// The Exceptions that a change to an Occurrence reaches in each scope,
/// besides the one changed (see [`ScopeExceptions`]), the fields in which
/// the Recurring Event changes, and those of them it takes from the changed
/// Occurrence beyond the edit, and the Snapshot of the read they were
/// counted in, the Scope Prompt's, which the user's choice hands back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ExceptionCounts {
    pub this_and_following: ScopeExceptions,
    /// None when "all events" isn't offered: the change moves the
    /// Occurrence to another day, and it isn't the first
    /// ([`CoreError::DayOnlyFromFirst`]).
    pub all: Option<ScopeExceptions>,
    /// The fields in which the Recurring Event changes, which those that
    /// stay take when the user asks for it, and "Also change …" names.
    pub taken: TakenFields,
    /// Of those, the ones the edit left as they were: values of its own of
    /// the changed Occurrence, an Exception, that the Recurring Event takes
    /// beyond the edit, which the question names in a line (ticket 262).
    pub own_values: TakenFields,
    /// The Snapshot the counts were read at (`GLOSSARY.md`, "Snapshot"),
    /// which a change in a wider scope hands back in its [`WiderChoice`].
    pub snapshot: SnapshotId,
}

/// Which of an Event's title, location and description a change gives:
/// the fields a change of a Recurring Event gives its Exceptions when the
/// user asks for it ("Also change …"), never their start and end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakenFields {
    pub title: bool,
    pub location: bool,
    pub description: bool,
}

impl TakenFields {
    /// These fields but those in `other`.
    fn without(self, other: Self) -> Self {
        Self {
            title: self.title && !other.title,
            location: self.location && !other.location,
            description: self.description && !other.description,
        }
    }
}

/// The Exceptions a change in one scope reaches. Those that `stay` keep
/// their own values of the [`TakenFields`] unless the user asks for them to
/// take the change too, and are counted only where that changes one
/// ([`Changes::differ_when_ticked`]). Those with values of their own, a
/// title, location, description, time or Unimplemented Field that differs
/// from what their Recurring Event gives them, or naming no Occurrence of
/// its rule (ADR 0022), whose Occurrence the change drops, or that name
/// none when it changes the timing, are `dropped`, and the user removes
/// them or keeps them as single Events. The cancelled Occurrences whose
/// original start the changed rule doesn't give come back, their excluded
/// dates dropped; `cancelled_back` counts those the user sees again (`Loaded::reshape`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScopeExceptions {
    pub stay: u32,
    pub dropped: u32,
    pub cancelled_back: u32,
}

/// The [`ExceptionCounts`] of `change` to the Occurrence `handed`, read
/// at the Snapshot `read`, as [`edit_occurrence`] would make it, judged and refused where
/// the Occurrence changed since its read as the change is, counted by the step that
/// carries the Exceptions over, in the Database Transaction `store`, whose
/// Snapshot they carry (they take no counts' Snapshot, they give one).
/// None when the change can only be to that Occurrence alone, with no
/// question: an Exception that names no Occurrence of its rule, or whose
/// Recurring Event is gone (ADR 0022), which as single-kind Exceptions the
/// check of the read refuses first. A scope in which the change gives
/// no Occurrence counts none, and the change is refused only where it
/// gives none in either.
pub(crate) fn exception_counts(
    store: &DatabaseTransaction,
    zone: Tz,
    handed: Handed,
    read: SnapshotId,
    change: &Edit,
) -> Result<Option<ExceptionCounts>> {
    let source = &**store;
    let (opened, named) = Opened::load_occurrence_as_read(source, handed, read)?;
    let named = &named;
    let loaded = &opened.loaded;
    let Target::InSeries { original, changing } = Target::of(&opened, named)? else {
        return Ok(None);
    };
    // What the change touches is the same in every scope, as [`Changes`]
    // holds no scope.
    let recurring = loaded.recurring_event();
    let taken = (loaded.changes(change.clone(), &changing, recurring, zone)?).taken();
    let edited =
        (loaded.changes(change.clone(), &changing, &changing.content.fields, zone)?).taken();
    let own_values = taken.without(edited);
    // Asked once for both scopes, as the slots don't change with the scope
    // (ticket 268).
    let slots = loaded.slots_of(&loaded.exceptions);
    let count = |scope| -> Result<ScopeExceptions> {
        let choice = Chosen {
            scope,
            ..Chosen::ALONE
        };
        let reshape = loaded.reshape(&changing, original, change.clone(), zone, choice)?;
        let mut counted = ScopeExceptions {
            cancelled_back: reshape.cancelled_back,
            ..ScopeExceptions::default()
        };
        for (exception, fate) in loaded.fates(&reshape, &slots) {
            if changing.stored == Some(exception.event_entry) {
                continue;
            }
            match fate {
                Fate::Stays { .. }
                    if reshape
                        .changes
                        .differ_when_ticked(&exception.content.fields, recurring) =>
                {
                    counted.stay += 1;
                }
                Fate::Dropped => counted.dropped += 1,
                Fate::Stays { .. } | Fate::Goes => {}
            }
        }
        Ok(counted)
    };
    let following = count(Scope::ThisAndFollowing);
    let all = match count(Scope::All) {
        Err(CoreError::DayOnlyFromFirst) => None,
        counted => Some(counted),
    };
    // A change that gives no Occurrence in one scope, such as an end before
    // the changed Occurrence, can still be made in the other: that one
    // counts none, and saving in it is refused as the error.
    let refused = following.is_err() && all.as_ref().is_none_or(Result::is_err);
    let or_none = |counted| match counted {
        Err(CoreError::InvalidRepeat) if !refused => Ok(ScopeExceptions::default()),
        counted => counted,
    };
    Ok(Some(ExceptionCounts {
        this_and_following: or_none(following)?,
        all: all.map(or_none).transpose()?,
        taken,
        own_values,
        snapshot: store.read_snapshot()?,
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

/// Changes the Occurrence of a Recurring Event `handed`, in the scope and
/// with the Exceptions as `choice` says (see [`ExceptionCounts`]), refused
/// where the Occurrence changed since the Snapshot `snapshot_writer` was
/// handed as read ([`Opened::load_occurrence_as_read`]), and in a wider scope where
/// any of the Event's Event Entries changed since the Snapshot of the
/// counts `choice` carries ([`ScopeChoice::checked`]). Times
/// in `change` are in the Display Time Zone `zone`. Gives back the Event
/// Entry of the Event the Occurrence belongs to afterwards: the Exception it
/// became or that changed it, else its Recurring Event, or the Event it
/// became in another Calendar.
pub(crate) fn edit_occurrence(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    handed: Handed,
    choice: ScopeChoice,
    change: Edit,
) -> Result<EventEntryId> {
    let read = snapshot_writer.read();
    let (opened, recurrence_id) = Opened::load_occurrence_as_read(snapshot_writer, handed, read)?;
    let choice = choice.checked(snapshot_writer, &opened.loaded)?;
    edit_opened(
        snapshot_writer,
        zone,
        &opened,
        &recurrence_id,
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
    choice: Chosen,
    change: Edit,
) -> Result<EventEntryId> {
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
    in_scope(snapshot_writer, loaded, &changing, &reshape)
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
            .map(|exception| (exception.event_entry, exception.content.clone()));
        let loaded = &opened.loaded;
        let Some(recurring) = loaded.recurring() else {
            let (event_entry, content) = exception.ok_or(CoreError::OccurrenceNotFound)?;
            return Ok(Self::Alone {
                changing: Changing::stored(event_entry, content, None),
                original: None,
            });
        };
        let original = named.original_start_named(recurring.times())?;
        let slot = rule::occurrence_at(recurring, original);
        let changing = match (exception, slot) {
            (Some((event_entry, content)), None) => {
                return Ok(Self::Alone {
                    changing: Changing::stored(event_entry, content, None),
                    original: Some(original),
                });
            }
            (Some((event_entry, content)), Some(_)) => Changing::stored(event_entry, content, slot),
            (None, Some(times)) => {
                Changing::occurrence(loaded.recurring_content(), original, times, slot)
            }
            (None, None) => return Err(CoreError::OccurrenceNotFound),
        };
        Ok(Self::InSeries { original, changing })
    }
}

/// Changes the Event `handed` alone, of the Occurrence Kind single as read
/// ([`Opened::find_as_read`], [`TakenKinds::Single`]): a single Event or a
/// single-kind Exception, refused as a Stale Edit where it changed or was
/// deleted since the Snapshot `snapshot_writer` was handed as read
/// (ADR 0027). Any other kind is changed in a scope, as the window's Scope
/// Prompt asks for it by the kind (`asksScope`,
/// `src/lib/windowDialogs.svelte.ts`), and handed here is a bug. One read as
/// a single Event that repeats now is refused as changed, as what decides is
/// the read, never a change since. Gives back the Event Entry of the Event
/// afterwards.
pub(crate) fn edit_event(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    handed: Handed,
    change: Edit,
) -> Result<EventEntryId> {
    let read = snapshot_writer.read();
    let opened = Opened::find_as_read(snapshot_writer, handed, read, TakenKinds::Single)?;
    if let Some(own) = opened.exception() {
        return edit_opened(
            snapshot_writer,
            zone,
            &opened,
            &own.recurrence_id,
            Chosen::ALONE,
            change,
        );
    }
    // A single Event, as read and as it is now. It is changed as its start's
    // Occurrence alone would be.
    debug_assert_eq!(opened.kind(), OccurrenceKind::Single);
    let changing = Changing::stored(opened.event_entry(), opened.content().clone(), None);
    alone(
        snapshot_writer,
        zone,
        &opened.loaded,
        &changing,
        None,
        change,
    )
}

/// What is being changed: a stored Event, one that doesn't repeat or an
/// Exception, or an Occurrence the rule gives, as the content an Exception
/// for it would start with.
struct Changing {
    /// The Event Entry of the stored Event, none for an Occurrence the
    /// rule gives.
    stored: Option<EventEntryId>,
    content: EntryVersionContent,
    /// Its time as the rule gives it, where an Exception was before it was
    /// changed; none when the rule doesn't give it.
    slot: Option<EventTimes>,
}

impl Changing {
    /// The stored Event of the Event Entry `event_entry` with `content`, at
    /// `slot`.
    fn stored(
        event_entry: EventEntryId,
        content: EntryVersionContent,
        slot: Option<EventTimes>,
    ) -> Self {
        Self {
            stored: Some(event_entry),
            content,
            slot,
        }
    }

    /// The Occurrence with the original start `original` of the Recurring
    /// Event `recurring`, at `times`, as the content an Exception for it would
    /// start with.
    fn occurrence(
        recurring: &EntryVersionContent,
        original: NaiveDateTime,
        times: EventTimes,
        slot: Option<EventTimes>,
    ) -> Self {
        Self {
            stored: None,
            // A recurrence ID FreeCal makes is in its one form beside its
            // Recurring Event, zoned when timed (ADR 0022).
            content: recurring.occurrence(
                RecurrenceId::of_start(original, recurring.fields.times()),
                times,
            ),
            slot,
        }
    }
}

/// The Event that the changed Occurrences became, `event`, written under
/// the UID `uid` to the Event Entry `event_entry`; no Exceptions yet. It
/// was written, not read, so it has no current Entry Versions. No read is
/// compared with it, as only [`Opened::find_as_read`] compares one, with
/// what it loaded; held by review. A type of its own without versions
/// would hold it, at the cost of the scope's changes, which take a
/// [`Loaded`] whether read or written, taking two types.
fn became(event: &StoredEvent, (uid, event_entry): (String, EventEntryId)) -> Loaded {
    Loaded {
        calendar_id: event.calendar_id,
        uid,
        event: Some((event_entry, event.content.clone())),
        exceptions: Vec::new(),
        versions: CurrentVersions::default(),
    }
}

/// The changes in a scope, on Events loaded with a Recurring Event, or on
/// the Recurring Event the changed Occurrences became.
impl Loaded {
    /// What `change` to the Occurrence `changing` of the Recurring Event
    /// changes: its title, location and description where they differ from
    /// those of `compared_with`, and its time as the user changed it. For
    /// the Occurrences in a scope, `compared_with` is the Recurring Event,
    /// so that it takes the values of an Exception the user left as they
    /// were too (ticket 262); for what the user changed in the edit, the
    /// Occurrence itself.
    fn changes(
        &self,
        change: Edit,
        changing: &Changing,
        compared_with: &EventFields,
        zone: Tz,
    ) -> Result<Changes> {
        let repeat = rule::repeat_of(self.recurring_event()).0;
        Changes::of(
            change,
            changing,
            compared_with,
            self.calendar_id,
            repeat,
            zone,
        )
    }

    /// What `change` to the Occurrence `changing`, with the original start
    /// `original`, makes of the Recurring Event in the scope `choice` names:
    /// for "this and following events", the Occurrences from it on become a
    /// Recurring Event of their own; for all events, all of them change. From
    /// the first Occurrence on, that is all of them. All events move to
    /// another day only from the first Occurrence
    /// ([`CoreError::DayOnlyFromFirst`]). Each cancelled Occurrence keeps
    /// its original start, in the form of the changed start (ADR 0022), and
    /// stays cancelled where the changed rule gives it; on a change of
    /// timing, one it doesn't give comes back, its excluded date dropped.
    /// On a change to or from all-day each excluded date is dropped
    /// ([`Reshape::slots_kept`]).
    /// Counted as coming back (`cancelled_back`) is only one the user saw
    /// cancelled and sees again: one the rule gave, where the changed rule
    /// repeats as often as before. An excluded date that named no
    /// Occurrence, or one a new frequency or interval leaves out, is
    /// dropped without a count, as nothing shows again.
    fn reshape(
        &self,
        changing: &Changing,
        original: NaiveDateTime,
        change: Edit,
        zone: Tz,
        choice: Chosen,
    ) -> Result<Reshape> {
        let recurring = self.recurring_event();
        let split = if choice.scope == Scope::ThisAndFollowing {
            let slot = changing.slot.ok_or(CoreError::OccurrenceNotFound)?;
            rule::schedule_until(recurring, original)?.map(|ended| (ended, slot))
        } else {
            None
        };
        let changes = self.changes(change, changing, recurring, zone)?;
        let first_occurrence = original == recurring.times().first_start();
        let another_day = (changes.times.as_ref())
            .is_some_and(|(from, to)| from.first_start().date() != to.first_start().date());
        if choice.scope == Scope::All && another_day && !first_occurrence {
            return Err(CoreError::DayOnlyFromFirst);
        }
        let (first, rule) = match &split {
            Some((_, slot)) => (*slot, rule::rule_from(recurring, original)),
            None => (
                *recurring.times(),
                recurring.rule().map(|rule| rule.text().to_owned()),
            ),
        };
        let fields = self.changed(&changes, &first, rule.clone())?;
        let mut reshape = Reshape {
            changes,
            was: self.recurring_content().clone(),
            fields,
            choice,
            split: split.map(|(ended, _)| (original, ended)),
            cancelled_back: 0,
        };
        // The cancelled Occurrences before a split stay with the Recurring
        // Event that ends there; those it carries go to the new one.
        let (carried, before): (Vec<_>, Vec<_>) =
            (recurring.schedule.excluded()).partition(|start| reshape.carries(*start));
        if let Some((_, ended)) = &mut reshape.split {
            *ended = ended.excluding(before);
            reshape.was.fields.schedule = match rule {
                Some(rule) => EventSchedule::repeating(first, rule)?.excluding(carried.clone()),
                None => EventSchedule::once(first),
            };
        }
        if reshape.fields.rule().is_some() {
            let timing = reshape.changes.changes_timing();
            // The changed schedule has none cancelled yet, so the rule alone
            // says whether it gives each.
            let now = &reshape.fields;
            // Each carried one names the Occurrence of the changed rule as
            // an incoming one does.
            let moved = (recurring.schedule).original_starts_in(carried, &now.schedule);
            // The rule is asked once for all of them (ticket 268).
            let given_now = if timing {
                reshape.slots_kept(moved.iter().map(|(_, original)| *original))
            } else {
                BTreeMap::new()
            };
            let (kept, dropped): (Vec<_>, Vec<_>) = (moved.into_iter())
                .partition(|(_, original)| !timing || given_now.contains_key(original));
            let pattern = |repeat: Option<Repeat>| repeat.map(|r| (r.frequency, r.interval));
            let as_often = (reshape.changes.repeat)
                .is_none_or(|repeat| pattern(repeat) == pattern(rule::repeat_of(recurring).0));
            let back = if as_often {
                rule::given(recurring, dropped.iter().map(|(start, _)| *start)).len()
            } else {
                0
            };
            // A count past u32::MAX would only say "many" on the scope
            // question, and no Local Store holds that many excluded dates.
            reshape.cancelled_back = u32::try_from(back).unwrap_or(u32::MAX);
            reshape.fields.schedule =
                (reshape.fields.schedule).excluding(kept.into_iter().map(|(_, original)| original));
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
        }
        new.zone_pinned &= !changes.give_zone();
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

    /// Writes `event` over the Event of the Event Entry `id`, one of these
    /// Events, with their UID. Moved
    /// into a Calendar that already has an Event with the UID, it arrives
    /// under a new UID instead, as a new Event, so that it joins none of
    /// that Calendar's: a Calendar has one Event per UID (ticket 104).
    /// Returns its UID and the Event Entry it was written to.
    fn write_over(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        id: EventEntryId,
        event: &StoredEvent,
    ) -> Result<(String, EventEntryId)> {
        let arrives = event.calendar_id != self.calendar_id;
        if !(arrives && Loaded::of_uid(snapshot_writer, event.calendar_id, &self.uid)?.exists()) {
            let event_entry = snapshot_writer.replace(id, event)?;
            return Ok((self.uid.clone(), event_entry));
        }
        snapshot_writer.delete(id)?;
        let uid = new_uid();
        let event_entry = snapshot_writer.create(&uid, event)?;
        Ok((uid, event_entry))
    }

    /// What becomes of each of these Exceptions that `reshape` carries:
    /// each keeps its original start, in the form the changed start gives it
    /// among those carried ([`Loaded::conformed_exceptions`]), and stays
    /// where the changed rule gives an Occurrence with it, `slots` holding
    /// the slots of these Exceptions ([`Loaded::slots_of`]). On a change to
    /// or from all-day none stays ([`Reshape::slots_kept`]). Each rule is
    /// walked once for all of them (ticket 268).
    fn fates(
        &self,
        reshape: &Reshape,
        slots: &BTreeMap<NaiveDateTime, EventTimes>,
    ) -> Vec<(&Exception, Fate)> {
        let recurring = self.recurring_content();
        let was = &recurring.fields;
        let now = &reshape.fields;
        let timing = reshape.changes.changes_timing();
        let carried = (self.exceptions.iter()).filter(|exception| {
            reshape.carries(exception.recurrence_id.original_start(was.times()))
        });
        let conformed = (Self::conformed_exceptions(carried, Some(&now.schedule)).into_iter())
            .map(|(exception, form, first)| (exception, first.then_some(form)))
            .collect::<Vec<_>>();
        let original_now = |recurrence_id: &RecurrenceId| recurrence_id.original_start(now.times());
        let slots_now = reshape.slots_kept(
            (conformed.iter()).filter_map(|(_, conformed)| conformed.as_ref().map(original_now)),
        );
        (conformed.into_iter())
            .map(|(exception, conformed)| {
                let was_at = self.slot_among(exception, slots);
                let at = (conformed.as_ref())
                    .and_then(|recurrence_id| slots_now.get(&original_now(recurrence_id)).copied());
                let fate = match (conformed, at) {
                    (Some(recurrence_id), Some(slot)) => Fate::Stays {
                        recurrence_id,
                        slot: Some(slot),
                    },
                    // One naming no Occurrence stays until a change of
                    // timing (ADR 0022).
                    (Some(recurrence_id), None) if !timing && was_at.is_none() => Fate::Stays {
                        recurrence_id,
                        slot: None,
                    },
                    // One that names no Occurrence, or that differs from
                    // what the Recurring Event gives it, has values of its
                    // own.
                    _ if was_at
                        .is_none_or(|slot| differs(&exception.content, recurring, &slot)) =>
                    {
                        Fate::Dropped
                    }
                    _ => Fate::Goes,
                };
                (exception, fate)
            })
            .collect()
    }

    /// Writes these Exceptions as the Exceptions of `new`, the Recurring
    /// Event that this one became as `reshape` says, each as its
    /// [`Fate`] says. Each that stays keeps what it changed on its own and
    /// follows the changes in the rest; the one that was changed,
    /// `changing`, takes them all. With `exceptions_too`, each takes those
    /// of the [`TakenFields`] too. One at its Occurrence's time moves with
    /// it; one with a time of its own keeps it. One dropped is deleted with
    /// `remove_dropped`, else kept as a single Event with a new UID; the one
    /// changed is deleted either way. Gives back the Event Entry the one
    /// changed was written to, none where it was deleted or isn't among
    /// these.
    fn carry_exceptions(
        &self,
        snapshot_writer: &mut SnapshotWriter,
        reshape: &Reshape,
        new: &Loaded,
        changing: Option<EventEntryId>,
    ) -> Result<Option<EventEntryId>> {
        let was = self.recurring_event();
        let changes = &reshape.changes;
        let choice = reshape.choice;
        let slots = self.slots_of(&self.exceptions);
        let mut changed = None;
        for (stored, fate) in self.fates(reshape, &slots) {
            let fields = &stored.content.fields;
            let is_changing = changing == Some(stored.event_entry);
            let (recurrence_id, slot) = match fate {
                Fate::Stays {
                    recurrence_id,
                    slot,
                } => (recurrence_id, slot),
                Fate::Dropped if !is_changing && !choice.remove_dropped => {
                    snapshot_writer.delete(stored.event_entry)?;
                    // In the Calendar the change moves the series to, as
                    // it was among the events the user changed.
                    let single = StoredEvent {
                        calendar_id: changes.calendar_id.unwrap_or(self.calendar_id),
                        content: stored.content.edited(
                            &self.uid,
                            EventFields {
                                recurrence_id: None,
                                zone_pinned: fields.zone_pinned && !changes.moves(),
                                ..fields.clone()
                            },
                        ),
                    };
                    snapshot_writer.create(&new_uid(), &single)?;
                    continue;
                }
                Fate::Dropped | Fate::Goes => {
                    snapshot_writer.delete(stored.event_entry)?;
                    continue;
                }
            };
            let mut exception = if is_changing {
                changes.applied(fields)?
            } else {
                let at = self.slot_among(stored, &slots);
                let mut exception = fields.clone();
                changes.follow(
                    &mut exception,
                    if choice.exceptions_too { fields } else { was },
                );
                // One at its Occurrence's time moves with it; one with a
                // time of its own keeps it.
                if let (Some(at), Some(slot)) = (&at, slot)
                    && at == fields.times()
                {
                    exception.set_times(slot)?;
                    // A time the user changed is theirs, as the Recurring
                    // Event's is (ADR 0007, rule 4).
                    exception.zone_pinned &= *at == slot;
                }
                exception.zone_pinned &= !changes.moves();
                exception
            };
            exception.recurrence_id = Some(recurrence_id);
            let exception = stored.content.edited(&self.uid, exception);
            let written = self.write_exception(snapshot_writer, stored, new, exception)?;
            if is_changing {
                changed = Some(written);
            }
        }
        Ok(changed)
    }
}

/// What the Occurrences in a scope become (Reshape, new term, code only):
/// the changes, and the Recurring Event they make.
struct Reshape {
    changes: Changes,
    /// (new term) The Recurring Event of these Occurrences before the change: itself,
    /// or for "this and following events" as it is from the changed
    /// Occurrence on, so that what the split alone derives counts as no
    /// change ([`EntryVersionContent::edited`]).
    was: EntryVersionContent,
    /// The Recurring Event the Occurrences become.
    fields: EventFields,
    /// The scope, and what becomes of the Exceptions in it.
    choice: Chosen,
    /// For "this and following events", the original start they are
    /// changed from, with the schedule of the Recurring Event ended before
    /// it, its cancelled Occurrences before it included; none for all
    /// events.
    split: Option<(NaiveDateTime, EventSchedule)>,
    /// How many cancelled Occurrences the user sees again, their excluded
    /// dates dropped as the changed rule doesn't give them.
    cancelled_back: u32,
}

impl Reshape {
    /// Whether the Occurrence with the original start `original` is among
    /// those changed.
    fn carries(&self, original: NaiveDateTime) -> bool {
        (self.split.as_ref()).is_none_or(|(from, _)| rule::is_from(original, *from))
    }

    /// Of the original starts `originals`, in the form of the changed start,
    /// each whose Exception or cancelled Occurrence keeps its Occurrence,
    /// with that Occurrence's time: those the changed rule gives. None on a
    /// change to or from all-day, as an all-day Occurrence's start is a
    /// date, so no original start is kept (ADR 0022, ticket 278).
    fn slots_kept(
        &self,
        originals: impl IntoIterator<Item = NaiveDateTime>,
    ) -> BTreeMap<NaiveDateTime, EventTimes> {
        if self.changes.changes_to_or_from_all_day() {
            return BTreeMap::new();
        }
        rule::occurrences_at(&self.fields, originals)
    }
}

/// What a change in a scope makes of an Exception it carries.
enum Fate {
    /// It stays, an Exception with `recurrence_id`, its own in the form of
    /// the changed start, whose time the rule gives as `slot`; none for one
    /// that names no Occurrence of its rule.
    Stays {
        recurrence_id: RecurrenceId,
        slot: Option<EventTimes>,
    },
    /// It has values of its own and its Occurrence goes, or it names none
    /// and the change is to the timing: the user removes it or keeps it.
    Dropped,
    /// Its Occurrence goes, and it has no values of its own: kept, it would
    /// only be the Occurrence the user removed. It is deleted.
    Goes,
}

/// Whether the Exception `exception` differs in its title, location,
/// description, time or Unimplemented Fields from what the Recurring Event
/// `recurring` gives it, at `slot`. Another client's alarm for that one
/// Occurrence counts like any field (ADR 0017), as it would be lost without
/// a word.
fn differs(
    exception: &EntryVersionContent,
    recurring: &EntryVersionContent,
    slot: &EventTimes,
) -> bool {
    if (exception.unimplemented).differ_for_exception(&recurring.unimplemented) {
        return true;
    }
    let (fields, recurring) = (&exception.fields, &recurring.fields);
    fields.title != recurring.title
        || fields.location != recurring.location
        || (&fields.description, fields.description_html)
            != (&recurring.description, recurring.description_html)
        || fields.times() != slot
}

/// Changes the Occurrences of `loaded` as `reshape` says, the changed one
/// being `changing`: every Occurrence, the whole Recurring Event, or with a
/// split the Occurrences from it on, which become a Recurring Event of their
/// own while the Recurring Event ends before them. Its cancelled Occurrences
/// and Exceptions keep their original starts ([`Loaded::fates`]). Gives
/// back the Event Entry of the Event the changed Occurrence belongs to
/// afterwards: the Exception that changed it, where it stays, else the
/// Recurring Event the changed Occurrences became.
fn in_scope(
    snapshot_writer: &mut SnapshotWriter,
    loaded: &Loaded,
    changing: &Changing,
    reshape: &Reshape,
) -> Result<EventEntryId> {
    let recurring = loaded.recurring_content();
    let calendar_id = reshape.changes.calendar_id.unwrap_or(loaded.calendar_id);
    let became_event = StoredEvent {
        calendar_id,
        content: (reshape.was).edited(&loaded.uid, reshape.fields.clone()),
    };
    let written = match &reshape.split {
        None => loaded.write_over(
            snapshot_writer,
            loaded.recurring_event_entry(),
            &became_event,
        )?,
        Some((_, ended)) => {
            // Its new end comes of the split, so it counts as no change, as
            // in [`Reshape::was`]: it keeps what still fits it.
            let ended = StoredEvent {
                calendar_id: loaded.calendar_id,
                content: EntryVersionContent {
                    unimplemented: recurring.unimplemented.fitting(&loaded.uid, ended, false),
                    fields: EventFields {
                        schedule: ended.clone(),
                        ..recurring.fields.clone()
                    },
                },
            };
            snapshot_writer.replace(loaded.recurring_event_entry(), &ended)?;
            let uid = new_uid();
            let event_entry = snapshot_writer.create(&uid, &became_event)?;
            (uid, event_entry)
        }
    };
    let new = became(&became_event, written);
    let changed = loaded.carry_exceptions(snapshot_writer, reshape, &new, changing.stored)?;
    Ok(changed.unwrap_or_else(|| {
        new.event_entry()
            .expect("the Recurring Event the Occurrences became")
    }))
}

/// What a change of an Occurrence changes: each field that differs from
/// the Occurrence as it was, none for one left as it was; for the
/// Occurrences in a scope, its title, location and description compared
/// with the Recurring Event's instead ([`Loaded::changes`]).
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
}

impl Changes {
    /// What `change` changes about the Occurrence `changing` of the Event in
    /// `calendar_id`, whose Recurring Event repeats by `repeat`: its title,
    /// location and description compared with those of `compared_with`, the
    /// Occurrence itself or, for the Occurrences in a scope, its Recurring
    /// Event.
    fn of(
        change: Edit,
        changing: &Changing,
        compared_with: &EventFields,
        calendar_id: CalendarId,
        repeat: Option<Repeat>,
        zone: Tz,
    ) -> Result<Self> {
        let was = &changing.content.fields;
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
            title: changed(&compared_with.title, draft.title),
            location: changed(&compared_with.location, draft.location),
            description: changed(&compared_with.description().text, draft.description),
            times: (times != *was.times()).then_some((*from, times)),
            calendar_id: (draft.calendar_id != calendar_id).then_some(draft.calendar_id),
            repeat: (draft.repeat != repeat).then_some(draft.repeat),
            end_date,
        })
    }

    /// Which of the title, location and description these changes change:
    /// for the Occurrences in a scope, those an Exception takes with "Also
    /// change …".
    fn taken(&self) -> TakenFields {
        TakenFields {
            title: self.title.is_some(),
            location: self.location.is_some(),
            description: self.description.is_some(),
        }
    }

    /// Whether `exception` takes more of these changes with "Also change …"
    /// ticked than without: where one of its touched fields differs from
    /// its Recurring Event's, `recurring`, and from the new value. Those are
    /// the Exceptions [`ExceptionCounts`] counts as staying.
    fn differ_when_ticked(&self, exception: &EventFields, recurring: &EventFields) -> bool {
        let (mut ticked, mut unticked) = (exception.clone(), exception.clone());
        self.follow(&mut ticked, exception);
        self.follow(&mut unticked, recurring);
        let taken = |fields: &EventFields| {
            (
                fields.title.clone(),
                fields.location.clone(),
                fields.description.clone(),
                fields.description_html,
            )
        };
        taken(&ticked) != taken(&unticked)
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

    /// Whether it makes a timed Recurring Event all-day or an all-day one
    /// timed. One kind of [`Self::changes_timing`].
    fn changes_to_or_from_all_day(&self) -> bool {
        (self.times.as_ref()).is_some_and(|(from, to)| from.is_all_day() != to.is_all_day())
    }

    /// (new term, code only) Whether they move the Events to another
    /// Calendar.
    fn moves(&self) -> bool {
        self.calendar_id.is_some()
    }

    /// (new term, code only) Whether they give a pinned Event its Pinned
    /// Zone for good (ADR 0007, rule 4): a time the user changed is theirs,
    /// and a move writes the time with its zone.
    fn give_zone(&self) -> bool {
        self.times.is_some() || self.moves()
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
    /// them. A description that reads as the new one does already stays as
    /// stored, HTML or not. Leaves the time alone.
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
            && fields.description().text != *description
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
        }
        fields.zone_pinned &= !self.give_zone();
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
/// Gives back the Event Entry of the Event the Occurrence belongs to
/// afterwards: the one it became, or its Recurring Event's where it needs
/// no Exception.
fn alone(
    snapshot_writer: &mut SnapshotWriter,
    zone: Tz,
    loaded: &Loaded,
    changing: &Changing,
    recurring: Option<(&EventFields, NaiveDateTime)>,
    change: Edit,
) -> Result<EventEntryId> {
    let calendar_id = loaded.calendar_id;
    // One naming no Occurrence shows no repeat rule, as an Event of its own
    // does (`Opened::to_details`).
    let repeat = (recurring.filter(|_| changing.slot.is_some()))
        .and_then(|(fields, _)| rule::repeat_of(fields).0);
    let was = &changing.content.fields;
    let changes = Changes::of(change, changing, was, calendar_id, repeat, zone)?;
    let mut fields = changes.applied(was)?;
    match changes.repeat {
        None => {}
        Some(Some(repeat)) if recurring.is_none() && was.recurrence_id.is_none() => {
            fields.schedule = rule::schedule_for(repeat, None, fields.times())?;
        }
        // An Exception can't repeat.
        Some(_) => return Err(CoreError::InvalidRepeat),
    }
    match (recurring, changes.calendar_id) {
        (Some((_, original)), Some(target)) => {
            match changing.stored {
                // One naming no Occurrence leaves none to cancel (ADR 0022).
                Some(id) if changing.slot.is_none() => snapshot_writer.delete(id)?,
                _ => loaded.cancel(snapshot_writer, original)?,
            }
            let event = StoredEvent {
                calendar_id: target,
                content: changing.content.edited(
                    &loaded.uid,
                    EventFields {
                        recurrence_id: None,
                        ..fields
                    },
                ),
            };
            snapshot_writer.create(&new_uid(), &event)
        }
        // An Occurrence the rule gives, left as it was, needs no Exception.
        (Some(_), None) if changes.is_empty() && changing.stored.is_none() => Ok(loaded
            .event_entry()
            .expect("a Recurring Event gives the Occurrence")),
        (_, target) => {
            // An Exception whose Recurring Event is gone keeps its original
            // start, floating as its time was, in the Pinned Zone.
            if let (Some(_), Some(zone), Some(id)) =
                (target, was.pinned_zone(), &fields.recurrence_id)
                && let Time::Wall(wall, None) = *id.original()
            {
                let original = Time::Wall(wall, Some(zone));
                fields.recurrence_id = Some(RecurrenceId::of_original(original, None));
            }
            let event = StoredEvent {
                calendar_id: target.unwrap_or(calendar_id),
                content: changing.content.edited(&loaded.uid, fields),
            };
            // Only a Recurring Event gives an Occurrence that isn't stored.
            match changing.stored {
                Some(id) => Ok(loaded.write_over(snapshot_writer, id, &event)?.1),
                None => snapshot_writer.create(&loaded.uid, &event),
            }
        }
    }
}
