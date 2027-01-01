//! What an Incoming Sync will write, decided before anything is written
//! (ADR 0019, "An Incoming Sync"): the UIDs it fetched, compared with the
//! user's current versions and the server's marks, or what an Unconfirmed Sent
//! Change names, by [`compare_event`], and in 0.1 the server's version wins
//! where both sides changed an Event differently (ADR 0027). Pure: it reads and
//! writes nothing; the
//! [`IncomingSyncWriter`](crate::history::IncomingSyncWriter) writes it.

use std::collections::{BTreeMap, BTreeSet};

use super::matching::{Stored, by_occurrence, match_exceptions};
use crate::CalendarId;
use crate::comparison::{
    EntryVersionContent, OccurrenceOutcome, UidOutcome, UidVersions, compare_event,
};
use crate::event::{EventSchedule, RecurrenceId};
use crate::store::{EventEntryId, UidEvent};

/// (new term, code only) The three sides of one fetched UID in a
/// Calendar, with what may be the base instead of `base`.
pub(crate) struct UidSides {
    pub(crate) uid: String,
    /// The versions last sent, where FreeCal doesn't know whether the server
    /// took them: the UID's Unconfirmed Sent Change.
    pub(crate) sent: Option<Vec<UidEvent>>,
    /// The versions with the server's Current-Version Mark.
    pub(crate) base: Vec<UidEvent>,
    /// The user's current versions.
    pub(crate) ours: Vec<UidEvent>,
    /// What the server holds now, one for each Occurrence, in the one form of
    /// its recurrence IDs (ADR 0022); none where it holds the UID no more.
    pub(crate) theirs: Vec<EntryVersionContent>,
}

/// What one Incoming Sync will write of the UIDs it fetched in one Calendar.
/// Its fields are private, so that this module alone decides what is written
/// and the server's Current-Version Marks that move with it, together.
/// Without a field for the CalDAV resources: their ETags are the Provider's,
/// written in the same Database Transaction.
pub(crate) struct IncomingSyncPlan<'a> {
    calendar_id: CalendarId,
    uids: Vec<UidPlan<'a>>,
}

/// (new term, code only) What an [`IncomingSyncPlan`] says of one UID. Each
/// of its Event Entries that neither `contents` nor `marks` names keeps its
/// current version, and has no server's mark afterwards.
pub(crate) struct UidPlan<'a> {
    uid: &'a str,
    contents: BTreeMap<EventEntryId, Option<EntryVersionContent>>,
    added: Vec<EntryVersionContent>,
    marks: BTreeMap<EventEntryId, &'a UidEvent>,
    replaced: Vec<EventEntryId>,
}

impl<'a> IncomingSyncPlan<'a> {
    /// The plan for the fetched UIDs `sides` of the Calendar `calendar_id`.
    pub(crate) fn new(calendar_id: CalendarId, sides: &'a [UidSides]) -> Self {
        Self {
            calendar_id,
            uids: sides.iter().map(UidPlan::new).collect(),
        }
    }

    pub(crate) fn calendar_id(&self) -> CalendarId {
        self.calendar_id
    }

    pub(crate) fn uids(&self) -> &[UidPlan<'a>] {
        &self.uids
    }
}

impl<'a> UidPlan<'a> {
    /// The plan for one UID. Each Occurrence follows the server or keeps
    /// the user's version by its outcome in [`compare_event`]. The whole UID
    /// follows the server where the Event that isn't an Exception does, a
    /// Conflict of the UID included: what the user changed of it is then
    /// replaced (ADR 0027). So it does where an Event Entry would be needed
    /// for two Occurrences, one the user's and one the server's.
    ///
    /// Where the server holds what an Unconfirmed Sent Change names, the server
    /// took it, and the versions sent are the base: what the user changed since
    /// is then the only change (ADR 0019, "An Outgoing Sync").
    fn new(sides: &'a UidSides) -> Self {
        let sides = (sides.sent.as_deref())
            .map(|sent| ComparedSides::new(sides, sent))
            .filter(ComparedSides::server_holds_the_base)
            .unwrap_or_else(|| ComparedSides::new(sides, &sides.base));
        let followed = match sides.compare() {
            UidOutcome::Conflict => None,
            UidOutcome::Decided(outcomes) => sides.decided(&outcomes),
        };
        followed.unwrap_or_else(|| sides.follow_the_server())
    }

    pub(crate) fn uid(&self) -> &str {
        self.uid
    }

    /// The content the server holds for each of these Event Entries, which
    /// becomes its current version and gets the server's mark; none for one
    /// that ends.
    pub(crate) fn contents(&self) -> &BTreeMap<EventEntryId, Option<EntryVersionContent>> {
        &self.contents
    }

    /// The content of each new Event Entry, which gets the server's mark.
    pub(crate) fn added(&self) -> &[EntryVersionContent] {
        &self.added
    }

    /// The stored versions that have the server's mark afterwards: the
    /// user's where it holds what the server does, and the base's where the
    /// user's stays to be sent: the one that has it already, or the one sent.
    pub(crate) fn marks(&self) -> impl Iterator<Item = &'a UidEvent> + '_ {
        self.marks.values().copied()
    }

    /// The Event Entries the user had changed, created or deleted whose
    /// state the server's version replaces: a Server Event Replacement.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "until ticket 332 records the replacements")
    )]
    pub(crate) fn replaced(&self) -> &[EventEntryId] {
        &self.replaced
    }
}

/// (new term, code only) One side's versions by their Occurrences, keyed as
/// in [`UidVersions`], each Exception's recurrence ID in the form the server's
/// Events give it, several where that form gives two one Occurrence, the one
/// that counts first ([`by_occurrence`]).
struct StoredSide<'a>(BTreeMap<Option<RecurrenceId>, Vec<(&'a UidEvent, EntryVersionContent)>>);

impl<'a> StoredSide<'a> {
    fn new(side: &'a [UidEvent], schedule: Option<&EventSchedule>) -> Self {
        let events: BTreeMap<EventEntryId, &UidEvent> = side
            .iter()
            .map(|event| (event.event_entry, event))
            .collect();
        let in_form = |occurrence: &RecurrenceId, event_entry| {
            let event: &UidEvent = events[&event_entry];
            (event, event.content.re_formed(Some(occurrence)))
        };
        let mut by_key: BTreeMap<Option<RecurrenceId>, Vec<_>> =
            (by_occurrence(&stored(side), schedule).iter())
                .map(|(occurrence, versions)| {
                    let versions = (versions.iter())
                        .map(|&(event_entry, _)| in_form(occurrence, event_entry))
                        .collect();
                    (Some(occurrence.clone()), versions)
                })
                .collect();
        let not_exception = (side.iter())
            .find(|event| event.content.fields.recurrence_id.is_none())
            .map(|event| vec![(event, event.content.clone())]);
        by_key.extend(not_exception.map(|event| (None, event)));
        Self(by_key)
    }

    /// The versions of an Occurrence, the one that counts first.
    fn at(&self, key: &Option<RecurrenceId>) -> &[(&'a UidEvent, EntryVersionContent)] {
        self.0.get(key).map_or(&[], Vec::as_slice)
    }

    /// The version of an Occurrence that takes part in the comparison.
    fn first(&self, key: &Option<RecurrenceId>) -> Option<&'a UidEvent> {
        self.at(key).first().map(|&(event, _)| event)
    }

    /// The versions the comparison compares.
    fn compared(&self) -> UidVersions {
        let first = |versions: &Vec<(_, EntryVersionContent)>| versions[0].1.clone();
        UidVersions::new(self.0.values().map(first)).expect("one version per Occurrence")
    }

    /// The canonical form of an Event Entry's version, with the Occurrence.
    fn forms(&self) -> BTreeMap<EventEntryId, (&Option<RecurrenceId>, String)> {
        (self.0.iter())
            .flat_map(|(key, versions)| {
                (versions.iter())
                    .map(move |(event, content)| (event.event_entry, (key, content.canonical())))
            })
            .collect()
    }

    /// The canonical forms of an Occurrence's versions, sorted, so whatever
    /// Event Entries they have.
    fn contents_at(&self, key: &Option<RecurrenceId>) -> Vec<String> {
        let mut contents: Vec<_> = (self.at(key).iter())
            .map(|(_, content)| content.canonical())
            .collect();
        contents.sort();
        contents
    }
}

/// `side` as the matching reads it.
fn stored(side: &[UidEvent]) -> Vec<Stored<'_>> {
    (side.iter())
        .map(|event| (event.event_entry, &event.content))
        .collect()
}

/// (new term, code only) The sides of one UID by their Occurrences, and the
/// Event Entry each of the server's Events is.
struct ComparedSides<'a> {
    uid: &'a str,
    base: StoredSide<'a>,
    ours: StoredSide<'a>,
    theirs: BTreeMap<Option<RecurrenceId>, &'a EntryVersionContent>,
    /// None for an Event that is a new Event Entry, as far as the sides tell.
    event_entries: BTreeMap<Option<RecurrenceId>, EventEntryId>,
}

impl<'a> ComparedSides<'a> {
    /// `sides` compared from `base`, the versions both sides last had.
    fn new(sides: &'a UidSides, base: &'a [UidEvent]) -> Self {
        let UidSides {
            uid, ours, theirs, ..
        } = sides;
        let theirs_by_key: BTreeMap<Option<RecurrenceId>, &EntryVersionContent> = (theirs.iter())
            .map(|content| (content.fields.recurrence_id.clone(), content))
            .collect();
        assert_eq!(
            theirs_by_key.len(),
            theirs.len(),
            "the server's Events are one for each Occurrence"
        );
        let schedule = (theirs_by_key.get(&None)).map(|content| &content.fields.schedule);
        let (base_side, ours_side) = (
            StoredSide::new(base, schedule),
            StoredSide::new(ours, schedule),
        );
        let mut event_entries: BTreeMap<Option<RecurrenceId>, EventEntryId> =
            (match_exceptions(&stored(base), &stored(ours), theirs).into_iter())
                .map(|(occurrence, event_entry)| (Some(occurrence), event_entry))
                .collect();
        let not_exception = (ours_side.first(&None)).or_else(|| base_side.first(&None));
        event_entries.extend(not_exception.map(|event| (None, event.event_entry)));
        Self {
            uid,
            base: base_side,
            ours: ours_side,
            theirs: theirs_by_key,
            event_entries,
        }
    }

    /// (new term, code only) Whether the server holds the base: the
    /// same Occurrences, each with the same content.
    fn server_holds_the_base(&self) -> bool {
        self.base.0.len() == self.theirs.len()
            && (self.theirs.iter())
                .all(|(key, content)| self.base.contents_at(key) == [content.canonical()])
    }

    fn compare(&self) -> UidOutcome {
        let theirs = UidVersions::new(self.theirs.values().map(|&content| content.clone()))
            .expect("one version per Occurrence");
        compare_event(&self.base.compared(), &self.ours.compared(), &theirs)
    }

    /// The plan that decides each Occurrence by its own outcome; none where
    /// the whole UID follows the server.
    fn decided(
        &self,
        outcomes: &BTreeMap<Option<RecurrenceId>, OccurrenceOutcome>,
    ) -> Option<UidPlan<'a>> {
        // What FreeCal could combine is replaced too in 0.1 (ADR 0027).
        let follows = |outcome: &OccurrenceOutcome| match outcome {
            OccurrenceOutcome::Theirs
            | OccurrenceOutcome::Combined(_)
            | OccurrenceOutcome::Conflict => true,
            OccurrenceOutcome::Unchanged | OccurrenceOutcome::Ours | OccurrenceOutcome::Agreed => {
                false
            }
        };
        if outcomes.get(&None).is_some_and(follows) {
            return None;
        }
        let mut marks = BTreeMap::new();
        for (key, outcome) in outcomes {
            if follows(outcome) || !self.theirs.contains_key(key) {
                continue;
            }
            let (base, ours) = (self.base.first(key), self.ours.first(key));
            let holds_the_servers = match outcome {
                OccurrenceOutcome::Agreed => true,
                // Only the form of its recurrence ID may still differ, where
                // the user changed the Recurring Event's schedule.
                OccurrenceOutcome::Unchanged => {
                    ours.is_some_and(|event| event.content.fields.recurrence_id == *key)
                }
                _ => false,
            };
            let marked = if holds_the_servers { ours } else { base }
                .expect("a side that equals the server's has the Occurrence");
            if marks.insert(marked.event_entry, marked).is_some() {
                return None;
            }
        }
        let followed = (outcomes.iter())
            .filter_map(|(key, outcome)| follows(outcome).then_some(key))
            .collect();
        self.plan(&followed, marks)
    }

    /// The plan by which the whole UID follows the server.
    fn follow_the_server(&self) -> UidPlan<'a> {
        let keys = (self.ours.0.keys()).chain(self.theirs.keys()).collect();
        self.plan(&keys, BTreeMap::new())
            .expect("no Event Entry is matched twice")
    }

    /// The plan by which the Occurrences `followed` follow the server and
    /// the others keep the user's version, `marks` being the others' server's
    /// marks; none where one Event Entry would be needed for both.
    fn plan(
        &self,
        followed: &BTreeSet<&Option<RecurrenceId>>,
        mut marks: BTreeMap<EventEntryId, &'a UidEvent>,
    ) -> Option<UidPlan<'a>> {
        let ours: BTreeMap<EventEntryId, (&Option<RecurrenceId>, &'a UidEvent)> =
            (self.ours.0.iter())
                .flat_map(|(key, versions)| {
                    (versions.iter()).map(move |&(event, _)| (event.event_entry, (key, event)))
                })
                .collect();
        let mut contents: BTreeMap<EventEntryId, Option<EntryVersionContent>> = (ours.iter())
            .filter(|(_, (key, _))| followed.contains(key))
            .map(|(&event_entry, _)| (event_entry, None))
            .collect();
        let mut added = Vec::new();
        for &key in followed {
            let Some(&content) = self.theirs.get(key) else {
                continue;
            };
            let Some(&event_entry) = self.event_entries.get(key) else {
                added.push(content.clone());
                continue;
            };
            let current = ours.get(&event_entry);
            let kept = current.is_some_and(|(key, _)| !followed.contains(key));
            if kept || marks.contains_key(&event_entry) {
                return None;
            }
            match current {
                // What it has is taken in with the mark, without a copy.
                Some((_, event)) if event.content.canonical() == content.canonical() => {
                    contents.remove(&event_entry);
                    marks.insert(event_entry, event);
                }
                _ => {
                    contents.insert(event_entry, Some(content.clone()));
                }
            }
        }
        let replaced = self.replaced(&contents);
        Some(UidPlan {
            uid: self.uid,
            contents,
            added,
            marks,
            replaced,
        })
    }

    /// The Event Entries of `contents` whose state the user had changed and
    /// that end in another. The user changed one if its version differs from
    /// the base's, as do those of an Occurrence of either:
    /// an Exception deleted and made again alike is no change.
    fn replaced(
        &self,
        contents: &BTreeMap<EventEntryId, Option<EntryVersionContent>>,
    ) -> Vec<EventEntryId> {
        if contents.is_empty() {
            return Vec::new();
        }
        let (base, ours) = (self.base.forms(), self.ours.forms());
        (contents.iter())
            .filter(|(event_entry, content)| {
                let (before, after) = (base.get(event_entry), ours.get(event_entry));
                let form = |version: Option<&(&Option<RecurrenceId>, String)>| {
                    version.map(|(_, form)| form.clone())
                };
                form(before) != form(after)
                    && form(after) != content.as_ref().map(EntryVersionContent::canonical)
                    && (before.iter().chain(after.iter()))
                        .any(|(key, _)| self.base.contents_at(key) != self.ours.contents_at(key))
            })
            .map(|(&event_entry, _)| event_entry)
            .collect()
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "makes Entry Versions as the Local Store reads them"
)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::event::EventTimes;
    use crate::store::EntryVersionId;
    use crate::sync::matching::tests::{MONDAY, TUESDAY, content, exception};

    const CALENDAR: CalendarId = CalendarId(1);
    const MONDAY_IN_BERLIN: &str = "2026-10-12T10:00:00[Europe/Berlin]";

    fn lunch() -> EventTimes {
        EventTimes::timed_in("2026-10-12T14:00:00", "2026-10-12T15:00:00", "UTC")
    }

    /// An Event that doesn't repeat.
    fn single(title: &str) -> EntryVersionContent {
        content(title, EventSchedule::once(lunch()), None)
    }

    fn at(title: &str, location: &str, recurrence_id: Option<&str>) -> EntryVersionContent {
        let mut content = content(title, EventSchedule::once(lunch()), recurrence_id);
        content.fields.location = location.to_owned();
        content
    }

    fn daily(title: &str, times: EventTimes) -> EntryVersionContent {
        let schedule = EventSchedule::repeating(times, "FREQ=DAILY".to_owned()).unwrap();
        content(title, schedule, None)
    }

    /// A Recurring Event every day at 8 in UTC, whose Occurrences
    /// [`MONDAY`] and [`TUESDAY`] name.
    fn series(title: &str) -> EntryVersionContent {
        let times = EventTimes::timed_in("2026-10-01T08:00:00", "2026-10-01T09:00:00", "UTC");
        daily(title, times)
    }

    fn series_in_berlin(title: &str) -> EntryVersionContent {
        let times = EventTimes::timed_in(
            "2026-10-01T10:00:00",
            "2026-10-01T11:00:00",
            "Europe/Berlin",
        );
        daily(title, times)
    }

    fn all_day_series(title: &str) -> EntryVersionContent {
        let start = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
        let end = start.succ_opt().unwrap();
        daily(title, EventTimes::AllDay { start, end })
    }

    type Side = Vec<(i64, EntryVersionContent)>;

    /// The version ID of the Event Entry `event_entry` with the server's
    /// mark is the tenfold; the user's has it too while their contents are
    /// equal, else [`users`].
    fn marked(event_entry: i64) -> (i64, i64) {
        (event_entry, event_entry * 10)
    }

    fn users(event_entry: i64) -> (i64, i64) {
        (event_entry, event_entry * 10 + 1)
    }

    fn sides(base: Side, ours: Side, theirs: Vec<EntryVersionContent>) -> UidSides {
        let event = |id: i64, event_entry, content| UidEvent {
            id: EntryVersionId(id),
            event_entry: EventEntryId(event_entry),
            calendar_id: CALENDAR,
            uid: "u".to_owned(),
            content,
        };
        let ours = (ours.into_iter())
            .map(|(id, content)| {
                let is_marked = (base.iter()).any(|(base_id, base)| {
                    *base_id == id && base.canonical() == content.canonical()
                });
                let (_, version) = if is_marked { marked(id) } else { users(id) };
                event(version, id, content)
            })
            .collect();
        let base = (base.into_iter())
            .map(|(id, content)| event(marked(id).1, id, content))
            .collect();
        UidSides {
            uid: "u".to_owned(),
            sent: None,
            base,
            ours,
            theirs,
        }
    }

    /// The plan where an Unconfirmed Sent Change names `sent`, whose version IDs
    /// are those of [`sent_version`].
    fn planned_after_sending(
        sent: Side,
        base: Side,
        ours: Side,
        theirs: Vec<EntryVersionContent>,
    ) -> Planned {
        let mut all = sides(base, ours, theirs);
        let mut sent = sides(sent, vec![], vec![]).base;
        for event in &mut sent {
            event.id = EntryVersionId(sent_version(event.event_entry.0).1);
        }
        all.sent = Some(sent);
        planned_of(&all)
    }

    fn sent_version(event_entry: i64) -> (i64, i64) {
        (event_entry, event_entry * 10 + 2)
    }

    /// Ticket 349: the server took the send, so the user's later change is the
    /// only one, and the server's mark moves to what was sent.
    #[test]
    fn what_the_server_took_is_no_change_of_the_servers() {
        let stays_to_be_sent = Planned {
            marks: vec![sent_version(1)],
            ..Planned::default()
        };
        let of =
            |base, ours| planned_after_sending(lunch_as("Sent"), base, ours, vec![single("Sent")]);
        assert_eq!(of(lunch_as("A"), lunch_as("A")), stays_to_be_sent, "undone");
        assert_eq!(of(lunch_as("A"), lunch_as("Newer")), stays_to_be_sent);
        assert_eq!(
            of(vec![], vec![]),
            stays_to_be_sent,
            "created, then deleted"
        );

        let deletion_undone = planned_after_sending(vec![], lunch_as("A"), lunch_as("A"), vec![]);
        assert_eq!(deletion_undone, Planned::default());

        let unchanged_since = of(lunch_as("A"), lunch_as("Sent"));
        let expected = Planned {
            marks: vec![users(1)],
            ..Planned::default()
        };
        assert_eq!(unchanged_since, expected);
    }

    /// Ticket 349: where the server holds anything else, an Exception more or
    /// less too, what was sent says nothing.
    #[test]
    fn an_unconfirmed_sent_change_the_server_doesnt_hold_says_nothing() {
        let others = vec![
            (lunch_as("Sent"), vec![single("Theirs")]),
            (lunch_as("Sent"), vec![]),
            (vec![], vec![single("Theirs")]),
            (
                with_exceptions("Sent", &[(2, "Moved", MONDAY)]),
                vec![series("Sent")],
            ),
            (
                with_exceptions("Sent", &[]),
                vec![series("Sent"), exception("Moved", MONDAY)],
            ),
        ];
        for (sent, theirs) in others {
            let as_without = planned(lunch_as("A"), lunch_as("Mine"), theirs.clone());
            let plan = planned_after_sending(sent, lunch_as("A"), lunch_as("Mine"), theirs);
            assert_eq!(plan, as_without);
        }
    }

    /// A plan by its titles and IDs.
    #[derive(Debug, Default, PartialEq)]
    struct Planned {
        /// The title each Event Entry gets; none for one that ends.
        contents: Vec<(i64, Option<String>)>,
        added: Vec<String>,
        marks: Vec<(i64, i64)>,
        replaced: Vec<i64>,
    }

    fn writes(contents: &[(i64, &str)]) -> Vec<(i64, Option<String>)> {
        (contents.iter())
            .map(|&(event_entry, title)| (event_entry, Some(title.to_owned())))
            .collect()
    }

    fn planned_of(sides: &UidSides) -> Planned {
        let sides = std::slice::from_ref(sides);
        let plan = IncomingSyncPlan::new(CALENDAR, sides);
        let [uid] = plan.uids() else {
            panic!("one UID");
        };
        let title = |content: &EntryVersionContent| content.fields.title.clone();
        Planned {
            contents: (uid.contents().iter())
                .map(|(event_entry, content)| (event_entry.0, content.as_ref().map(title)))
                .collect(),
            added: uid.added().iter().map(title).collect(),
            marks: (uid.marks())
                .map(|event| (event.event_entry.0, event.id.0))
                .collect(),
            replaced: uid.replaced().iter().map(|id| id.0).collect(),
        }
    }

    fn planned(base: Side, ours: Side, theirs: Vec<EntryVersionContent>) -> Planned {
        planned_of(&sides(base, ours, theirs))
    }

    fn lunch_as(title: &str) -> Side {
        vec![(1, single(title))]
    }

    #[test]
    fn nothing_changed() {
        let plan = planned(lunch_as("A"), lunch_as("A"), vec![single("A")]);
        let expected = Planned {
            marks: vec![marked(1)],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    #[test]
    fn what_the_server_alone_changed_follows_it() {
        let edited = planned(lunch_as("A"), lunch_as("A"), vec![single("B")]);
        let expected = Planned {
            contents: writes(&[(1, "B")]),
            ..Planned::default()
        };
        assert_eq!(edited, expected);

        let created = planned(vec![], vec![], vec![single("New")]);
        let expected = Planned {
            added: vec!["New".to_owned()],
            ..Planned::default()
        };
        assert_eq!(created, expected);

        let deleted = planned(lunch_as("A"), lunch_as("A"), vec![]);
        let expected = Planned {
            contents: vec![(1, None)],
            ..Planned::default()
        };
        assert_eq!(deleted, expected);
    }

    /// The server's mark stays where it is, so that the user's change is
    /// still to be sent.
    #[test]
    fn what_the_user_alone_changed_stays() {
        let expected = Planned {
            marks: vec![marked(1)],
            ..Planned::default()
        };
        let edited = planned(lunch_as("A"), lunch_as("Mine"), vec![single("A")]);
        assert_eq!(edited, expected);
        let deleted = planned(lunch_as("A"), vec![], vec![single("A")]);
        assert_eq!(deleted, expected);
        let created = planned(vec![], lunch_as("Mine"), vec![]);
        assert_eq!(created, Planned::default());
    }

    #[test]
    fn both_to_the_same_content_agree_on_the_users_row() {
        let on_the_users = Planned {
            marks: vec![users(1)],
            ..Planned::default()
        };
        let edited = planned(lunch_as("A"), lunch_as("B"), vec![single("B")]);
        assert_eq!(edited, on_the_users);
        let created = planned(vec![], lunch_as("B"), vec![single("B")]);
        assert_eq!(created, on_the_users);
        let deleted = planned(lunch_as("A"), vec![], vec![]);
        assert_eq!(deleted, Planned::default());
    }

    #[test]
    fn what_both_changed_differently_is_replaced_by_the_servers() {
        let replaced = Planned {
            contents: writes(&[(1, "B")]),
            replaced: vec![1],
            ..Planned::default()
        };
        let edited = planned(lunch_as("A"), lunch_as("Mine"), vec![single("B")]);
        assert_eq!(edited, replaced);
        let created = planned(vec![], lunch_as("Mine"), vec![single("B")]);
        assert_eq!(created, replaced);
        let deleted_here = planned(lunch_as("A"), vec![], vec![single("B")]);
        assert_eq!(deleted_here, replaced);

        let deleted_there = planned(lunch_as("A"), lunch_as("Mine"), vec![]);
        let expected = Planned {
            contents: vec![(1, None)],
            replaced: vec![1],
            ..Planned::default()
        };
        assert_eq!(deleted_there, expected);
    }

    /// 0.1 merges nothing (ADR 0027).
    #[test]
    fn changes_to_different_field_groups_are_replaced_too() {
        let plan = planned(
            lunch_as("A"),
            lunch_as("Mine"),
            vec![at("A", "Canteen", None)],
        );
        let expected = Planned {
            contents: writes(&[(1, "A")]),
            replaced: vec![1],
            ..Planned::default()
        };
        assert_eq!(plan, expected);

        let with = |exception| vec![(1, series("S")), (2, exception)];
        let plan = planned(
            with(exception("A", MONDAY)),
            with(exception("Mine", MONDAY)),
            vec![series("S"), at("A", "Canteen", Some(MONDAY))],
        );
        let expected = Planned {
            contents: writes(&[(2, "A")]),
            marks: vec![marked(1)],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// An edit back by hand is a new row with the content the server had:
    /// no change, so the server's is followed and nothing is replaced, and
    /// where the server changed nothing, its mark moves to the user's row.
    #[test]
    fn an_edit_back_by_hand_is_no_change() {
        let edited_back = |theirs| {
            let mut sides = sides(lunch_as("A"), lunch_as("A"), vec![single(theirs)]);
            sides.ours[0].id = EntryVersionId(users(1).1);
            planned_of(&sides)
        };
        let expected = Planned {
            contents: writes(&[(1, "B")]),
            ..Planned::default()
        };
        assert_eq!(edited_back("B"), expected);
        let expected = Planned {
            marks: vec![users(1)],
            ..Planned::default()
        };
        assert_eq!(edited_back("A"), expected);
    }

    fn with_exceptions(recurring: &str, exceptions: &[(i64, &str, &str)]) -> Side {
        let exceptions = (exceptions.iter())
            .map(|&(event_entry, title, occurrence)| (event_entry, exception(title, occurrence)));
        std::iter::once((1, series(recurring)))
            .chain(exceptions)
            .collect()
    }

    #[test]
    fn changes_to_different_exceptions_are_both_kept() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY), (3, "A", TUESDAY)]),
            with_exceptions("S", &[(2, "Mine", MONDAY), (3, "A", TUESDAY)]),
            vec![series("S"), exception("A", MONDAY), exception("B", TUESDAY)],
        );
        let expected = Planned {
            contents: writes(&[(3, "B")]),
            marks: vec![marked(1), marked(2)],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    #[test]
    fn of_two_exceptions_only_the_one_both_changed_is_replaced() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY), (3, "A", TUESDAY)]),
            with_exceptions("S", &[(2, "Mine", MONDAY), (3, "Mine", TUESDAY)]),
            vec![series("S"), exception("A", MONDAY), exception("B", TUESDAY)],
        );
        let expected = Planned {
            contents: writes(&[(3, "B")]),
            marks: vec![marked(1), marked(2)],
            replaced: vec![3],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    #[test]
    fn an_exception_deleted_on_one_side_and_changed_on_the_other_is_replaced_alone() {
        let base = || with_exceptions("S", &[(2, "A", MONDAY), (3, "A", TUESDAY)]);
        let deleted_there = planned(
            base(),
            with_exceptions("S", &[(2, "Mine", MONDAY), (3, "Mine", TUESDAY)]),
            vec![series("S"), exception("A", TUESDAY)],
        );
        let expected = Planned {
            contents: vec![(2, None)],
            marks: vec![marked(1), marked(3)],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(deleted_there, expected);

        let deleted_here = planned(
            base(),
            with_exceptions("S", &[(3, "Mine", TUESDAY)]),
            vec![series("S"), exception("B", MONDAY), exception("A", TUESDAY)],
        );
        let expected = Planned {
            contents: writes(&[(2, "B")]),
            marks: vec![marked(1), marked(3)],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(deleted_here, expected);
    }

    /// Either way round, and the user's other Exceptions with it. Those the
    /// user didn't change aren't named as replaced.
    #[test]
    fn the_recurring_event_against_an_exception_replaces_the_whole_uid() {
        let base = || with_exceptions("S", &[(2, "A", MONDAY), (3, "A", TUESDAY)]);
        let series_changed_here = planned(
            base(),
            with_exceptions("Mine", &[(2, "A", MONDAY), (3, "A", TUESDAY)]),
            vec![series("S"), exception("B", MONDAY), exception("A", TUESDAY)],
        );
        let expected = Planned {
            contents: writes(&[(1, "S"), (2, "B")]),
            marks: vec![marked(3)],
            replaced: vec![1],
            ..Planned::default()
        };
        assert_eq!(series_changed_here, expected);

        let created = "2026-10-14T08:00:00[UTC]";
        let series_changed_there = planned(
            base(),
            with_exceptions("S", &[(2, "Mine", MONDAY), (4, "Mine", created)]),
            vec![
                series("Theirs"),
                exception("A", MONDAY),
                exception("A", TUESDAY),
            ],
        );
        let expected = Planned {
            contents: vec![
                (1, Some("Theirs".to_owned())),
                (2, Some("A".to_owned())),
                (3, Some("A".to_owned())),
                (4, None),
            ],
            replaced: vec![2, 3, 4],
            ..Planned::default()
        };
        assert_eq!(series_changed_there, expected);
    }

    /// The server's Recurring Event gone, with an Exception of the user's.
    #[test]
    fn a_uid_gone_from_the_server_goes_with_the_users_exceptions() {
        let plan = planned(
            with_exceptions("S", &[]),
            with_exceptions("S", &[(2, "Mine", MONDAY)]),
            vec![],
        );
        let expected = Planned {
            contents: vec![(1, None), (2, None)],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// The same change to the Recurring Event counts for neither side.
    #[test]
    fn exceptions_are_decided_alone_beside_a_change_both_made_alike() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY)]),
            with_exceptions("Both", &[(2, "Mine", MONDAY)]),
            vec![
                series("Both"),
                exception("A", MONDAY),
                exception("New", TUESDAY),
            ],
        );
        let expected = Planned {
            added: vec!["New".to_owned()],
            marks: vec![users(1), marked(2)],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// The user's Exception deleted and made again on one Occurrence
    /// (ADR 0019): the server's change goes on in the first, and where the
    /// server holds the second, the mark moves to it.
    #[test]
    fn an_exception_deleted_and_made_again_here() {
        let plan = |again, theirs| {
            planned(
                with_exceptions("S", &[(2, "First", MONDAY)]),
                with_exceptions("S", &[(3, again, MONDAY)]),
                vec![series("S"), exception(theirs, MONDAY)],
            )
        };
        let replaced = Planned {
            contents: vec![(2, Some("Theirs".to_owned())), (3, None)],
            marks: vec![marked(1)],
            replaced: vec![2, 3],
            ..Planned::default()
        };
        assert_eq!(plan("Second", "Theirs"), replaced);
        // Made again alike, it is no change of the user's.
        let followed = Planned {
            replaced: vec![],
            ..replaced
        };
        assert_eq!(plan("First", "Theirs"), followed);
        let agreed = Planned {
            marks: vec![marked(1), users(3)],
            ..Planned::default()
        };
        assert_eq!(plan("Second", "Second"), agreed);
        let still_to_send = Planned {
            marks: vec![marked(1), marked(2)],
            ..Planned::default()
        };
        assert_eq!(plan("Second", "First"), still_to_send);
    }

    /// The server changed the zone: the same Occurrences under other
    /// recurrence IDs, so the user's change is found, and one the user
    /// changed alike isn't named as replaced.
    #[test]
    fn a_zone_changed_on_the_server_replaces_the_whole_uid() {
        let plan = |mine, theirs| {
            planned(
                with_exceptions("S", &[(2, "A", MONDAY)]),
                with_exceptions("S", &[(2, mine, MONDAY)]),
                vec![series_in_berlin("S"), exception(theirs, MONDAY_IN_BERLIN)],
            )
        };
        let replaced = Planned {
            contents: writes(&[(1, "S"), (2, "A")]),
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(plan("Mine", "A"), replaced);
        let alike = Planned {
            contents: writes(&[(1, "S"), (2, "B")]),
            ..Planned::default()
        };
        assert_eq!(plan("B", "B"), alike);
    }

    /// The user changed the zone: the Exception they didn't change has the
    /// server's mark on the version in the server's form, as the other is
    /// still to be sent.
    #[test]
    fn a_zone_changed_here_keeps_the_marks_in_the_servers_form() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY)]),
            vec![
                (1, series_in_berlin("S")),
                (2, exception("A", MONDAY_IN_BERLIN)),
            ],
            vec![series("S"), exception("A", MONDAY)],
        );
        let expected = Planned {
            marks: vec![marked(1), marked(2)],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// The server made the series all-day, which gives two Exceptions one
    /// day: the one that counts first goes on, the other ends, and is named
    /// where the user had changed it.
    #[test]
    fn two_exceptions_on_one_day_of_a_series_made_all_day() {
        let late = "2026-10-12T20:00:00[UTC]";
        let plan = |mine| {
            planned(
                with_exceptions("S", &[(2, "A", MONDAY), (3, "Late", late)]),
                with_exceptions("S", &[(2, "A", MONDAY), (3, mine, late)]),
                vec![all_day_series("S"), exception("A", "2026-10-12")],
            )
        };
        let expected = |replaced| Planned {
            contents: vec![
                (1, Some("S".to_owned())),
                (2, Some("A".to_owned())),
                (3, None),
            ],
            replaced,
            ..Planned::default()
        };
        assert_eq!(plan("Late"), expected(vec![]));
        assert_eq!(plan("Mine"), expected(vec![3]));
    }

    /// An Event Entry that the server's change needs for one Occurrence and
    /// the user's has for another can't hold both, so the whole UID follows
    /// the server.
    #[test]
    fn an_event_entry_needed_for_two_occurrences_replaces_the_whole_uid() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY)]),
            with_exceptions("S", &[(2, "Mine", TUESDAY), (3, "Mine", MONDAY)]),
            vec![series("S"), exception("B", MONDAY)],
        );
        let expected = Planned {
            contents: vec![(2, Some("B".to_owned())), (3, None)],
            marks: vec![marked(1)],
            replaced: vec![2, 3],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// As above where the user's changes alone moved an Event Entry to the
    /// Occurrence of another: both would keep the server's mark on it. That
    /// the user's deletion is replaced isn't in the plan, as the Event comes
    /// back as a new Event Entry; no change in FreeCal leads here.
    #[test]
    fn an_event_entry_marked_for_two_occurrences_replaces_the_whole_uid() {
        let plan = planned(
            with_exceptions("S", &[(2, "A", MONDAY), (3, "A", TUESDAY)]),
            with_exceptions("S", &[(2, "A", TUESDAY)]),
            vec![series("S"), exception("A", MONDAY), exception("A", TUESDAY)],
        );
        let expected = Planned {
            added: vec!["A".to_owned()],
            marks: vec![marked(1), users(2)],
            ..Planned::default()
        };
        assert_eq!(plan, expected);
    }

    /// The Recurring Event's own Event Entry counts as changed where the
    /// server alone dropped or added it and kept the Exceptions.
    #[test]
    fn a_recurring_event_dropped_or_added_by_the_server_alone_replaces_the_whole_uid() {
        let alone = |title| vec![(2, exception(title, MONDAY))];
        let dropped = planned(
            with_exceptions("S", &[(2, "A", MONDAY)]),
            with_exceptions("S", &[(2, "Mine", MONDAY)]),
            vec![exception("A", MONDAY)],
        );
        let expected = Planned {
            contents: vec![(1, None), (2, Some("A".to_owned()))],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(dropped, expected);

        let added = planned(
            alone("A"),
            alone("Mine"),
            vec![series("S"), exception("A", MONDAY)],
        );
        let expected = Planned {
            contents: writes(&[(2, "A")]),
            added: vec!["S".to_owned()],
            replaced: vec![2],
            ..Planned::default()
        };
        assert_eq!(added, expected);
    }
}
