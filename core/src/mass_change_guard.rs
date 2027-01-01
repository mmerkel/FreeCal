//! The Mass-Change Guard (spec: "Sync engine"; ADR 0019, "The Mass-Change
//! Guard"): the one rule for how many Events an Outgoing Sync may change or
//! delete on the server without asking the user. The Sender asks [`check`]
//! before its first request, and past the thresholds sends nothing, which
//! pauses the Calendar.

use serde::{Deserialize, Serialize};

use crate::history::changes_to_server;
use crate::store::Store;
use crate::{CalendarId, Result};

/// (new term, code only) What an Outgoing Sync would change and delete of what
/// the server holds of a Calendar, as the Mass-Change Guard counts it: each
/// Event Entry as one, a Recurring Event and each of its Exceptions on its own.
/// What it would create, and what an import changed last, isn't counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChangesToServer {
    pub to_change: u32,
    pub to_delete: u32,
}

impl ChangesToServer {
    /// (new term, code only) Whether these change no more and delete no more
    /// than `approved`, each number on its own.
    fn within(self, approved: Self) -> bool {
        self.to_change <= approved.to_change && self.to_delete <= approved.to_delete
    }
}

/// What an Outgoing Sync of the Calendar `calendar_id` would change and delete
/// on the server, when that is past the thresholds and more than the user
/// `approved` with "Send", if they did; none when it may send.
pub(crate) fn check(
    store: &Store,
    calendar_id: CalendarId,
    approved: Option<ChangesToServer>,
) -> Result<Option<ChangesToServer>> {
    let (changes, on_server) = changes_to_server(store, calendar_id)?;
    let counted = changes.to_change as usize + changes.to_delete as usize;
    let held_back = exceeded(counted, on_server as usize)
        && !approved.is_some_and(|approved| changes.within(approved));
    Ok(held_back.then_some(changes))
}

/// More changed and deleted Event Entries than this can be unusually many.
const EVENTS: usize = 10;

/// More than this share of the Event Entries the server holds of a Calendar,
/// in percent, can be unusually many.
const PERCENT: usize = 5;

/// Whether changing or deleting `counted` Event Entries of a Calendar of which
/// the server holds `on_server` is past the thresholds: more than 10, and more
/// than 5% of what it holds, so that a small Calendar isn't guarded at every
/// change and a large one still is past 10.
fn exceeded(counted: usize, on_server: usize) -> bool {
    counted > EVENTS && counted * 100 > on_server * PERCENT
}

#[cfg(test)]
mod tests {
    use super::exceeded;

    #[test]
    fn more_than_10_events_and_more_than_5_percent_of_the_calendar() {
        assert!(!exceeded(10, 10));
        assert!(exceeded(11, 11));
        assert!(exceeded(11, 219));
        assert!(!exceeded(11, 220));
        assert!(exceeded(412, 8_000));
        assert!(!exceeded(400, 8_000));
        assert!(!exceeded(1, 3));
    }
}
