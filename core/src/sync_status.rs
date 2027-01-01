//! Sync Status (spec: "Sync engine" and "Overall status"): the current
//! sync state of each server Account and Calendar, which "Sync status
//! changed" carries, and the overall status that the window's status
//! indicator and the tray show. The Local Account and its Calendars have
//! none.
//!
//! Only the Running Syncs live in memory, as [`RunningSyncs`]. How each one's
//! last sync ended is its [`SyncRecord`], which only the Local Store keeps, so
//! that a relaunch shows it until the next sync, and removing an Account or
//! Calendar removes it. The Sync Records are read and the Unsent Changes
//! counted in one Local Store read, whenever a [`SyncStatusReport`] is made.
//!
//! [`SyncStatusKeeper`] is the only code that touches the Running Syncs,
//! writes a Sync Record or sends "Sync status changed".

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use chrono::{DateTime, FixedOffset, Utc};
use serde::{Deserialize, Serialize};

use crate::mass_change_guard::{self, ChangesToServer};
use crate::store::{ServerCalendarState, Store};
use crate::{AccountId, CalendarId, Clock, CoreError, ErrorCode, Result, Signal, SignalSink};

/// Whether the user started a sync (sync now, adding Calendars, "Send" on a
/// paused one), so that its Syncing shows at once, or FreeCal did (polls and
/// the other triggers), so that it shows only once it has run for a while
/// (spec: "Overall status"). The user ranks above FreeCal, so that the
/// stronger of two is their `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartedBy {
    FreeCal,
    User,
}

/// The Sync Status of one server Account or Calendar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SyncStatus {
    /// A sync runs. `by_user` says that the user started it, so that the
    /// window shows it at once.
    #[serde(rename_all = "camelCase")]
    Syncing {
        by_user: bool,
    },
    Synced,
    /// Its server can't be reached at the network level. Only an Account
    /// is Offline: its Calendars keep their own Sync Status meanwhile.
    Offline,
    /// The Mass-Change Guard holds back what an Outgoing Sync would send,
    /// `changes`, until the user chooses "Send" or undoes enough of it. Only a
    /// Calendar is Paused. While it syncs, its last sync says so still.
    Paused {
        changes: ChangesToServer,
    },
    /// A problem stopped it from syncing; `error` says which, for the
    /// frontend to put into words.
    SyncError {
        error: ErrorCode,
    },
}

/// How a sync ended. The Local Store keeps it as its JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SyncOutcome {
    Synced,
    Offline,
    /// The Mass-Change Guard held back `changes`, and the Incoming Sync ran.
    Paused {
        changes: ChangesToServer,
    },
    /// A problem stopped it, `error`. Of a Calendar, `held_back` is what the
    /// Mass-Change Guard holds back beside that, so that the user can still
    /// choose "Send"; none of an Account, or where the server takes no writes.
    #[serde(rename_all = "camelCase")]
    SyncError {
        error: ErrorCode,
        held_back: Option<ChangesToServer>,
    },
}

impl From<SyncOutcome> for SyncStatus {
    fn from(outcome: SyncOutcome) -> Self {
        match outcome {
            SyncOutcome::Synced => SyncStatus::Synced,
            SyncOutcome::Offline => SyncStatus::Offline,
            SyncOutcome::Paused { changes } => SyncStatus::Paused { changes },
            SyncOutcome::SyncError { error, .. } => SyncStatus::SyncError { error },
        }
    }
}

impl SyncOutcome {
    /// The Sync Outcome as the Local Store keeps it, as JSON.
    pub(crate) fn stored(&self) -> String {
        serde_json::to_string(self).expect("a Sync Outcome always serializes")
    }

    /// Reads a stored Sync Outcome, untrusted: none when it can't be read,
    /// and a Sync Error's text made plain again (see [`ErrorCode::checked`]).
    pub(crate) fn from_stored(json: &str) -> Option<Self> {
        match serde_json::from_str(json).ok()? {
            SyncOutcome::SyncError { error, held_back } => Some(SyncOutcome::SyncError {
                error: error.checked()?,
                held_back,
            }),
            outcome => Some(outcome),
        }
    }

    /// How a sync that failed with `error` ended: Offline when its server
    /// couldn't be reached at the network level, a Sync Error otherwise, beside
    /// which the Mass-Change Guard holds back `held_back`.
    fn of_failure(error: &CoreError, held_back: Option<ChangesToServer>) -> Self {
        match error {
            CoreError::ServerUnreachable { .. } => SyncOutcome::Offline,
            error => SyncOutcome::SyncError {
                error: error.code(),
                held_back,
            },
        }
    }

    /// (new term, code only) What the Mass-Change Guard holds back of the
    /// Calendar whose sync ended so, or none.
    fn held_back(&self) -> Option<ChangesToServer> {
        match self {
            SyncOutcome::Paused { changes } => Some(*changes),
            SyncOutcome::SyncError { held_back, .. } => *held_back,
            SyncOutcome::Synced | SyncOutcome::Offline => None,
        }
    }
}

/// How the last sync of a server Account or Calendar ended, and when its
/// last successful one finished (new term: Sync Record). The Local Store
/// keeps it, so that a relaunch shows it until the next sync.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SyncRecord {
    pub last: Option<(DateTime<FixedOffset>, SyncOutcome)>,
    pub last_synced: Option<DateTime<FixedOffset>>,
}

impl SyncRecord {
    /// What the Mass-Change Guard holds back, as the last sync found, or none.
    fn held_back(&self) -> Option<ChangesToServer> {
        (self.last.as_ref()).and_then(|(_, outcome)| outcome.held_back())
    }
}

/// The last sync of an Account or Calendar that finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FinishedSync {
    /// When it finished: an instant, in RFC 3339 UTC, as the overall
    /// status's last sync.
    #[cfg_attr(test, ts(type = "string"))]
    pub at: DateTime<Utc>,
    pub outcome: SyncOutcome,
}

/// What "Sync status changed" says about one server Account or Calendar
/// (new term: Sync Status Report).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusReport {
    pub status: SyncStatus,
    /// None until a sync of it has finished.
    pub last_sync: Option<FinishedSync>,
    /// Its Unsent Changes; an Account's are those of all its Calendars.
    pub unsent_changes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AccountSyncStatus {
    pub account_id: AccountId,
    pub report: SyncStatusReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CalendarSyncStatus {
    pub calendar_id: CalendarId,
    pub report: SyncStatusReport,
    /// (new term, code only) Whether a sync of it has succeeded, whatever its
    /// Sync Status: until then, its next sync is its First Sync. Read from its
    /// Sync Record, as `CalendarToSync::has_synced` is, so that it holds after
    /// a relaunch too.
    pub has_synced: bool,
}

/// The most important state of all server Accounts and Calendars, as the
/// status indicator and the tray show it (spec: "Overall status").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OverallState {
    /// An Event is in Conflict. Conflicts come with ticket 190.
    Conflict,
    /// An Account or Calendar has a Sync Error.
    SyncError,
    /// The Mass-Change Guard pauses a Calendar.
    Paused,
    /// There is a server Account, and every server Account is Offline.
    Offline,
    /// A sync runs; `by_user` when the user started one of those running.
    #[serde(rename_all = "camelCase")]
    Syncing { by_user: bool },
    /// Online and synced, also with no server Account at all.
    Synced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OverallStatus {
    pub state: OverallState,
    /// The oldest of the server Accounts' and Calendars' last successful
    /// syncs: all of them are synced at least up to then. None while one
    /// of them hasn't synced since FreeCal started. An instant, in RFC 3339
    /// UTC, not a wall time, so that the time since it doesn't jump across
    /// a DST change.
    #[cfg_attr(test, ts(type = "string | null"))]
    pub last_sync: Option<DateTime<Utc>>,
}

/// The Sync Status of every server Account and Calendar, with the overall
/// status, as the window reads them on starting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SyncStatuses {
    pub overall: OverallStatus,
    pub accounts: Vec<AccountSyncStatus>,
    pub calendars: Vec<CalendarSyncStatus>,
}

/// Whether a failure is about the whole Account, rather than the Calendar
/// whose sync it stopped: being offline, a TLS failure, a server
/// address FreeCal doesn't connect to, or a login the server or the keyring
/// doesn't give (spec: Account-level states). Every
/// other failure is the Calendar's.
pub(crate) fn about_account(error: &CoreError) -> bool {
    matches!(
        error,
        CoreError::ServerUnreachable { .. }
            | CoreError::SecureConnectionFailed(_)
            | CoreError::WrongCredentials
            | CoreError::KeyringUnavailable(_)
            | CoreError::PasswordNotInKeyring
            | CoreError::InvalidServerUrl
            | CoreError::ServerUrlWithLogin
    )
}

/// The running syncs of one server Account or Calendar: how many run, and
/// whether the user started one of them.
#[derive(Debug, Clone, Copy, Default)]
struct Running {
    syncs: u32,
    by_user: bool,
}

/// Every Running Sync: all the sync state that lives in memory. Only
/// [`SyncStatusKeeper`] locks it.
#[derive(Debug, Default)]
pub(crate) struct RunningSyncs(Mutex<RunningSyncCounts>);

/// The running syncs by the server Account or Calendar they sync. One with
/// no entry runs no sync.
#[derive(Debug, Default)]
struct RunningSyncCounts {
    accounts: HashMap<AccountId, Running>,
    calendars: HashMap<CalendarId, Running>,
}

/// What a Running Sync syncs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Syncing {
    Account(AccountId),
    Calendar(CalendarId),
}

impl RunningSyncCounts {
    fn of(&mut self, syncing: Syncing) -> &mut Running {
        match syncing {
            Syncing::Account(id) => self.accounts.entry(id).or_default(),
            Syncing::Calendar(id) => self.calendars.entry(id).or_default(),
        }
    }

    fn start(&mut self, syncing: Syncing, started_by: StartedBy) {
        let running = self.of(syncing);
        running.syncs += 1;
        running.by_user |= started_by == StartedBy::User;
    }

    /// Ends one of the running syncs of `syncing`, and forgets it once none
    /// runs.
    fn end(&mut self, syncing: Syncing) {
        let running = self.of(syncing);
        running.syncs = running.syncs.saturating_sub(1);
        if running.syncs == 0 {
            match syncing {
                Syncing::Account(id) => self.accounts.remove(&id),
                Syncing::Calendar(id) => self.calendars.remove(&id),
            };
        }
    }

    fn account(&self, id: AccountId) -> Running {
        self.accounts.get(&id).copied().unwrap_or_default()
    }

    fn calendar(&self, id: CalendarId) -> Running {
        self.calendars.get(&id).copied().unwrap_or_default()
    }
}

/// One server Account's or Calendar's sync state, without its Unsent
/// Changes: its running syncs and its Sync Record.
struct SyncState<'a> {
    running: Running,
    record: &'a SyncRecord,
}

impl SyncState<'_> {
    /// Whether it is Offline, or still taken as Offline while FreeCal
    /// tries it again by itself, so that the overall status doesn't flicker
    /// to Syncing on each try.
    fn offline(&self) -> bool {
        let last_offline = matches!(self.record.last, Some((_, SyncOutcome::Offline)));
        last_offline && (self.running.syncs == 0 || !self.running.by_user)
    }

    /// Whether it is Paused, or still taken as Paused while FreeCal syncs it by
    /// itself, as [`Self::offline`] does.
    fn paused(&self) -> bool {
        self.record.held_back().is_some() && (self.running.syncs == 0 || !self.running.by_user)
    }

    fn status(&self) -> SyncStatus {
        if self.running.syncs > 0 {
            return SyncStatus::Syncing {
                by_user: self.running.by_user,
            };
        }
        self.record
            .last
            .as_ref()
            .map_or(SyncStatus::Synced, |(_, outcome)| outcome.clone().into())
    }

    fn report(&self, unsent_changes: u32) -> SyncStatusReport {
        SyncStatusReport {
            status: self.status(),
            last_sync: self.record.last.as_ref().map(|(at, outcome)| FinishedSync {
                at: at.with_timezone(&Utc),
                outcome: outcome.clone(),
            }),
            unsent_changes,
        }
    }
}

/// The Sync Status module (new term: Sync Status Keeper): the only code
/// that touches the Running Syncs, writes a Sync Record or sends "Sync
/// status changed". The core makes one on demand. It takes the Store lock
/// and then its own, always in that order, and sends Signals only once
/// both are released, so that a subscriber can read straight away.
#[derive(Clone, Copy)]
pub(crate) struct SyncStatusKeeper<'a> {
    pub store: &'a Mutex<Store>,
    pub running: &'a RunningSyncs,
    pub clock: &'a dyn Clock,
    pub signals: &'a dyn SignalSink,
}

impl<'a> SyncStatusKeeper<'a> {
    /// Locks the Local Store, then the Running Syncs.
    fn lock(&self) -> (MutexGuard<'a, Store>, MutexGuard<'a, RunningSyncCounts>) {
        let store = self.store.lock().unwrap();
        (store, self.running.0.lock().unwrap())
    }

    /// Starts a sync of the server Account `id`, started by `started_by`,
    /// and sends its Sync Status.
    pub fn start_account(&self, id: AccountId, started_by: StartedBy) -> RunningSync<'a> {
        self.lock().1.start(Syncing::Account(id), started_by);
        self.send(&[id], &[]);
        self.running_sync(Syncing::Account(id))
    }

    /// Starts a sync of the server Calendar `id`, started by `started_by`,
    /// and sends its Sync Status. Where one of it runs already, this one counts
    /// as running too while it waits for that (see
    /// [`SyncActivities`](crate::sync::SyncActivities)).
    pub fn start_calendar(&self, id: CalendarId, started_by: StartedBy) -> RunningSync<'a> {
        self.lock().1.start(Syncing::Calendar(id), started_by);
        self.send(&[], &[id]);
        self.running_sync(Syncing::Calendar(id))
    }

    /// (new term, code only) Sends the Sync Status of the server Calendars
    /// `ids`, just added.
    pub fn calendars_added(&self, ids: &[CalendarId]) {
        self.send(&[], ids);
    }

    fn running_sync(&self, syncing: Syncing) -> RunningSync<'a> {
        RunningSync {
            keeper: *self,
            syncing,
            ended: false,
        }
    }

    /// Makes every server Account that runs no sync Offline, as if its sync
    /// had just found the network gone, keeps its Sync Record and sends its
    /// Sync Status.
    pub fn mark_offline_without_trying(&self) {
        let marked = (|| {
            let (store, running) = self.lock();
            let now = self.clock.now();
            let marked: Vec<AccountId> = store
                .account_sync_records()?
                .into_iter()
                .map(|(id, _)| id)
                .filter(|id| running.account(*id).syncs == 0)
                .collect();
            store.write(|database_transaction| {
                marked.iter().try_for_each(|id| {
                    database_transaction.finish_account_sync(*id, now, &SyncOutcome::Offline)
                })
            })?;
            Ok::<_, CoreError>(marked)
        })();
        match marked {
            Ok(marked) => self.send(&marked, &[]),
            Err(error) => log::warn!("Couldn't mark the Accounts Offline: {error}"),
        }
    }

    /// Sends the Sync Status of those of `calendars` that are a server
    /// Account's, and of their Accounts, after a local change, as their
    /// Unsent Changes may have changed. Returns those Calendars whose
    /// Account isn't Offline, with their Accounts, to send the change at
    /// once; none should the Local Store fail.
    pub fn after_local_change(&self, calendars: &[CalendarId]) -> Vec<(AccountId, CalendarId)> {
        let Some(current) = self.read_to_send() else {
            return Vec::new();
        };
        let changed: Vec<&ServerCalendarState> = current
            .calendars
            .iter()
            .map(|(calendar, _)| calendar)
            .filter(|calendar| calendars.contains(&calendar.calendar_id))
            .collect();
        let accounts: Vec<AccountId> = changed.iter().map(|calendar| calendar.account_id).collect();
        self.send_signals(current.signals(&accounts, calendars));
        let offline: Vec<AccountId> = current
            .account_states()
            .filter(|(_, state)| state.offline())
            .map(|(id, _)| id)
            .collect();
        changed
            .into_iter()
            .filter(|calendar| !offline.contains(&calendar.account_id))
            .map(|calendar| (calendar.account_id, calendar.calendar_id))
            .collect()
    }

    /// (new term, code only) The Account of the server Calendar `id`, which the
    /// Mass-Change Guard pauses, as its last sync found, also where that sync
    /// then failed; fails for any other Calendar.
    pub fn account_of_paused(&self, id: CalendarId) -> Result<AccountId> {
        let states = self.store.lock().unwrap().server_calendar_states()?;
        (states.into_iter())
            .find(|calendar| calendar.calendar_id == id && calendar.record.held_back().is_some())
            .map(|calendar| calendar.account_id)
            .ok_or(CoreError::CalendarNotPaused)
    }

    /// (new term, code only) What the Mass-Change Guard holds back of the
    /// Calendar `id`, as its last sync found; none where it isn't paused.
    pub fn held_back_in(&self, id: CalendarId) -> Result<Option<ChangesToServer>> {
        let states = self.store.lock().unwrap().server_calendar_states()?;
        Ok((states.iter())
            .find(|calendar| calendar.calendar_id == id)
            .and_then(|calendar| calendar.record.held_back()))
    }

    /// The Sync Status of every server Account and Calendar, with the
    /// overall status.
    pub fn sync_statuses(&self) -> Result<SyncStatuses> {
        self.read().map(|current| current.sync_statuses())
    }

    /// The Sync Records and Server Calendar States, read together with the
    /// Running Syncs.
    fn read(&self) -> Result<Current> {
        let (store, running) = self.lock();
        Ok(Current {
            accounts: store
                .account_sync_records()?
                .into_iter()
                .map(|(id, record)| (id, running.account(id), record))
                .collect(),
            calendars: store
                .server_calendar_states()?
                .into_iter()
                .map(|calendar| {
                    let calendar_running = running.calendar(calendar.calendar_id);
                    (calendar, calendar_running)
                })
                .collect(),
        })
    }

    /// [`Self::read`] for sending Signals: should the Local Store fail, logs
    /// why and gives none.
    fn read_to_send(&self) -> Option<Current> {
        self.read()
            .inspect_err(|error| log::warn!("Couldn't read the Sync Status to send: {error}"))
            .ok()
    }

    /// Sends "Sync status changed" for the server Accounts `accounts` and
    /// Calendars `calendars` as they are now. Those not in the Local Store,
    /// as the Local Account's and those removed meanwhile, are left out.
    /// Should the Local Store fail, none is sent; the next one says it all
    /// again.
    fn send(&self, accounts: &[AccountId], calendars: &[CalendarId]) {
        if let Some(current) = self.read_to_send() {
            self.send_signals(current.signals(accounts, calendars));
        }
    }

    /// Sends "Sync status changed" for what a Running Sync syncs.
    fn send_about(&self, syncing: Syncing) {
        match syncing {
            Syncing::Account(id) => self.send(&[id], &[]),
            Syncing::Calendar(id) => self.send(&[], &[id]),
        }
    }

    fn send_signals(&self, signals: Vec<Signal>) {
        signals
            .into_iter()
            .for_each(|signal| self.signals.send(signal));
    }
}

/// The server Accounts and Calendars with their Sync Records and running
/// syncs, as read together.
struct Current {
    accounts: Vec<(AccountId, Running, SyncRecord)>,
    calendars: Vec<(ServerCalendarState, Running)>,
}

impl Current {
    fn account_states(&self) -> impl Iterator<Item = (AccountId, SyncState<'_>)> {
        self.accounts.iter().map(|(id, running, record)| {
            (
                *id,
                SyncState {
                    running: *running,
                    record,
                },
            )
        })
    }

    fn calendar_states(&self) -> impl Iterator<Item = (&ServerCalendarState, SyncState<'_>)> {
        self.calendars.iter().map(|(calendar, running)| {
            (
                calendar,
                SyncState {
                    running: *running,
                    record: &calendar.record,
                },
            )
        })
    }

    fn account_status(&self, id: AccountId, state: &SyncState) -> AccountSyncStatus {
        let unsent_changes = self
            .calendars
            .iter()
            .filter(|(calendar, _)| calendar.account_id == id)
            .map(|(calendar, _)| calendar.unsent_changes)
            .sum();
        AccountSyncStatus {
            account_id: id,
            report: state.report(unsent_changes),
        }
    }

    fn calendar_status(calendar: &ServerCalendarState, state: &SyncState) -> CalendarSyncStatus {
        CalendarSyncStatus {
            calendar_id: calendar.calendar_id,
            report: state.report(calendar.unsent_changes),
            has_synced: calendar.record.last_synced.is_some(),
        }
    }

    /// "Sync status changed" for those of `accounts` and `calendars` read:
    /// the Calendars' first, each in the order they were added.
    fn signals(&self, accounts: &[AccountId], calendars: &[CalendarId]) -> Vec<Signal> {
        let calendar_signals = self
            .calendar_states()
            .filter(|(calendar, _)| calendars.contains(&calendar.calendar_id))
            .map(|(calendar, state)| {
                Signal::CalendarSyncStatusChanged(Self::calendar_status(calendar, &state))
            });
        let account_signals = self
            .account_states()
            .filter(|(id, _)| accounts.contains(id))
            .map(|(id, state)| Signal::AccountSyncStatusChanged(self.account_status(id, &state)));
        calendar_signals.chain(account_signals).collect()
    }

    fn sync_statuses(&self) -> SyncStatuses {
        SyncStatuses {
            overall: self.overall(),
            accounts: self
                .account_states()
                .map(|(id, state)| self.account_status(id, &state))
                .collect(),
            calendars: self
                .calendar_states()
                .map(|(calendar, state)| Self::calendar_status(calendar, &state))
                .collect(),
        }
    }

    /// The overall status of every server Account and Calendar.
    fn overall(&self) -> OverallStatus {
        let account_states: Vec<SyncState> =
            self.account_states().map(|(_, state)| state).collect();
        let all_states = || {
            self.account_states()
                .map(|(_, state)| state)
                .chain(self.calendar_states().map(|(_, state)| state))
        };
        let statuses: Vec<SyncStatus> = all_states().map(|state| state.status()).collect();
        let syncing_by = |by_user: bool| {
            statuses.iter().any(|status| matches!(status, SyncStatus::Syncing { by_user: user } if *user == by_user))
        };
        let state = if statuses
            .iter()
            .any(|status| matches!(status, SyncStatus::SyncError { .. }))
        {
            OverallState::SyncError
        } else if all_states().any(|state| state.paused()) {
            OverallState::Paused
        } else if !account_states.is_empty() && account_states.iter().all(SyncState::offline) {
            OverallState::Offline
        } else if syncing_by(true) {
            OverallState::Syncing { by_user: true }
        } else if syncing_by(false) {
            OverallState::Syncing { by_user: false }
        } else {
            OverallState::Synced
        };
        let last_sync = all_states()
            .map(|state| state.record.last_synced)
            .collect::<Option<Vec<_>>>()
            .and_then(|times| times.into_iter().min())
            .map(|at| at.with_timezone(&Utc));
        OverallStatus { state, last_sync }
    }
}

/// A Running Sync: one sync of a server Account or Calendar while it runs,
/// which says Syncing from its start. [`RunningSync::end`] gives its Sync
/// Status how it ended; dropped without that, it ends as before the sync.
#[must_use = "a Running Sync dropped at once ends as before the sync"]
pub(crate) struct RunningSync<'a> {
    keeper: SyncStatusKeeper<'a>,
    syncing: Syncing,
    ended: bool,
}

impl RunningSync<'_> {
    /// Ends the sync with its `result`, what the Mass-Change Guard held back of
    /// a Calendar or none, keeps the Sync Record and sends the new Sync Status.
    /// Returns whether what it synced is still there.
    ///
    /// A failure ends it with a Sync Error, or Offline when its server
    /// couldn't be reached at the network level, and is returned. For a
    /// Calendar, a failure about the whole Account (see [`about_account`])
    /// leaves its Sync Status as before the sync, and is returned for the
    /// Account's; any other keeps what the Mass-Change Guard holds back then,
    /// counted anew. A "Send" refused as the Calendar isn't paused leaves its
    /// Sync Status too and is returned. Its removal meanwhile is no failure and
    /// gives false.
    /// Failing to keep the Sync Record of a sync that succeeded is
    /// returned. One removed meanwhile keeps nothing and sends nothing.
    pub fn end(mut self, result: Result<Option<ChangesToServer>>) -> Result<bool> {
        self.ended = true;
        let syncing = self.syncing;
        let (outcome, result) = match (syncing, result) {
            (Syncing::Calendar(id), Err(CoreError::CalendarNotFound(removed))) if removed == id => {
                (None, Ok(false))
            }
            (Syncing::Calendar(_), Err(error))
                if about_account(&error) || matches!(error, CoreError::CalendarNotPaused) =>
            {
                (None, Err(error))
            }
            (Syncing::Calendar(id), Err(error)) => match self.still_held_back(id, &error) {
                Ok(held_back) => (Some(SyncOutcome::of_failure(&error, held_back)), Err(error)),
                Err(error) => (Some(SyncOutcome::of_failure(&error, None)), Err(error)),
            },
            (Syncing::Account(_), Err(error)) => {
                (Some(SyncOutcome::of_failure(&error, None)), Err(error))
            }
            (_, Ok(None)) => (Some(SyncOutcome::Synced), Ok(true)),
            (_, Ok(Some(changes))) => (Some(SyncOutcome::Paused { changes }), Ok(true)),
        };
        let kept = self.finish(outcome);
        self.keeper.send_about(syncing);
        result.and_then(|there| kept.map(|()| there))
    }

    /// (new term, code only) What the Mass-Change Guard holds back of the
    /// Calendar `id` after its sync failed with `error`; none where the server
    /// takes no writes, as the user's "Send" couldn't send it, or where the
    /// Calendar was removed meanwhile.
    fn still_held_back(
        &self,
        id: CalendarId,
        error: &CoreError,
    ) -> Result<Option<ChangesToServer>> {
        let store = self.keeper.store.lock().unwrap();
        let server_read_only = match store.read_only(id) {
            Ok(read_only) => read_only.server_read_only(),
            Err(CoreError::CalendarNotFound(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        if server_read_only || matches!(error, CoreError::WritesRefused) {
            return Ok(None);
        }
        mass_change_guard::check(&store, id, None)
    }

    /// Ends one of the running syncs, with `outcome`, or as before the sync
    /// with none, and keeps the Sync Record, in one hold of the locks.
    fn finish(&self, outcome: Option<SyncOutcome>) -> Result<()> {
        let (store, mut running) = self.keeper.lock();
        running.end(self.syncing);
        let Some(outcome) = outcome else {
            return Ok(());
        };
        let now = self.keeper.clock.now();
        store.write(|database_transaction| match self.syncing {
            Syncing::Account(id) => database_transaction.finish_account_sync(id, now, &outcome),
            Syncing::Calendar(id) => database_transaction.finish_calendar_sync(id, now, &outcome),
        })
    }
}

impl Drop for RunningSync<'_> {
    /// Ends as before the sync, as for a Calendar a sync didn't reach.
    fn drop(&mut self) {
        // The locks may be poisoned while a panic unwinds.
        if self.ended || std::thread::panicking() {
            return;
        }
        if let Err(error) = self.finish(None) {
            log::warn!("Couldn't end a sync: {error}");
        }
        self.keeper.send_about(self.syncing);
    }
}
