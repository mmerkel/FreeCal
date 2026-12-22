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
    Account, AccountId, AddedAccount, Apart, Appearance, AvailableCalendar, Calendar, CalendarId,
    Colour, ErrorCode, EventDraft, EventEntryId, EventFingerprint, EventKind, ExceptionCounts,
    ExistingEvents, Frequency, ImportOutcome, ImportSummary, Occurrence, OccurrenceDetails,
    OccurrenceIdentity, OccurrenceReference, OccurrenceVersion, Piece, PinnedZone, Provider,
    Repeat, RepeatEnd, Scope, ScopeChoice, ScopeExceptions, SendFailure, ServerLogin, Settings,
    SettingsUpdate, ShownTimes, SidebarState, Signal, StructuredText, TakenFields, UnsentChange,
    View, WiderChoice,
};
use crate::{
    AccountSyncStatus, CalendarSyncStatus, FinishedSync, OverallState, OverallStatus, SyncOutcome,
    SyncStatus, SyncStatusReport, SyncStatuses,
};
use crate::{
    AsksFirst, ChangedIn, LaterChange, LeftOut, LeftOutReason, MoveSideTakenBack, NamedChange,
    UndoAnswer, UndoReply, Unwritable,
};
use crate::{EventHistoryChange, EventHistoryLine, FieldGroupChange, ScheduleShown, ShownGroup};
use crate::{FieldGroup, Meanwhile, SavedEdit, StaleChoice};
use crate::{SnapshotId, SnapshotOrigin, Undone, UserAction};

const TYPES: &str = "../src/core/types.generated.ts";
const SAMPLES: &str = "../src/core/samples.generated.ts";

const HEADER: &str = "// Generated from the Rust core by core/src/typescript.rs. Don't edit;\n\
                      // run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` \
                      instead.\n\n";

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
    types.visit::<OccurrenceDetails>();
    types.visit::<EventDraft>();
    types.visit::<Scope>();
    types.visit::<ExceptionCounts>();
    types.visit::<ScopeExceptions>();
    types.visit::<TakenFields>();
    types.visit::<ScopeChoice>();
    types.visit::<WiderChoice>();
    types.visit::<EventFingerprint>();
    types.visit::<StaleChoice>();
    types.visit::<SavedEdit>();
    types.visit::<Signal>();
    types.visit::<View>();
    types.visit::<SidebarState>();
    types.visit::<Settings>();
    types.visit::<SettingsUpdate>();
    types.visit::<ImportSummary>();
    types.visit::<ExistingEvents>();
    types.visit::<ImportOutcome>();
    types.visit::<UndoReply>();
    types.visit::<UndoAnswer>();
    types.visit::<EventHistoryLine>();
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
    let event_id = EventEntryId(7);
    let exception_id = EventEntryId(8);
    let recurrence_id = RecurrenceId::read("2026-10-05T09:30:00[Europe/Berlin]").unwrap();
    let reference = |identity, kind, exception| OccurrenceReference {
        identity,
        version: OccurrenceVersion::sample(Some(11), exception),
        kind,
    };
    let event = OccurrenceDetails {
        reference: reference(
            OccurrenceIdentity::of_event(event_id),
            EventKind::RecurringEvent,
            None,
        ),
        fingerprint: Some(EventFingerprint::sample(11)),
        calendar_id: CalendarId(2),
        title: "Dentist".to_owned(),
        shown_times: timed,
        location: StructuredText::from_plain_text("Main Street 1"),
        description: description.clone(),
        pinned_zone: Some("Europe/Berlin".to_owned()),
        repeat: Some(repeat),
        custom_repeat: true,
        repeat_editable: true,
        apart: None,
        has_guests: false,
        unsent_change: None,
        made_by: Some(SnapshotId(6)),
    };
    let unsent_since = date(5).and_hms_opt(7, 45, 0).unwrap().and_utc();
    let unsent_change = UnsentChange {
        since: unsent_since,
        send_failure: Some(SendFailure::ServerChanged),
    };
    let exception = OccurrenceDetails {
        reference: reference(
            OccurrenceIdentity::of_event(exception_id),
            EventKind::Exception,
            Some(12),
        ),
        has_guests: true,
        unsent_change: Some(unsent_change.clone()),
        ..event.clone()
    };
    let apart = OccurrenceDetails {
        reference: reference(
            OccurrenceIdentity::of_event(exception_id),
            EventKind::Single,
            Some(12),
        ),
        repeat: None,
        custom_repeat: false,
        repeat_editable: false,
        apart: Some(Apart::NamesNoOccurrence),
        ..event.clone()
    };
    let of_the_rule = OccurrenceDetails {
        reference: reference(
            OccurrenceIdentity {
                event: event_id,
                recurrence_id: Some(recurrence_id.clone()),
            },
            EventKind::RecurringEvent,
            None,
        ),
        fingerprint: None,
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
    let made_at = date(5).and_hms_opt(14, 2, 0).unwrap().and_utc();
    let undone = Undone {
        undo: SnapshotId(8),
        taken_back: SnapshotId(7),
        named_change: NamedChange {
            origin: SnapshotOrigin::Import,
            made_at,
        },
        title: Some("Dentist".to_owned()),
        changed: vec![ChangedIn {
            calendar: CalendarId(3),
            events: 2,
        }],
    };
    let later_change = LaterChange {
        event: exception_id,
        snapshot: SnapshotId(9),
        origin: SnapshotOrigin::UserAction {
            action: UserAction::Rescheduled,
        },
        replaced: false,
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
        named_change: NamedChange {
            origin: SnapshotOrigin::UserAction {
                action: UserAction::Deleted,
            },
            made_at,
        },
        title: None,
        uid: Some("dentist@example.org".into()),
        left_out: left_out_reasons
            .iter()
            .map(|reason| LeftOut {
                event: event_id,
                calendar: CalendarId(3),
                uid: "dentist@example.org".to_owned(),
                title: "Dentist".to_owned(),
                reason: reason.clone(),
            })
            .collect(),
        others: 2,
    };
    let schedule = ScheduleShown {
        shown_times: timed,
        repeat: Some(repeat),
        custom_repeat: false,
        excluded_dates: vec![date(19)],
    };
    let field_group_changes = [
        FieldGroupChange::Times {
            before: schedule.clone(),
            after: ScheduleShown {
                shown_times: all_day,
                repeat: None,
                excluded_dates: Vec::new(),
                ..schedule.clone()
            },
        },
        FieldGroupChange::Title {
            before: "Dentist".to_owned(),
            after: "Doctor".to_owned(),
        },
        FieldGroupChange::Location {
            before: String::new(),
            after: "Main Street 1".to_owned(),
        },
        FieldGroupChange::Description {
            before: "Agenda".to_owned(),
            after: String::new(),
        },
        FieldGroupChange::Unshown {
            of: ShownGroup::Times,
        },
    ];
    let history_changes = [
        EventHistoryChange::Appeared {
            title: "Dentist".to_owned(),
        },
        // Each Field Group once: the Times shown, so not the Unshown last.
        EventHistoryChange::Changed {
            changes: field_group_changes[..4].to_vec(),
        },
        EventHistoryChange::Deleted,
    ];
    let history_line = EventHistoryLine {
        made_at,
        origin: SnapshotOrigin::IncomingSync,
        of_recurring_event: true,
        change: history_changes[1].clone(),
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
        samples(&[event_id, exception_id]),
        samples(&[
            OccurrenceIdentity::of_event(event_id),
            OccurrenceIdentity {
                event: event_id,
                recurrence_id: Some(recurrence_id.clone()),
            },
        ]),
        samples(&[
            RecurrenceId::read("2026-10-19T09:30:00[Europe/Berlin]").unwrap(),
            RecurrenceId::read("2026-10-19T09:30:00").unwrap(),
            RecurrenceId::read("2026-10-19").unwrap(),
        ]),
        samples(&[all_day, timed]),
        samples(&[EventDraft {
            calendar_id: CalendarId(2),
            title: "Dentist".to_owned(),
            shown_times: timed,
            location: "Main Street 1".to_owned(),
            description: description.text.clone(),
            repeat: Some(repeat),
        }]),
        samples(&[
            OccurrenceVersion::sample(Some(11), None),
            OccurrenceVersion::sample(Some(11), Some(12)),
            OccurrenceVersion::sample(None, Some(12)),
        ]),
        samples(&[event.reference.clone(), exception.reference.clone()]),
        samples(&[event.clone(), exception, apart, of_the_rule]),
        samples(&[
            Occurrence {
                reference: OccurrenceReference {
                    identity: OccurrenceIdentity::of_event(EventEntryId(9)),
                    version: OccurrenceVersion::sample(Some(13), None),
                    kind: EventKind::Single,
                },
                calendar_id: CalendarId(2),
                title: "Holiday".to_owned(),
                shown_times: all_day,
                has_guests: false,
                unsent_since: None,
            },
            Occurrence {
                reference: reference(
                    OccurrenceIdentity::of_event(exception_id),
                    EventKind::Exception,
                    Some(12),
                ),
                calendar_id: CalendarId(2),
                title: "Dentist".to_owned(),
                shown_times: timed,
                has_guests: true,
                unsent_since: Some(unsent_since),
            },
            Occurrence {
                reference: reference(
                    OccurrenceIdentity {
                        event: event_id,
                        recurrence_id: Some(recurrence_id),
                    },
                    EventKind::RecurringEvent,
                    None,
                ),
                calendar_id: CalendarId(2),
                title: "Dentist".to_owned(),
                shown_times: timed,
                has_guests: false,
                unsent_since: None,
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
        samples(&[
            EventKind::Single,
            EventKind::RecurringEvent,
            EventKind::Exception,
        ]),
        samples(&[Apart::OfItsOwn, Apart::NamesNoOccurrence]),
        samples(&[
            ExceptionCounts {
                this_and_following: ScopeExceptions {
                    stay: 1,
                    dropped: 0,
                    cancelled_back: 0,
                },
                all: Some(ScopeExceptions {
                    stay: 2,
                    dropped: 1,
                    cancelled_back: 1,
                }),
                taken: TakenFields {
                    title: true,
                    location: false,
                    description: true,
                },
                own_values: TakenFields {
                    title: false,
                    location: false,
                    description: true,
                },
                fingerprint: EventFingerprint::sample(11),
            },
            ExceptionCounts {
                this_and_following: ScopeExceptions {
                    stay: 0,
                    dropped: 1,
                    cancelled_back: 2,
                },
                all: None,
                taken: TakenFields {
                    title: false,
                    location: true,
                    description: false,
                },
                own_values: TakenFields {
                    title: false,
                    location: true,
                    description: false,
                },
                fingerprint: EventFingerprint::sample(12),
            },
        ]),
        samples(&[ScopeExceptions {
            stay: 3,
            dropped: 2,
            cancelled_back: 1,
        }]),
        samples(&[TakenFields {
            title: true,
            location: true,
            description: false,
        }]),
        samples(&[
            ScopeChoice::This,
            ScopeChoice::ThisAndFollowing(WiderChoice {
                fingerprint: EventFingerprint::sample(11),
                exceptions_too: false,
                remove_dropped: true,
            }),
            ScopeChoice::All(WiderChoice {
                fingerprint: EventFingerprint::sample(11),
                exceptions_too: true,
                remove_dropped: false,
            }),
        ]),
        samples(&[WiderChoice {
            fingerprint: EventFingerprint::sample(11),
            exceptions_too: true,
            remove_dropped: false,
        }]),
        samples(&[EventFingerprint::sample(11)]),
        samples(&[StaleChoice::Refuse, StaleChoice::SaveMine]),
        samples(&[
            SavedEdit {
                event: EventEntryId(7),
                combined_with: vec![FieldGroup::Location],
            },
            SavedEdit {
                event: EventEntryId(7),
                combined_with: Vec::new(),
            },
        ]),
        samples(&[
            Meanwhile::Changed {
                groups: vec![FieldGroup::Times, FieldGroup::Title],
            },
            Meanwhile::Changed { groups: Vec::new() },
            Meanwhile::Deleted,
        ]),
        samples(&[
            FieldGroup::Times,
            FieldGroup::Title,
            FieldGroup::Location,
            FieldGroup::Description,
            FieldGroup::Unimplemented,
        ]),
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
        samples(&[ImportOutcome {
            imported: 40,
            updated: 2,
            skipped: 0,
            removed: 1,
            left_out: 1,
        }]),
        samples(&[SnapshotId(7)]),
        samples(&[
            UndoReply::Undone(undone.clone()),
            UndoReply::AsksFirst(asks_first.clone()),
        ]),
        samples(std::slice::from_ref(&undone.changed[0])),
        samples(&[undone.named_change, asks_first.named_change]),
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
        samples(&[history_line]),
        samples(&history_changes),
        samples(&field_group_changes),
        samples(&[schedule]),
        samples(&[
            ShownGroup::Times,
            ShownGroup::Title,
            ShownGroup::Location,
            ShownGroup::Description,
        ]),
        samples(&[
            SnapshotOrigin::UserAction {
                action: UserAction::Rescheduled,
            },
            SnapshotOrigin::Import,
            SnapshotOrigin::Undo,
            SnapshotOrigin::FirstSync,
            SnapshotOrigin::IncomingSync,
        ]),
        samples(&[
            UserAction::Created,
            UserAction::Edited,
            UserAction::Rescheduled,
            UserAction::MovedBetweenCalendars,
            UserAction::Deleted,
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
