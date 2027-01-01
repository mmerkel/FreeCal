//! What an Incoming Sync writes of the Calendar History (ADR 0019, "An
//! Incoming Sync"): its Incoming Sync Snapshot and the server's
//! Current-Version Marks that move with it.

use std::collections::BTreeSet;

use super::{ContentAfterwards, ContentsAfterwards, SnapshotWriter, versions};
use crate::Result;
use crate::event::Source;
use crate::store::StoredEvent;
use crate::sync::plan::IncomingSyncPlan;

/// (new term, glossary) Writes the Entry Versions of an Incoming Sync, in the
/// Database Transaction of its caller's [`SnapshotWriter`]. It writes an
/// [`IncomingSyncPlan`] whole and has no operation that moves the server's
/// marks alone (ADR 0019, "The invariant").
pub(crate) struct IncomingSyncWriter<'w, 'a>(&'w mut SnapshotWriter<'a>);

impl<'w, 'a> IncomingSyncWriter<'w, 'a> {
    /// # Panics
    ///
    /// Panics in a Snapshot that isn't an Incoming Sync's.
    pub(crate) fn new(snapshot_writer: &'w mut SnapshotWriter<'a>) -> Self {
        assert!(
            snapshot_writer.origin.is_incoming_sync(),
            "only an Incoming Sync writes what the server holds"
        );
        Self(snapshot_writer)
    }

    /// Writes `plan`: of each of its UIDs the contents, which begin with the
    /// Incoming Sync Snapshot, and the server's marks, on each content written
    /// and where the plan says. The Calendar counts as changed also where that
    /// only moved the server's marks, as the window shows Unsent Changes. A
    /// plan that writes no content makes no Snapshot.
    pub(crate) fn write(self, plan: &IncomingSyncPlan) -> Result<()> {
        let snapshot_writer = self.0;
        let calendar_id = plan.calendar_id();
        for uid_plan in plan.uids() {
            let uid = uid_plan.uid();
            // Asked only until the Calendar counts as changed.
            let differed = if snapshot_writer.calendars.contains(&calendar_id) {
                None
            } else {
                let database_transaction = &snapshot_writer.database_transaction;
                Some(database_transaction.differing_event_entries(calendar_id, uid)?)
            };
            let contents: ContentsAfterwards = (uid_plan.contents().iter())
                .map(|(&event_entry, content)| {
                    (event_entry, content.clone().map(ContentAfterwards::New))
                })
                .collect();
            // Those that end do so before one added takes their Occurrence.
            snapshot_writer.write_contents(&contents)?;
            let mut written: BTreeSet<_> = uid_plan.contents().keys().copied().collect();
            for content in uid_plan.added() {
                let event = StoredEvent {
                    calendar_id,
                    content: content.clone(),
                };
                written.insert(snapshot_writer.create(uid, &event)?);
            }
            // One that ended is no longer among the current versions.
            let current = snapshot_writer.events_with_uid(calendar_id, uid)?;
            let marked = (current.iter())
                .filter(|event| written.contains(&event.event_entry))
                .chain(uid_plan.marks())
                .map(|event| (event.event_entry, event.id));
            versions::move_server_marks(snapshot_writer.sql(), calendar_id, uid, marked)?;
            // For an Unsent Change the user made while the sync ran and this
            // ended without a Snapshot: `Core::sync_calendar` sends the Signal
            // only where there were some, or Unconfirmed Sent Changes, when
            // the sync began.
            if let Some(differed) = differed
                && (snapshot_writer.database_transaction)
                    .differing_event_entries(calendar_id, uid)?
                    != differed
            {
                snapshot_writer.calendar_changed(calendar_id);
            }
        }
        Ok(())
    }
}
