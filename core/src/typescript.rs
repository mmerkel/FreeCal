//! The TypeScript copy of the core interface's types, generated with ts-rs so
//! that the frontend's types can't drift from these. Next to the types goes
//! one serialized sample of each type and variant, which `npm run check`
//! checks against the types, so that serde's output and the declared types
//! can't disagree either. `cargo test` fails while the generated files are out
//! of date; run it with `FREECAL_WRITE_TYPES=1` to write them.

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use chrono::NaiveDate;
use serde::Serialize;
use ts_rs::{Config, TS, TypeVisitor};

use crate::event::RecurrenceId;

use crate::{
    Account, AccountId, AddedAccount, Appearance, AvailableCalendar, Calendar, CalendarId, Changed,
    Colour, CombinedEventKey, ErrorCode, Event, EventDraft, ExceptionCounts, ExistingEvents,
    Frequency, ImportOutcome, ImportSummary, JournalTransactionId, Occurrence, Piece, PinnedZone,
    Provider, Repeat, RepeatEnd, Scope, SendFailure, ServerLogin, Settings, SettingsUpdate,
    ShownTimes, SidebarState, Signal, StructuredText, UnsentChange, View,
};
use crate::{
    AccountSyncStatus, CalendarSyncStatus, FinishedSync, OverallState, OverallStatus, SyncOutcome,
    SyncStatus, SyncStatusReport, SyncStatuses,
};
use crate::{
    AsksFirst, LaterChange, LeftOut, LeftOutReason, MoveSideTakenBack, UndoAnswer, UndoReply,
    Unwritable,
};
use crate::{
    DangerousUndo, JournalEventModificationKind, LaterJournalTransaction,
    ListedJournalEventModification, ListedJournalTransaction, SkipReason, SkippedEvent, SnapshotId,
    TransactionOrigin, UndoHistory, UndoHistoryStep, UndoOutcome, UndoTarget, Undone, UserAction,
};

const TYPES: &str = "../src/core/types.generated.ts";
const SAMPLES: &str = "../src/core/samples.generated.ts";

const HEADER: &str = "// Generated from the Rust core by core/src/typescript.rs. Don't edit;\n\
                      // run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` instead.\n\n";

/// Declares each visited type and every type it uses, once, by name. The
/// derived `visit_dependencies` visits in an order that changes between
/// builds, so the names give the order.
struct Declarations<'a> {
    config: &'a Config,
    seen: HashSet<TypeId>,
    declarations: BTreeMap<String, String>,
}

impl TypeVisitor for Declarations<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        // Types without an output path are TypeScript's own, like `string`.
        if T::output_path().is_none() || !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        let docs = T::docs().unwrap_or_default();
        self.declarations.insert(
            T::ident(self.config),
            format!("{docs}export {}\n", T::decl(self.config)),
        );
        T::visit_dependencies(self);
    }
}

/// The interface's TypeScript declarations, and the names they declare.
fn types() -> (String, Vec<String>) {
    let config = Config::new().with_large_int("number");
    let mut types = Declarations {
        config: &config,
        seen: HashSet::new(),
        declarations: BTreeMap::new(),
    };
    // The types the commands and Signals take and return.
    types.visit::<Account>();
    types.visit::<AddedAccount>();
    types.visit::<Calendar>();
    types.visit::<Occurrence>();
    types.visit::<Event>();
    types.visit::<EventDraft>();
    types.visit::<Scope>();
    types.visit::<ExceptionCounts>();
    types.visit::<Signal>();
    types.visit::<View>();
    types.visit::<SidebarState>();
    types.visit::<Settings>();
    types.visit::<SettingsUpdate>();
    types.visit::<ImportSummary>();
    types.visit::<ExistingEvents>();
    types.visit::<ImportOutcome>();
    types.visit::<Changed<Event>>();
    types.visit::<UndoTarget>();
    types.visit::<Changed<UndoOutcome>>();
    types.visit::<Changed<UndoReply>>();
    types.visit::<UndoAnswer>();
    types.visit::<ListedJournalTransaction>();
    types.visit::<ListedJournalEventModification>();
    types.visit::<UndoHistory>();
    types.visit::<ErrorCode>();
    types.visit::<SyncStatuses>();
    let names = types.declarations.keys().cloned().collect();
    let declarations: Vec<_> = types.declarations.into_values().collect();
    (generated(&declarations.join("\n")), names)
}

/// The samples of one type: its name, `name: [..]` and its line in the
/// `Samples` type.
fn samples<T: TS + Serialize>(values: &[T]) -> (String, String, String) {
    let name = T::ident(&Config::new());
    let json = serde_json::to_string_pretty(values).expect("serialize the samples");
    (
        name.clone(),
        format!("  {name}: {},\n", json.replace('\n', "\n  ")),
        format!("  {name}: Unbranded<T.{name}>[];\n"),
    )
}

/// Like [`samples`], for a generic type with the argument `argument`.
fn generic_samples<T: TS + Serialize>(values: &[T], argument: &str) -> (String, String, String) {
    let (name, value, _) = samples(values);
    let r#type = format!("  {name}: Unbranded<T.{name}<T.{argument}>>[];\n");
    (name, value, r#type)
}

/// The samples file, and the names of the types it has samples of.
fn samples_file() -> (String, Vec<String>) {
    let date = |day| NaiveDate::from_ymd_opt(2026, 10, day).unwrap();
    let all_day = ShownTimes::AllDay {
        start: date(5),
        end: date(6),
    };
    let timed = ShownTimes::Timed {
        start: date(5).and_hms_opt(9, 30, 0).unwrap(),
        end: date(5).and_hms_opt(10, 0, 0).unwrap(),
    };
    let text = Piece::Text {
        text: "Agenda: ".to_owned(),
    };
    let link = Piece::Link {
        text: "notes".to_owned(),
        url: "https://example.org/notes".to_owned(),
    };
    let description = StructuredText {
        paragraphs: vec![vec![text.clone(), link.clone()]],
        text: "Agenda: notes (https://example.org/notes)".to_owned(),
    };
    let refused = ErrorCode::ServerRefused {
        status: 403,
        message: "Forbidden".to_owned(),
    };
    let finished = FinishedSync {
        at: date(5).and_hms_opt(7, 30, 0).unwrap().and_utc(),
        outcome: SyncOutcome::Synced,
    };
    let report = SyncStatusReport {
        status: SyncStatus::Syncing { by_user: true },
        last_sync: Some(finished.clone()),
        unsent_changes: 2,
    };
    let account_status = AccountSyncStatus {
        account_id: AccountId(3),
        report: report.clone(),
    };
    let calendar_status = CalendarSyncStatus {
        calendar_id: CalendarId(2),
        report: SyncStatusReport {
            status: SyncStatus::Synced,
            last_sync: None,
            unsent_changes: 0,
        },
        first_sync_unfinished: true,
    };
    let overall = OverallStatus {
        state: OverallState::Synced,
        last_sync: Some(date(5).and_hms_opt(7, 30, 0).unwrap().and_utc()),
    };
    let calendar = Calendar {
        id: CalendarId(2),
        account_id: AccountId(1),
        name: "Home".to_owned(),
        colour: Colour::parse("#3a86ff").unwrap(),
        shown: true,
        read_only: false,
        server_read_only: false,
    };
    let repeat = Repeat {
        frequency: Frequency::Weekly,
        interval: 2,
        end: RepeatEnd::Until { date: date(31) },
    };
    let key = CombinedEventKey::without_recurrence_id(CalendarId(2), "dentist@example.org");
    let exception_key = CombinedEventKey {
        recurrence_id: Some(RecurrenceId::read("2026-10-19T09:30:00[Europe/Berlin]").unwrap()),
        ..key.clone()
    };
    let event = Event {
        combined_event_key: key.clone(),
        calendar_id: CalendarId(2),
        title: "Dentist".to_owned(),
        shown_times: timed,
        location: StructuredText::from_plain_text("Main Street 1"),
        description: description.clone(),
        pinned_zone: Some("Europe/Berlin".to_owned()),
        repeat: Some(repeat),
        custom_repeat: true,
        recurrence_id: None,
        has_guests: false,
        unsent_change: None,
    };
    let unsent_since = date(5).and_hms_opt(7, 45, 0).unwrap().and_utc();
    let unsent_change = UnsentChange {
        since: unsent_since,
        send_failure: Some(SendFailure::ServerChanged),
    };
    let exception = Event {
        combined_event_key: exception_key.clone(),
        recurrence_id: Some("2026-10-19T09:30:00".to_owned()),
        has_guests: true,
        unsent_change: Some(unsent_change.clone()),
        ..event.clone()
    };
    let server = ServerLogin {
        url: "https://dav.example.org/".to_owned(),
        username: "alice".to_owned(),
    };
    let available = AvailableCalendar {
        url: "https://dav.example.org/alice/work/".to_owned(),
        name: "Work".to_owned(),
        colour: Some(Colour::parse("#3a86ff").unwrap()),
        read_only: false,
    };
    let moved = ListedJournalTransaction {
        id: JournalTransactionId(4),
        origin: TransactionOrigin::UserAction {
            action: UserAction::Rescheduled,
        },
        made_at: 1_791_100_700,
        undoes: None,
        events: 1,
        undone_events: 0,
        calendar_ids: vec![CalendarId(2)],
        titles: vec!["Dentist".to_owned()],
        undone_per_event: false,
        undo_changed_nothing: false,
    };
    let later = LaterJournalTransaction {
        id: JournalTransactionId(5),
        made_at: 1_791_100_800,
        titles: vec!["Dentist".to_owned()],
    };
    let danger = DangerousUndo {
        later_journal_transactions: vec![later.clone()],
        server_changes: 3,
        exceeds_mass_change_guard: true,
        events: 412,
    };
    let skipped = SkippedEvent {
        title: "Team meeting".to_owned(),
        reason: SkipReason::NotInChangeJournal,
    };
    let undone = Undone {
        undo: SnapshotId(8),
        taken_back: SnapshotId(7),
        origin: TransactionOrigin::Import,
    };
    let later_change = LaterChange {
        key: exception_key.clone(),
        snapshot: SnapshotId(9),
        origin: TransactionOrigin::UserAction {
            action: UserAction::Rescheduled,
        },
    };
    let left_out_reasons = [
        LeftOutReason::Conflict {
            later_changes: vec![later_change.clone()],
        },
        LeftOutReason::ReadOnly,
        LeftOutReason::MoveSide {
            other_side: Unwritable::ReadOnly {
                calendar: CalendarId(3),
            },
            then: MoveSideTakenBack::RestoredInOrigin,
        },
        LeftOutReason::MoveSide {
            other_side: Unwritable::Removed,
            then: MoveSideTakenBack::DeletedFromTarget,
        },
    ];
    let asks_first = AsksFirst {
        taken_back: SnapshotId(7),
        origin: TransactionOrigin::Import,
        uid: Some("dentist@example.org".into()),
        left_out: left_out_reasons
            .iter()
            .map(|reason| LeftOut {
                key: key.clone(),
                reason: reason.clone(),
            })
            .collect(),
        others: 2,
    };
    let entries = [
        samples(&[AccountId(1)]),
        samples(&[Provider::Local, Provider::CalDav]),
        samples(&[
            Account {
                id: AccountId(1),
                provider: Provider::Local,
                server: None,
            },
            Account {
                id: AccountId(2),
                provider: Provider::CalDav,
                server: Some(server.clone()),
            },
        ]),
        samples(&[AddedAccount {
            account: Account {
                id: AccountId(2),
                provider: Provider::CalDav,
                server: Some(server.clone()),
            },
            available: vec![available.clone()],
        }]),
        samples(&[
            available,
            AvailableCalendar {
                url: "https://dav.example.org/alice/1b2c/".to_owned(),
                name: "1b2c".to_owned(),
                colour: None,
                read_only: true,
            },
        ]),
        samples(&[server]),
        samples(&[CalendarId(2)]),
        samples(std::slice::from_ref(&calendar.colour)),
        samples(&[calendar]),
        samples(&[key.clone(), exception_key.clone()]),
        samples(&[all_day, timed]),
        samples(&[EventDraft {
            calendar_id: CalendarId(2),
            title: "Dentist".to_owned(),
            shown_times: timed,
            location: "Main Street 1".to_owned(),
            description: description.text.clone(),
            repeat: Some(repeat),
        }]),
        samples(&[event.clone(), exception]),
        samples(&[
            Occurrence {
                combined_event_key: key.clone(),
                calendar_id: CalendarId(2),
                title: "Holiday".to_owned(),
                shown_times: all_day,
                recurrence_id: None,
                has_guests: false,
                unsent_since: None,
            },
            Occurrence {
                combined_event_key: exception_key.clone(),
                calendar_id: CalendarId(2),
                title: "Dentist".to_owned(),
                shown_times: timed,
                recurrence_id: Some("2026-10-05T09:30:00".to_owned()),
                has_guests: true,
                unsent_since: Some(unsent_since),
            },
        ]),
        samples(&[unsent_change]),
        samples(&[
            SendFailure::ServerChanged,
            SendFailure::AddressTaken,
            SendFailure::WaitingForServerVersion,
            SendFailure::Unbuildable,
            SendFailure::Failed {
                error: ErrorCode::ServerUnreachable,
            },
        ]),
        samples(&[repeat]),
        samples(&[
            Frequency::Daily,
            Frequency::Weekly,
            Frequency::Monthly,
            Frequency::Yearly,
        ]),
        samples(&[
            RepeatEnd::Never,
            RepeatEnd::Until { date: date(31) },
            RepeatEnd::Count { count: 10 },
        ]),
        samples(&[Scope::This, Scope::ThisAndFollowing, Scope::All]),
        samples(&[ExceptionCounts {
            this_and_following: 1,
            all: 2,
        }]),
        samples(&[description]),
        samples(&[text, link]),
        samples(&[
            Signal::CalendarsChanged,
            Signal::OccurrencesChanged {
                calendar_ids: vec![CalendarId(2)],
            },
            Signal::DateChanged { date: date(4) },
            Signal::AccountSyncStatusChanged(account_status.clone()),
            Signal::CalendarSyncStatusChanged(calendar_status.clone()),
        ]),
        samples(&[
            SyncStatus::Syncing { by_user: false },
            SyncStatus::Synced,
            SyncStatus::Offline,
            SyncStatus::SyncError {
                error: refused.clone(),
            },
        ]),
        samples(&[
            SyncOutcome::Synced,
            SyncOutcome::Offline,
            SyncOutcome::SyncError { error: refused },
        ]),
        samples(&[finished]),
        samples(&[report]),
        samples(std::slice::from_ref(&account_status)),
        samples(std::slice::from_ref(&calendar_status)),
        samples(&[
            OverallState::Conflict,
            OverallState::SyncError,
            OverallState::Offline,
            OverallState::Syncing { by_user: true },
            OverallState::Synced,
        ]),
        samples(&[
            overall.clone(),
            OverallStatus {
                state: OverallState::Offline,
                last_sync: None,
            },
        ]),
        samples(&[SyncStatuses {
            overall,
            accounts: vec![account_status],
            calendars: vec![calendar_status],
        }]),
        samples(&[View::Day, View::Week, View::Month]),
        samples(&[
            SidebarState::default(),
            SidebarState {
                shown: false,
                width: Some(18.5),
            },
        ]),
        samples(&[Appearance::System, Appearance::Light, Appearance::Dark]),
        samples(&[Settings {
            appearance: Appearance::Dark,
            run_in_background: false,
            start_at_login: true,
        }]),
        samples(&[
            SettingsUpdate::default(),
            SettingsUpdate {
                appearance: Some(Appearance::Light),
                run_in_background: Some(false),
                start_at_login: Some(true),
            },
        ]),
        samples(&[ImportSummary {
            calendar_id: CalendarId(2),
            new_events: 40,
            existing_events: 2,
            pinned: vec![PinnedZone {
                zone: "Europe/Berlin".to_owned(),
                events: 3,
            }],
        }]),
        samples(&[PinnedZone {
            zone: "Europe/Berlin".to_owned(),
            events: 3,
        }]),
        samples(&[
            ExistingEvents::Update,
            ExistingEvents::Skip,
            ExistingEvents::Copy,
        ]),
        samples(&[JournalTransactionId(4)]),
        samples(&[ImportOutcome {
            journal_transaction: Some(JournalTransactionId(4)),
            imported: 40,
            updated: 2,
            skipped: 0,
        }]),
        generic_samples(
            &[
                Changed {
                    journal_transaction: Some(JournalTransactionId(4)),
                    value: event.clone(),
                },
                Changed {
                    journal_transaction: None,
                    value: event,
                },
            ],
            "Event",
        ),
        samples(&[SnapshotId(7)]),
        samples(&[
            UndoReply::Undone(undone),
            UndoReply::AsksFirst(asks_first.clone()),
        ]),
        samples(&[undone]),
        samples(std::slice::from_ref(&asks_first)),
        samples(&asks_first.left_out),
        samples(&left_out_reasons),
        samples(&[later_change]),
        samples(&[
            Unwritable::ReadOnly {
                calendar: CalendarId(3),
            },
            Unwritable::Removed,
        ]),
        samples(&[
            MoveSideTakenBack::RestoredInOrigin,
            MoveSideTakenBack::DeletedFromTarget,
        ]),
        samples(&[UndoAnswer::TheOthers, UndoAnswer::AllOverTheLaterChanges]),
        samples(&[
            UndoTarget::JournalTransaction {
                id: JournalTransactionId(4),
            },
            UndoTarget::Event {
                journal_transaction: JournalTransactionId(4),
                combined_event_key: key.clone(),
            },
            UndoTarget::CalendarSince {
                calendar_id: CalendarId(2),
                since: 1_791_100_800,
            },
        ]),
        samples(&[
            TransactionOrigin::UserAction {
                action: UserAction::Rescheduled,
            },
            TransactionOrigin::Import,
            TransactionOrigin::Undo,
            TransactionOrigin::FirstSync,
            TransactionOrigin::IncomingSync,
        ]),
        samples(&[
            UserAction::Created,
            UserAction::Edited,
            UserAction::Rescheduled,
            UserAction::MovedBetweenCalendars,
            UserAction::Deleted,
        ]),
        samples(&[
            ListedJournalTransaction {
                id: JournalTransactionId(6),
                origin: TransactionOrigin::Undo,
                made_at: 1_791_100_860,
                undoes: Some(JournalTransactionId(5)),
                events: 1,
                undone_events: 0,
                calendar_ids: vec![CalendarId(2)],
                titles: vec!["Dentist".to_owned()],
                undone_per_event: false,
                undo_changed_nothing: false,
            },
            ListedJournalTransaction {
                id: JournalTransactionId(5),
                origin: TransactionOrigin::IncomingSync,
                made_at: 1_791_100_800,
                undoes: None,
                events: 3,
                undone_events: 1,
                calendar_ids: vec![CalendarId(2), CalendarId(3)],
                titles: vec!["Standup".to_owned(), "Yoga".to_owned(), String::new()],
                undone_per_event: true,
                undo_changed_nothing: true,
            },
            moved.clone(),
        ]),
        samples(&[
            JournalEventModificationKind::Created,
            JournalEventModificationKind::Edited,
            JournalEventModificationKind::Deleted,
        ]),
        samples(&[
            ListedJournalEventModification {
                journal_transaction: JournalTransactionId(5),
                origin: TransactionOrigin::IncomingSync,
                made_at: 1_791_100_800,
                title: "Standup".to_owned(),
                calendar_id: CalendarId(2),
                kind: JournalEventModificationKind::Edited,
                undone: false,
                undo: Some(UndoTarget::Event {
                    journal_transaction: JournalTransactionId(5),
                    combined_event_key: key.clone(),
                }),
            },
            ListedJournalEventModification {
                journal_transaction: JournalTransactionId(4),
                origin: TransactionOrigin::UserAction {
                    action: UserAction::Deleted,
                },
                made_at: 1_791_100_700,
                title: "Standup".to_owned(),
                calendar_id: CalendarId(2),
                kind: JournalEventModificationKind::Deleted,
                undone: true,
                undo: None,
            },
        ]),
        samples(&[
            UndoHistory {
                undo: Some(UndoHistoryStep {
                    journal_transaction: JournalTransactionId(6),
                    user_change: Some(moved.clone()),
                }),
                redo: Some(UndoHistoryStep {
                    journal_transaction: JournalTransactionId(7),
                    user_change: None,
                }),
            },
            UndoHistory {
                undo: None,
                redo: None,
            },
        ]),
        samples(&[UndoHistoryStep {
            journal_transaction: JournalTransactionId(6),
            user_change: Some(moved),
        }]),
        samples(std::slice::from_ref(&later)),
        samples(std::slice::from_ref(&danger)),
        samples(&[
            SkipReason::ReadOnlyCalendar {
                calendar_id: CalendarId(2),
            },
            SkipReason::HasGuests,
            SkipReason::NotInChangeJournal,
            SkipReason::ChangedTogetherWith {
                title: "Yoga".to_owned(),
            },
        ]),
        samples(std::slice::from_ref(&skipped)),
        samples(&[
            UndoOutcome::Undone {
                skipped: vec![skipped.clone()],
            },
            UndoOutcome::Dangerous {
                danger,
                skipped: Vec::new(),
            },
        ]),
        samples(&ErrorCode::all()),
    ];
    let mut names = Vec::new();
    let (mut values, mut types) = (String::new(), String::new());
    for (name, value, r#type) in entries {
        names.push(name);
        values.push_str(&value);
        types.push_str(&r#type);
    }
    let file = generated(&format!(
        "import type * as T from './types.generated';\n\
         import type {{ Unbranded }} from './types';\n\n\
         /** One serialized sample of each interface type and variant. */\n\
         export const samples = {{\n{values}}} satisfies Samples;\n\n\
         type Samples = {{\n{types}}};\n"
    ));
    (file, names)
}

fn generated(body: &str) -> String {
    format!("{HEADER}{body}")
        .lines()
        .map(|line| format!("{}\n", line.trim_end()))
        .collect()
}

/// Checks the committed file against `expected`, first writing it when asked.
fn check(relative: &str, expected: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    if std::env::var_os("FREECAL_WRITE_TYPES").is_some() {
        std::fs::write(&path, expected).expect("write the generated file");
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == expected,
        "{relative} is out of date; run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core`"
    );
}

#[test]
fn the_typescript_types_are_up_to_date() {
    check(TYPES, &types().0);
}

#[test]
fn the_typescript_samples_are_up_to_date() {
    let (file, mut sampled) = samples_file();
    let (_, mut declared) = types();
    sampled.sort();
    declared.sort();
    assert_eq!(sampled, declared, "every interface type needs samples");
    check(SAMPLES, &file);
}
