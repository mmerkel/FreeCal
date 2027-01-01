//! The Sync Engine: it exchanges a Calendar's changes with its server, by
//! Incoming Syncs and Outgoing Syncs, and is the only code that writes the
//! Server Objects and Ignored Resources: it is a Guard, and the Local Store's
//! writes of them take a [`SyncEngineWritePermission`], which only this module
//! can make. Each Provider's part lives in a module of its own, CalDAV's in
//! [`caldav`] (ADR 0015); this module holds what every Provider and both
//! directions share: the entry that syncs a Calendar both ways and picks the
//! Provider's Sync Engine ([`sync_calendar`]), how a sync came to be started
//! ([`SyncStart`]), the [`Recorder`] it makes Snapshots through, which
//! Calendars have a sync activity now ([`SyncActivities`]), the writing of what
//! was fetched ([`take_in`]), and the Write Permission. Which Event Entry an
//! incoming Exception is, the same for every Provider, is in `matching`, and
//! what an Incoming Sync writes of what it fetched is decided in [`plan`]. A
//! Calendar's Events with one UID belong to the UID's Corresponding Server
//! Object, and only that Server Object writes them (ADR 0015).

pub(crate) mod caldav;
mod matching;
pub(crate) mod plan;

use std::collections::HashSet;
use std::sync::{Condvar, Mutex};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::comparison::EntryVersionContent;
use crate::event::Source;
use crate::history::{IncomingSyncWriter, SnapshotOrigin, SnapshotWriter, has_something_to_send};
use crate::mass_change_guard::{self, ChangesToServer};
use crate::remote::Remote;
use crate::store::{CalendarToSync, Store};
use crate::sync_status::{StartedBy, about_account};
use crate::{CalendarId, Clock, CoreError, ErrorCode, Provider, Result};
use plan::{IncomingSyncPlan, UidSides};

/// Runs a change as one Snapshot of an origin and then sends its Signals,
/// as `Core::write_snapshot` does, so that what follows a commit stays in
/// one place, `Core::signal`. The Sync Engine makes every Snapshot through
/// it.
pub(crate) type Recorder<'a> =
    &'a dyn Fn(SnapshotOrigin, &mut dyn FnMut(&mut SnapshotWriter) -> Result<()>) -> Result<()>;

/// (new term, code only) Which Calendars have a sync activity now, each at
/// most one: an Incoming Sync waits for a running Outgoing Sync of its
/// Calendar, and the other way round, whoever starts them (ADR 0019, "An
/// Outgoing Sync"). [`sync_calendar`] syncs only the Calendar of a
/// [`SyncActivity`].
#[derive(Debug, Default)]
pub(crate) struct SyncActivities {
    running: Mutex<HashSet<CalendarId>>,
    ended: Condvar,
}

/// (new term, code only) The one sync activity of a Calendar, which ends when
/// this is dropped.
#[must_use = "a Sync Activity dropped at once holds back no other"]
pub(crate) struct SyncActivity<'a> {
    activities: &'a SyncActivities,
    calendar_id: CalendarId,
}

impl SyncActivities {
    /// Begins the sync activity of the Calendar `calendar_id`, once the one
    /// running has ended. The caller holds no lock on the Local Store, which
    /// that one needs to end.
    pub(crate) fn begin(&self, calendar_id: CalendarId) -> SyncActivity<'_> {
        let mut running = (self.ended)
            .wait_while(self.running.lock().unwrap(), |running| {
                running.contains(&calendar_id)
            })
            .unwrap();
        running.insert(calendar_id);
        SyncActivity {
            activities: self,
            calendar_id,
        }
    }
}

impl Drop for SyncActivity<'_> {
    fn drop(&mut self) {
        (self.activities.running.lock().unwrap()).remove(&self.calendar_id);
        self.activities.ended.notify_all();
    }
}

/// (new term, code only) How a sync came to be started, which decides what it
/// does beside syncing and what the Mass-Change Guard lets it send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SyncStart {
    pub started_by: StartedBy,
    /// Whether it is the launch sync.
    pub at_launch: bool,
    /// The numbers the user was shown when they chose "Send" on the paused
    /// Calendar it syncs, up to which the Mass-Change Guard lets its one
    /// Outgoing Sync send; none in every other sync. Nothing stores them, so
    /// the next one is checked afresh (ADR 0019).
    pub approved: Option<ChangesToServer>,
}

impl SyncStart {
    /// Whether the sync looks for permissions the server granted again.
    fn looks_for_grants(self) -> bool {
        self.at_launch || self.started_by == StartedBy::User
    }
}

/// What syncing a Calendar both ways ([`sync_calendar`]) came to, from
/// which the core sends its Signals (new term: Calendar Sync Result).
/// Server read-only may have changed and the sync still failed, as when the
/// server refused a write.
pub(crate) struct CalendarSyncResult {
    /// How the sync ended: with what the Mass-Change Guard held back, which
    /// pauses the Calendar, or none. When the Outgoing Sync failed or was held
    /// back but the Incoming Sync ran, its Snapshot is committed but the failure
    /// or what was held back is returned. A failure doesn't say what was held
    /// back: that is counted anew as the Running Sync ends.
    pub outcome: Result<Option<ChangesToServer>>,
    /// Whether the Calendar's Server read-only changed, which "Calendars
    /// changed" tells.
    pub server_read_only_changed: bool,
    /// (new term, code only) Whether what the Calendar has to send now waits
    /// only for its next sync: after a First Sync, which sends nothing, or where
    /// the Incoming Sync took so much of what the Mass-Change Guard held back
    /// that the rest may be sent.
    pub send_next: bool,
}

/// Syncs the Calendar of `activity` both ways through its Account's server
/// `remote`, by the Sync Engine of the Account's Provider, in a sync started as
/// `start` says. Snapshots are made through
/// `record`; `clock` gives the time of revision of what the Outgoing Sync
/// writes, and the Display Time Zone, where floating times without a zone
/// of the Calendar's show.
///
/// First its Outgoing Sync sends its Unsent Changes, then its Incoming Sync
/// brings in what changed on the server, or everything in a Full Fetch where
/// nothing tells what changed ([`Remote::changes`]). Sending first gets the
/// user's changes to the server soonest, and the Incoming Sync right after
/// finds what failed a precondition. The price: a server change since the last
/// sync makes a write fail its precondition, a request in vain, where an
/// Incoming Sync first would have read the new version beforehand. A failure of the
/// Outgoing Sync about the whole Account (see [`about_account`]) stops the
/// sync; any other still lets the Incoming Sync run, and is the outcome
/// once it ran, so that the Calendar shows a Sync Error. The Outgoing Sync
/// makes a Snapshot only where the server stored another form of what it was
/// sent: an Incoming Sync Snapshot ([`caldav::sender`]).
///
/// Past the Mass-Change Guard's thresholds the Outgoing Sync sends nothing,
/// unless it is no more than the numbers the user chose "Send" for, as `start`
/// says; the Incoming Sync runs as ever, unchecked (ADR 0019).
///
/// While the Calendar has Unconfirmed Sent Changes, an Incoming Sync goes before
/// the Outgoing Sync too, and nothing is sent if it fails: it finds whether the
/// server took what was sent, so that what the user changed since is sent on
/// the new ETags in the same sync, and the Outgoing Sync's own record
/// replaces none still needed (ADR 0019).
///
/// A Server read-only Calendar sends nothing: where something is left to send
/// after its Incoming Sync, the sync fails with [`CoreError::WritesRefused`]
/// without a request, the Calendar's Sync Error, as the server would refuse it.
/// The user's Read-only mark holds none back: it only stops new changes, so
/// those made before it are sent (ticket 130). A First Sync, the sync of a
/// Calendar that hasn't finished one yet, is the Incoming Sync alone: what the
/// user changed meanwhile goes with the sync the core asks for right after it,
/// as FreeCal may not know the Calendar's Server Objects yet, so that a create
/// could meet a UID the server holds.
///
/// Whether the server lets the user change the Calendar, Server read-only,
/// is read when it is added, and again only when FreeCal has a reason to
/// think it changed (ticket 130), so that a Poll costs no request for it. A
/// write the server refuses reads it again, to notice a revoked permission;
/// the refusal stays the outcome unless that reading fails about the whole
/// Account. A Server read-only Calendar sends no writes, so nothing tells of
/// a permission granted again: a sync the user starts and the launch sync
/// read it again before sending, but for a First Sync, which sends nothing.
/// Trade-off, named: this rule exists because reading a CalDAV Calendar's
/// privileges costs one request per Calendar, so a CalDAV cost rule lives in
/// Provider-neutral code; with one Provider, a rule per Provider would be a
/// seam for a hypothetical (ticket 213 may move it into the Provider).
pub(crate) fn sync_calendar(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    activity: &SyncActivity,
    start: SyncStart,
    clock: &dyn Clock,
    record: Recorder,
) -> CalendarSyncResult {
    let mut result = CalendarSyncResult {
        outcome: Ok(None),
        server_read_only_changed: false,
        send_next: false,
    };
    result.outcome = sync_both_ways(remote, store, activity, start, clock, record, &mut result);
    result
}

/// The body of [`sync_calendar`], which returns the outcome. Sets the rest of
/// `result`, even when the sync then fails: whether a reading changed Server
/// read-only, and whether what is unsent waits only for the next sync. How far
/// the Calendar is synced is read here, as the sync waited for may have moved
/// it.
fn sync_both_ways(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    activity: &SyncActivity,
    start: SyncStart,
    clock: &dyn Clock,
    record: Recorder,
    result: &mut CalendarSyncResult,
) -> Result<Option<ChangesToServer>> {
    let calendar_id = activity.calendar_id;
    let calendar = &(store.lock().unwrap().calendar_to_sync(calendar_id)?)
        .ok_or(CoreError::CalendarNotFound(calendar_id))?;
    let first_sync = !calendar.has_synced;
    result.send_next = first_sync;
    let mut server_read_only = store
        .lock()
        .unwrap()
        .read_only(calendar_id)?
        .server_read_only();
    // A First Sync sends nothing, so a grant changes nothing yet.
    if server_read_only && start.looks_for_grants() && calendar.has_synced {
        server_read_only = read_server_read_only(
            remote,
            store,
            calendar,
            &mut result.server_read_only_changed,
        )?;
    }
    let sent = if first_sync || server_read_only {
        Ok(None)
    } else {
        if store
            .lock()
            .unwrap()
            .has_unconfirmed_sent_changes(calendar_id)?
        {
            run_incoming_sync(remote, store, calendar, clock, record)?;
        }
        let now = clock.now().with_timezone(&Utc);
        let sent = match remote.provider() {
            Provider::Local => unreachable!("the Local Provider has no server"),
            Provider::CalDav => caldav::sender::send(
                remote,
                store,
                calendar,
                now,
                clock.time_zone(),
                record,
                start.approved,
            ),
        };
        match sent {
            // Refused by the server: has a permission been revoked?
            Err(CoreError::WritesRefused) => {
                if let Err(error) = read_server_read_only(
                    remote,
                    store,
                    calendar,
                    &mut result.server_read_only_changed,
                ) {
                    if about_account(&error) {
                        return Err(error);
                    }
                    log::warn!(
                        "Reading the privileges of Calendar {} failed: {error}",
                        calendar_id.0
                    );
                }
                Err(CoreError::WritesRefused)
            }
            sent => sent,
        }
    };
    if let Err(error) = &sent
        && about_account(error)
    {
        return sent;
    }
    run_incoming_sync(remote, store, calendar, clock, record)?;
    // Asked only now, as the Incoming Sync may find that the server holds a
    // change taken back after a send whose answer was lost.
    if server_read_only
        && !first_sync
        && has_something_to_send(&store.lock().unwrap(), calendar_id)?
    {
        return Err(CoreError::WritesRefused);
    }
    if let Ok(Some(_)) = sent {
        // What the server's versions replaced isn't held back any more.
        let held_back = mass_change_guard::check(&store.lock().unwrap(), calendar_id, None)?;
        result.send_next = held_back.is_none();
        return Ok(held_back);
    }
    sent
}

/// (new term, code only) Runs the Incoming Sync of `calendar`, by the
/// Sync Engine of its Provider.
fn run_incoming_sync(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    calendar: &CalendarToSync,
    clock: &dyn Clock,
    record: Recorder,
) -> Result<()> {
    match remote.provider() {
        Provider::Local => unreachable!("the Local Provider has no server"),
        Provider::CalDav => {
            caldav::incoming::sync(remote, store, calendar, clock.time_zone(), record)
        }
    }
}

/// (new term, code only) Takes `fetched` into the Calendar `calendar_id`:
/// what the server holds now of each of these UIDs, one content for each
/// Occurrence in the one form of its recurrence IDs (ADR 0022), none for a
/// UID it holds no more. Compares them with the user's current versions, the
/// server's marks and the Unconfirmed Sent Changes, read in the Database
/// Transaction of `snapshot_writer`, and writes what the [`IncomingSyncPlan`]
/// says in the same one (ADR 0019, "The invariant").
fn take_in(
    snapshot_writer: &mut SnapshotWriter,
    calendar_id: CalendarId,
    fetched: Vec<(String, Vec<EntryVersionContent>)>,
) -> Result<()> {
    let sides = (fetched.into_iter())
        .map(|(uid, theirs)| {
            Ok(UidSides {
                sent: (snapshot_writer.database_transaction())
                    .unconfirmed_sent_change(calendar_id, &uid)?,
                base: (snapshot_writer.database_transaction())
                    .versions_with_server_mark(calendar_id, &uid)?,
                ours: snapshot_writer.events_with_uid(calendar_id, &uid)?,
                theirs,
                uid,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    IncomingSyncWriter::new(snapshot_writer).write(&IncomingSyncPlan::new(calendar_id, &sides))
}

/// Reads from the server `remote` whether it lets the user change
/// `calendar`, keeps it as its Server read-only, sets `changed` when that
/// changed, and returns it.
fn read_server_read_only(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    &CalendarToSync {
        id: calendar_id,
        ref url,
        ..
    }: &CalendarToSync,
    changed: &mut bool,
) -> Result<bool> {
    let server_read_only = remote.server_read_only(url)?;
    *changed |= store.lock().unwrap().write(|database_transaction| {
        database_transaction.set_server_read_only(calendar_id, server_read_only)
    })?;
    Ok(server_read_only)
}

/// Why the Sender's last try to send the Unsent Changes of a UID didn't send
/// them (a Send Failure), kept by Calendar and UID until a send succeeds or the
/// UID differs no more from what the server has, for "Not yet synced: …" with
/// its reason (spec: "Event details"). It covers only what is about the UID
/// itself. What is about its Account or Calendar is that one's Sync Status
/// instead, and stores none: the Account Offline, the Calendar's Sync Error
/// (the server refusing writes), its being Paused or its First Sync, not
/// finished yet; one from an earlier try stays. A UID never tried has none. A
/// change made after the try shows it too, until the next try. The Local Store
/// keeps it as its JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SendFailure {
    /// An update or a delete failed its precondition: the server holds a
    /// version FreeCal hasn't read yet, which the Incoming Sync brings in and
    /// compares with the user's.
    ServerChanged,
    /// A create failed its precondition: something already is at the
    /// address of the new resource, maybe holding another UID.
    AddressTaken,
    /// An update or a delete waits until the server's version reads, as
    /// FreeCal holds no ETag to make it conditional on (ADR 0015's
    /// amendment).
    WaitingForServerVersion,
    /// The resource to send can't be built from the UID's Events, as
    /// one has a time FreeCal can't read.
    Unbuildable,
    /// The request failed with `error`, as when the server refused it.
    Failed { error: ErrorCode },
}

impl SendFailure {
    /// The Send Failure as the Local Store keeps it, as JSON.
    pub(crate) fn stored(&self) -> String {
        serde_json::to_string(self).expect("a Send Failure always serializes")
    }

    /// Reads a stored Send Failure, untrusted: none when it can't be read,
    /// and an error code checked as a Sync Record's is
    /// ([`ErrorCode::checked`]).
    pub(crate) fn from_stored(json: &str) -> Option<Self> {
        match serde_json::from_str(json).ok()? {
            SendFailure::Failed { error } => Some(SendFailure::Failed {
                error: error.checked()?,
            }),
            failure => Some(failure),
        }
    }
}

/// The Sync Engine's Write Permission (ADR 0015), which the writes of the
/// Server Objects, of the Ignored Resources, of a new Send Failure and of the
/// Unconfirmed Sent Changes take. Its field is private to this module, so that
/// nothing else can make one.
pub(crate) struct SyncEngineWritePermission(());

/// The [`SyncEngineWritePermission`] the Sync Engine's writes pass.
const WRITE_PERMISSION: &SyncEngineWritePermission = &SyncEngineWritePermission(());

#[cfg(test)]
mod tests {
    use super::{ErrorCode, SendFailure};

    #[test]
    fn a_stored_send_failure_is_read_back_untrusted() {
        let failure = SendFailure::Failed {
            error: ErrorCode::ServerRefused {
                status: 500,
                message: "No".to_owned(),
            },
        };
        assert_eq!(SendFailure::from_stored(&failure.stored()), Some(failure));
        assert_eq!(
            SendFailure::from_stored(
                r#"{"kind":"failed","error":{"code":"serverRefused","status":500,"message":"a\nb"}}"#
            ),
            Some(SendFailure::Failed {
                error: ErrorCode::ServerRefused {
                    status: 500,
                    message: "a b".to_owned()
                }
            })
        );
        assert_eq!(SendFailure::from_stored("{\"kind\":\"other\"}"), None);
        assert_eq!(SendFailure::from_stored("not json"), None);
    }
}
