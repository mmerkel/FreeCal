//! The Mass-Change Guard (ticket 201, ADR 0019): an Outgoing Sync that would
//! change or delete unusually many Events on the server sends nothing and
//! pauses the Calendar, until the user chooses "Send" or undoes enough.
//! Tested against Radicale.

mod support;

use freecal_core::{
    CoreError, EventDraft, ExistingEvents, OverallState, ServerChanges, Signal, StartedBy,
    SyncOutcome, SyncStatus,
};
use support::radicale::{NewCalendar, Radicale, RewritingProxy};
use support::{
    OnServer, calendar, calendar_sync_status, ctrl_z, dentist, draft, event, ics, import, redo,
    reference, write_files,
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
        changes: ServerChanges {
            to_change,
            to_delete,
        },
    }
}

impl OnServer {
    /// A writable Calendar with `count` Events on the server.
    fn holding(count: usize) -> Self {
        let files: Vec<(String, Vec<u8>)> = (0..count)
            .map(|number| (title(number), ics(&vevent(number, &title(number)))))
            .collect();
        let files: Vec<(&str, Vec<u8>)> = (files.iter())
            .map(|(name, ics)| (name.as_str(), ics.clone()))
            .collect();
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            None,
            write_files(&files),
        )
        .writable()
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
    assert!(!on_server.radicale.event_names(&on_server.url).is_empty());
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
    on_server.core.send_paused(on_server.work).unwrap();
    assert_eq!(on_server.served(" imported"), 0);

    redo(&on_server.core);
    assert_eq!(on_server.synced(), paused(12, 0));
}

#[test]
fn what_an_import_deleted_doesnt_count() {
    let on_server = OnServer::writable_with(&[("daily", daily(12))]);

    import(
        &on_server.core,
        on_server.work,
        daily(0),
        ExistingEvents::Update,
    );
    assert_eq!(on_server.unsent(on_server.work), 12);

    assert_eq!(on_server.synced(), SyncStatus::Synced);
    assert!(!on_server.on_the_server("daily").contains("Moved"));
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
    let on_server = OnServer::holding(12);
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    on_server.rename(11, " here");

    on_server.core.send_paused(on_server.work).unwrap();

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    assert_eq!(on_server.served(" here"), 12);
    for number in 0..11 {
        on_server.delete(&format!("{} here", title(number)));
    }
    assert_eq!(on_server.synced(), paused(0, 11));
}

#[test]
fn send_is_refused_on_a_calendar_that_isnt_paused() {
    let on_server = OnServer::holding(1);
    on_server.rename(0, " here");
    let home = calendar(&on_server.core, "Home").id;
    let before = on_server.core.sync_statuses().unwrap();
    on_server.harness.signals.clear();

    for id in [on_server.work, home] {
        let refused = on_server.core.send_paused(id);
        assert!(matches!(refused, Err(CoreError::CalendarNotPaused)));
    }

    assert_eq!(on_server.served(" here"), 0);
    assert_eq!(on_server.core.sync_statuses().unwrap(), before);
    assert_eq!(on_server.harness.signals.received(), []);
}

#[test]
fn a_second_send_that_waited_for_the_first_is_refused() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &(0..11)
            .map(title)
            .collect::<Vec<_>>()
            .iter()
            .enumerate()
            .map(|(number, name)| (name.as_str(), ics(&vevent(number, name))))
            .collect::<Vec<_>>(),
    )
    .writable();
    on_server.rename_all(0..11);
    assert_eq!(on_server.synced(), paused(11, 0));
    let first_answer = proxy.hold_answer("SUMMARY:e000 here");

    std::thread::scope(|scope| {
        let first = scope.spawn(|| on_server.core.send_paused(on_server.work));
        first_answer.wait();
        let second = scope.spawn(|| on_server.core.send_paused(on_server.work));
        // The second counts as running once it waits.
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(first_answer);
        first.join().unwrap().unwrap();
        let second = second.join().unwrap();
        assert!(matches!(second, Err(CoreError::CalendarNotPaused)));
    });

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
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
    let overall = |on_server: &OnServer| on_server.core.sync_statuses().unwrap().overall.state;
    assert_eq!(overall(&on_server), OverallState::Paused);

    on_server.harness.signals.clear();
    on_server.synced();

    let while_syncing = (on_server.harness.signals.received().into_iter())
        .find_map(|signal| match signal {
            Signal::CalendarSyncStatusChanged(status) => Some(status.report),
            _ => None,
        })
        .unwrap();
    assert_eq!(while_syncing.status, SyncStatus::Syncing { by_user: false });
    assert!(matches!(
        while_syncing.last_sync.unwrap().outcome,
        SyncOutcome::Paused {
            changes: ServerChanges {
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
    assert_eq!(overall(&on_server), OverallState::Paused);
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
