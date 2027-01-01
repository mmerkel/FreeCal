//! Test harness for the core application interface: a real SQLite Local Store
//! in a temporary directory, a controllable clock, a recording Signal
//! subscriber, a recording keyring and a real Radicale server.

#![allow(dead_code)]

pub mod captured_log;
pub mod radicale;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use chrono_tz::Tz;
use freecal_core::{
    AccountId, AccountSyncStatus, CalDavLogin, Calendar, CalendarId, CalendarSyncStatus, Clock,
    Colour, Core, CoreError, ErrorCode, EventDraft, EventEntryId, ExistingEvents, Frequency,
    ImportFile, ImportOutcome, Keyring, KeyringError, Occurrence, OccurrenceDetails,
    OccurrenceIdentity, OccurrenceReference, RecurrenceId, Repeat, RepeatEnd, Scope, ScopeChoice,
    ShownTimes, Signal, SignalSink, SnapshotId, StartedBy, SyncStatus, WiderChoice,
};
use freecal_core::{BlockedReason, UndoReply, Undone};
use tempfile::TempDir;

use radicale::{NewCalendar, Radicale, RewritingProxy, User};

/// Runs the Store Check on its Local Store when dropped, failing the test
/// on a violation (ADR 0023, "Where the invariants are recorded").
pub struct Harness {
    data_dir: TempDir,
    /// Whether the Store Check runs on drop: once the core opened the
    /// Local Store, so that it has this build's schema, and not after
    /// [`Harness::damage_local_store_file`].
    store_check_on_drop: AtomicBool,
    /// The invariant the test broke on purpose with
    /// [`Harness::break_local_store`], which the Store Check on drop is to
    /// find broken, and no other.
    broken: Mutex<Option<&'static str>>,
    pub clock: Arc<TestClock>,
    pub signals: Arc<RecordingSignals>,
    pub keyring: Arc<RecordingKeyring>,
}

impl Harness {
    pub fn new() -> Self {
        Self {
            data_dir: TempDir::new().expect("create temporary data directory"),
            store_check_on_drop: AtomicBool::new(false),
            broken: Mutex::new(None),
            clock: Arc::new(TestClock::at("2026-10-03T12:00:00+02:00")),
            signals: Arc::new(RecordingSignals::default()),
            keyring: Arc::new(RecordingKeyring::default()),
        }
    }

    /// Opens the core on this harness's data directory, like launching FreeCal.
    /// Opening again on the same harness is a relaunch on the same Local Store.
    pub fn open(&self) -> Core {
        self.try_open().expect("open core")
    }

    /// Writes over the Local Store's file with bytes that aren't SQLite's,
    /// as a damaged disk might.
    pub fn damage_local_store_file(&self) {
        self.store_check_on_drop.store(false, Ordering::Relaxed);
        std::fs::write(
            self.data_dir.path().join("freecal.sqlite3"),
            [0x5a_u8; 4096],
        )
        .expect("write over the Local Store's file");
    }

    /// Like [`Harness::open`], for tests where launching is expected to fail.
    pub fn try_open(&self) -> Result<Core, CoreError> {
        let core = Core::open(
            self.data_dir.path(),
            self.clock.clone(),
            self.signals.clone(),
            self.keyring.clone(),
        )?;
        self.store_check_on_drop.store(true, Ordering::Relaxed);
        Ok(core)
    }

    /// Like [`Harness::open`], on a Local Store without the Calendars a new
    /// one starts with, and with no Signals recorded yet.
    pub fn open_without_starting_calendars(&self) -> Core {
        let core = self.open();
        for calendar in core.list_calendars().expect("list calendars") {
            core.delete_calendar(calendar.id).expect("delete calendar");
        }
        self.signals.clear();
        core
    }

    /// Arranges the Local Store's state before a launch by running `sql`
    /// directly on its file. Only for putting the file into a state the
    /// interface can't produce; tests verify through the interface, never here.
    /// It runs past the triggers on `entry_version`, `entry_version_span`,
    /// `event_entry` and `snapshot`, which refuse a change to an Entry
    /// Version's content, a second current Exception, a change to a Version
    /// Span but its ending, or a change to an Event Entry or a Snapshot, as a
    /// Local Store written by something else, or damaged, would be. A trigger
    /// `stop` is a test's own, which `sql` may create and drop.
    #[allow(
        clippy::disallowed_methods,
        reason = "test code may read the Local Store directly"
    )]
    pub fn arrange_local_store(&self, sql: &str) {
        let path = self.data_dir.path().join("freecal.sqlite3");
        let conn = rusqlite::Connection::open(path).expect("open the Local Store");
        let triggers: Vec<(String, String)> = conn
            .prepare(
                "SELECT name, sql FROM sqlite_master \
                 WHERE type = 'trigger' AND tbl_name IN ('entry_version', 'entry_version_span', 'event_entry', 'snapshot') \
                 AND name != 'stop'",
            )
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect()
            })
            .expect("read the triggers");
        let drop: String = triggers
            .iter()
            .map(|(name, _)| format!("DROP TRIGGER {name};"))
            .collect();
        let create: String = triggers.iter().map(|(_, sql)| format!("{sql};")).collect();
        conn.execute_batch(&format!("BEGIN; {drop} {sql}\n; {create} COMMIT;"))
            .expect("arrange the Local Store");
    }

    /// An SQL condition on `entry_version` that picks the current Entry
    /// Version of the Event `id` names, by its ID, for
    /// arranging the Local Store.
    pub fn current_entry_version(&self, id: EventEntryId) -> String {
        format!("id = {}", self.current_entry_version_id(id))
    }

    /// The row ID of the current Entry Version of the Event `id` names.
    pub fn current_entry_version_id(&self, id: EventEntryId) -> i64 {
        let version: Vec<i64> = self.read_local_store(&format!(
            "SELECT id FROM current_entry_version WHERE event_entry = {}",
            number(id)
        ));
        *version.first().expect("the Event's current Entry Version")
    }

    /// An SQL condition on `derived_utc_instants` that picks the row of the
    /// Event `id` names, by its Event Entry's ID, for
    /// arranging the Local Store.
    pub fn derived_utc_instants(&self, id: EventEntryId) -> String {
        format!("event_entry = {}", number(id))
    }

    /// An SQL condition on `event_entry` that picks the Event Entry
    /// `id` names, by its ID, which holds its Calendar and
    /// UID, for arranging the Local Store.
    pub fn event_entry(&self, id: EventEntryId) -> String {
        format!("id = {}", number(id))
    }

    /// The recurrence ID the Local Store keeps for the current Event `id`
    /// names; none for an Event that isn't an Exception. The core interface
    /// doesn't show it, so it is read from the Local Store.
    pub fn stored_recurrence_id(&self, id: EventEntryId) -> Option<RecurrenceId> {
        let found: Vec<String> = self.read_local_store(&format!(
            "SELECT COALESCE(recurrence_id, '') FROM current_entry_version WHERE event_entry = {}",
            number(id)
        ));
        let stored = found.first().expect("the Event's current Entry Version");
        (!stored.is_empty()).then(|| recurrence_id(stored))
    }

    /// What the Local Store keeps of the Corresponding Server Object of the
    /// Event `id` names. The core interface doesn't show it, so it is read
    /// from the Local Store.
    pub fn held_object(&self, id: EventEntryId) -> Option<HeldObject> {
        let column = |column: &str| {
            self.read_local_store::<Option<String>>(&format!(
                "SELECT object.{column} FROM caldav_server_object AS object \
                 JOIN event_entry AS entry USING (calendar_id, uid) WHERE entry.id = {}",
                number(id)
            ))
            .pop()
        };
        Some(HeldObject {
            href: column("href")?.expect("an href"),
            etag: column("etag")?,
        })
    }

    /// The recurrence ID of `occurrence`: its Occurrence Identity's, or else the
    /// one its Event stores, an Exception's.
    pub fn recurrence_id_of(&self, occurrence: &Occurrence) -> Option<RecurrenceId> {
        (occurrence.reference.identity.recurrence_id.clone())
            .or_else(|| self.stored_recurrence_id(occurrence.reference.identity.event))
    }

    /// The first column of what the query `sql` reads from the Local Store,
    /// for tests of how it keeps what the core interface doesn't show, such
    /// as the Entry Versions' rows.
    #[allow(
        clippy::disallowed_methods,
        reason = "test code may read the Local Store directly"
    )]
    pub fn read_local_store<T: rusqlite::types::FromSql>(&self, sql: &str) -> Vec<T> {
        let path = self.data_dir.path().join("freecal.sqlite3");
        let conn = rusqlite::Connection::open(path).unwrap();
        let mut stmt = conn.prepare(sql).unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Like [`Harness::arrange_local_store`], for a state that breaks the
    /// Store Check's `invariant` on purpose: on drop, the Store Check is to
    /// find that invariant broken, and no other.
    pub fn break_local_store(&self, invariant: &'static str, sql: &str) {
        self.arrange_local_store(sql);
        *self.broken.lock().unwrap() = Some(invariant);
    }

    /// Like [`Harness::arrange_local_store`], for SQL the Local Store is
    /// expected to refuse.
    pub fn try_arrange_local_store(&self, sql: &str) -> rusqlite::Result<()> {
        let path = self.data_dir.path().join("freecal.sqlite3");
        rusqlite::Connection::open(path).and_then(|conn| conn.execute_batch(sql))
    }
}

/// Where a Server Object is on the server, and the version of it FreeCal
/// has read or sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldObject {
    pub href: String,
    pub etag: Option<String>,
}

impl Drop for Harness {
    /// Runs the Store Check on the Local Store the test left, if the core
    /// opened one, and fails the test on a violation but of the invariant
    /// it broke on purpose, or if that one isn't found; a test failing
    /// already fails for its own reason.
    fn drop(&mut self) {
        if std::thread::panicking() || !self.store_check_on_drop.load(Ordering::Relaxed) {
            return;
        }
        let broken = *self.broken.get_mut().unwrap();
        let (found_broken, violations): (Vec<_>, Vec<_>) =
            freecal_core::check_local_store(self.data_dir.path())
                .expect("run the Store Check")
                .into_iter()
                .partition(|violation| Some(violation.invariant) == broken);
        assert!(
            violations.is_empty(),
            "the Store Check found violations: {violations:#?}"
        );
        assert!(
            broken.is_none() || !found_broken.is_empty(),
            "the Store Check didn't find {broken:?} broken"
        );
    }
}

impl Harness {
    /// Whether any file in the data directory holds `bytes`, as written to
    /// disk so far.
    pub fn data_dir_contains(&self, bytes: &[u8]) -> bool {
        std::fs::read_dir(self.data_dir.path())
            .unwrap()
            .map(|entry| std::fs::read(entry.unwrap().path()).unwrap())
            .any(|file| file.windows(bytes.len()).any(|window| window == bytes))
    }
}

/// A clock that stands still where a test puts it, in a system time zone the
/// test chooses (Europe/Berlin unless it chooses one).
pub struct TestClock {
    now: Mutex<DateTime<Utc>>,
    zone: Mutex<Tz>,
}

impl TestClock {
    pub fn at(rfc3339: &str) -> Self {
        Self {
            now: Mutex::new(parse(rfc3339).with_timezone(&Utc)),
            zone: Mutex::new(Tz::Europe__Berlin),
        }
    }

    pub fn set(&self, rfc3339: &str) {
        *self.now.lock().unwrap() = parse(rfc3339).with_timezone(&Utc);
    }

    /// Changes the system time zone, as when travelling.
    pub fn set_time_zone(&self, name: &str) {
        *self.zone.lock().unwrap() = name.parse().expect("a known time zone");
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<FixedOffset> {
        let zone = *self.zone.lock().unwrap();
        self.now.lock().unwrap().with_timezone(&zone).fixed_offset()
    }

    fn time_zone(&self) -> Tz {
        *self.zone.lock().unwrap()
    }
}

fn parse(rfc3339: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(rfc3339).expect("valid RFC 3339 time")
}

/// What a test does with each Signal as it is sent.
type Reaction = Arc<dyn Fn(&Signal) + Send + Sync>;

#[derive(Default)]
pub struct RecordingSignals {
    received: Mutex<Vec<Signal>>,
    on_receive: Mutex<Option<Reaction>>,
}

impl RecordingSignals {
    /// Calls `react` with each Signal from now on, as a subscriber that
    /// reads the core on a Signal would.
    pub fn on_receive(&self, react: impl Fn(&Signal) + Send + Sync + 'static) {
        *self.on_receive.lock().unwrap() = Some(Arc::new(react));
    }

    pub fn received(&self) -> Vec<Signal> {
        self.received.lock().unwrap().clone()
    }

    /// The Signals received but "Sync status changed", for tests about the
    /// others.
    pub fn received_but_sync_status(&self) -> Vec<Signal> {
        self.received()
            .into_iter()
            .filter(|signal| {
                !matches!(
                    signal,
                    Signal::AccountSyncStatusChanged(_) | Signal::CalendarSyncStatusChanged(_)
                )
            })
            .collect()
    }

    pub fn clear(&self) {
        self.received.lock().unwrap().clear();
    }
}

impl SignalSink for RecordingSignals {
    fn send(&self, signal: Signal) {
        self.received.lock().unwrap().push(signal.clone());
        // Unlocked while it reacts, which may send Signals of its own.
        let react = self.on_receive.lock().unwrap().clone();
        if let Some(react) = react {
            react(&signal);
        }
    }
}

/// A keyring that keeps secrets in memory, or fails like a system without a
/// working keyring once broken.
#[derive(Default)]
pub struct RecordingKeyring {
    secrets: Mutex<BTreeMap<String, String>>,
    broken: AtomicBool,
}

impl RecordingKeyring {
    /// The secrets it holds, in the order of their keys.
    pub fn secrets(&self) -> Vec<String> {
        self.secrets.lock().unwrap().values().cloned().collect()
    }

    /// Deletes every secret, as a user can in an app that shows the keyring.
    pub fn forget_all(&self) {
        self.secrets.lock().unwrap().clear();
    }

    /// Makes every further request fail, as without a keyring.
    pub fn break_it(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    fn working(&self) -> Result<(), KeyringError> {
        match self.broken.load(Ordering::Relaxed) {
            true => Err(KeyringError("no keyring in this test".to_owned())),
            false => Ok(()),
        }
    }
}

impl Keyring for RecordingKeyring {
    fn store(&self, key: &str, _label: &str, secret: &str) -> Result<(), KeyringError> {
        self.working()?;
        self.secrets
            .lock()
            .unwrap()
            .insert(key.to_owned(), secret.to_owned());
        Ok(())
    }

    fn secret(&self, key: &str) -> Result<Option<String>, KeyringError> {
        self.working()?;
        Ok(self.secrets.lock().unwrap().get(key).cloned())
    }

    fn delete(&self, key: &str) -> Result<(), KeyringError> {
        self.working()?;
        self.secrets.lock().unwrap().remove(key);
        Ok(())
    }
}

/// A new Local Calendar.
pub fn calendar(core: &Core, name: &str) -> Calendar {
    let local = core.list_accounts().unwrap()[0].id;
    core.create_calendar(local, name, Colour::parse("#3366cc").unwrap())
        .unwrap()
}

// Events and their times, written as text.

/// The recurrence ID `text` names, read as the core reads the window's;
/// panics when it is refused.
pub fn recurrence_id(text: &str) -> RecurrenceId {
    serde_json::from_value(serde_json::Value::from(text)).expect("a recurrence ID that reads")
}

/// The recurrence ID of `occurrence`, an Occurrence its Recurring Event's
/// rule gives.
pub fn rid(occurrence: &Occurrence) -> &RecurrenceId {
    (occurrence.reference.identity.recurrence_id.as_ref())
        .expect("an Occurrence of a Recurring Event")
}

/// The number of the Event Entry ID `id`, for SQL in tests: the window
/// gets it as that number.
pub fn number(id: EventEntryId) -> i64 {
    serde_json::to_value(id).unwrap().as_i64().unwrap()
}

/// The Occurrence Identity of the Occurrence of the Recurring Event `id`
/// with the recurrence ID `text`, as the window hands one back.
pub fn identity_at(id: EventEntryId, text: &str) -> OccurrenceIdentity {
    OccurrenceIdentity {
        event: id,
        recurrence_id: Some(recurrence_id(text)),
    }
}

/// The text the window gets for `recurrence_id`, if there is one, for
/// assertions on the stored form.
pub fn rid_text(recurrence_id: Option<&RecurrenceId>) -> Option<String> {
    recurrence_id.map(|id| {
        serde_json::to_value(id)
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    })
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn time(text: &str) -> NaiveDateTime {
    text.parse().unwrap()
}

/// An instant, written in RFC 3339.
pub fn utc(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

pub fn timed(start: &str, end: &str) -> ShownTimes {
    ShownTimes::Timed {
        start: time(start),
        end: time(end),
    }
}

pub fn all_day(start: &str, end: &str) -> ShownTimes {
    ShownTimes::AllDay {
        start: date(start),
        end: date(end),
    }
}

pub fn draft(calendar_id: CalendarId, title: &str, shown_times: ShownTimes) -> EventDraft {
    EventDraft {
        calendar_id,
        title: title.to_owned(),
        shown_times,
        location: String::new(),
        description: String::new(),
        repeat: None,
    }
}

/// "Dentist" on 5 October 2026, 9:00 to 10:00 in Berlin.
pub fn dentist(calendar_id: CalendarId) -> EventDraft {
    draft(
        calendar_id,
        "Dentist",
        timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
    )
}

/// A single Event, Dentist on 7 October 2026 at 10:00, as the grid reads it.
pub fn read_dentist(core: &Core, calendar_id: CalendarId) -> Occurrence {
    let times = timed("2026-10-07T10:00:00", "2026-10-07T11:00:00");
    core.create_event(draft(calendar_id, "Dentist", times))
        .unwrap();
    on(core, "2026-10-07")
}

pub fn weekly(end: RepeatEnd) -> Repeat {
    Repeat {
        frequency: Frequency::Weekly,
        interval: 1,
        end,
    }
}

/// Yoga on Mondays from 5 October 2026, 18:00 to 19:00 in Berlin.
pub fn yoga(core: &Core, calendar_id: CalendarId, end: RepeatEnd) -> EventEntryId {
    core.create_event(yoga_draft(calendar_id, end)).unwrap()
}

/// The draft [`yoga`] creates.
pub fn yoga_draft(calendar_id: CalendarId, end: RepeatEnd) -> EventDraft {
    EventDraft {
        repeat: Some(weekly(end)),
        ..draft(
            calendar_id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
        )
    }
}

/// The one Occurrence of a shown Calendar on `date`.
pub fn on(core: &Core, date: &str) -> Occurrence {
    let day = self::date(date);
    let mut found = core.occurrences(day, day.succ_opt().unwrap()).unwrap();
    assert_eq!(found.len(), 1, "one Occurrence on {date}");
    found.remove(0)
}

/// `occurrence` named as at the Snapshot `read` was read at: what a read
/// shows apart from the Snapshot, which a read after a write names anew.
pub fn at_snapshot_of(mut occurrence: Occurrence, read: &Occurrence) -> Occurrence {
    occurrence.reference.snapshot = read.reference.snapshot;
    occurrence
}

/// The titles of a Calendar's Occurrences in October 2026, in order.
pub fn titles(core: &Core, calendar_id: CalendarId) -> Vec<String> {
    core.occurrences(date("2026-10-01"), date("2026-11-01"))
        .unwrap()
        .into_iter()
        .filter(|occurrence| occurrence.calendar_id == calendar_id)
        .map(|occurrence| occurrence.title)
        .collect()
}

/// The start an Occurrence is shown at, as text: a date for an all-day one.
pub fn start_text(shown_times: &ShownTimes) -> String {
    match shown_times {
        ShownTimes::Timed { start, .. } => start.to_string(),
        ShownTimes::AllDay { start, .. } => start.to_string(),
    }
}

/// The shown starts of the Occurrences in October 2026 titled `title`.
pub fn october_starts(core: &Core, title: &str) -> Vec<String> {
    core.occurrences(date("2026-10-01"), date("2026-11-01"))
        .unwrap()
        .into_iter()
        .filter(|occurrence| occurrence.title == title)
        .map(|occurrence| start_text(&occurrence.shown_times))
        .collect()
}

// Files to import, written as text.

/// A floating daily `VEVENT` of the UID `daily`, starting 5 October 2026 at
/// 09:00 for half an hour, repeating as `rule`, with `extra` lines (ADR
/// 0007's pinning).
pub fn floating_daily(title: &str, rule: &str, extra: &str) -> String {
    format!(
        "BEGIN:VEVENT\nUID:daily\nSUMMARY:{title}\nDTSTART:20261005T090000\n\
         DTEND:20261005T093000\nRRULE:{rule}\n{extra}END:VEVENT\n"
    )
}

/// An Exception of [`floating_daily`], titled `Moved`: its Occurrence of 6
/// October moved from 09:00 to 11:00, floating.
pub const FLOATING_DAILY_MOVED: &str = "BEGIN:VEVENT\nUID:daily\nSUMMARY:Moved\nRECURRENCE-ID:20261006T090000\n\
     DTSTART:20261006T110000\nDTEND:20261006T113000\nEND:VEVENT\n";

/// An `.ics` file with `body` between `BEGIN:VCALENDAR` and `END:VCALENDAR`,
/// one property per line.
pub fn ics(body: &str) -> Vec<u8> {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n{body}END:VCALENDAR\r\n")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .into_bytes()
}

/// Imports `contents`, a file's, into the Calendar `calendar_id`: previews
/// it, then runs it with `existing`.
pub fn import(
    core: &Core,
    calendar_id: CalendarId,
    contents: Vec<u8>,
    existing: ExistingEvents,
) -> ImportOutcome {
    let preview = core.preview_import(&ImportFile::new("events.ics", contents), calendar_id);
    core.run_import(&preview.unwrap(), existing).unwrap()
}

/// A `.zip` holding `entries`, each a file's name and contents.
pub fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, contents) in entries {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A `VEVENT` whose title is its UID, with `start` and `end` as whole lines.
pub fn event(uid: &str, start: &str, end: &str) -> String {
    format!("BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{uid}\n{start}\n{end}\nEND:VEVENT\n")
}

/// The CalDAV login at `url`.
pub fn login(url: &str, username: &str, password: &str) -> CalDavLogin {
    CalDavLogin {
        url: url.to_owned(),
        username: username.to_owned(),
        password: password.to_owned(),
    }
}

/// The login of `user` on `radicale`.
pub fn user_login(radicale: &Radicale, user: &User) -> CalDavLogin {
    login(&radicale.url(), &user.name, &user.password)
}

/// Adds a CalDAV Account for a new Radicale user, with one Calendar.
pub fn add_account_with_calendar(core: &Core, radicale: &Radicale) -> (AccountId, CalendarId) {
    let user = radicale.user();
    let url = radicale.create_calendar(&user, NewCalendar::default());
    let account = add_account(core, radicale, &user);
    let calendar = add_loaded_calendars(core, account, &[url])[0].id;
    (account, calendar)
}

/// (new term, code only) Adds the Available Calendars at `urls` of `account`
/// and runs the syncs due, their First Syncs among them, which must work.
pub fn add_loaded_calendars(core: &Core, account: AccountId, urls: &[String]) -> Vec<Calendar> {
    let added = core.add_calendars(account, urls).unwrap();
    core.run_scheduled_syncs();
    for calendar in &added {
        let status = calendar_sync_status(core, calendar.id);
        assert!(status.has_synced, "{status:?}");
    }
    added
}

/// Adds the CalDAV Account of `user` on `radicale`.
pub fn add_account(core: &Core, radicale: &Radicale, user: &User) -> AccountId {
    core.add_caldav_account(&user_login(radicale, user))
        .unwrap()
        .account
        .id
}

/// The content of an Entry Version with its UID, as one line.
const CONTENT: &str = "json_array(event_entry.uid, title, all_day, start_at, end_at, \
     start_zone, end_zone, location, description, description_html, zone_pinned, rrule, \
     exdates, recurrence_id, unimplemented)";

/// A Radicale user with a Calendar "Work", and a new Core with the user's
/// CalDAV Account added and that Calendar's First Sync done. The Signals
/// of setting it up are forgotten.
pub struct OnServer {
    pub radicale: &'static Radicale,
    pub user: User,
    /// The Calendar's URL on the server.
    pub url: String,
    pub harness: Harness,
    pub core: Core,
    pub account: AccountId,
    pub work: CalendarId,
}

/// Puts `events` (name, iCalendar object) on the server, for
/// [`OnServer::arranged`].
pub fn put_events(events: &[(&str, Vec<u8>)]) -> impl FnOnce(&Radicale, &User, &str) {
    move |radicale, user, url| {
        for (name, ics) in events {
            radicale.put_event(user, url, name, ics.clone());
        }
    }
}

/// Writes `files` (name, iCalendar object) straight into the server's
/// storage (see [`Radicale::write_event_file`]), for [`OnServer::arranged`].
pub fn write_files(files: &[(&str, Vec<u8>)]) -> impl FnOnce(&Radicale, &User, &str) {
    move |radicale, _, url| {
        for (name, ics) in files {
            radicale.write_event_file(url, name, ics.clone());
        }
    }
}

impl OnServer {
    /// A new user's Calendar with `events` (name, iCalendar object) on the
    /// server first. FreeCal adds it Read-only.
    pub fn with(events: &[(&str, Vec<u8>)]) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            None,
            put_events(events),
        )
    }

    /// Like [`OnServer::with`], with `files` written straight into the
    /// server's storage, as Radicale refuses a second resource holding
    /// one UID.
    pub fn with_files(files: &[(&str, Vec<u8>)]) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            None,
            write_files(files),
        )
    }

    /// `user`'s Calendar `calendar`, named "Work" and made by `create`,
    /// once `arrange` put what it holds on the server, which FreeCal
    /// reaches through the proxy at `through` if given. FreeCal adds it
    /// Read-only, by the address the server gives, which may differ from
    /// `url` in escapes, as in a username with `@`.
    pub fn arranged(
        user: User,
        calendar: NewCalendar,
        create: fn(&Radicale, &User, NewCalendar) -> String,
        through: Option<&str>,
        arrange: impl FnOnce(&Radicale, &User, &str),
    ) -> Self {
        let radicale = Radicale::shared();
        let url = create(
            radicale,
            &user,
            NewCalendar {
                name: Some("Work"),
                ..calendar
            },
        );
        arrange(radicale, &user, &url);
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let server = through.map_or_else(|| radicale.url(), str::to_owned);
        let account = core
            .add_caldav_account(&CalDavLogin {
                url: server,
                ..user_login(radicale, &user)
            })
            .unwrap()
            .account
            .id;
        let offered = core.available_calendars(account).unwrap()[0].url.clone();
        let work = add_loaded_calendars(&core, account, &[offered])[0].id;
        harness.signals.clear();
        Self {
            radicale,
            user,
            url,
            harness,
            core,
            account,
            work,
        }
    }

    /// Like [`OnServer::with`], with the Calendar marked writable, so that
    /// the user can change it.
    pub fn writable_with(events: &[(&str, Vec<u8>)]) -> Self {
        Self::with(events).writable()
    }

    /// Like [`OnServer::with`], reaching the server through `proxy`.
    pub fn through(proxy: &RewritingProxy, events: &[(&str, Vec<u8>)]) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            Some(&proxy.url),
            put_events(events),
        )
    }

    /// A new user's Calendar with no Events that the server lets the user
    /// only read, reached through `proxy`, and marked writable; FreeCal
    /// takes it as writable while `proxy` says so.
    pub fn read_only_through(proxy: &RewritingProxy) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_read_only_calendar,
            Some(&proxy.url),
            |_, _, _| {},
        )
        .writable()
    }

    /// Puts the object `name` into the Calendar on the server.
    pub fn put(&self, name: &str, ics: Vec<u8>) {
        self.radicale.put_event(&self.user, &self.url, name, ics);
    }

    /// Deletes the object `name` of the Calendar on the server.
    pub fn delete_on_the_server(&self, name: &str) {
        self.radicale.delete_event(&self.user, &self.url, name);
    }

    /// The text of the object `name` of the Calendar on the server.
    pub fn on_the_server(&self, name: &str) -> String {
        self.radicale.get_event(&self.user, &self.url, name).1
    }

    /// A second FreeCal of the user after its First Sync of the Calendar at
    /// `url`, a whole listing of what the server holds, and the Calendar.
    pub fn another_client(&self, url: &str) -> (Harness, Core, CalendarId) {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, self.radicale, &self.user);
        let calendar = add_loaded_calendars(&core, account, &[url.to_owned()])[0].id;
        (harness, core, calendar)
    }

    /// It with the Calendar marked writable.
    pub fn writable(self) -> Self {
        self.core.set_calendar_read_only(self.work, false).unwrap();
        self.harness.signals.clear();
        self
    }

    /// (new term, code only) It after quitting FreeCal and launching it again,
    /// its launch syncs due.
    pub fn relaunched(self) -> Self {
        drop(self.core);
        let core = self.harness.open();
        self.harness.signals.clear();
        Self { core, ..self }
    }

    /// The Event titled `title`, in October 2026.
    pub fn event(&self, title: &str) -> OccurrenceDetails {
        let occurrence = self
            .core
            .occurrences(date("2026-10-01"), date("2026-11-01"))
            .unwrap()
            .into_iter()
            .find(|occurrence| occurrence.title == title)
            .unwrap_or_else(|| panic!("an Event titled {title:?}"));
        details(&self.core, occurrence.reference.identity.event)
    }

    /// What FreeCal keeps of the Server Object the Event titled `title` is
    /// in.
    pub fn held(&self, title: &str) -> Option<HeldObject> {
        self.harness
            .held_object(self.event(title).reference.identity.event)
    }

    /// The titles of the Calendar's Occurrences in October 2026, in order.
    pub fn titles(&self) -> Vec<String> {
        titles(&self.core, self.work)
    }

    /// The Calendar's titles, in the alphabet's order.
    pub fn sorted_titles(&self) -> Vec<String> {
        let mut titles = self.titles();
        titles.sort();
        titles
    }

    /// The Unsent Changes of the Calendar `id`.
    pub fn unsent(&self, id: CalendarId) -> u32 {
        calendar_sync_status(&self.core, id).report.unsent_changes
    }

    /// The Sync Status of the Calendar `id`.
    pub fn status(&self, id: CalendarId) -> SyncStatus {
        calendar_sync_status(&self.core, id).report.status
    }

    /// The content of the Entry Versions with the server's mark.
    pub fn marked(&self) -> Vec<String> {
        self.harness.read_local_store(&format!(
            "SELECT {CONTENT} AS content FROM event_entry \
             JOIN entry_version ON entry_version.id = event_entry.server_version \
             ORDER BY content"
        ))
    }

    /// Asserts that the Entry Versions with the server's mark read as the
    /// server's resources do: as the Events a second FreeCal has after its
    /// First Sync of the Calendar.
    pub fn assert_marked_as_on_the_server(&self) {
        let (harness, _core, _) = self.another_client(&self.url);
        let on_server = harness.read_local_store::<String>(&format!(
            "SELECT {CONTENT} AS content FROM event_entry \
             JOIN entry_version ON entry_version.event_entry = event_entry.id \
             WHERE entry_version.id IN (SELECT id FROM current_entry_version) \
             ORDER BY content"
        ));
        assert_eq!(self.marked(), on_server);
    }

    /// The UIDs with an Event whose server's mark isn't on its current Entry
    /// Version, or on one where it has none.
    pub fn differing(&self) -> Vec<String> {
        self.harness.read_local_store(
            "SELECT DISTINCT event_entry.uid FROM event_entry \
             LEFT JOIN current_entry_version AS current ON current.event_entry = event_entry.id \
             WHERE event_entry.server_version IS NOT current.id ORDER BY 1",
        )
    }

    /// Syncs while the Calendar's server takes no writes: only the Incoming
    /// Sync does something, and the sync fails where a change is still
    /// unsent after it.
    pub fn sync_incoming_only(&self) {
        self.harness
            .arrange_local_store("UPDATE calendar SET server_read_only = 1 WHERE url IS NOT NULL");
        let synced = self.core.sync_account(self.account, StartedBy::FreeCal);
        let unsent = self.unsent(self.work) > 0;
        let refused = synced.err().map(|error| error.code());
        assert_eq!(refused, unsent.then_some(ErrorCode::WritesRefused));
        self.harness
            .arrange_local_store("UPDATE calendar SET server_read_only = 0");
    }
}

/// A Recurring Event on 5, 12 and 19 October 2026 titled `title`, with an
/// Exception of each day in `exceptions`, a title each.
pub fn weekly_ics(title: &str, exceptions: &[(u32, &str)]) -> Vec<u8> {
    let exceptions: String = (exceptions.iter())
        .map(|(day, title)| {
            format!(
                "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\n\
                 RECURRENCE-ID:202610{day:02}T080000Z\nDTSTART:202610{day:02}T090000Z\n\
                 DTEND:202610{day:02}T100000Z\nEND:VEVENT\n"
            )
        })
        .collect();
    ics(&format!(
        "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nDTSTART:20261005T080000Z\n\
         DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n{exceptions}"
    ))
}

/// The Sync Status of the server Account `id`.
pub fn account_sync_status(core: &Core, id: AccountId) -> AccountSyncStatus {
    core.sync_statuses()
        .unwrap()
        .accounts
        .into_iter()
        .find(|status| status.account_id == id)
        .unwrap()
}

/// The Sync Status of the server Calendar `id`.
pub fn calendar_sync_status(core: &Core, id: CalendarId) -> CalendarSyncStatus {
    core.sync_statuses()
        .unwrap()
        .calendars
        .into_iter()
        .find(|status| status.calendar_id == id)
        .unwrap()
}

/// The text FreeCal stops with where the `Core` method `call`, a change or
/// a count, is handed an Occurrence Reference no read gave (ADR 0021, "A
/// call the window never makes"): a fixed text naming the call.
pub fn no_read_gave(call: &str) -> String {
    format!("a bug: {call} was handed an Occurrence Reference no read gave")
}

/// Checks that `change`, a call of the `Core` method `call` on `core`,
/// ends in the panic of a reference no read gave ([`no_read_gave`]),
/// writing nothing; the Core opened again after it, as a bug stops
/// FreeCal.
pub fn assert_no_read_gave<T: std::fmt::Debug>(
    harness: &Harness,
    core: Core,
    call: &str,
    change: impl FnOnce(&Core) -> T,
) -> Core {
    let before = newest_snapshot(harness);
    let message = panic_message(|| change(&core));
    drop(core);
    assert_eq!(message, no_read_gave(call));
    assert_eq!(newest_snapshot(harness), before, "wrote nothing");
    harness.open()
}

/// The message of the panic `run` ends in, as a Local Store Malfunction
/// stops FreeCal (ADR 0021, case 1); fails when `run` returns.
pub fn panic_message<T: std::fmt::Debug>(run: impl FnOnce() -> T) -> String {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(returned) => panic!("expected a panic, got {returned:?}"),
        Err(payload) => freecal_core::panic_text(&*payload)
            .unwrap_or_default()
            .to_owned(),
    }
}

/// Checks that `message` is a Local Store Malfunction's, naming the stored
/// `field` of a row: its table and IDs, no Event content.
pub fn assert_malfunction(message: &str, field: &str) {
    let prefix = format!("Local Store Malfunction: the field {field} of ");
    let row = message
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix(" doesn't read"));
    let Some(row) = row else {
        panic!("{message}");
    };
    let words: Vec<&str> = row.split(' ').collect();
    let is_id = |word: &str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit());
    let table = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
    };
    assert!(
        matches!(words[..], [name, id, "in", "Calendar", calendar]
            if table(name) && is_id(id) && is_id(calendar))
            || matches!(words[..], [name, id] if table(name) && is_id(id)),
        "{message}"
    );
}

/// The newest Snapshot made, kept or dropped, 0 before the first: what a
/// read made now names.
pub fn newest_snapshot(harness: &Harness) -> SnapshotId {
    SnapshotId(
        harness.read_local_store::<i64>(
            "SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'snapshot'), 0)",
        )[0],
    )
}

/// Drops the Snapshot `snapshot` as ticket 185 will (ADR 0023, "Keeping
/// and dropping"): the Version Spans it began keep an empty `begin`, and
/// the History Horizon, written after the delete, is at least `snapshot`.
pub fn drop_snapshot(harness: &Harness, snapshot: SnapshotId) {
    harness.arrange_local_store(&format!(
        "UPDATE entry_version_span SET \"begin\" = NULL WHERE \"begin\" = {0};
         DELETE FROM snapshot WHERE id = {0};
         INSERT INTO history_horizon (id, snapshot) VALUES (1, {0})
             ON CONFLICT (id) DO UPDATE SET snapshot = max(snapshot, excluded.snapshot);",
        snapshot.0
    ));
}

/// What the Undo or redo `reply` says was made took back.
pub fn undone(reply: UndoReply) -> Undone {
    match reply {
        UndoReply::Undone(undone) => undone,
        other => panic!("nothing taken back: {other:?}"),
    }
}

/// Why `reply` says the next step is blocked.
pub fn blocked(reply: UndoReply) -> BlockedReason {
    match reply {
        UndoReply::Blocked { reason } => reason,
        other => panic!("not blocked: {other:?}"),
    }
}

/// What Ctrl+Z took back.
pub fn ctrl_z(core: &Core) -> Undone {
    undone(core.ctrl_z().unwrap())
}

/// What redo took back.
pub fn redo(core: &Core) -> Undone {
    undone(core.redo().unwrap())
}

/// The choice in the Scope Prompt of `scope` for a change to the
/// Occurrence `identity`, with `exceptions_too`, and the Exceptions whose
/// Occurrence the change drops removed, as the question has it at first;
/// for a wider scope with the Snapshot a read of it is made at now.
pub fn choice(
    core: &Core,
    identity: &OccurrenceIdentity,
    scope: Scope,
    exceptions_too: bool,
) -> ScopeChoice {
    let wider = || WiderChoice {
        snapshot: read_now(core, identity),
        exceptions_too,
        remove_dropped: true,
    };
    match scope {
        Scope::This => ScopeChoice::This,
        Scope::ThisAndFollowing => ScopeChoice::ThisAndFollowing(wider()),
        Scope::All => ScopeChoice::All(wider()),
    }
}

/// `choice` with the Exceptions whose Occurrence the change drops removed
/// where `remove_dropped`, else kept as single Events.
pub fn removing_dropped(choice: ScopeChoice, remove_dropped: bool) -> ScopeChoice {
    let chosen = |wider: WiderChoice| WiderChoice {
        remove_dropped,
        ..wider
    };
    match choice {
        ScopeChoice::This => ScopeChoice::This,
        ScopeChoice::ThisAndFollowing(wider) => ScopeChoice::ThisAndFollowing(chosen(wider)),
        ScopeChoice::All(wider) => ScopeChoice::All(chosen(wider)),
    }
}

/// The Snapshot a read of the Occurrence or Event `of` is made at now, as
/// the Scope Prompt's counts would carry it.
pub fn read_now(core: &Core, of: impl Identifies) -> SnapshotId {
    reference(core, of).snapshot
}

/// What a test names an Occurrence or an Event by, to read its
/// [`OccurrenceReference`] with [`reference`].
pub trait Identifies {
    fn named(self) -> OccurrenceIdentity;
}

impl Identifies for EventEntryId {
    fn named(self) -> OccurrenceIdentity {
        OccurrenceIdentity::of_event(self)
    }
}

impl Identifies for &OccurrenceIdentity {
    fn named(self) -> OccurrenceIdentity {
        self.clone()
    }
}

/// The Occurrence Reference of `of` as `core` reads it now, for a change
/// that is to what is current, as [`details`] reads it.
pub fn reference(core: &Core, of: impl Identifies) -> OccurrenceReference {
    details_or_first_occurrence(core, &of.named()).reference
}

/// An Occurrence Reference naming `identity`, at the Snapshot its Event is
/// read at now, for a change by an identity no read gives (the window hands
/// back only what it read) that gets past the check of the read to the
/// check of the identity.
pub fn named_as_read(core: &Core, identity: &OccurrenceIdentity) -> OccurrenceReference {
    OccurrenceReference {
        identity: identity.clone(),
        ..reference(core, identity.event)
    }
}

/// The first Occurrence of the Recurring Event `id` in 2026 that its rule
/// gives, as the grid reads it.
pub fn first_occurrence(core: &Core, id: EventEntryId) -> Occurrence {
    let year = core.occurrences(date("2026-01-01"), date("2027-01-01"));
    (year.unwrap().into_iter())
        .filter(|occurrence| occurrence.reference.identity.event == id)
        .min_by_key(|occurrence| start_text(&occurrence.shown_times))
        .unwrap_or_else(|| panic!("{id:?} has an Occurrence in 2026"))
}

/// Changes the Recurring Event `id` with all its Occurrences to `draft`,
/// as "All events" does from its first Occurrence, its Exceptions keeping
/// what they changed, as the window edits a series (ADR 0020, "No
/// Recurring Event is opened whole").
pub fn edit_all(
    core: &Core,
    id: EventEntryId,
    draft: EventDraft,
) -> Result<EventEntryId, CoreError> {
    let first = first_occurrence(core, id);
    let all = choice(core, &first.reference.identity, Scope::All, false);
    core.edit_occurrence(&first.reference, all, draft)
}

/// Moves the Recurring Event `id` with all its Occurrences to `shown_times`,
/// its first Occurrence's, as [`edit_all`] changes it.
pub fn reschedule_all(
    core: &Core,
    id: EventEntryId,
    shown_times: ShownTimes,
) -> Result<EventEntryId, CoreError> {
    let first = first_occurrence(core, id);
    let all = choice(core, &first.reference.identity, Scope::All, false);
    core.reschedule_occurrence(&first.reference, all, shown_times)
}

/// The details of the Event `id` as the window opens them: by its ID
/// alone for a single Event or an Exception, and for a Recurring Event,
/// whose ID alone names no Occurrence, by its first Occurrence of the rule
/// in 2026 ([`first_occurrence`]).
pub fn details(core: &Core, id: EventEntryId) -> OccurrenceDetails {
    details_or_first_occurrence(core, &OccurrenceIdentity::of_event(id))
}

/// The details of `identity`, or for a Recurring Event's ID alone, which
/// names no Occurrence, of its first Occurrence of the rule, as
/// [`details`] opens them: a test's shorthand, not an identity the core
/// reads as another.
fn details_or_first_occurrence(core: &Core, identity: &OccurrenceIdentity) -> OccurrenceDetails {
    let read = match core.occurrence_details(identity) {
        Err(CoreError::OccurrenceNotFound) if identity.recurrence_id.is_none() => {
            let first = first_occurrence(core, identity.event);
            core.occurrence_details(&first.reference.identity)
        }
        read => read,
    };
    read.unwrap_or_else(|error| panic!("{identity:?} reads: {error}"))
}
