mod support;

use std::thread;

use freecal_core::{
    AccountId, CalDavLogin, Calendar, CalendarId, Core, CoreError, ErrorCode, FETCH_PAGE, Piece,
    Signal, SnapshotId, StartedBy, SyncStatus, link_allowed,
};
use support::radicale::{HeldAnswer, NewCalendar, Radicale, RewritingProxy, User};
use support::{
    Harness, OnServer, add_account, add_loaded_calendars, all_day, calendar_sync_status, date,
    dentist, details, event, ics, newest_snapshot, timed, titles, user_login,
};

fn server_calendar(radicale: &Radicale, user: &User) -> String {
    radicale.create_calendar(
        user,
        NewCalendar {
            name: Some("Work"),
            ..NewCalendar::default()
        },
    )
}

fn occurrences_changed(harness: &Harness, calendar_id: CalendarId) -> usize {
    harness
        .signals
        .received()
        .into_iter()
        .filter(|signal| {
            *signal
                == Signal::OccurrencesChanged {
                    calendar_ids: vec![calendar_id],
                }
        })
        .count()
}

#[test]
fn adding_a_calendar_pulls_its_events() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = server_calendar(radicale, &user);
    radicale.put_event(
        &user,
        &work,
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261005T070000Z",
            "DTEND:20261005T073000Z",
        )),
    );
    radicale.put_event(
        &user,
        &work,
        "offsite",
        ics(&event(
            "offsite",
            "DTSTART;VALUE=DATE:20261007",
            "DTEND;VALUE=DATE:20261009",
        )),
    );
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let account = add_account(&core, radicale, &user);

    let added = add_loaded_calendars(&core, account, &[work]);

    let occurrences = core
        .occurrences(date("2026-10-01"), date("2026-11-01"))
        .unwrap();
    assert_eq!(occurrences.len(), 2);
    let standup = details(&core, occurrences[0].reference.identity.event);
    assert_eq!(standup.calendar_id, added[0].id);
    assert_eq!(standup.title, "standup");
    assert_eq!(
        standup.shown_times,
        timed("2026-10-05T09:00:00", "2026-10-05T09:30:00")
    );
    let offsite = details(&core, occurrences[1].reference.identity.event);
    assert_eq!(offsite.shown_times, all_day("2026-10-07", "2026-10-09"));
}

#[test]
fn a_recurring_event_comes_with_its_exceptions() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = server_calendar(radicale, &user);
    radicale.put_event(
        &user,
        &work,
        "weekly",
        ics(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T070000Z\n\
             DTEND:20261005T080000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:weekly\nSUMMARY:Moved\nRECURRENCE-ID:20261012T070000Z\n\
             DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n",
        ),
    );
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let account = add_account(&core, radicale, &user);

    let added = add_loaded_calendars(&core, account, std::slice::from_ref(&work));

    assert_eq!(titles(&core, added[0].id), ["Weekly", "Moved", "Weekly"]);
    // The Recurring Event and its Exception refer to the object holding them.
    let occurrences = core
        .occurrences(date("2026-10-01"), date("2026-11-01"))
        .unwrap();
    let (etag, _) = radicale.get_event(&user, &work, "weekly");
    let held = |occurrence: usize| {
        harness
            .held_object(occurrences[occurrence].reference.identity.event)
            .expect("a Server Object")
    };
    assert!(held(0).href.ends_with("/weekly.ics"));
    assert_eq!(held(0).etag, Some(etag));
    assert_eq!(held(1), held(0));
}

/// (new term, code only) A new Core with a user's Account, whose server has
/// the Calendar "Work" with more Events than a page holds, reached through
/// `proxy`. The Calendar isn't added yet.
struct Large {
    user: User,
    /// Of the Calendar, without the proxy.
    url: String,
    proxy: RewritingProxy,
    harness: Harness,
    core: Core,
    account: AccountId,
}

impl Large {
    const EVENTS: usize = FETCH_PAGE + 1;

    fn new() -> Self {
        let radicale = Radicale::shared();
        let user = radicale.user();
        let url = server_calendar(radicale, &user);
        for index in 0..Self::EVENTS {
            let uid = format!("event-{index:03}");
            let held = event(&uid, "DTSTART:20261005T070000Z", "DTEND:20261005T073000Z");
            radicale.put_event(&user, &url, &uid, ics(&held));
        }
        let proxy = RewritingProxy::passthrough(radicale);
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = core
            .add_caldav_account(&CalDavLogin {
                url: proxy.url.clone(),
                ..user_login(radicale, &user)
            })
            .unwrap()
            .account
            .id;
        Self {
            user,
            url,
            proxy,
            harness,
            core,
            account,
        }
    }

    /// Adds the Calendar, which runs no sync.
    fn add(&self) -> Calendar {
        let url = self.core.available_calendars(self.account).unwrap()[0]
            .url
            .clone();
        self.core
            .add_calendars(self.account, &[url])
            .unwrap()
            .remove(0)
    }

    /// It after quitting FreeCal and launching it again.
    fn relaunched(self) -> Self {
        drop(self.core);
        let core = self.harness.open();
        Self { core, ..self }
    }

    /// Runs the syncs due, and calls `meanwhile` while the answer with the
    /// Calendar's second page is kept back.
    fn sync_with_the_second_page_held(&self, meanwhile: impl FnOnce()) {
        self.sync_with_the_first_page_held(|first| {
            let second = self.proxy.hold_answer("calendar-multiget");
            drop(first);
            second.wait();
            meanwhile();
        });
    }

    /// Runs the syncs due, and calls `meanwhile` with the answer with the
    /// Calendar's first page, kept back until it is dropped.
    fn sync_with_the_first_page_held(&self, meanwhile: impl FnOnce(HeldAnswer)) {
        let first = self.proxy.hold_answer("calendar-multiget");
        thread::scope(|scope| {
            let sync = scope.spawn(|| self.core.run_scheduled_syncs());
            first.wait();
            meanwhile(first);
            sync.join().unwrap();
        });
    }

    fn entry_versions(&self) -> Vec<i64> {
        (self.harness).read_local_store("SELECT COUNT(*) FROM entry_version")
    }

    fn sync_token(&self) -> Vec<Option<String>> {
        (self.harness).read_local_store(
            "SELECT sync_token FROM calendar JOIN account ON account.id = calendar.account_id \
             WHERE account.provider = 'caldav'",
        )
    }

    /// The Event Entries whose server's mark is on their current Entry
    /// Version.
    fn marked_as_current(&self) -> usize {
        self.harness
            .read_local_store::<i64>(
                "SELECT event_entry.id FROM event_entry JOIN current_entry_version AS current \
                 ON current.id = event_entry.server_version",
            )
            .len()
    }
}

#[test]
fn adding_a_calendar_stores_it_empty_without_fetching_its_events() {
    let large = Large::new();
    large.harness.signals.clear();

    let work = large.add();

    assert_eq!(large.proxy.requests_holding("calendar-multiget"), 0);
    assert!(large.core.list_calendars().unwrap().contains(&work));
    assert_eq!(large.entry_versions(), [0]);
    assert_eq!(large.sync_token(), [None]);
    let status = calendar_sync_status(&large.core, work.id);
    assert!(!status.has_synced);
    // "Calendars changed" once, and how the added Calendar stands.
    assert_eq!(
        large.harness.signals.received(),
        [
            Signal::CalendarsChanged,
            Signal::CalendarSyncStatusChanged(status)
        ]
    );
}

#[test]
fn a_first_sync_is_one_incoming_sync_snapshot_with_nothing_stored_before() {
    let large = Large::new();
    let work = large.add();
    let before = newest_snapshot(&large.harness);

    large.sync_with_the_second_page_held(|| {
        assert_eq!(large.entry_versions(), [0]);
        assert_eq!(large.sync_token(), [None]);
        let status = calendar_sync_status(&large.core, work.id);
        assert!(!status.has_synced);
        assert_eq!(status.report.status, SyncStatus::Syncing { by_user: true });
    });

    assert!(calendar_sync_status(&large.core, work.id).has_synced);
    assert_eq!(titles(&large.core, work.id).len(), Large::EVENTS);
    assert_eq!(large.marked_as_current(), Large::EVENTS);
    assert!(large.sync_token()[0].is_some());
    assert_eq!(
        newest_snapshot(&large.harness),
        SnapshotId(before.0 + 1),
        "one Snapshot"
    );
    assert_eq!(occurrences_changed(&large.harness, work.id), 1);
}

/// By the network, and then by FreeCal closing: the next Incoming Sync
/// fetches every page again.
#[test]
fn an_interrupted_first_sync_leaves_nothing_and_runs_again_from_the_beginning() {
    let large = Large::new();
    let work = large.add();

    large.sync_with_the_first_page_held(|_first| large.proxy.go_away());

    assert_eq!(large.entry_versions(), [0]);
    assert_eq!(large.sync_token(), [None]);
    assert!(!calendar_sync_status(&large.core, work.id).has_synced);

    large.proxy.come_back();
    let large = large.relaunched();
    assert!(!calendar_sync_status(&large.core, work.id).has_synced);
    let pages = large.proxy.requests_holding("calendar-multiget");
    large.core.run_scheduled_syncs();

    assert_eq!(large.proxy.requests_holding("calendar-multiget") - pages, 2);
    assert_eq!(titles(&large.core, work.id).len(), Large::EVENTS);
    assert!(calendar_sync_status(&large.core, work.id).has_synced);
}

/// Ticket 353: each page has to answer for what it was asked for.
#[test]
fn a_resource_left_out_of_the_second_page_fails_the_first_sync() {
    let large = Large::new();
    let work = large.add();

    large.sync_with_the_first_page_held(|_first| {
        let name = (0..Large::EVENTS)
            .map(|index| format!("event-{index:03}"))
            .find(|name| large.proxy.requests_holding(&format!("{name}.ics")) == 0)
            .expect("one on the second page");
        large.proxy.leave_out(&name);
    });

    assert_eq!(
        calendar_sync_status(&large.core, work.id).report.status,
        SyncStatus::SyncError {
            error: ErrorCode::ResourceLeftOut
        }
    );
    assert_eq!(large.entry_versions(), [0]);
    assert_eq!(large.sync_token(), [None]);
}

#[test]
fn an_event_created_while_its_calendar_loads_is_sent_after_the_first_sync() {
    let large = Large::new();
    let work = large.add();
    (large.core).set_calendar_read_only(work.id, false).unwrap();
    let on_server = || Radicale::shared().event_names(&large.url).len();

    large.sync_with_the_second_page_held(|| {
        large.core.create_event(dentist(work.id)).unwrap();
    });

    assert_eq!(titles(&large.core, work.id).len(), Large::EVENTS + 1);
    assert_eq!(on_server(), Large::EVENTS, "the First Sync sends nothing");
    let unsent = || {
        calendar_sync_status(&large.core, work.id)
            .report
            .unsent_changes
    };
    assert_eq!(unsent(), 1);

    large.core.run_scheduled_syncs();

    assert_eq!(on_server(), Large::EVENTS + 1);
    assert_eq!(unsent(), 0);
    assert_eq!(large.marked_as_current(), Large::EVENTS + 1);
}

/// Its own sync request and the First Sync's are one, which sends nothing.
#[test]
fn an_event_created_before_the_first_sync_begins_is_sent_right_after_it() {
    let large = Large::new();
    let work = large.add();
    (large.core).set_calendar_read_only(work.id, false).unwrap();
    large.core.create_event(dentist(work.id)).unwrap();
    let on_server = || Radicale::shared().event_names(&large.url).len();

    large.core.run_scheduled_syncs();
    assert_eq!(on_server(), Large::EVENTS, "the First Sync sends nothing");

    // Before the next Poll: the clock stands still.
    large.core.run_scheduled_syncs();
    assert_eq!(on_server(), Large::EVENTS + 1);
}

#[test]
fn a_calendar_removed_during_its_first_sync_fetches_no_further_page() {
    let large = Large::new();
    let work = large.add();

    large.sync_with_the_first_page_held(|_first| large.core.remove_calendar(work.id).unwrap());

    assert_eq!(large.proxy.requests_holding("calendar-multiget"), 1);
    assert_eq!(large.entry_versions(), [0]);
}

#[test]
fn a_calendar_removed_during_its_first_sync_stops_it() {
    let large = Large::new();
    let work = large.add();

    large.sync_with_the_second_page_held(|| large.core.remove_calendar(work.id).unwrap());

    assert!(!large.core.list_calendars().unwrap().contains(&work));
    assert_eq!(large.entry_versions(), [0]);
    let available = large.core.available_calendars(large.account).unwrap();
    assert_eq!(available.len(), 1, "it is available again");
}

/// Adding the Calendar worked; its First Sync's failure is shown on it.
#[test]
fn a_first_sync_that_fails_is_the_calendars_sync_error() {
    let large = Large::new();
    let work = large.add();
    Radicale::shared().delete_calendar(&large.user, &large.url);

    large.core.run_scheduled_syncs();

    let status = calendar_sync_status(&large.core, work.id);
    assert!(!status.has_synced);
    assert!(
        matches!(
            status.report.status,
            SyncStatus::SyncError {
                error: ErrorCode::ServerRefused { status: 404, .. }
            }
        ),
        "{status:?}"
    );
}

/// After a reset of the sync token, and on a server that gives no ETags:
/// the next sync fetches every resource again. Where nothing changed, it
/// makes no Snapshot.
#[test]
fn a_reset_sync_token_and_a_server_without_etags_make_a_sync_a_full_fetch() {
    let standup = event(
        "standup",
        "DTSTART:20261005T070000Z",
        "DTEND:20261005T073000Z",
    );
    let forms = [
        "UPDATE calendar SET sync_token = 'http://radicale.org/ns/sync/unknown' \
         WHERE sync_token IS NOT NULL",
        "UPDATE caldav_server_object SET etag = NULL",
    ];
    for form in forms {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::through(&proxy, &[("standup", ics(&standup))]);
        on_server.harness.arrange_local_store(form);
        let fetched = proxy.requests_holding("standup.ics");
        let before = newest_snapshot(&on_server.harness);

        on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();

        assert_eq!(proxy.requests_holding("standup.ics") - fetched, 1, "{form}");
        assert_eq!(newest_snapshot(&on_server.harness), before, "{form}");
        assert_eq!(on_server.titles(), ["standup"]);
    }
}

/// It gives a sync token, which FreeCal doesn't rely on.
#[test]
fn a_server_without_etags_is_asked_for_its_whole_calendar() {
    let standup = event(
        "standup",
        "DTSTART:20261005T070000Z",
        "DTEND:20261005T073000Z",
    );
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("standup", ics(&standup))]);
    on_server
        .harness
        .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");

    on_server
        .core
        .sync_account(on_server.account, StartedBy::FreeCal)
        .unwrap();

    assert_eq!(proxy.requests_holding("sync-collection"), 0);
}

/// The First Sync, with no ETags to compare yet, is a Full Fetch. After it,
/// the ETags tell what is new or changed, and the listing what went.
#[test]
fn a_server_without_sync_tokens_is_asked_only_for_what_its_etags_say_changed() {
    let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
    let at_seven = |uid, title: &str| {
        let times = "DTSTART:20261005T070000Z\nDTEND:20261005T073000Z";
        ics(&format!(
            "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\n{times}\nEND:VEVENT\n"
        ))
    };
    let names = ["standup", "review", "lunch", "dentist"];
    let fetches = || names.map(|name| proxy.requests_holding(&format!("/{name}.ics")));
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", at_seven("standup", "Standup")),
            ("review", at_seven("review", "Review")),
            ("lunch", at_seven("lunch", "Lunch")),
        ],
    );
    let sync = || {
        (on_server.core)
            .sync_account(on_server.account, StartedBy::FreeCal)
            .unwrap();
    };
    assert_eq!(fetches(), [1, 1, 1, 0]);
    let before = newest_snapshot(&on_server.harness);

    sync();
    assert_eq!(fetches(), [1, 1, 1, 0], "nothing changed");
    assert_eq!(newest_snapshot(&on_server.harness), before);

    on_server.put("review", at_seven("review", "Review moved"));
    on_server.delete_on_the_server("lunch");
    on_server.put("dentist", at_seven("dentist", "Dentist"));
    sync();

    assert_eq!(fetches(), [1, 2, 1, 1]);
    let mut titles = on_server.titles();
    titles.sort();
    assert_eq!(titles, ["Dentist", "Review moved", "Standup"]);
    assert_eq!(
        newest_snapshot(&on_server.harness),
        SnapshotId(before.0 + 1),
        "one Snapshot"
    );
    assert_eq!(proxy.requests_holding("sync-collection"), 0);
}

/// What a whole listing doesn't name is gone from the server, so one that isn't
/// whole makes the sync fail: cut off, without the Calendar itself, or said by
/// the server to be cut short (507).
#[test]
fn a_listing_cut_short_takes_no_event_for_gone() {
    let response = |href: &str, kind: &str, status: &str| {
        format!(
            "<response><href>{href}</href><propstat><prop><resourcetype>{kind}</resourcetype>\
             </prop><status>HTTP/1.1 200 OK</status></propstat></response>{status}"
        )
    };
    let multistatus = |inner: &str| {
        format!(
            "<multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">\
             {inner}</multistatus>"
        )
    };
    let calendar = response("./", "<collection/><C:calendar/>", "");
    let too_long = "<response><href>./</href>\
                    <status>HTTP/1.1 507 Insufficient Storage</status></response>";
    let whole = multistatus(&calendar);
    let answers = [
        String::new(),
        whole.replace("</multistatus>", ""),
        multistatus(""),
        multistatus(&response("inner/", "<collection/>", "")),
        multistatus(&response("./", "<collection/><C:calendar/>", too_long)),
    ];
    let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
    let times = ("DTSTART:20261005T070000Z", "DTEND:20261005T073000Z");
    let standup = ics(&event("standup", times.0, times.1));
    let on_server = OnServer::through(&proxy, &[("standup", standup)]);
    let sync = || (on_server.core).sync_account(on_server.account, StartedBy::FreeCal);

    for answer in &answers {
        proxy.answer_instead("sync-token", answer);

        let synced = sync();

        assert!(synced.is_err(), "{answer}");
        assert_eq!(on_server.titles(), ["standup"], "{answer}");
    }

    // Whole and without a member: the Event is gone.
    proxy.answer_instead("sync-token", &whole);
    sync().unwrap();
    assert_eq!(on_server.titles(), Vec::<String>::new());

    proxy.answer_again();
    sync().unwrap();
    assert_eq!(on_server.titles(), ["standup"]);
}

/// The listing says that an Event went, but the fetch of another fails.
#[test]
fn a_fetch_that_fails_after_the_listing_takes_no_event_for_gone() {
    let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
    let times = ("DTSTART:20261005T070000Z", "DTEND:20261005T073000Z");
    let at_seven = |uid| ics(&event(uid, times.0, times.1));
    let on_server = OnServer::through(&proxy, &[("standup", at_seven("standup"))]);
    on_server.delete_on_the_server("standup");
    on_server.put("review", at_seven("review"));
    proxy.overload("calendar-multiget");

    let synced = (on_server.core).sync_account(on_server.account, StartedBy::FreeCal);

    assert!(synced.is_err());
    assert_eq!(on_server.titles(), ["standup"]);
}

#[test]
fn an_overloaded_server_isnt_asked_for_a_full_fetch() {
    let standup = event(
        "standup",
        "DTSTART:20261005T070000Z",
        "DTEND:20261005T073000Z",
    );
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("standup", ics(&standup))]);
    let fetched = proxy.requests_holding("calendar-multiget");
    proxy.overload("sync-collection");

    let synced = on_server
        .core
        .sync_account(on_server.account, StartedBy::FreeCal);

    assert!(
        matches!(synced, Err(CoreError::ServerRefused { status: 503, .. })),
        "{synced:?}"
    );
    assert_eq!(proxy.requests_holding("calendar-multiget"), fetched);
}

#[test]
fn a_calendar_with_no_events_sends_no_occurrences_changed() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = server_calendar(radicale, &user);
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let account = add_account(&core, radicale, &user);
    harness.signals.clear();

    add_loaded_calendars(&core, account, &[work]);

    assert!(
        !harness
            .signals
            .received()
            .iter()
            .any(|signal| matches!(signal, Signal::OccurrencesChanged { .. }))
    );
}

#[test]
fn an_event_the_server_holds_that_freecal_cant_read_is_left_out() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = radicale.create_calendar(
        &user,
        NewCalendar {
            name: Some("Work"),
            components: &["VEVENT", "VTODO"],
            ..NewCalendar::default()
        },
    );
    // Valid on the server, but not an Event.
    radicale.put_event(
        &user,
        &work,
        "todo",
        ics("BEGIN:VTODO\nUID:todo\nSUMMARY:Todo\nEND:VTODO\n"),
    );
    radicale.put_event(
        &user,
        &work,
        "standup",
        ics(&event(
            "standup",
            "DTSTART:20261005T070000Z",
            "DTEND:20261005T073000Z",
        )),
    );
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let account = add_account(&core, radicale, &user);

    let added = add_loaded_calendars(&core, account, &[work]);

    assert_eq!(titles(&core, added[0].id), ["standup"]);
    assert_eq!(occurrences_changed(&harness, added[0].id), 1);
}

mod floating_times {
    use super::*;

    const NEW_YORK: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n\
        BEGIN:VTIMEZONE\r\nTZID:America/New_York\r\nBEGIN:STANDARD\r\n\
        DTSTART:19701101T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\n\
        TZOFFSETFROM:-0400\r\nTZOFFSETTO:-0500\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\n\
        DTSTART:19700308T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\n\
        TZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
        END:VCALENDAR\r\n";

    fn floating_standup(radicale: &Radicale, user: &User, calendar: &str) {
        radicale.put_event(
            user,
            calendar,
            "standup",
            ics(&event(
                "standup",
                "DTSTART:20261005T090000",
                "DTEND:20261005T093000",
            )),
        );
    }

    #[test]
    fn are_pinned_to_the_calendars_own_time_zone() {
        let radicale = Radicale::shared();
        let user = radicale.user();
        let work = radicale.create_calendar(
            &user,
            NewCalendar {
                name: Some("Work"),
                timezone: Some(NEW_YORK),
                ..NewCalendar::default()
            },
        );
        floating_standup(radicale, &user, &work);
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, radicale, &user);

        add_loaded_calendars(&core, account, &[work]);

        let occurrences = core
            .occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap();
        let standup = details(&core, occurrences[0].reference.identity.event);
        assert_eq!(standup.pinned_zone.as_deref(), Some("America/New_York"));
        assert_eq!(
            standup.shown_times,
            timed("2026-10-05T15:00:00", "2026-10-05T15:30:00")
        );
    }

    #[test]
    fn are_pinned_to_the_display_time_zone_without_one() {
        let radicale = Radicale::shared();
        let user = radicale.user();
        let work = server_calendar(radicale, &user);
        floating_standup(radicale, &user, &work);
        let harness = Harness::new();
        harness.clock.set_time_zone("Asia/Tokyo");
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, radicale, &user);

        add_loaded_calendars(&core, account, &[work]);

        let occurrences = core
            .occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap();
        let standup = details(&core, occurrences[0].reference.identity.event);
        assert_eq!(standup.pinned_zone.as_deref(), Some("Asia/Tokyo"));
        assert_eq!(
            standup.shown_times,
            timed("2026-10-05T09:00:00", "2026-10-05T09:30:00")
        );
    }
}

mod hostile {
    use super::*;
    use icalendar::{Component, EventLike};

    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../../fixtures/hostile-event.json")).unwrap()
    }

    fn field(name: &str) -> String {
        fixture()[name].as_str().unwrap().to_owned()
    }

    /// Radicale holding the hostile Event in the Calendar at the URL it
    /// returns, as the object "hostile", for the user it returns.
    fn on_radicale() -> (User, String) {
        let radicale = Radicale::shared();
        let user = radicale.user();
        let work = server_calendar(radicale, &user);
        let file = icalendar::Calendar::new()
            .push(
                icalendar::Event::new()
                    .uid("hostile")
                    .summary(&field("title"))
                    .location(&field("location"))
                    .description(&field("description"))
                    .starts(support::time("2026-10-05T09:00:00"))
                    .ends(support::time("2026-10-05T10:00:00"))
                    .done(),
            )
            .done()
            .to_string()
            .into_bytes();
        radicale.put_event(&user, &work, "hostile", file);
        (user, work)
    }

    #[test]
    fn it_is_pulled_and_stored_as_text_and_allowed_links() {
        let radicale = Radicale::shared();
        let (user, work) = on_radicale();
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, radicale, &user);

        add_loaded_calendars(&core, account, &[work]);

        let occurrences = core
            .occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap();
        let event = details(&core, occurrences[0].reference.identity.event);
        // CalDAV's XML turns line breaks into `\n` (XML 1.0, 2.11).
        assert_eq!(event.title, field("title").replace("\r\n", "\n"));
        assert_eq!(event.location.text, field("location"));
        assert_eq!(
            serde_json::to_value(&event.description).unwrap(),
            fixture()["expected"]["html"]
        );
        assert_eq!(
            serde_json::to_value(&event.location).unwrap(),
            fixture()["expected"]["location"]
        );
        for piece in event
            .description
            .paragraphs
            .iter()
            .chain(&event.location.paragraphs)
            .flatten()
        {
            if let Piece::Link { url, .. } = piece {
                assert!(link_allowed(url), "{url:?} must not be a link");
            }
        }
    }

    #[test]
    fn its_server_object_is_kept_with_its_href_and_etag() {
        let radicale = Radicale::shared();
        let (user, work) = on_radicale();
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, radicale, &user);

        add_loaded_calendars(&core, account, std::slice::from_ref(&work));

        let occurrences = core
            .occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap();
        let stored = harness
            .held_object(occurrences[0].reference.identity.event)
            .unwrap();
        let (etag, _) = radicale.get_event(&user, &work, "hostile");
        assert_eq!(stored.etag, Some(etag));
        assert!(stored.href.ends_with("/hostile.ics"), "{}", stored.href);
    }
}
