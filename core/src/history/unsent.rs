//! What a server Calendar has to send and its Unsent Changes, which no list
//! keeps (ADR 0019, "What to send"). What to send is what differs between the
//! two Current-Version Marks, the schema's view `differing_event_entry`: the
//! Sender, the Mass-Change Guard and the Sync Engine's check of a Server
//! read-only Calendar ask this module for it, and the writes of the Send
//! Failures ask the view. The Unsent Changes, as the user sees them, are that
//! and what the user changed since a send whose answer was lost, the view
//! `unsent_event_entry`: the Unsent Mark asks this module for them, and the
//! count in a Calendar's Sync Status, which the quit flow reads, the view
//! ([`Store::server_calendar_states`]).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::event::{Loaded, UnsentChange};
use crate::history::SnapshotOrigin;
use crate::mass_change_guard::ChangesToServer;
use crate::store::{EventEntryId, Store};
use crate::{CalendarId, Result};

/// (new term, code only) The Events, as they are now, of each UID of the
/// Calendar `calendar_id` with something to send: one without Events was
/// deleted. They come in the order of their first differing Event Entries.
/// What an Outgoing Sync sends, and what the server holds once it took it
/// ([`super::server_took`]).
pub(crate) fn events_to_send(store: &Store, calendar_id: CalendarId) -> Result<Vec<Loaded>> {
    (store.uids_to_send(calendar_id)?.iter())
        .map(|uid| Loaded::of_uid(store, calendar_id, uid))
        .collect()
}

/// (new term, code only) Whether the Calendar `calendar_id` has something to
/// send, a deleted Event's too.
pub(crate) fn has_something_to_send(store: &Store, calendar_id: CalendarId) -> Result<bool> {
    store.has_something_to_send(calendar_id)
}

/// (new term, code only) What the Mass-Change Guard counts of the Calendar
/// `calendar_id`, and how many Event Entries the server holds of it. The one
/// place where sync reads the origins of Snapshots: an import's preview was the
/// user's approval of what it changed, but not of what it deleted, which it
/// doesn't name (ADR 0019). A Backup restore's confirmation will be one of both
/// (until ticket 11).
pub(crate) fn changes_to_server(
    store: &Store,
    calendar_id: CalendarId,
) -> Result<(ChangesToServer, u32)> {
    store.changes_to_server(calendar_id, SnapshotOrigin::Import)
}

/// (new term, code only) The Unsent Changes of the Events one read shows,
/// those of each UID read once.
#[derive(Default)]
pub(crate) struct UnsentChanges(HashMap<(CalendarId, String), HashMap<EventEntryId, UnsentChange>>);

impl UnsentChanges {
    /// The Unsent Change of the Event `event_entry`, of the UID `uid` in the
    /// Calendar `calendar_id`, none when the server surely has its current
    /// version.
    pub(crate) fn of(
        &mut self,
        store: &Store,
        calendar_id: CalendarId,
        uid: &str,
        event_entry: EventEntryId,
    ) -> Result<Option<&UnsentChange>> {
        let of_uid = match self.0.entry((calendar_id, uid.to_owned())) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                entry.insert((store.unsent_changes_of(calendar_id, uid)?.into_iter()).collect())
            }
        };
        Ok(of_uid.get(&event_entry))
    }
}
