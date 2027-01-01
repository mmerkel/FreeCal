//! The CalDAV Incoming Sync: what changed in a Calendar on its server, asked
//! for before its Snapshot is begun ([`changes`]), then, in one Database
//! Transaction, written to the CalDAV table and taken in as one Snapshot, or
//! one for each page of a First Sync until ticket 194, by the Incoming Sync
//! Plan ([`sync::take_in`]). Fetched resources are matched with the Known
//! Server Resources by address, and a CalDAV Server Object is its Calendar and
//! UID: an Ambiguous UID is kept by one at a time (ADR 0015).

use std::collections::HashMap;
use std::sync::Mutex;

use chrono_tz::Tz;

use super::{
    Holds, Ignored, KnownServerResource, ResourceVersion, fixed_order, forget_ignored, ignore,
    ignored_to_fetch, keep_object, read_caldav_resource, remove_object, unreadable,
};
use crate::event::{self, Loaded};
use crate::history::{SnapshotOrigin, SnapshotWriter};
use crate::ical::read::PinningZones;
use crate::remote::{Changes, KnownVersions, Remote, ServerObject};
use crate::store::{CalendarToSync, Store};
use crate::sync::{self, Recorder, WRITE_PERMISSION};
use crate::{CalendarId, ImportedEvent, Result};

/// Runs the CalDAV Incoming Sync of `calendar`, as
/// [`crate::sync::sync_calendar`] says, deciding from its Known Server
/// Resources: a Calendar whose First Sync is unfinished, without a sync
/// point, gets the rest of it, unrecorded like the rest: page by page
/// ([`first_sync`]) while it holds nothing from its server yet, otherwise
/// as one Snapshot of the origin First Sync. Any other Calendar gets what
/// changed since its sync point as one Snapshot of the origin Incoming
/// Sync.
pub(crate) fn sync(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    &(calendar_id, ref url, ref state): &CalendarToSync,
    display: Tz,
    record: Recorder,
) -> Result<()> {
    let known = store.lock().unwrap().known_server_resources(calendar_id)?;
    let origin = match state {
        None if known.is_empty() => {
            return first_sync(remote, store, calendar_id, url, display, record);
        }
        None => SnapshotOrigin::FirstSync,
        Some(_) => SnapshotOrigin::IncomingSync,
    };
    let token = state.as_ref().and_then(|state| state.token.as_deref());
    let changes = changes(remote, &known, url, token, display)?;
    record(origin, &mut |snapshot_writer| {
        incoming_sync(snapshot_writer, calendar_id, &changes)
    })
}

/// Pulls every Event of the Calendar `calendar_id` at `url` on the server,
/// page by page, as a First Sync, each page one Snapshot, with "Occurrences
/// changed"
/// for each page. A Calendar removed meanwhile ends it with
/// [`CoreError::CalendarNotFound`](crate::CoreError::CalendarNotFound).
fn first_sync(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    calendar_id: CalendarId,
    url: &str,
    display: Tz,
    record: Recorder,
) -> Result<()> {
    let state = remote.all_events(url, display, &mut |fetched, zone| {
        record(SnapshotOrigin::FirstSync, &mut |snapshot_writer| {
            keep_and_take_in(snapshot_writer, calendar_id, &fetched, &[], zone)
        })
    })?;
    store.lock().unwrap().write(|database_transaction| {
        database_transaction.set_synced(calendar_id, state.token.as_deref())
    })
}

/// Asks `remote` what changed in the Calendar at `url` since `token`, given
/// `known`, its Known Server Resources by address. The Ignored Resources
/// that a takeover may need ([`ignored_to_fetch`])
/// are fetched in the same request as the rest. Runs before the
/// Snapshot, as no network request runs inside a Database Transaction.
fn changes(
    remote: &dyn Remote,
    known: &HashMap<String, KnownServerResource>,
    url: &str,
    token: Option<&str>,
    display: Tz,
) -> Result<Changes> {
    let versions: KnownVersions = known
        .iter()
        .map(|(href, resource)| (href.clone(), resource.etag.clone()))
        .collect();
    remote.changes(url, token, &versions, display, &|asked| {
        ignored_to_fetch(known, asked)
    })
}

/// Brings `changes` into the Calendar `calendar_id` in `snapshot_writer`,
/// as [`keep_and_take_in`] does it, and records its new sync state with
/// them. The Calendar's Unanswered Sends go: the server holds what was sent, as
/// the plan of each UID fetched found, or something else, which is now known.
fn incoming_sync(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    changes: &Changes,
) -> Result<()> {
    keep_and_take_in(
        snapshot_writer,
        calendar_id,
        &changes.changed,
        &changes.removed,
        changes.zone,
    )?;
    (snapshot_writer.database_transaction())
        .delete_unanswered_sends(WRITE_PERMISSION, calendar_id)?;
    snapshot_writer.synced(calendar_id, changes.state.token.as_deref())
}

/// A fetched CalDAV resource holding the Events `events` of one UID: a
/// candidate to keep it.
#[derive(Clone, Copy)]
struct Candidate<'a> {
    object: &'a ServerObject,
    events: &'a [ImportedEvent],
}

impl Candidate<'_> {
    fn fixed_order(&self) -> (bool, &str) {
        let only_exceptions = (self.events.iter()).all(|event| event.recurrence_id.is_some());
        fixed_order(&self.object.href, only_exceptions)
    }
}

/// (new term, code only) Brings the CalDAV table of the Calendar `calendar_id`
/// up to the resources `fetched`, their floating times pinned to `zone`, and
/// those gone at the addresses `removed`, and takes in the UIDs they hold or
/// held ([`sync::take_in`]), all in `snapshot_writer`. A removed Server Object,
/// or one that no longer holds the UID it kept, goes from the CalDAV table
/// first, and the server holds the UID no more unless a resource takes over.
/// The resources holding one UID, an Ambiguous UID when there are several,
/// compete to keep it as [`keep`] decides; the one keeping it is the UID's
/// Server Object, whose Events are what the server holds of the UID, and the
/// others are Ignored Resources. A resource holding nothing FreeCal keeps isn't
/// kept; one holding several UIDs, which RFC 4791 §4.1 forbids, or an Event
/// that doesn't repeat with Exceptions, which RFC 5545 forbids, is an Ignored
/// Resource ([`ignore`]), and an Ignored Resource that now holds nothing, or is
/// removed, is forgotten. One FreeCal can't read loses its ETag, so that it is
/// fetched again ([`unreadable`]): a Server Object keeps its UID and the Events
/// of its last readable version, an Ignored Resource its UID, and a new one
/// becomes an Ignored Resource. A Server Object holds its whole UID, so its
/// Exceptions take the form of the Recurring Event it holds, or none without
/// one (ADR 0022). Called by the Incoming Sync, and by the Sender for its
/// read-back.
pub(super) fn keep_and_take_in(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    fetched: &[ServerObject],
    removed: &[String],
    zone: Tz,
) -> Result<()> {
    snapshot_writer.writable(calendar_id)?;
    // First every Server Object that goes or stops keeping its UID goes, so
    // that the UID is free for another before any is kept, and its
    // address for another UID.
    let mut lost = Vec::new();
    for href in removed {
        forget_ignored(snapshot_writer, calendar_id, href)?;
        lost.extend(remove_at(snapshot_writer, calendar_id, href, |_| true)?);
    }
    // Each UID's floating times are read in its Pinned Zone, any other's in
    // `zone` (ADR 0007). A UID with none now that was sent with one, or that
    // the server had with one, is read in that, so that the plan knows it as
    // what was sent, or as unchanged on the server.
    let mut pinned = (snapshot_writer.database_transaction()).server_pinned_zones(calendar_id)?;
    pinned.extend((snapshot_writer.database_transaction()).sent_pinned_zones(calendar_id)?);
    pinned.extend((snapshot_writer.database_transaction()).pinned_zones(calendar_id)?);
    let pinning = PinningZones::new(pinned, zone);
    let read: Vec<(&ServerObject, Holds)> = fetched
        .iter()
        .map(|object| (object, read_caldav_resource(object, &pinning)))
        .collect();
    let mut by_uid: Vec<(&str, Vec<Candidate>)> = Vec::new();
    let mut place_of_uid: HashMap<&str, usize> = HashMap::new();
    for (object, holds) in &read {
        let href = &object.href;
        lost.extend(remove_at(snapshot_writer, calendar_id, href, |uid| {
            !holds.keeps(uid)
        })?);
        match holds {
            Holds::Unreadable => unreadable(snapshot_writer, calendar_id, href)?,
            Holds::NoEvents => forget_ignored(snapshot_writer, calendar_id, href)?,
            Holds::SeveralUids(uids) => {
                ignore(
                    snapshot_writer,
                    calendar_id,
                    &ResourceVersion::of(object),
                    Ignored::SeveralUids(uids),
                )?;
            }
            Holds::ExceptionsOfASingleEvent(uid) => {
                ignore(
                    snapshot_writer,
                    calendar_id,
                    &ResourceVersion::of(object),
                    Ignored::ExceptionsOfASingleEvent { uid },
                )?;
            }
            Holds::OneUid { uid, events } => {
                let candidate = Candidate { object, events };
                let place = *place_of_uid.entry(uid).or_insert_with(|| {
                    by_uid.push((uid, Vec::new()));
                    by_uid.len() - 1
                });
                by_uid[place].1.push(candidate);
            }
        }
    }
    let mut held = Vec::new();
    for (uid, candidates) in by_uid {
        if let Some(events) = keep(snapshot_writer, calendar_id, uid, &candidates)? {
            held.push((uid.to_owned(), event::contents_of_uid(events)));
        }
    }
    for uid in lost {
        let database_transaction = snapshot_writer.database_transaction();
        if (database_transaction.server_object(calendar_id, &uid)?).is_none() {
            held.push((uid, Vec::new()));
        }
    }
    sync::take_in(snapshot_writer, calendar_id, held)
}

/// Removes the Server Object at `href` in the Calendar `calendar_id` from
/// the CalDAV table if `goes` says so of the UID it keeps, and returns that UID.
fn remove_at(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    href: &str,
    goes: impl Fn(&str) -> bool,
) -> Result<Option<String>> {
    let uid = snapshot_writer
        .database_transaction()
        .uid_at(calendar_id, href)?
        .filter(|uid| goes(uid));
    if let Some(uid) = &uid {
        remove_object(snapshot_writer.database_transaction(), calendar_id, uid)?;
    }
    Ok(uid)
}

/// Decides which of `candidates`, the fetched resources holding `uid` in the
/// Calendar `calendar_id`, keeps the UID, an Ambiguous UID when they are
/// several or a Server Object holds it already, keeps it, makes the others
/// Ignored Resources holding `uid` (ADR 0015), and returns the Events of the
/// one that keeps it; none where a Server Object that is no candidate does, as
/// the server's Events are then those with the server's mark. The Server Object keeping
/// `uid` keeps it as long as it holds it: when it is a candidate, it keeps it,
/// and when it is unchanged, no candidate does. With no Server Object keeping
/// `uid`, as when it went in this Incoming Sync, removed, moved to another
/// address or holding something else now, the first candidate by the
/// [`fixed_order`] keeps it. In a First Sync, every Server Object was fetched
/// in the same Incoming Sync, so the one keeping `uid` competes with the
/// candidates by the fixed order, and becomes an Ignored Resource if one comes
/// first. Whether it holds only Exceptions is told by the UID's current Events,
/// as its text isn't kept: a user's change made in the middle of the First Sync
/// counts too.
fn keep<'a>(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    uid: &str,
    candidates: &[Candidate<'a>],
) -> Result<Option<&'a [ImportedEvent]>> {
    let first = (candidates.iter()).min_by(|a, b| a.fixed_order().cmp(&b.fixed_order()));
    let held = snapshot_writer
        .database_transaction()
        .server_object(calendar_id, uid)?;
    let keeper = match held {
        None => first,
        Some(held) => {
            if let Some(candidate) =
                (candidates.iter()).find(|candidate| candidate.object.href == held.href)
            {
                Some(candidate)
            } else if snapshot_writer.origin() == SnapshotOrigin::FirstSync
                && let only_exceptions =
                    Loaded::of_uid(snapshot_writer, calendar_id, uid)?.only_exceptions()
                && let Some(first) = first.filter(|candidate| {
                    candidate.fixed_order() < fixed_order(&held.href, only_exceptions)
                })
            {
                remove_object(snapshot_writer.database_transaction(), calendar_id, uid)?;
                let kept_by = &first.object.href;
                ignore(
                    snapshot_writer,
                    calendar_id,
                    &held,
                    Ignored::UidKept { uid, kept_by },
                )?;
                Some(first)
            } else {
                // It stays and keeps the UID.
                ignore_others(snapshot_writer, calendar_id, uid, candidates, &held.href)?;
                return Ok(None);
            }
        }
    };
    let Some(&Candidate { object, events }) = keeper else {
        return Ok(None);
    };
    keep_object(
        snapshot_writer.database_transaction(),
        calendar_id,
        &ResourceVersion::of(object),
        uid,
    )?;
    ignore_others(snapshot_writer, calendar_id, uid, candidates, &object.href)?;
    Ok(Some(events))
}

/// Makes each of `candidates` but the one at `kept_by`, which keeps `uid`,
/// an Ignored Resource holding `uid`.
fn ignore_others(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    uid: &str,
    candidates: &[Candidate],
    kept_by: &str,
) -> Result<()> {
    for candidate in candidates {
        if candidate.object.href != kept_by {
            ignore(
                snapshot_writer,
                calendar_id,
                &ResourceVersion::of(candidate.object),
                Ignored::UidKept { uid, kept_by },
            )?;
        }
    }
    Ok(())
}
