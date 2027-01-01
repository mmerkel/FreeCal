//! What differs between the two Current-Version Marks of a server Calendar (ADR
//! 0019, "What to send"): its Unsent Changes, which no list keeps. The Sender,
//! the Mass-Change Guard, the Unsent Mark and the Sync Engine's check of a
//! Server read-only Calendar ask this module. All else that asks what differs,
//! such as the count in a Calendar's Sync Status
//! ([`Store::server_calendar_states`]) and the writes of the Send Failures,
//! asks the same view of the schema, `differing_event_entry`.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::event::{Loaded, UnsentChange};
use crate::history::SnapshotOrigin;
use crate::mass_change_guard::ServerChanges;
use crate::store::{EventEntryId, Store};
use crate::{CalendarId, Result};

/// (new term, code only) The Events, as they are now, of each UID of the
/// Calendar `calendar_id` with an Unsent Change: one without Events was
/// deleted. They come in the order of their first differing Event Entries.
/// What an Outgoing Sync sends, and what the server holds once it took it
/// ([`super::server_took`]).
pub(crate) fn events_to_send(store: &Store, calendar_id: CalendarId) -> Result<Vec<Loaded>> {
    (store.unsent_uids(calendar_id)?.iter())
        .map(|uid| Loaded::of_uid(store, calendar_id, uid))
        .collect()
}

/// (new term, code only) Whether the Calendar `calendar_id` has an Unsent
/// Change, a deleted Event's too.
pub(crate) fn has_unsent_changes(store: &Store, calendar_id: CalendarId) -> Result<bool> {
    store.has_unsent_changes(calendar_id)
}

/// (new term, code only) What the Mass-Change Guard counts of the Calendar
/// `calendar_id`, and how many Event Entries the server holds of it. The one
/// place where sync reads the origins of Snapshots: an import's preview was the
/// user's approval of what it changed or deleted (ADR 0019), and so will a
/// Backup restore's confirmation be (until ticket 11).
pub(crate) fn server_changes(
    store: &Store,
    calendar_id: CalendarId,
) -> Result<(ServerChanges, u32)> {
    store.server_changes(calendar_id, SnapshotOrigin::Import)
}

/// (new term, code only) The Unsent Changes of the Events one read shows,
/// those of each UID read once.
#[derive(Default)]
pub(crate) struct UnsentChanges(HashMap<(CalendarId, String), HashMap<EventEntryId, UnsentChange>>);

impl UnsentChanges {
    /// The Unsent Change of the Event `event_entry`, of the UID `uid` in the
    /// Calendar `calendar_id`, none when the server has its current version.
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
