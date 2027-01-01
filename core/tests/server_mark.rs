//! The server's Current-Version Mark (ticket 188, ADR 0023): which Entry
//! Versions FreeCal records as what the server holds, after Incoming Syncs
//! and after sends. Tested against Radicale, by what a second FreeCal
//! reads from it. The core interface doesn't show the marks, so the tests
//! read them in the Local Store.

mod support;

use freecal_core::{ErrorCode, EventDraft, EventEntryId, ScopeChoice, StartedBy};
use support::radicale::{NewCalendar, Radicale, RewritingProxy};
use support::{
    Harness, OnServer, add_account, dentist, draft, ics, newest_snapshot, put_events, reference,
    reschedule_all, timed,
};

/// The content of an Entry Version with its UID, as one line.
const CONTENT: &str = "json_array(event_entry.uid, title, all_day, start_at, end_at, \
     start_zone, end_zone, location, description, description_html, zone_pinned, rrule, \
     exdates, recurrence_id, unimplemented)";

impl OnServer {
    /// The content of the Entry Versions with the server's mark.
    fn marked(&self) -> Vec<String> {
        self.harness.read_local_store(&format!(
            "SELECT {CONTENT} AS content FROM event_entry \
             JOIN entry_version ON entry_version.id = event_entry.server_version \
             ORDER BY content"
        ))
    }

    /// Asserts that the Entry Versions with the server's mark read as the
    /// server's resources do: as the Events a second FreeCal has after its
    /// First Sync of the Calendar.
    fn assert_marked_as_on_the_server(&self) {
        let harness = Harness::new();
        let core = harness.open_without_starting_calendars();
        let account = add_account(&core, self.radicale, &self.user);
        core.add_calendars(account, std::slice::from_ref(&self.url))
            .unwrap();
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
    fn differing(&self) -> Vec<String> {
        self.harness.read_local_store(
            "SELECT DISTINCT event_entry.uid FROM event_entry \
             LEFT JOIN current_entry_version AS current ON current.event_entry = event_entry.id \
             WHERE event_entry.server_version IS NOT current.id ORDER BY 1",
        )
    }

    /// Renames the Event titled `title` to `new_title`.
    fn rename(&self, title: &str, new_title: &str) {
        let event = self.event(title);
        self.core
            .edit_event(
                &reference(&self.core, event.reference.identity.event),
                EventDraft {
                    title: new_title.to_owned(),
                    ..draft(self.work, "", event.shown_times)
                },
            )
            .unwrap();
    }

    fn delete(&self, title: &str) {
        self.core
            .delete_event(&self.event(title).reference)
            .unwrap();
    }

    fn sync(&self) {
        self.core
            .sync_account(self.account, StartedBy::FreeCal)
            .unwrap();
    }

    /// Syncs with the Calendar's Unsent Changes staying unsent, as its
    /// server takes no writes: only the Incoming Sync does something.
    fn sync_incoming_only(&self) {
        self.harness
            .arrange_local_store("UPDATE calendar SET server_read_only = 1 WHERE url IS NOT NULL");
        let refused = self.core.sync_account(self.account, StartedBy::FreeCal);
        assert_eq!(refused.unwrap_err().code(), ErrorCode::WritesRefused);
    }
}

/// An Event with the UID `uid`, with a property FreeCal doesn't show.
fn titled(uid: &str, title: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\nX-CUSTOM;X-PARAM=1:kept as it is\nEND:VEVENT\n"
    ))
}

/// A Recurring Event with Exceptions of its Occurrences on `days` of
/// October 2026.
fn weekly(days: &[u32]) -> Vec<u8> {
    let exceptions: String = (days.iter())
        .map(|day| {
            format!(
                "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Moved {day}\n\
                 RECURRENCE-ID:202610{day:02}T080000Z\nDTSTART:202610{day:02}T090000Z\n\
                 DTEND:202610{day:02}T100000Z\nEND:VEVENT\n"
            )
        })
        .collect();
    ics(&format!(
        "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
         DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n{exceptions}"
    ))
}

#[test]
fn after_an_incoming_sync_the_marked_versions_read_as_the_servers_resources() {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("gone", titled("gone", "Gone")),
        ("weekly", weekly(&[12])),
    ]);
    assert_eq!(on_server.marked().len(), 4, "the First Sync's");
    on_server.assert_marked_as_on_the_server();

    on_server.put("standup", titled("standup", "Standup moved"));
    on_server.put("new", titled("new", "New"));
    on_server.put("weekly", weekly(&[19]));
    on_server
        .radicale
        .delete_event(&on_server.user, &on_server.url, "gone");
    on_server.sync();

    assert_eq!(on_server.marked().len(), 4);
    on_server.assert_marked_as_on_the_server();
    assert_eq!(on_server.differing(), [""; 0]);
}

/// An Unsent Change leaves the mark on the version the server holds, and
/// so does an Incoming Sync that fetches other Events, or deletes them.
#[test]
fn with_unsent_changes_the_marked_versions_read_as_the_servers_resources() {
    let on_server = OnServer::with(&[
        ("edited", titled("edited", "Edited")),
        ("deleted", titled("deleted", "Deleted")),
        ("gone", titled("gone", "Gone")),
        ("standup", titled("standup", "Standup")),
    ])
    .writable();
    on_server.rename("Edited", "Edited by the user");
    on_server.delete("Deleted");
    on_server.delete("Gone");
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    on_server.assert_marked_as_on_the_server();

    on_server.put("standup", titled("standup", "Standup moved"));
    on_server
        .radicale
        .delete_event(&on_server.user, &on_server.url, "gone");
    on_server.sync_incoming_only();

    assert_eq!(on_server.marked().len(), 3);
    on_server.assert_marked_as_on_the_server();
    let differing = on_server.differing();
    assert_eq!(differing.len(), 3, "{differing:?}");
    for uid in ["edited", "deleted"] {
        assert!(differing.contains(&uid.to_owned()), "{differing:?}");
    }
}

/// Both sides having changed an Event to the same content, the Incoming
/// Sync makes no Snapshot, and its mark moves to the user's version: one
/// Entry Version, named by both marks.
#[test]
fn a_version_both_sides_reached_gets_the_mark_without_a_snapshot() {
    let on_server = OnServer::with(&[("standup", titled("standup", "Standup"))]).writable();
    on_server.rename("Standup", "Standup moved");
    assert_eq!(on_server.differing(), ["standup"]);
    let before = newest_snapshot(&on_server.harness);
    on_server.put("standup", titled("standup", "Standup moved"));

    on_server.sync_incoming_only();

    assert_eq!(newest_snapshot(&on_server.harness), before);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// A kept resource FreeCal can't read any more keeps its marks and loses
/// its ETag.
#[test]
fn a_resource_that_becomes_unreadable_keeps_its_marks() {
    let on_server = OnServer::with(&[("standup", titled("standup", "Standup"))]);
    let marked = on_server.marked();
    let unreadable = String::from_utf8(titled("standup", "Standup moved"))
        .unwrap()
        .replace("DTSTART:", "DTSTART;TZID=Europe/Berlin:");
    on_server
        .radicale
        .write_event_file(&on_server.url, "standup", unreadable.into_bytes());

    on_server.sync();

    assert_eq!(on_server.held("Standup").expect("kept").etag, None);
    assert_eq!(on_server.marked(), marked);
}

#[test]
fn after_a_send_the_marks_are_on_the_versions_sent() {
    let on_server = OnServer::with(&[("standup", titled("standup", "Standup"))]).writable();
    let sent = |marked: usize| {
        assert_ne!(on_server.differing(), [""; 0]);
        let before = newest_snapshot(&on_server.harness);
        on_server.sync();
        assert_eq!(on_server.unsent(on_server.work), 0);
        assert_eq!(newest_snapshot(&on_server.harness), before);
        assert_eq!(on_server.differing(), [""; 0]);
        assert_eq!(on_server.marked().len(), marked);
        on_server.assert_marked_as_on_the_server();
    };

    on_server.rename("Standup", "Standup moved");
    sent(1);
    on_server
        .core
        .create_event(dentist(on_server.work))
        .unwrap();
    sent(2);
    on_server.delete("Standup moved");
    sent(1);
    support::ctrl_z(&on_server.core);
    sent(2);
}

/// Where the server changed an Event the user changed too, or only one of
/// them deleted it, the server's version becomes the user's and gets the
/// mark.
#[test]
fn a_fetched_event_with_an_unsent_change_gets_the_mark_on_the_servers_version() {
    let on_server = OnServer::with(&[
        ("both", titled("both", "Both")),
        ("deleted", titled("deleted", "Deleted here")),
        ("gone", titled("gone", "Gone there")),
    ])
    .writable();
    on_server.rename("Both", "Both by the user");
    on_server.delete("Deleted here");
    on_server.rename("Gone there", "Gone there by the user");
    on_server.put("both", titled("both", "Both on the server"));
    on_server.put("deleted", titled("deleted", "Deleted here moved"));
    on_server
        .radicale
        .delete_event(&on_server.user, &on_server.url, "gone");

    on_server.sync_incoming_only();

    assert_eq!(on_server.marked().len(), 2);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// An Ignored Resource that takes its UID over brings the marks with it.
#[test]
fn a_resource_taking_over_gets_the_marks() {
    let on_server = OnServer::with_files(&[
        ("a-standup", titled("standup", "Standup A")),
        ("b-standup", titled("standup", "Standup B")),
    ]);
    assert_eq!(on_server.titles(), ["Standup A"]);
    on_server
        .radicale
        .delete_event(&on_server.user, &on_server.url, "a-standup");

    on_server.sync();

    assert_eq!(on_server.titles(), ["Standup B"]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// An Incoming Sync that fails at its last write keeps the marks and ETags
/// of before, both.
#[test]
fn an_incoming_sync_that_fails_moves_neither_marks_nor_etags() {
    let on_server = OnServer::with(&[("standup", titled("standup", "Standup"))]);
    let marked = on_server.marked();
    let etag = on_server.held("Standup").expect("kept").etag;
    on_server.put("standup", titled("standup", "Standup moved"));
    on_server.harness.arrange_local_store(
        "CREATE TRIGGER fail BEFORE UPDATE OF sync_token ON calendar \
         BEGIN SELECT RAISE(ABORT, 'the last write fails'); END;",
    );

    let failed = on_server
        .core
        .sync_account(on_server.account, StartedBy::FreeCal);

    assert!(failed.is_err());
    assert_eq!(on_server.marked(), marked);
    assert_eq!(on_server.held("Standup").expect("kept").etag, etag);
    on_server.harness.arrange_local_store("DROP TRIGGER fail;");
    on_server.sync();
    assert_ne!(on_server.held("Standup moved").expect("kept").etag, etag);
    on_server.assert_marked_as_on_the_server();
}

/// One send moves the marks of every Event Entry of its UID: to a changed
/// Recurring Event and a new Exception, and off a deleted one.
#[test]
fn a_send_moves_the_marks_of_a_recurring_event_and_its_exceptions() {
    let on_server = OnServer::with(&[("weekly", weekly(&[12]))]).writable();
    assert_eq!(on_server.marked().len(), 2);
    let occurrence = support::on(&on_server.core, "2026-10-19");
    on_server
        .core
        .edit_occurrence(
            &occurrence.reference,
            ScopeChoice::This,
            EventDraft {
                repeat: on_server.event("Weekly").repeat,
                ..draft(on_server.work, "Changed 19", occurrence.shown_times)
            },
        )
        .unwrap();
    on_server
        .core
        .delete_occurrence(&on_server.event("Moved 12").reference)
        .unwrap();
    assert_eq!(on_server.marked().len(), 2);

    on_server.sync();

    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.marked().len(), 2);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 282 (ADR 0019): an Exception deleted here and changed on the server
/// goes on in its Event Entry; deleted on both sides and back on the server,
/// it is a new one.
#[test]
fn an_exception_deleted_here_goes_on_while_it_has_the_servers_mark() {
    let on_server = OnServer::with(&[("weekly", weekly(&[12]))]).writable();
    let event_entry = || on_server.event("Moved 12").reference.identity.event;
    let delete = || {
        on_server
            .core
            .delete_occurrence(&on_server.event("Moved 12").reference)
            .unwrap();
    };
    let first = event_entry();

    delete();
    on_server.put("weekly", weekly(&[12, 19]));
    on_server.sync_incoming_only();
    assert_eq!(event_entry(), first);

    on_server
        .harness
        .arrange_local_store("UPDATE calendar SET server_read_only = 0");
    delete();
    on_server.put("weekly", weekly(&[19]));
    on_server.sync_incoming_only();
    on_server.put("weekly", weekly(&[12, 19]));
    on_server.sync_incoming_only();
    assert_ne!(event_entry(), first);
    on_server.assert_marked_as_on_the_server();
}

impl OnServer {
    fn event_entry(&self, title: &str) -> EventEntryId {
        self.event(title).reference.identity.event
    }

    /// Deletes the Exception titled "Moved 12" of [`weekly`] and makes another
    /// of its Occurrence, titled "Made again": the Recurring Event is moved
    /// by an hour, which drops the Exception, and back. Gives back the two.
    fn delete_and_make_again(&self) -> [EventEntryId; 2] {
        let first = self.event_entry("Moved 12");
        let weekly = self.event_entry("Weekly");
        for (start, end) in [("11:00", "12:00"), ("10:00", "11:00")] {
            let times = timed(
                &format!("2026-10-05T{start}:00"),
                &format!("2026-10-05T{end}:00"),
            );
            reschedule_all(&self.core, weekly, times).unwrap();
        }
        let occurrence = support::on(&self.core, "2026-10-12");
        assert_eq!(occurrence.title, "Weekly", "the Exception is deleted");
        self.core
            .edit_occurrence(
                &occurrence.reference,
                ScopeChoice::This,
                EventDraft {
                    repeat: self.event("Weekly").repeat,
                    ..draft(self.work, "Made again", occurrence.shown_times)
                },
            )
            .unwrap();
        let second = self.event_entry("Made again");
        assert_ne!(second, first);
        [first, second]
    }
}

/// Ticket 282 (ADR 0019): an Exception deleted and made again here, and the
/// Server Object changed meanwhile, whether the Exception is unchanged on the
/// server or changed: it goes on in the first's Event Entry.
#[test]
fn an_exception_deleted_and_made_again_here_goes_on_in_the_first_ones_event_entry() {
    let changed = || {
        let text = String::from_utf8(weekly(&[12])).unwrap();
        text.replace("Moved 12", "Changed 12").into_bytes()
    };
    for (on_the_server, title) in [(weekly(&[12, 19]), "Moved 12"), (changed(), "Changed 12")] {
        let on_server = OnServer::with(&[("weekly", weekly(&[12]))]).writable();
        let [first, _] = on_server.delete_and_make_again();

        on_server.put("weekly", on_the_server);
        on_server.sync_incoming_only();

        assert_eq!(on_server.event_entry(title), first);
        assert!(!on_server.titles().contains(&"Made again".to_owned()));
        on_server.assert_marked_as_on_the_server();
    }
}

/// Ticket 282 (ADR 0019, step 1): the send of an Exception deleted and made
/// again here reaches the server, but its answer is lost. The next Incoming
/// Sync finds the user's own content: it stays their Event Entry, and the
/// server's mark moves to it from the first's.
#[test]
fn an_exception_made_again_stays_its_event_entry_after_a_send_whose_answer_was_lost() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::arranged(
        Radicale::shared().user(),
        NewCalendar::default(),
        Radicale::create_calendar,
        Some(&proxy.url),
        put_events(&[("weekly", weekly(&[12]))]),
    )
    .writable();
    let [first, second] = on_server.delete_and_make_again();
    let marked = |event_entry: EventEntryId| {
        on_server.harness.read_local_store::<bool>(&format!(
            "SELECT server_version IS NOT NULL FROM event_entry WHERE id = {}",
            support::number(event_entry)
        ))
    };

    proxy.lose_answers_of_writes();
    let lost = on_server
        .core
        .sync_account(on_server.account, StartedBy::FreeCal);
    assert!(lost.is_err(), "the answer is lost");
    proxy.come_back();
    assert_eq!([marked(first), marked(second)], [[true], [false]]);

    on_server.sync_incoming_only();

    assert_eq!(on_server.event_entry("Made again"), second);
    assert_eq!([marked(first), marked(second)], [[false], [true]]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}
