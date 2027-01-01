//! The CalDAV Sender (ticket 127): every sync of an Account sends the
//! Unsent Changes of its writable CalDAV Calendars, with conditional
//! requests, before their Incoming Syncs. A change is sent right after it
//! is made, and a server refusing writes is a Sync Error of the Calendar
//! (ticket 124). Tested against Radicale.

mod support;

use support::reference;

use freecal_core::{
    CalendarId, Core, ErrorCode, EventDraft, EventEntryId, Occurrence, RepeatEnd, Scope,
    ShownTimes, Signal, SnapshotId, StartedBy, SyncStatus,
};
use support::radicale::{NewCalendar, Radicale, RewritingProxy};
use support::{
    Harness, OnServer, add_account, date, dentist, details, draft, ics, newest_snapshot, on,
    put_events, timed, yoga,
};

impl OnServer {
    /// A writable Calendar with `events` (name, iCalendar object) on the
    /// server first.
    fn writable_with(events: &[(&str, Vec<u8>)]) -> Self {
        Self::with(events).writable()
    }

    /// Like [`OnServer::writable_with`], with `files` written straight into
    /// the server's storage, as Radicale refuses a second resource holding
    /// one UID.
    fn writable_with_files(files: &[(&str, Vec<u8>)]) -> Self {
        Self::with_files(files).writable()
    }

    /// Like [`OnServer::writable_with`], reaching the server through
    /// `proxy`.
    fn through(proxy: &RewritingProxy, events: &[(&str, Vec<u8>)]) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            Some(&proxy.url),
            put_events(events),
        )
        .writable()
    }

    /// A second writable Calendar "Home" of the same Account, synced.
    fn add_home(&self) -> (CalendarId, String) {
        let url = self.radicale.create_calendar(
            &self.user,
            NewCalendar {
                name: Some("Home"),
                ..NewCalendar::default()
            },
        );
        let home = self
            .core
            .add_calendars(self.account, std::slice::from_ref(&url))
            .unwrap()[0]
            .id;
        self.core.set_calendar_read_only(home, false).unwrap();
        (home, url)
    }

    /// Syncs the Account, and returns the Snapshots its Calendars' syncs
    /// made.
    fn sync(&self) -> Vec<SnapshotId> {
        let before = newest_snapshot(&self.harness);
        self.core
            .sync_account(self.account, StartedBy::FreeCal)
            .unwrap();
        self.harness
            .read_local_store::<i64>(&format!(
                "SELECT id FROM snapshot WHERE id > {} ORDER BY id",
                before.0
            ))
            .into_iter()
            .map(SnapshotId)
            .collect()
    }

    /// Renames the Event titled `title` to `new_title`, moving it to the
    /// Calendar `calendar_id`.
    fn edit(&self, title: &str, new_title: &str, calendar_id: CalendarId) {
        let event = self.event(title);
        self.core
            .edit_event(
                &reference(&self.core, event.reference.identity.event),
                EventDraft {
                    title: new_title.to_owned(),
                    ..draft(calendar_id, "", event.shown_times)
                },
            )
            .unwrap();
    }

    /// The ETag and text the server serves the resource at `href` with, a
    /// resource of the Calendar at `calendar`.
    fn served(&self, calendar: &str, href: &str) -> (String, String) {
        let name = href
            .rsplit('/')
            .next()
            .and_then(|name| name.strip_suffix(".ics"))
            .expect("an href ending in .ics");
        self.radicale.get_event(&self.user, calendar, name)
    }

    /// The text of the resource `name` of the Calendar "Work" on the server.
    fn on_server(&self, name: &str) -> String {
        self.radicale.get_event(&self.user, &self.url, name).1
    }

    /// Runs the syncs FreeCal launches with, and forgets their Signals.
    fn launched(&self) {
        self.core.run_scheduled_syncs();
        self.harness.signals.clear();
    }

    /// Runs the syncs the Sync Scheduler finds due, and returns the
    /// Calendars that synced, in order.
    fn run_scheduled_syncs(&self) -> Vec<CalendarId> {
        self.harness.signals.clear();
        self.core.run_scheduled_syncs();
        self.harness
            .signals
            .received()
            .into_iter()
            .filter_map(|signal| match signal {
                Signal::CalendarSyncStatusChanged(status) => match status.report.status {
                    SyncStatus::Syncing { .. } => Some(status.calendar_id),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// What the Calendar shows, as [`shows`].
    fn shows(&self, calendar_id: CalendarId) -> Vec<(String, ShownTimes)> {
        shows(&self.core, calendar_id)
    }

    /// What a second client shows of the Calendar at `url` after its First
    /// Sync, a whole listing of what the server holds.
    fn another_client_shows(&self, url: &str) -> Vec<(String, ShownTimes)> {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, self.radicale, &self.user);
        let calendar = core.add_calendars(account, &[url.to_owned()]).unwrap()[0].id;
        shows(&core, calendar)
    }

    /// Asserts that a second client reads back from the server what the
    /// Calendar `calendar_id` at `url` shows, and that nothing waits.
    fn assert_read_back(&self, calendar_id: CalendarId, url: &str) {
        assert_eq!(self.unsent(calendar_id), 0);
        assert_eq!(self.status(calendar_id), SyncStatus::Synced);
        assert_eq!(self.another_client_shows(url), self.shows(calendar_id));
    }

    /// The names of the resources the Calendar at `url` holds on the server.
    fn names(&self, url: &str) -> Vec<String> {
        self.radicale.event_names(url)
    }

    /// The one Occurrence the Calendar shows on `date`.
    fn on(&self, date: &str) -> Occurrence {
        on(&self.core, date)
    }

    /// Yoga as [`yoga`] with `count` Occurrences, created in "Work" and sent.
    fn with_yoga(count: u32) -> (Self, EventEntryId) {
        let on_server = Self::writable_with(&[]);
        let id = yoga(&on_server.core, on_server.work, RepeatEnd::Count { count });
        on_server.sync();
        assert_eq!(on_server.names(&on_server.url).len(), 1);
        (on_server, id)
    }

    /// Renames the Occurrence on `date` to `title`, in `scope`.
    fn rename(&self, date: &str, scope: Scope, title: &str) {
        let occurrence = self.on(date);
        let event = details(&self.core, occurrence.reference.identity.event);
        self.core
            .edit_occurrence(
                &reference(&self.core, &occurrence.reference.identity),
                crate::support::choice(&self.core, &occurrence.reference.identity, scope, false),
                EventDraft {
                    title: title.to_owned(),
                    repeat: event.repeat,
                    ..draft(event.calendar_id, "", occurrence.shown_times)
                },
            )
            .unwrap();
    }

    /// Moves the Occurrence on `date` to `shown_times`, in `scope`.
    fn reschedule(&self, date: &str, scope: Scope, shown_times: ShownTimes) {
        let occurrence = self.on(date);
        self.core
            .reschedule_occurrence(
                &reference(&self.core, &occurrence.reference.identity),
                crate::support::choice(&self.core, &occurrence.reference.identity, scope, false),
                shown_times,
            )
            .unwrap();
    }
}

/// The text of the one resource of the Calendar at `url`.
fn only(on_server: &OnServer, url: &str) -> String {
    let names = on_server.names(url);
    let [name] = &names[..] else {
        panic!("one resource: {names:?}")
    };
    on_server.radicale.get_event(&on_server.user, url, name).1
}

/// A server Event with properties FreeCal doesn't show.
fn standup(title: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nSUMMARY:{title}\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\nX-CUSTOM;X-PARAM=1:kept as it is\nEND:VEVENT\n"
    ))
}

#[test]
fn a_created_event_is_created_on_the_server_and_its_unsent_change_goes() {
    let on_server = OnServer::writable_with(&[]);
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    assert_eq!(on_server.unsent(on_server.work), 1);

    on_server.sync();

    let held = on_server.held("Dentist").expect("a Server Object");
    let (etag, text) = on_server.served(&on_server.url, &held.href);
    assert!(text.contains("SUMMARY:Dentist"), "{text}");
    assert_eq!(held.etag, Some(etag));
    assert_eq!(on_server.unsent(on_server.work), 0);
}

#[test]
fn an_edit_is_written_over_the_servers_version_keeping_what_freecal_doesnt_show() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server.edit("Standup", "Standup moved", on_server.work);

    on_server.sync();

    let text = on_server.on_server("standup");
    assert!(text.contains("SUMMARY:Standup moved"), "{text}");
    assert!(text.contains("X-CUSTOM;X-PARAM=1:kept as it is"), "{text}");
    let held = on_server.held("Standup moved").unwrap();
    assert!(held.href.ends_with("/standup.ics"));
    assert_eq!(
        held.etag,
        Some(on_server.served(&on_server.url, &held.href).0)
    );
    assert_eq!(on_server.unsent(on_server.work), 0);
}

#[test]
fn a_deleted_event_is_deleted_on_the_server() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server
        .core
        .delete_event(&on_server.event("Standup").reference)
        .unwrap();

    on_server.sync();

    let status = on_server
        .radicale
        .status_of(&on_server.user, &format!("{}standup.ics", on_server.url));
    assert_eq!(status, 404);
    assert_eq!(on_server.unsent(on_server.work), 0);
}

#[test]
fn an_event_moved_to_another_calendar_moves_on_the_server() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    let (home, home_url) = on_server.add_home();
    on_server.edit("Standup", "Standup", home);

    on_server.sync();

    let status = on_server
        .radicale
        .status_of(&on_server.user, &format!("{}standup.ics", on_server.url));
    assert_eq!(status, 404);
    let held = on_server.held("Standup").unwrap();
    assert!(
        held.href
            .starts_with(&home_url.replace(&on_server.radicale.url(), "/"))
    );
    let text = on_server.served(&home_url, &held.href).1;
    assert!(text.contains("UID:standup"), "{text}");
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.unsent(home), 0);
}

/// ADR 0014: a server change met while sending is the Conflict code's
/// (ticket 190), so the Sender writes nothing over it.
#[test]
#[ignore = "until ticket 192: the old Conflict detection goes; 192 sends from the marks"]
fn an_edit_is_not_written_over_a_newer_server_version() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server.radicale.put_event(
        &on_server.user,
        &on_server.url,
        "standup",
        standup("Standup on the server"),
    );
    on_server.edit("Standup", "Standup in FreeCal", on_server.work);

    on_server.sync();

    assert!(
        on_server
            .on_server("standup")
            .contains("SUMMARY:Standup on the server")
    );
}

/// ADR 0015's amendment: with no stored ETag, an update can't be
/// conditional, so it waits.
#[test]
#[ignore = "until ticket 192: the old Conflict detection goes; 192 sends from the marks"]
fn an_update_without_a_stored_etag_waits() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server.edit("Standup", "Standup moved", on_server.work);
    on_server
        .harness
        .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");

    on_server.sync();

    assert!(
        on_server
            .on_server("standup")
            .contains("SUMMARY:Standup\r\n")
    );
}

#[test]
#[ignore = "until ticket 192: the old Conflict detection goes; 192 sends from the marks"]
fn a_delete_without_a_stored_etag_waits() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server
        .core
        .delete_event(&on_server.event("Standup").reference)
        .unwrap();
    on_server
        .harness
        .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");

    on_server.sync();

    assert!(on_server.on_server("standup").contains("SUMMARY:Standup"));
}

/// RFC 4791 §5.3.4 lets a server that changed the text it stores answer
/// without an ETag; then the Incoming Sync fetches what it stored, in the
/// same sync, as the Outgoing Sync runs first.
#[test]
#[ignore = "until ticket 193: the old Conflict detection goes; 193 reads back"]
fn a_write_answered_without_an_etag_leaves_the_incoming_sync_to_fetch_the_servers_version() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    proxy.drop_etags_of_writes();
    let on_server = OnServer::through(&proxy, &[]);
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();

    on_server.sync();

    let held = on_server.held("Dentist").unwrap();
    let (etag, _) = on_server.served(&on_server.url, &held.href);
    assert_eq!(held.etag, Some(etag));
    assert_eq!(on_server.unsent(on_server.work), 0);
}

/// An Unsent Change about an Event created and deleted before a sync
/// matches neither Events nor a Server Object, so it is dropped.
#[test]
fn an_unsent_change_matching_nothing_is_dropped() {
    let on_server = OnServer::writable_with(&[]);
    let created = on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    on_server
        .core
        .delete_event(&reference(&on_server.core, created))
        .unwrap();
    assert_eq!(on_server.unsent(on_server.work), 1);

    on_server.sync();

    assert_eq!(on_server.unsent(on_server.work), 0);
}

#[test]
fn unsent_changes_made_before_the_user_marked_the_calendar_read_only_are_sent() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server
        .core
        .delete_event(&on_server.event("Standup").reference)
        .unwrap();
    on_server
        .core
        .set_calendar_read_only(on_server.work, true)
        .unwrap();

    on_server.sync();

    assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(
        on_server
            .radicale
            .status_of(&on_server.user, &format!("{}standup.ics", on_server.url)),
        404
    );
}

/// Ticket 69: every change is in the Calendar History as it is made,
/// before it is sent; sending it makes no Snapshot.
#[test]
fn a_sent_change_is_in_the_calendar_history_and_sending_makes_no_snapshot() {
    let on_server = OnServer::writable_with(&[]);
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();

    assert_eq!(on_server.sync(), []);

    let href = on_server.held("Dentist").expect("sent").href;
    // The creation's Snapshot holds no earlier Entry Version, so its Undo
    // deletes the Event, and that is sent too.
    support::ctrl_z(&on_server.core);
    assert_eq!(on_server.sync(), []);
    let status = on_server.radicale.status_of(
        &on_server.user,
        &format!(
            "{}{}",
            on_server.radicale.url(),
            href.trim_start_matches('/')
        ),
    );
    assert_eq!(status, 404);
    assert_eq!(on_server.unsent(on_server.work), 0);
}

/// Ticket 69, for an edit and a delete: the Calendar History holds each
/// Event's earlier Entry Version, so undoing a sent change gives it back,
/// and the Undo is sent like any change.
#[test]
fn a_sent_edit_and_delete_are_in_the_calendar_history() {
    let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
    on_server
        .core
        .edit_event(
            &reference(
                &on_server.core,
                on_server.event("Standup").reference.identity.event,
            ),
            EventDraft {
                title: "Standup moved".to_owned(),
                ..draft(on_server.work, "", on_server.event("Standup").shown_times)
            },
        )
        .unwrap();
    assert_eq!(on_server.sync(), []);
    assert!(
        on_server
            .on_server("standup")
            .contains("SUMMARY:Standup moved")
    );

    support::ctrl_z(&on_server.core);
    assert_eq!(on_server.sync(), []);
    assert!(
        on_server
            .on_server("standup")
            .contains("SUMMARY:Standup\r\n")
    );

    on_server
        .core
        .delete_event(&on_server.event("Standup").reference)
        .unwrap();
    assert_eq!(on_server.sync(), []);
    support::ctrl_z(&on_server.core);
    assert_eq!(on_server.sync(), []);

    let held = on_server.held("Standup").expect("created again");
    let text = on_server.served(&on_server.url, &held.href).1;
    assert!(text.contains("SUMMARY:Standup\r\n"), "{text}");
    assert_eq!(on_server.unsent(on_server.work), 0);
}

/// Ticket 128 (ADR 0015): a sent DELETE frees its UID for the Ignored
/// Resources holding it, and the first by the fixed order takes over in
/// the same sync, as after an Incoming Sync, so the Event comes back. The
/// Sync Engine writes it, so it is no Unsent Change, and the Sender
/// deletes none of the Ignored Resources.
#[test]
fn a_delete_hands_its_uid_on_to_the_first_ignored_resource_holding_it() {
    let on_server = OnServer::writable_with_files(&[
        ("a-standup", standup("Standup A")),
        ("c-standup", standup("Standup C")),
        ("b-standup", standup("Standup B")),
    ]);
    assert_eq!(on_server.titles(), ["Standup A"]);
    on_server
        .core
        .delete_event(&on_server.event("Standup A").reference)
        .unwrap();

    on_server.sync();

    let status = on_server
        .radicale
        .status_of(&on_server.user, &format!("{}a-standup.ics", on_server.url));
    assert_eq!(status, 404);
    assert_eq!(on_server.titles(), ["Standup B"]);
    assert!(
        on_server
            .held("Standup B")
            .unwrap()
            .href
            .ends_with("/b-standup.ics")
    );
    assert!(
        on_server
            .on_server("b-standup")
            .contains("SUMMARY:Standup B")
    );
    assert!(
        on_server
            .on_server("c-standup")
            .contains("SUMMARY:Standup C")
    );
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.sync(), []);
    assert_eq!(on_server.titles(), ["Standup B"]);
}

/// [`standup`] with a start FreeCal can't read: a UTC time with a zone,
/// which Radicale takes.
fn unreadable_standup(title: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nSUMMARY:{title}\n\
         DTSTART;TZID=Europe/Berlin:20261005T070000Z\n\
         DTEND;TZID=Europe/Berlin:20261005T073000Z\nEND:VEVENT\n"
    ))
}

/// With no Ignored Resource holding the UID readable, the UID stays
/// without Events; once one reads, it takes over.
#[test]
fn a_delete_with_no_readable_ignored_resource_holding_its_uid_leaves_no_events() {
    let on_server = OnServer::writable_with_files(&[
        ("a-standup", standup("Standup A")),
        ("b-standup", unreadable_standup("Standup B")),
    ]);
    assert_eq!(on_server.titles(), ["Standup A"]);
    on_server
        .core
        .delete_event(&on_server.event("Standup A").reference)
        .unwrap();

    on_server.sync();

    assert_eq!(on_server.titles(), Vec::<String>::new());
    assert_eq!(on_server.unsent(on_server.work), 0);
    on_server
        .radicale
        .write_event_file(&on_server.url, "b-standup", standup("Standup B"));
    on_server.sync();
    assert_eq!(on_server.titles(), ["Standup B"]);
    assert_eq!(on_server.unsent(on_server.work), 0);
}

/// Ticket 124: a change is sent right after it is made, by a sync of its
/// Calendar alone, both ways.
mod sent_as_made {
    use super::*;

    #[test]
    fn a_change_is_sent_right_after_it_is_made() {
        let on_server = OnServer::writable_with(&[]);
        on_server.launched();
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();

        assert_eq!(on_server.run_scheduled_syncs(), [on_server.work]);

        let held = on_server.held("Dentist").expect("sent");
        assert!(
            on_server
                .served(&on_server.url, &held.href)
                .1
                .contains("SUMMARY:Dentist")
        );
        assert_eq!(on_server.unsent(on_server.work), 0);
    }

    #[test]
    fn a_change_syncs_only_the_calendars_it_changed() {
        let on_server = OnServer::writable_with(&[("standup", standup("Standup"))]);
        let (home, home_url) = on_server.add_home();
        // A third Calendar the change leaves alone.
        let url = on_server.radicale.create_calendar(
            &on_server.user,
            NewCalendar {
                name: Some("Third"),
                ..NewCalendar::default()
            },
        );
        on_server
            .core
            .add_calendars(on_server.account, &[url])
            .unwrap();
        on_server.launched();

        // Moving an Event changes the Calendar it leaves and the one it
        // joins.
        on_server.edit("Standup", "Standup", home);

        assert_eq!(on_server.run_scheduled_syncs(), [on_server.work, home]);
        let held = on_server.held("Standup").unwrap();
        assert!(
            on_server
                .served(&home_url, &held.href)
                .1
                .contains("UID:standup")
        );
        assert_eq!(on_server.unsent(on_server.work), 0);
        assert_eq!(on_server.unsent(home), 0);
    }

    /// Offline replay is ticket 18's: the Poll, or the network's return,
    /// sends what waits. The harness clock starts at 12:00, when the
    /// launch's Poll runs.
    #[test]
    fn a_change_while_its_account_is_offline_waits_for_the_next_sync() {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::through(&proxy, &[]);
        on_server.launched();
        proxy.go_away();
        assert!(
            on_server
                .core
                .sync_account(on_server.account, StartedBy::FreeCal)
                .is_err()
        );
        proxy.come_back();

        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();

        assert_eq!(on_server.run_scheduled_syncs(), []);
        assert_eq!(on_server.unsent(on_server.work), 1);
        on_server.harness.clock.set("2026-10-03T12:05:00+02:00");
        assert_eq!(on_server.run_scheduled_syncs(), [on_server.work]);
        assert_eq!(on_server.unsent(on_server.work), 0);
    }

    /// The sync right after a delete runs the Calendar's Incoming Sync
    /// too, so an Ignored Resource holding the UID takes it over at once
    /// (ticket 128).
    #[test]
    fn a_deleted_uid_is_handed_on_right_after_the_delete_is_sent() {
        let on_server = OnServer::writable_with_files(&[
            ("a-standup", standup("Standup A")),
            ("b-standup", standup("Standup B")),
        ]);
        on_server.launched();
        on_server
            .core
            .delete_event(&on_server.event("Standup A").reference)
            .unwrap();

        on_server.run_scheduled_syncs();

        assert_eq!(on_server.titles(), ["Standup B"]);
    }
}

/// Ticket 124: a server refusing writes to a Calendar is a Sync Error of
/// that Calendar, and its Unsent Changes stay.
mod writes_refused {
    use super::*;

    /// Radicale lets the user only read the Calendar, and answers a write
    /// with 403; the proxy says they may change it.
    #[test]
    fn a_write_the_server_refuses_is_a_sync_error_of_the_calendar() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = OnServer::read_only_through(&proxy);
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        on_server
            .core
            .create_event(EventDraft {
                title: "Lunch".to_owned(),
                ..dentist(on_server.work)
            })
            .unwrap();

        let synced = on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal);

        assert_eq!(synced.unwrap_err().code(), ErrorCode::WritesRefused,);
        assert_eq!(
            on_server.status(on_server.work),
            SyncStatus::SyncError {
                error: ErrorCode::WritesRefused
            }
        );
        assert_eq!(on_server.unsent(on_server.work), 2);
        // Once refused, the Calendar's other changes aren't tried.
        assert_eq!(proxy.requests_holding("BEGIN:VCALENDAR"), 1);
    }

    /// Ticket 130: once a refusal made the Calendar Server read-only, its
    /// Unsent Changes fail without a request.
    #[test]
    fn unsent_changes_of_a_server_read_only_calendar_are_a_sync_error_without_a_request() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = OnServer::read_only_through(&proxy);
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        proxy.stop_rewriting();
        let refused = on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal);
        assert_eq!(refused.unwrap_err().code(), ErrorCode::WritesRefused);

        let synced = on_server
            .core
            .sync_account(on_server.account, StartedBy::FreeCal);

        assert_eq!(synced.unwrap_err().code(), ErrorCode::WritesRefused);
        assert_eq!(
            on_server.status(on_server.work),
            SyncStatus::SyncError {
                error: ErrorCode::WritesRefused
            }
        );
        assert_eq!(on_server.unsent(on_server.work), 1);
        assert_eq!(proxy.requests_holding("BEGIN:VCALENDAR"), 1);
    }
}

/// What a Calendar shows in October and November 2026: each Occurrence's
/// title and time, in order.
fn shows(core: &Core, calendar_id: CalendarId) -> Vec<(String, ShownTimes)> {
    core.occurrences(date("2026-10-01"), date("2026-12-01"))
        .unwrap()
        .into_iter()
        .filter(|occurrence| occurrence.calendar_id == calendar_id)
        .map(|occurrence| (occurrence.title, occurrence.shown_times))
        .collect()
}

/// Ticket 125: recurrence scope edits, moves and deletes, and new, changed
/// and deleted Exceptions, reach the server as one resource per UID, and a
/// second client reads the same Events back.
mod recurrence {
    use super::*;
    use support::{assert_malfunction, panic_message};

    #[test]
    fn a_new_exception_joins_its_recurring_events_resource() {
        let (on_server, _) = OnServer::with_yoga(3);
        let name = on_server.names(&on_server.url);

        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), name);
        let text = on_server.on_server(&name[0]);
        assert!(text.contains("RECURRENCE-ID"), "{text}");
        assert!(text.contains("SUMMARY:Yoga outside"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn a_changed_exception_and_a_cancelled_occurrence_reach_the_server() {
        let (on_server, _) = OnServer::with_yoga(4);
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        on_server.reschedule(
            "2026-10-12",
            Scope::This,
            timed("2026-10-13T08:00:00", "2026-10-13T09:00:00"),
        );
        let third = on_server.on("2026-10-19");
        on_server.core.delete_occurrence(&third.reference).unwrap();
        on_server.sync();

        assert_eq!(on_server.shows(on_server.work).len(), 3);
        assert_eq!(on_server.names(&on_server.url).len(), 1);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn a_deleted_exception_reaches_the_server() {
        let (on_server, _) = OnServer::with_yoga(3);
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        let exception = on_server.on("2026-10-12");
        on_server
            .core
            .delete_occurrence(&exception.reference)
            .unwrap();
        on_server.sync();

        assert_eq!(on_server.shows(on_server.work).len(), 2);
        let text = on_server.on_server(&on_server.names(&on_server.url)[0]);
        assert!(!text.contains("Yoga outside"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn this_and_following_events_reach_the_server_as_a_second_resource() {
        let (on_server, _) = OnServer::with_yoga(4);
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        on_server.reschedule(
            "2026-10-12",
            Scope::ThisAndFollowing,
            timed("2026-10-13T17:00:00", "2026-10-13T18:00:00"),
        );
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url).len(), 2);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn all_events_reach_the_server_with_their_exceptions() {
        let (on_server, _) = OnServer::with_yoga(3);
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        // A change of title keeps the Exception (ticket 259).
        on_server.rename("2026-10-19", Scope::All, "Pilates");
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url).len(), 1);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn all_events_moved_to_another_calendar_move_on_the_server_with_their_exceptions() {
        let (on_server, _) = OnServer::with_yoga(3);
        let (home, home_url) = on_server.add_home();
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        let first = on_server.on("2026-10-05");
        let event = details(&on_server.core, first.reference.identity.event);
        on_server
            .core
            .edit_occurrence(
                &reference(&on_server.core, &first.reference.identity),
                crate::support::choice(
                    &on_server.core,
                    &first.reference.identity,
                    Scope::All,
                    false,
                ),
                EventDraft {
                    repeat: event.repeat,
                    ..draft(home, "Yoga", first.shown_times)
                },
            )
            .unwrap();
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), Vec::<String>::new());
        assert_eq!(on_server.names(&home_url).len(), 1);
        assert_eq!(on_server.shows(home).len(), 3);
        on_server.assert_read_back(home, &home_url);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn a_deleted_recurring_event_is_deleted_on_the_server_with_its_exceptions() {
        let (on_server, id) = OnServer::with_yoga(3);
        on_server.rename("2026-10-12", Scope::This, "Yoga outside");
        on_server.sync();

        on_server
            .core
            .delete_event(&reference(&on_server.core, id))
            .unwrap();
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), Vec::<String>::new());
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    /// A server Recurring Event and its Exception with properties and
    /// parameters FreeCal doesn't show.
    fn server_yoga() -> Vec<u8> {
        ics(
            "BEGIN:VEVENT\nUID:yoga\nSUMMARY:Yoga\nDTSTART:20261005T160000Z\n\
             DTEND:20261005T170000Z\nRRULE:FREQ=WEEKLY;COUNT=4\n\
             X-CUSTOM;X-PARAM=1:on the Recurring Event\n\
             ATTACH;FMTTYPE=text/plain:https://example.com/mat.txt\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:yoga\nRECURRENCE-ID:20261012T160000Z\nSUMMARY:Yoga outside\n\
             DTSTART:20261012T160000Z\nDTEND:20261012T170000Z\n\
             X-CUSTOM;X-PARAM=2:on the Exception\nEND:VEVENT\n",
        )
    }

    /// An Exception whose stored recurrence ID doesn't read stops FreeCal
    /// on sending its Calendar, and its Unsent Change stays (ticket 215;
    /// ADR 0021, case 1).
    #[test]
    fn an_exception_with_an_unreadable_recurrence_id_stops_freecal_on_sending() {
        let on_server = OnServer::writable_with(&[("yoga", server_yoga())]);
        on_server.rename("2026-10-19", Scope::This, "Yoga late");
        on_server.harness.break_local_store(
            "entry_version_reads",
            "UPDATE entry_version SET recurrence_id = 'not a time ' || id \
             WHERE recurrence_id IS NOT NULL",
        );

        let stopped = panic_message(|| {
            on_server
                .core
                .sync_account(on_server.account, StartedBy::FreeCal)
        });

        assert_malfunction(&stopped, "recurrence_id");
        assert_eq!(
            on_server
                .harness
                .read_local_store::<i64>("SELECT count(*) FROM unsent_change"),
            [1]
        );
        assert!(!on_server.on_server("yoga").contains("Yoga late"));
    }

    /// The writer's own tests check the text; this, that it survives the
    /// round trip.
    #[test]
    fn unknown_fields_survive_scope_edits_on_the_server() {
        let on_server = OnServer::writable_with(&[("yoga", server_yoga())]);

        on_server.rename("2026-10-12", Scope::This, "Yoga in the park");
        on_server.rename("2026-10-19", Scope::This, "Yoga late");
        // An hour longer: the Exceptions keep their Occurrences (ticket
        // 259), paired with their VEVENTs by their original start.
        on_server.reschedule(
            "2026-10-05",
            Scope::All,
            timed("2026-10-05T18:00:00", "2026-10-05T20:00:00"),
        );
        on_server.sync();

        let kept = [
            "X-CUSTOM;X-PARAM=1:on the Recurring Event",
            "ATTACH;FMTTYPE=text/plain:https://example.com/mat.txt",
            "X-CUSTOM;X-PARAM=2:on the Exception",
            "SUMMARY:Yoga in the park",
            "SUMMARY:Yoga late",
        ];
        let text = on_server.on_server("yoga");
        for kept in kept {
            assert!(text.contains(kept), "{kept} in {text}");
        }
        assert!(text.contains("RECURRENCE-ID:20261012T160000Z"), "{text}");
        assert!(text.contains("DTEND:20261005T180000Z"), "{text}");
        assert_eq!(on_server.names(&on_server.url), ["yoga"]);
        on_server.assert_read_back(on_server.work, &on_server.url);

        // Undone, the Occurrences are an hour long again.
        support::ctrl_z(&on_server.core);
        on_server.sync();
        let text = on_server.on_server("yoga");
        for kept in kept {
            assert!(text.contains(kept), "{kept} in {text}");
        }
        assert!(text.contains("RECURRENCE-ID:20261012T160000Z"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);

        // Cancelling an Exception and another Occurrence leaves the other
        // VEVENTs as they were.
        let late = on_server.on("2026-10-19");
        on_server.core.delete_occurrence(&late.reference).unwrap();
        let last = on_server.on("2026-10-26");
        on_server.core.delete_occurrence(&last.reference).unwrap();
        on_server.sync();
        let text = on_server.on_server("yoga");
        for kept in &kept[..4] {
            assert!(text.contains(kept), "{kept} in {text}");
        }
        assert!(!text.contains("Yoga late"), "{text}");
        assert!(text.contains("EXDATE"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);
    }
}

/// Ticket 125: an undo or redo in a server Calendar is sent like any
/// other change, under the original identity.
mod undo {
    use super::*;

    #[test]
    fn undoing_and_redoing_this_and_following_events_is_sent_under_the_original_identity() {
        let (on_server, _) = OnServer::with_yoga(4);
        let original = on_server.names(&on_server.url);
        let before = on_server.shows(on_server.work);
        on_server.rename("2026-10-19", Scope::ThisAndFollowing, "Yoga later");
        on_server.sync();
        let split_names = on_server.names(&on_server.url);
        let after = on_server.shows(on_server.work);
        assert_eq!(split_names.len(), 2);

        support::ctrl_z(&on_server.core);
        on_server.sync();
        assert_eq!(on_server.names(&on_server.url), original);
        assert_eq!(on_server.shows(on_server.work), before);
        on_server.assert_read_back(on_server.work, &on_server.url);

        support::redo(&on_server.core);
        on_server.sync();
        assert_eq!(on_server.names(&on_server.url), split_names);
        assert_eq!(on_server.shows(on_server.work), after);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn undoing_a_cancelled_occurrence_is_sent() {
        let (on_server, _) = OnServer::with_yoga(3);
        let second = on_server.on("2026-10-12");
        on_server.core.delete_occurrence(&second.reference).unwrap();
        on_server.sync();
        assert_eq!(on_server.another_client_shows(&on_server.url).len(), 2);

        support::ctrl_z(&on_server.core);
        on_server.sync();
        assert_eq!(on_server.shows(on_server.work).len(), 3);
        on_server.assert_read_back(on_server.work, &on_server.url);

        support::redo(&on_server.core);
        on_server.sync();
        assert_eq!(on_server.shows(on_server.work).len(), 2);
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    /// A server Event at a name that isn't its UID's. Once the DELETE is
    /// sent, its href is no longer kept, so the undo creates it anew,
    /// at the name FreeCal gives the UID (ADR 0019).
    #[test]
    fn undoing_a_sent_delete_puts_the_event_back_under_its_uid() {
        let on_server = OnServer::writable_with(&[("from-elsewhere", standup("Standup"))]);
        on_server
            .core
            .delete_event(&on_server.event("Standup").reference)
            .unwrap();
        on_server.sync();
        assert_eq!(on_server.names(&on_server.url), Vec::<String>::new());

        support::ctrl_z(&on_server.core);
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), ["standup"]);
        let text = on_server.on_server("standup");
        assert!(text.contains("UID:standup"), "{text}");
        assert!(text.contains("SUMMARY:Standup\r\n"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);
    }
}

/// Ticket 235: a Server Object is read in the zone its UID's Events were
/// pinned to while FreeCal writes them into it, so its floating `UNTIL`
/// keeps its wall time. Each test syncs a floating daily Event whose rule is
/// `rule` while the Display Time Zone is in New York, west of Berlin, then
/// renames its Occurrence on `renamed` in Berlin, sends it, and returns the
/// Server Object.
mod sent_in_the_pinned_zone {
    use super::*;

    fn renamed_in_berlin(rule: &str, renamed: &str) -> String {
        let on_server = OnServer::writable_with(&[]);
        on_server.harness.clock.set_time_zone("America/New_York");
        on_server.radicale.put_event(
            &on_server.user,
            &on_server.url,
            "daily",
            ics(&format!(
                "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\nDTSTART:20261005T090000\n\
                 DTEND:20261005T093000\nRRULE:{rule}\nEND:VEVENT\n"
            )),
        );
        on_server.sync();
        on_server.harness.clock.set_time_zone("Europe/Berlin");

        on_server.rename(renamed, Scope::This, "Daily renamed");
        on_server.sync();

        assert_eq!(on_server.unsent(on_server.work), 0);
        assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
        on_server.on_server("daily")
    }

    #[test]
    fn an_until_on_the_first_start_still_builds() {
        let sent = renamed_in_berlin("FREQ=DAILY;UNTIL=20261005T090000", "2026-10-05");

        assert!(sent.contains("SUMMARY:Daily renamed"));
    }

    #[test]
    fn an_until_on_the_last_occurrence_keeps_it() {
        let sent = renamed_in_berlin("FREQ=DAILY;UNTIL=20261007T090000", "2026-10-07");

        assert!(
            sent.lines()
                .any(|line| line.trim_end() == "RRULE:FREQ=DAILY;UNTIL=20261007T090000"),
            "{sent}"
        );
        assert!(sent.contains("RECURRENCE-ID:20261007T090000"), "{sent}");
        assert!(sent.contains("SUMMARY:Daily renamed"), "{sent}");
    }
}

/// Ticket 187: every resource is built from the UID's Entry Versions and
/// their Unimplemented Fields alone, as no text received is kept (ADR 0017).
/// Each test reads the resource back from Radicale.
mod what_freecal_doesnt_show {
    use super::*;

    /// What FreeCal doesn't show of [`workshop`]: an alarm, a custom
    /// property and unknown parameters.
    const UNSHOWN: [&str; 7] = [
        "BEGIN:VALARM",
        "ACTION:DISPLAY",
        "TRIGGER;X-SNOOZE=5:-PT15M",
        "END:VALARM",
        "X-CUSTOM;X-PARAM=1:kept as it is",
        "LOCATION;X-ROOM=7:Library",
        "DTSTART;X-ORIGIN=phone:20261005T070000Z",
    ];

    /// An Event of the lines `more`, whose title is "Workshop".
    fn workshop(more: &str) -> Vec<u8> {
        ics(&format!(
            "BEGIN:VEVENT\nUID:workshop\nSUMMARY;X-MOOD=good:Workshop\n\
             DTSTART;X-ORIGIN=phone:20261005T070000Z\nDTEND:20261005T080000Z\n{more}\
             LOCATION;X-ROOM=7:Library\nX-CUSTOM;X-PARAM=1:kept as it is\n\
             BEGIN:VALARM\nACTION:DISPLAY\nDESCRIPTION:Soon\n\
             TRIGGER;X-SNOOZE=5:-PT15M\nEND:VALARM\nEND:VEVENT\n"
        ))
    }

    fn assert_has(text: &str, lines: &[&str]) {
        for line in lines {
            assert!(text.lines().any(|held| held == *line), "{line} in {text}");
        }
    }

    /// The lines of `text` but the title's and the ones each write sets,
    /// sorted, as their order means nothing here.
    fn but_title_and_stamps(text: &str) -> Vec<&str> {
        let set = ["SUMMARY", "DTSTAMP", "LAST-MODIFIED", "PRODID"];
        let mut lines: Vec<&str> = (text.lines())
            .filter(|line| !set.iter().any(|name| line.starts_with(name)))
            .collect();
        lines.sort_unstable();
        lines
    }

    #[test]
    fn stays_through_an_edit_which_drops_only_the_edited_propertys_parameters() {
        let on_server = OnServer::writable_with(&[("workshop", workshop(""))]);
        let before = on_server.on_server("workshop");
        assert_has(&before, &UNSHOWN);
        assert_has(&before, &["SUMMARY;X-MOOD=good:Workshop"]);

        let event = on_server.event("Workshop");
        on_server
            .core
            .edit_event(
                &event.reference,
                EventDraft {
                    title: "Workshop II".to_owned(),
                    location: "Library".to_owned(),
                    ..draft(on_server.work, "", event.shown_times)
                },
            )
            .unwrap();
        on_server.sync();

        let after = on_server.on_server("workshop");
        assert_has(&after, &["SUMMARY:Workshop II"]);
        assert_eq!(but_title_and_stamps(&after), but_title_and_stamps(&before));
    }

    #[test]
    fn moves_with_its_event_to_another_calendar() {
        let on_server = OnServer::writable_with(&[("workshop", workshop(""))]);
        let (home, home_url) = on_server.add_home();

        let event = on_server.event("Workshop");
        on_server
            .core
            .edit_event(
                &event.reference,
                EventDraft {
                    location: "Library".to_owned(),
                    ..draft(home, "Workshop", event.shown_times)
                },
            )
            .unwrap();
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), Vec::<String>::new());
        let text = only(&on_server, &home_url);
        assert_has(&text, &UNSHOWN);
        assert_has(&text, &["SUMMARY;X-MOOD=good:Workshop"]);
    }

    /// ADR 0019: a resource created again gets an href of its own.
    #[test]
    fn comes_back_with_the_undo_of_a_sent_delete_under_a_new_href() {
        let on_server = OnServer::writable_with(&[("from-elsewhere", workshop(""))]);
        on_server
            .core
            .delete_event(&on_server.event("Workshop").reference)
            .unwrap();
        on_server.sync();
        assert_eq!(on_server.names(&on_server.url), Vec::<String>::new());

        support::ctrl_z(&on_server.core);
        on_server.sync();

        assert_eq!(on_server.names(&on_server.url), ["workshop"]);
        let text = on_server.on_server("workshop");
        assert_has(&text, &UNSHOWN);
        assert_has(&text, &["SUMMARY;X-MOOD=good:Workshop"]);
    }

    #[test]
    fn is_on_both_recurring_events_after_this_and_following_events() {
        let weekly = workshop("RRULE:FREQ=WEEKLY;COUNT=4\n");
        let on_server = OnServer::writable_with(&[("workshop", weekly)]);

        on_server.reschedule(
            "2026-10-19",
            Scope::ThisAndFollowing,
            timed("2026-10-20T09:00:00", "2026-10-20T10:00:00"),
        );
        on_server.sync();

        let names = on_server.names(&on_server.url);
        assert_eq!(names.len(), 2);
        // All but the start, which the new Recurring Event has of its own.
        let (_, but_start) = UNSHOWN.split_last().unwrap();
        for name in names {
            assert_has(&on_server.on_server(&name), but_start);
        }
        assert_has(&on_server.on_server("workshop"), &UNSHOWN);
    }
}

/// ADR 0007: a floating Event goes out floating for as long as the user
/// changes no time of it, and with its Pinned Zone once they do or move it
/// to another Calendar.
mod floating_times {
    use super::*;

    /// A floating daily Event with an Excluded Date and an Exception,
    /// whose lines of times are [`FLOATING`].
    fn daily() -> OnServer {
        OnServer::writable_with(&[(
            "daily",
            ics(
                "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\nDTSTART:20261005T090000\n\
                 DTEND:20261005T093000\nRRULE:FREQ=DAILY;UNTIL=20261009T090000\n\
                 EXDATE:20261006T090000\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily late\n\
                 RECURRENCE-ID:20261007T090000\nDTSTART:20261007T140000\n\
                 DTEND:20261007T143000\nEND:VEVENT\n",
            ),
        )])
    }

    const FLOATING: [&str; 8] = [
        "DTSTART:20261005T090000",
        "DTEND:20261005T093000",
        "RRULE:FREQ=DAILY;UNTIL=20261009T090000",
        "EXDATE:20261006T090000",
        "RECURRENCE-ID:20261007T090000",
        "DTSTART:20261007T140000",
        "DTEND:20261007T143000",
        "SUMMARY:Daily II",
    ];

    #[test]
    fn go_out_as_received_when_the_user_changes_no_time() {
        let on_server = daily();
        // Elsewhere, they still mean the Pinned Zone's wall time.
        on_server.harness.clock.set_time_zone("America/New_York");

        on_server.rename("2026-10-05", Scope::All, "Daily II");
        on_server.sync();

        let text = on_server.on_server("daily");
        for line in FLOATING {
            assert!(text.lines().any(|held| held == line), "{line} in {text}");
        }
        assert!(!text.contains("TZID"), "{text}");
    }

    #[test]
    fn go_out_in_the_pinned_zone_after_a_change_of_the_time() {
        let on_server = daily();

        on_server.reschedule(
            "2026-10-05",
            Scope::All,
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        );
        on_server.sync();

        let text = on_server.on_server("daily");
        for line in [
            "DTSTART;TZID=Europe/Berlin:20261005T090000",
            "DTEND;TZID=Europe/Berlin:20261005T100000",
            "RRULE:FREQ=DAILY;UNTIL=20261009T070000Z",
            "EXDATE;TZID=Europe/Berlin:20261006T090000",
            "RECURRENCE-ID;TZID=Europe/Berlin:20261007T090000",
        ] {
            assert!(text.lines().any(|held| held == line), "{line} in {text}");
        }
        assert!(text.contains("BEGIN:VTIMEZONE"), "{text}");
        on_server.assert_read_back(on_server.work, &on_server.url);
    }

    #[test]
    fn go_out_in_the_pinned_zone_after_a_move_to_another_calendar() {
        let on_server = daily();
        let (home, home_url) = on_server.add_home();

        let occurrence = on_server.on("2026-10-05");
        let identity = &occurrence.reference.identity;
        let core = &on_server.core;
        core.edit_occurrence(
            &reference(core, identity),
            crate::support::choice(core, identity, Scope::All, false),
            EventDraft {
                repeat: details(core, identity.event).repeat,
                ..draft(home, "Daily", occurrence.shown_times)
            },
        )
        .unwrap();
        on_server.sync();

        let text = only(&on_server, &home_url);
        for line in [
            "DTSTART;TZID=Europe/Berlin:20261005T090000",
            "DTEND;TZID=Europe/Berlin:20261005T093000",
            "RRULE:FREQ=DAILY;UNTIL=20261009T070000Z",
            "EXDATE;TZID=Europe/Berlin:20261006T090000",
            "RECURRENCE-ID;TZID=Europe/Berlin:20261007T090000",
            "DTSTART;TZID=Europe/Berlin:20261007T140000",
            "DTEND;TZID=Europe/Berlin:20261007T143000",
        ] {
            assert!(text.lines().any(|held| held == line), "{line} in {text}");
        }
        on_server.assert_read_back(home, &home_url);
    }

    /// An Exception without its Recurring Event, whose recurrence ID then
    /// has the form for one without it, in UTC (ADR 0022).
    #[test]
    fn of_an_exception_alone_go_out_with_a_zone_after_a_move_to_another_calendar() {
        let on_server = OnServer::writable_with(&[(
            "daily",
            ics("BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily late\n\
                 RECURRENCE-ID:20261007T090000\nDTSTART:20261007T140000\n\
                 DTEND:20261007T143000\nEND:VEVENT\n"),
        )]);
        let (home, home_url) = on_server.add_home();

        let event = on_server.on("2026-10-07");
        (on_server.core)
            .edit_event(
                &event.reference,
                draft(home, "Daily later", event.shown_times),
            )
            .unwrap();
        on_server.sync();

        let text = only(&on_server, &home_url);
        for line in [
            "RECURRENCE-ID:20261007T070000Z",
            "DTSTART;TZID=Europe/Berlin:20261007T140000",
            "DTEND;TZID=Europe/Berlin:20261007T143000",
        ] {
            assert!(text.lines().any(|held| held == line), "{line} in {text}");
        }
        on_server.assert_read_back(home, &home_url);
    }
}
