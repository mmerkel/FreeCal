mod support;

use std::sync::{Arc, Mutex, Weak};

use freecal_core::{CalendarId, Core, FIRST_SYNC_PAGE, Piece, Signal, SyncStatus, link_allowed};
use support::radicale::{NewCalendar, Radicale, User};
use support::{Harness, add_account, all_day, date, details, event, ics, timed, titles};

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

    let added = core.add_calendars(account, &[work]).unwrap();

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

    let added = core
        .add_calendars(account, std::slice::from_ref(&work))
        .unwrap();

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

#[test]
fn the_first_sync_commits_page_by_page_and_reports_that_it_runs() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = server_calendar(radicale, &user);
    for index in 0..=FIRST_SYNC_PAGE {
        let uid = format!("event-{index:03}");
        radicale.put_event(
            &user,
            &work,
            &uid,
            ics(&event(
                &uid,
                "DTSTART:20261005T070000Z",
                "DTEND:20261005T073000Z",
            )),
        );
    }
    let harness = Harness::new();
    let core = Arc::new(harness.open_without_starting_calendars());
    let account = add_account(&core, radicale, &user);
    // What a subscriber reading the core on each Signal sees: whether the
    // Calendar's Sync Status says it is on its first sync, and how many of
    // its Events are there.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let reader: Weak<Core> = Arc::downgrade(&core);
    let record = seen.clone();
    harness.signals.on_receive(move |signal| {
        let core = reader.upgrade().unwrap();
        let first_sync = core
            .sync_statuses()
            .unwrap()
            .calendars
            .pop()
            .is_some_and(|calendar| {
                calendar.first_sync_unfinished
                    && matches!(calendar.report.status, SyncStatus::Syncing { .. })
            });
        let events = core
            .occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap()
            .len();
        let kind = match signal {
            Signal::CalendarsChanged => "calendars changed",
            Signal::OccurrencesChanged { .. } => "occurrences changed",
            Signal::AccountSyncStatusChanged(_) => "account sync status changed",
            Signal::CalendarSyncStatusChanged(_) => "calendar sync status changed",
            Signal::DateChanged { .. } => "date changed",
        };
        record.lock().unwrap().push((kind, first_sync, events));
    });
    harness.signals.clear();

    core.add_calendars(account, &[work]).unwrap();

    assert_eq!(
        *seen.lock().unwrap(),
        [
            ("calendars changed", true, 0),
            ("calendar sync status changed", true, 0),
            ("account sync status changed", true, 0),
            ("occurrences changed", true, FIRST_SYNC_PAGE),
            ("occurrences changed", true, FIRST_SYNC_PAGE + 1),
            ("calendar sync status changed", false, FIRST_SYNC_PAGE + 1),
            ("account sync status changed", false, FIRST_SYNC_PAGE + 1),
        ]
    );
}

#[test]
fn a_calendar_removed_during_its_first_sync_stops_it() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let work = server_calendar(radicale, &user);
    for index in 0..=FIRST_SYNC_PAGE {
        let uid = format!("event-{index:03}");
        radicale.put_event(
            &user,
            &work,
            &uid,
            ics(&event(
                &uid,
                "DTSTART:20261005T070000Z",
                "DTEND:20261005T073000Z",
            )),
        );
    }
    let harness = Harness::new();
    let core = Arc::new(harness.open_without_starting_calendars());
    let account = add_account(&core, radicale, &user);
    let reader: Weak<Core> = Arc::downgrade(&core);
    harness.signals.on_receive(move |signal| {
        if let Signal::OccurrencesChanged { calendar_ids } = signal {
            let core = reader.upgrade().unwrap();
            #[expect(clippy::let_underscore_must_use, reason = "a later Signal may find the Calendar removed already; the test checks that removing it during a Signal works")]
            let _ = core.remove_calendar(calendar_ids[0]);
        }
    });

    core.add_calendars(account, std::slice::from_ref(&work))
        .unwrap();

    assert_eq!(core.list_calendars().unwrap(), []);
    assert_eq!(
        core.occurrences(date("2026-10-05"), date("2026-10-06"))
            .unwrap(),
        []
    );
    assert_eq!(
        core.available_calendars(account).unwrap()[0].url,
        work,
        "it is available again"
    );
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

    core.add_calendars(account, &[work]).unwrap();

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

    let added = core.add_calendars(account, &[work]).unwrap();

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

        core.add_calendars(account, &[work]).unwrap();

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

        core.add_calendars(account, &[work]).unwrap();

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

        core.add_calendars(account, &[work]).unwrap();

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

        core.add_calendars(account, std::slice::from_ref(&work))
            .unwrap();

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
