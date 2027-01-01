//! The CalDAV Incoming Sync: what changed in a Calendar on its server, asked
//! for before its Snapshot is begun ([`changes`]), then, in one Database
//! Transaction, written to the CalDAV table and taken in as one Snapshot by the
//! Incoming Sync Plan ([`sync::take_in`]). A Full Fetch, a First Sync's too,
//! goes the same way, so an interrupted one leaves nothing behind. Fetched
//! resources are matched with the Known Server Resources by address, and a
//! CalDAV Server Object is its Calendar and UID: an Ambiguous UID is kept by one
//! at a time (ADR 0015).

use std::collections::HashMap;
use std::sync::Mutex;

use chrono_tz::Tz;

use super::{
    CheckedResource, Holds, Ignored, KnownServerResource, ResourceVersion, fixed_order,
    forget_ignored, ignore, ignore_without_events, ignored_to_fetch, keep_object,
    read_caldav_resource, remove_object, unreadable,
};
use crate::event;
use crate::history::{SnapshotOrigin, SnapshotWriter};
use crate::ical::read::PinningZones;
use crate::remote::{Changes, KnownVersions, Remote, ServerObject, StillWanted};
use crate::store::{CalendarToSync, Store};
use crate::sync::{self, Recorder, WRITE_PERMISSION};
use crate::{CalendarId, CoreError, ImportedEvent, Result};

/// Runs the CalDAV Incoming Sync of `calendar`, as
/// [`crate::sync::sync_calendar`] says: gets what changed by its sync token or
/// its ETags, or everything in a Full Fetch ([`Remote::changes`]),
/// and takes it in as one Snapshot, through `record`. A Calendar removed
/// meanwhile ends it, before its next page is fetched, with
/// [`CoreError::CalendarNotFound`].
pub(crate) fn sync(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    calendar: &CalendarToSync,
    display: Tz,
    record: Recorder,
) -> Result<()> {
    let known = store.lock().unwrap().known_server_resources(calendar.id)?;
    let token = calendar.sync_token.as_deref();
    let still_wanted = || match store.lock().unwrap().calendar_to_sync(calendar.id)? {
        Some(_) => Ok(()),
        None => Err(CoreError::CalendarNotFound(calendar.id)),
    };
    let mut changes = changes(remote, &known, &calendar.url, token, display, &still_wanted)?;
    let changed = CheckedResource::all(std::mem::take(&mut changes.changed), changes.zone);
    record(SnapshotOrigin::IncomingSync, &mut |snapshot_writer| {
        incoming_sync(snapshot_writer, calendar.id, &changes, &changed)
    })
}

/// Asks `remote` what changed in the Calendar at `url` since `token`, given
/// `known`, its Known Server Resources by address. The Ignored Resources that a
/// takeover may need ([`ignored_to_fetch`]) are fetched in the same request as
/// the rest, as long as `still_wanted`. Runs before the Snapshot, as no network
/// request runs inside a Database Transaction.
fn changes(
    remote: &dyn Remote,
    known: &HashMap<String, KnownServerResource>,
    url: &str,
    token: Option<&str>,
    display: Tz,
    still_wanted: StillWanted,
) -> Result<Changes> {
    let versions: KnownVersions = known
        .iter()
        .map(|(href, resource)| (href.clone(), resource.etag.clone()))
        .collect();
    let fetch_too = |asked: &[String]| ignored_to_fetch(known, asked);
    remote.changes(url, token, &versions, display, &fetch_too, still_wanted)
}

/// Brings `changes`, whose resources fetched are `changed`, into the Calendar
/// `calendar_id` in `snapshot_writer`, as [`keep_and_take_in`] does it, and
/// records its new sync token with them. The Calendar's Unconfirmed Sent
/// Changes go: the server holds what was sent, as the plan of each UID fetched
/// found, or something else, which is now known.
fn incoming_sync(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    changes: &Changes,
    changed: &[CheckedResource],
) -> Result<()> {
    keep_and_take_in(
        snapshot_writer,
        calendar_id,
        changed,
        &changes.removed,
        changes.zone,
    )?;
    (snapshot_writer.database_transaction())
        .delete_unconfirmed_sent_changes(WRITE_PERMISSION, calendar_id)?;
    snapshot_writer.set_sync_token(calendar_id, changes.sync_token.as_deref())
}

/// A fetched CalDAV resource holding the Events `events` of one UID, and
/// whether it has a Round-Trip Loss: a candidate to keep it.
#[derive(Clone, Copy)]
struct Candidate<'a> {
    object: &'a ServerObject,
    events: &'a [ImportedEvent],
    round_trip_loss: bool,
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
/// others are Ignored Resources. One holding several UIDs, which RFC 4791 §4.1
/// forbids, or an Event that doesn't repeat with Exceptions, which RFC 5545
/// forbids, is an Ignored Resource ([`ignore`]), and so is one without Events
/// ([`ignore_without_events`]). An Ignored Resource that is removed is
/// forgotten. One FreeCal can't read loses its ETag, so that it is
/// fetched again ([`unreadable`]): a Server Object keeps its UID and the Events
/// of its last readable version, an Ignored Resource its UID, and a new one
/// becomes an Ignored Resource. A Server Object holds its whole UID, so its
/// Exceptions take the form of the Recurring Event it holds, or none without
/// one (ADR 0022). A Calendar whose Round-Trip Losses changed counts as
/// changed, with or without a change of its Events, as the details show them.
/// Called by the Incoming Sync, and by the Sender for its read-back.
pub(super) fn keep_and_take_in(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    fetched: &[CheckedResource],
    removed: &[String],
    zone: Tz,
) -> Result<()> {
    snapshot_writer.writable(calendar_id)?;
    // As before these changes, to tell a version held already.
    let known = (snapshot_writer.database_transaction()).known_server_resources(calendar_id)?;
    let losses_before =
        (snapshot_writer.database_transaction()).uids_with_round_trip_loss(calendar_id)?;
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
    let read: Vec<(&CheckedResource, Holds)> = fetched
        .iter()
        .map(|resource| {
            let known = known.get(&resource.object.href);
            let holds =
                read_caldav_resource(calendar_id, resource, known, &losses_before, &pinning);
            (resource, holds)
        })
        .collect();
    let mut by_uid: Vec<(&str, Vec<Candidate>)> = Vec::new();
    let mut place_of_uid: HashMap<&str, usize> = HashMap::new();
    for (CheckedResource { object, losses }, holds) in &read {
        let href = &object.href;
        lost.extend(remove_at(snapshot_writer, calendar_id, href, |uid| {
            !holds.keeps(uid)
        })?);
        match holds {
            Holds::Unreadable => unreadable(snapshot_writer, calendar_id, href)?,
            Holds::NoEvents => {
                ignore_without_events(snapshot_writer, calendar_id, &ResourceVersion::of(object))?;
            }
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
                let candidate = Candidate {
                    object,
                    events,
                    round_trip_loss: !losses.is_empty(),
                };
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
    let losses = (snapshot_writer.database_transaction()).uids_with_round_trip_loss(calendar_id)?;
    if losses != losses_before {
        snapshot_writer.calendar_changed(calendar_id);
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
/// several or a Server Object holds it already. Records that one, makes the
/// others Ignored Resources holding `uid` (ADR 0015), and returns the Events of
/// the one that keeps it; none where a Server Object that is no candidate does,
/// as the server's Events are then those with the server's mark. The Server
/// Object keeping `uid` keeps it as long as it holds it: when it is a
/// candidate, it keeps it, and when it is unchanged, no candidate does. With no
/// Server Object keeping `uid`, as when it went in this Incoming Sync, removed,
/// moved to another address or holding something else now, the first candidate
/// by the [`fixed_order`] keeps it.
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
            } else {
                // It stays and keeps the UID.
                ignore_others(snapshot_writer, calendar_id, uid, candidates, &held.href)?;
                return Ok(None);
            }
        }
    };
    let Some(&Candidate {
        object,
        events,
        round_trip_loss,
    }) = keeper
    else {
        return Ok(None);
    };
    keep_object(
        snapshot_writer.database_transaction(),
        calendar_id,
        &ResourceVersion::of(object),
        uid,
        round_trip_loss,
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
