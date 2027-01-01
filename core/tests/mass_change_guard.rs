//! The Mass-Change Guard (ticket 201, ADR 0019): an Outgoing Sync that would
//! change or delete unusually many Events on the server sends nothing and
//! pauses the Calendar, until the user chooses "Send" or undoes enough.
//! Tested against Radicale.

mod support;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use freecal_core::{
    ChangesToServer, CoreError, EventDraft, ExistingEvents, OverallState, Signal, StartedBy,
    SyncOutcome, SyncStatus, SyncStatuses,
};
use support::radicale::{Radicale, RewritingProxy};
use support::{
    OnServer, calendar, calendar_sync_status, ctrl_z, dentist, draft, event, ics, import, redo,
    reference,
};

/// The title and UID of the Event number `number`.
fn title(number: usize) -> String {
    format!("e{number:03}")
}

/// A `VEVENT` of the Event number `number`, titled `title`.
fn vevent(number: usize, title: &str) -> String {
    event(
        &self::title(number),
        "DTSTART:20261005T080000Z",
        "DTEND:20261005T090000Z",
    )
    .replace(
        &format!("SUMMARY:{}", self::title(number)),
        &format!("SUMMARY:{title}"),
    )
}

/// A file of the Events numbered from 0 up to `count`, their titles ending in
/// `ending`.
fn file(count: usize, ending: &str) -> Vec<u8> {
    let events: String = (0..count)
        .map(|number| vevent(number, &format!("{}{ending}", title(number))))
        .collect();
    ics(&events)
}

fn paused(to_change: u32, to_delete: u32) -> SyncStatus {
    SyncStatus::Paused {
        changes: ChangesToServer {
            to_change,
            to_delete,
        },
    }
}

impl OnServer {
    /// A writable Calendar with `count` Events on the server.
    fn holding(count: usize) -> Self {
        Self::with_numbered(count, Self::with_files)
    }

    /// (new term, code only) A writable Calendar with the Events numbered from
    /// 0 up to `count` on the server, which `arrange` puts there.
    fn with_numbered(count: usize, arrange: impl FnOnce(&[(&str, Vec<u8>)]) -> Self) -> Self {
        let titles: Vec<String> = (0..count).map(title).collect();
        let files: Vec<(&str, Vec<u8>)> = (titles.iter().enumerate())
            .map(|(number, title)| (title.as_str(), ics(&vevent(number, title))))
            .collect();
        arrange(&files).writable()
    }

    /// A writable Calendar with 11 Events on the server, reached through
    /// `proxy`, each renamed since and so paused.
    fn paused_through(proxy: &RewritingProxy) -> Self {
        let on_server = Self::with_numbered(11, |files| Self::through(proxy, files));
        on_server.rename_all(0..11);
        assert_eq!(on_server.synced(), paused(11, 0));
        on_server
    }

    fn overall(&self) -> OverallState {
        self.core.sync_statuses().unwrap().overall.state
    }

    /// What the Mass-Change Guard holds back, as the Calendar's last sync says,
    /// which ended with a Sync Error.
    fn held_back_by_a_failed_sync(&self) -> Option<ChangesToServer> {
        let report = calendar_sync_status(&self.core, self.work).report;
        assert!(
            matches!(report.status, SyncStatus::SyncError { .. }),
            "{report:?}"
        );
        match report.last_sync.unwrap().outcome {
            SyncOutcome::SyncError { held_back, .. } => held_back,
            outcome => panic!("{outcome:?}"),
        }
    }

    /// Renames the Event number `number`, adding `ending` to its title.
    fn rename(&self, number: usize, ending: &str) {
        let event = self.event(&title(number));
        self.core
            .edit_event(
                &reference(&self.core, event.reference.identity.event),
                EventDraft {
                    title: format!("{}{ending}", title(number)),
                    ..draft(self.work, "", event.shown_times)
                },
            )
            .unwrap();
    }

    fn rename_all(&self, numbers: std::ops::Range<usize>) {
        numbers.for_each(|number| self.rename(number, " here"));
    }

    fn delete(&self, title: &str) {
        let event = self.event(title).reference.identity.event;
        self.core
            .delete_event(&reference(&self.core, event))
            .unwrap();
    }

    /// Syncs the Account, and returns the Calendar's Sync Status.
    fn synced(&self) -> SyncStatus {
        self.core
            .sync_account(self.account, StartedBy::FreeCal)
            .unwrap();
        self.status(self.work)
    }

    /// "Send" in the dialog showing these numbers.
    fn send(&self, to_change: u32, to_delete: u32) -> Result<Option<ChangesToServer>, CoreError> {
        let shown = ChangesToServer {
            to_change,
            to_delete,
        };
        self.core.send_paused(self.work, shown)
    }

    /// How many Events on the server have a title ending in `ending`.
    fn served(&self, ending: &str) -> usize {
        self.radicale
            .event_names(&self.url)
            .iter()
            .filter(|name| {
                let name = name.strip_suffix(".ics").unwrap_or(name);
                self.on_the_server(name)
                    .lines()
                    .any(|line| line.starts_with("SUMMARY:") && line.ends_with(ending))
            })
            .count()
    }
}

#[test]
fn up_to_10_events_are_sent_and_an_11th_pauses_the_calendar() {
    let on_server = OnServer::holding(11);
    on_server.rename_all(0..10);
    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 10);

    on_server.rename(10, " there");
    (0..10).for_each(|number| {
        on_server.delete(&format!("{} here", title(number)));
    });

    assert_eq!(on_server.synced(), paused(1, 10));
    assert_eq!(on_server.served(" here"), 10);
    assert_eq!(on_server.served(" there"), 0);
    assert_eq!(on_server.unsent(on_server.work), 11);
}

#[test]
fn exactly_5_percent_of_what_the_server_holds_is_sent_and_more_pauses() {
    let on_server = OnServer::holding(220);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), SyncStatus::Synced);

    let on_server = OnServer::holding(219);
    // One the server doesn't hold yet is none of its share.
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    assert_eq!(on_server.served(" here"), 0);
    assert_eq!(on_server.served("Dentist"), 0);
}

#[test]
fn created_events_dont_count() {
    let on_server = OnServer::holding(1);
    for _ in 0..12 {
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
    }

    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert_eq!(on_server.served("Dentist"), 12);
}

/// A daily Recurring Event with an Exception on each of its first `exceptions`
/// days.
fn daily(exceptions: usize) -> Vec<u8> {
    let exceptions: String = (1..=exceptions)
        .map(|day| {
            format!(
                "BEGIN:VEVENT\nUID:daily\nSUMMARY:Moved {day}\n\
                 RECURRENCE-ID:202610{day:02}T080000Z\nDTSTART:202610{day:02}T100000Z\n\
                 DTEND:202610{day:02}T110000Z\nEND:VEVENT\n"
            )
        })
        .collect();
    ics(&format!(
        "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\nDTSTART:20261001T080000Z\n\
         DTEND:20261001T090000Z\nRRULE:FREQ=DAILY;COUNT=20\nEND:VEVENT\n{exceptions}"
    ))
}

#[test]
fn a_recurring_event_and_each_of_its_exceptions_count_as_one_each() {
    let on_server = OnServer::writable_with(&[("daily", daily(11))]);

    on_server.delete("Daily");

    assert_eq!(on_server.synced(), paused(0, 12));
}

#[test]
fn an_import_is_sent_without_a_pause_and_its_undo_and_redo_arent() {
    let on_server = OnServer::holding(12);
    import(
        &on_server.core,
        on_server.work,
        file(12, " imported"),
        ExistingEvents::Update,
    );
    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert_eq!(on_server.served(" imported"), 12);

    ctrl_z(&on_server.core);
    assert_eq!(on_server.synced(), paused(12, 0));
    on_server.send(12, 0).unwrap();
    assert_eq!(on_server.served(" imported"), 0);

    redo(&on_server.core);
    assert_eq!(on_server.synced(), paused(12, 0));
}

#[test]
fn what_an_import_deleted_counts_and_what_it_changed_doesnt() {
    let on_server = OnServer::writable_with(&[("daily", daily(11))]);
    let without_exceptions = String::from_utf8(daily(0)).unwrap();

    import(
        &on_server.core,
        on_server.work,
        without_exceptions
            .replace("SUMMARY:Daily", "SUMMARY:Imported")
            .into_bytes(),
        ExistingEvents::Update,
    );
    assert_eq!(on_server.unsent(on_server.work), 12);

    assert_eq!(on_server.synced(), paused(0, 11));
    assert!(on_server.on_the_server("daily").contains("Moved"));

    assert_eq!(on_server.send(0, 11).unwrap(), None);
    let sent = on_server.on_the_server("daily");
    assert!(sent.contains("SUMMARY:Imported") && !sent.contains("Moved"));
}

#[test]
fn an_import_edited_since_counts_whether_it_was_sent_or_not() {
    for sent in [true, false] {
        let on_server = OnServer::holding(11);
        import(
            &on_server.core,
            on_server.work,
            file(11, ""),
            ExistingEvents::Update,
        );
        import(
            &on_server.core,
            on_server.work,
            ics(&(0..11)
                .map(|number| {
                    vevent(number, &title(number))
                        .replace("END:VEVENT", "LOCATION:Room 1\nEND:VEVENT")
                })
                .collect::<String>()),
            ExistingEvents::Update,
        );
        if sent {
            assert_eq!(on_server.synced(), SyncStatus::Synced);
        }

        on_server.rename_all(0..11);

        assert_eq!(on_server.synced(), paused(11, 0), "sent: {sent}");
    }
}

#[test]
fn send_sends_once_and_the_next_outgoing_sync_is_checked_again() {
    let on_server = OnServer::holding(11);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));

    assert_eq!(on_server.send(11, 0).unwrap(), None);

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 11);
    for number in 0..11 {
        on_server.delete(&format!("{} here", title(number)));
    }
    assert_eq!(on_server.synced(), paused(0, 11));
}

#[test]
fn send_approves_only_the_numbers_shown() {
    let on_server = OnServer::holding(13);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));

    // More to change than shown, then more to delete, though fewer to change.
    on_server.rename(11, " here");
    let held_back = on_server.send(11, 0).unwrap();
    assert_eq!(
        held_back.map(|changes| SyncStatus::Paused { changes }),
        Some(paused(12, 0))
    );
    assert_eq!(on_server.status(on_server.work), paused(12, 0));
    on_server.delete("e011 here");
    assert!(on_server.send(12, 0).unwrap().is_some());
    assert_eq!(on_server.status(on_server.work), paused(11, 1));
    assert_eq!(on_server.served(" here"), 0);
    assert_eq!(on_server.radicale.event_names(&on_server.url).len(), 13);

    // Fewer than shown.
    ctrl_z(&on_server.core);
    ctrl_z(&on_server.core);
    assert_eq!(on_server.send(12, 1).unwrap(), None);
    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 11);
}

#[test]
fn send_sends_what_is_under_the_thresholds_whatever_was_shown() {
    let on_server = OnServer::holding(11);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    ctrl_z(&on_server.core);
    on_server.delete("e009 here");

    assert_eq!(on_server.send(11, 0).unwrap(), None);

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 9);
}

/// What a later sync holds back isn't taken for what "Send" held back.
#[test]
fn a_send_that_sent_says_so_though_a_sync_right_after_it_is_held_back() {
    let on_server = Arc::new(OnServer::holding(11));
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    let sender = Arc::downgrade(&on_server);
    let account_signals = AtomicUsize::new(0);
    on_server.harness.signals.on_receive(move |signal| {
        // The Account's second is the end of "Send".
        if matches!(signal, Signal::AccountSyncStatusChanged(_))
            && account_signals.fetch_add(1, Ordering::SeqCst) == 1
        {
            let on_server = sender.upgrade().unwrap();
            for number in 0..11 {
                on_server.delete(&format!("{} here", title(number)));
            }
            assert_eq!(on_server.synced(), paused(0, 11));
        }
    });

    assert_eq!(on_server.send(11, 0).unwrap(), None);

    assert_eq!(on_server.status(on_server.work), paused(0, 11));
    assert_eq!(on_server.served(" here"), 11);
}

#[test]
fn send_is_refused_on_a_calendar_that_isnt_paused() {
    let on_server = OnServer::holding(1);
    on_server.rename(0, " here");
    let home = calendar(&on_server.core, "Home").id;
    let before = on_server.core.sync_statuses().unwrap();
    on_server.harness.signals.clear();

    for id in [on_server.work, home] {
        let shown = ChangesToServer {
            to_change: 1,
            to_delete: 0,
        };
        let refused = on_server.core.send_paused(id, shown);
        assert!(matches!(refused, Err(CoreError::CalendarNotPaused)));
    }

    assert_eq!(on_server.served(" here"), 0);
    assert_eq!(on_server.core.sync_statuses().unwrap(), before);
    assert_eq!(on_server.harness.signals.received(), []);
}

#[test]
fn a_second_send_that_waited_for_the_first_is_refused() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::paused_through(&proxy);
    on_server.harness.signals.clear();
    let first_answer = proxy.hold_answer("SUMMARY:e000 here");

    std::thread::scope(|scope| {
        let first = scope.spawn(|| on_server.send(11, 0));
        first_answer.wait();
        let second = scope.spawn(|| on_server.send(11, 0));
        // The first's start says Syncing, then the second's, which waits.
        let calendar_signals = || {
            (on_server.harness.signals.received().iter())
                .filter(|signal| matches!(signal, Signal::CalendarSyncStatusChanged(_)))
                .count()
        };
        while calendar_signals() < 2 {
            std::thread::yield_now();
        }
        drop(first_answer);
        first.join().unwrap().unwrap();
        let second = second.join().unwrap();
        assert!(matches!(second, Err(CoreError::CalendarNotPaused)));
    });

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
}

/// Refused before it asked the server anything, a "Send" is no sync of the
/// Account either.
#[test]
fn a_refused_send_that_waited_leaves_the_accounts_sync_status() {
    let on_server = Arc::new(OnServer::holding(11));
    on_server.rename_all(0..11);
    on_server.synced();
    let after_the_pause = Arc::new(Mutex::new(None));
    let (reader, kept) = (Arc::downgrade(&on_server), after_the_pause.clone());
    let reacted = AtomicBool::new(false);
    on_server.harness.signals.on_receive(move |signal| {
        // As "Send" starts, a sync ends the pause before it.
        if matches!(signal, Signal::AccountSyncStatusChanged(_))
            && !reacted.swap(true, Ordering::SeqCst)
        {
            let on_server = reader.upgrade().unwrap();
            ctrl_z(&on_server.core);
            assert_eq!(on_server.synced(), SyncStatus::Synced);
            *kept.lock().unwrap() = Some(on_server.core.sync_statuses().unwrap());
            on_server.harness.clock.set("2026-10-03T18:00:00+02:00");
        }
    });

    let refused = on_server.send(11, 0);

    assert!(matches!(refused, Err(CoreError::CalendarNotPaused)));
    let account = |statuses: &SyncStatuses| {
        let status = (statuses.accounts.iter())
            .find(|status| status.account_id == on_server.account)
            .unwrap();
        status.report.last_sync.clone()
    };
    let before = after_the_pause.lock().unwrap().take().unwrap();
    assert!(account(&before).is_some());
    assert_eq!(
        account(&on_server.core.sync_statuses().unwrap()),
        account(&before)
    );
}

#[test]
fn a_paused_calendar_whose_incoming_sync_fails_says_both_and_can_still_be_sent() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::paused_through(&proxy);
    on_server.delete("e000 here");
    proxy.overload("sync-collection");

    let failed = (on_server.core).sync_account(on_server.account, StartedBy::FreeCal);

    assert!(matches!(
        failed,
        Err(CoreError::ServerRefused { status: 503, .. })
    ));
    let held_back = Some(ChangesToServer {
        to_change: 10,
        to_delete: 1,
    });
    assert_eq!(on_server.held_back_by_a_failed_sync(), held_back);
    assert_eq!(on_server.overall(), OverallState::SyncError);
    assert_eq!(on_server.served(" here"), 0);
    let on_server = on_server.relaunched();
    assert_eq!(on_server.held_back_by_a_failed_sync(), held_back);

    let sent = on_server.send(10, 1);

    assert!(matches!(
        sent,
        Err(CoreError::ServerRefused { status: 503, .. })
    ));
    assert_eq!(on_server.served(" here"), 10);
    assert_eq!(on_server.held_back_by_a_failed_sync(), None);
}

#[test]
fn a_send_the_server_fails_leaves_the_calendar_to_be_sent_again() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::paused_through(&proxy);
    proxy.overload("SUMMARY:");

    assert!(on_server.send(11, 0).is_err());

    assert_eq!(
        on_server.held_back_by_a_failed_sync(),
        Some(ChangesToServer {
            to_change: 11,
            to_delete: 0
        })
    );
    proxy.come_back();
    on_server.send(11, 0).unwrap();
    assert_eq!(on_server.served(" here"), 11);
    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
}

#[test]
fn a_pause_ranks_above_offline_overall() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::paused_through(&proxy);
    proxy.go_away();

    let failed = (on_server.core).sync_account(on_server.account, StartedBy::FreeCal);

    assert!(matches!(failed, Err(CoreError::ServerUnreachable { .. })));
    assert_eq!(on_server.status(on_server.work), paused(11, 0));
    assert_eq!(on_server.overall(), OverallState::Paused);
}

#[test]
fn a_pause_ends_once_the_user_undid_enough_and_its_numbers_follow() {
    let on_server = OnServer::holding(12);
    on_server.rename_all(0..12);
    assert_eq!(on_server.synced(), paused(12, 0));

    ctrl_z(&on_server.core);
    assert_eq!(on_server.synced(), paused(11, 0));

    ctrl_z(&on_server.core);
    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 10);
}

#[test]
fn a_paused_calendar_says_so_overall_while_it_syncs_and_after_a_relaunch() {
    let on_server = OnServer::holding(11);
    on_server.rename_all(0..11);
    on_server.synced();
    assert_eq!(on_server.overall(), OverallState::Paused);

    on_server.harness.signals.clear();
    on_server.synced();

    let reports: Vec<_> = (on_server.harness.signals.received().into_iter())
        .filter_map(|signal| match signal {
            Signal::CalendarSyncStatusChanged(status) => Some(status.report),
            _ => None,
        })
        .collect();
    let [while_syncing, ended] = reports.try_into().unwrap();
    assert_eq!(ended.status, paused(11, 0));
    assert_eq!(while_syncing.status, SyncStatus::Syncing { by_user: false });
    assert!(matches!(
        while_syncing.last_sync.unwrap().outcome,
        SyncOutcome::Paused {
            changes: ChangesToServer {
                to_change: 11,
                to_delete: 0
            }
        }
    ));
    // No Send Failure: the reason is the Calendar's Sync Status.
    let unsent_change = on_server.event("e000 here").unsent_change.unwrap();
    assert_eq!(unsent_change.send_failure, None);

    let on_server = on_server.relaunched();
    assert_eq!(on_server.status(on_server.work), paused(11, 0));
    assert_eq!(on_server.overall(), OverallState::Paused);
}

#[test]
fn a_paused_calendar_takes_in_incoming_syncs_however_large() {
    let on_server = OnServer::holding(24);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    for number in 11..24 {
        let renamed = format!("{} there", title(number));
        on_server.put(&title(number), ics(&vevent(number, &renamed)));
    }

    assert_eq!(on_server.synced(), paused(11, 0));

    let there = (on_server.titles().iter())
        .filter(|title| title.ends_with(" there"))
        .count();
    assert_eq!(there, 13);
}

#[test]
fn what_the_servers_version_replaced_isnt_counted() {
    let on_server = OnServer::holding(12);
    on_server.rename_all(0..12);
    for number in 0..3 {
        let renamed = format!("{} there", title(number));
        on_server.put(&title(number), ics(&vevent(number, &renamed)));
    }

    // Held back first, but 9 are left once the server's versions replaced 3.
    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert_eq!(on_server.unsent(on_server.work), 9);

    // So it asked for the sync that sends them.
    on_server.core.run_scheduled_syncs();
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.served(" here"), 9);
    assert_eq!(
        calendar_sync_status(&on_server.core, on_server.work)
            .report
            .status,
        SyncStatus::Synced
    );
}
