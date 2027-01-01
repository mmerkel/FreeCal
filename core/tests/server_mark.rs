//! The server's Current-Version Mark (ticket 188, ADR 0023): which Entry
//! Versions FreeCal records as what the server holds, after Incoming Syncs
//! and after sends. Tested against Radicale, by what a second FreeCal
//! reads from it. The core interface doesn't show the marks, so the tests
//! read them in the Local Store.

mod support;

use freecal_core::{EventDraft, EventEntryId, ExistingEvents, ScopeChoice, SendFailure, StartedBy};
use support::radicale::{Radicale, RewritingProxy};
use support::{
    OnServer, ctrl_z, dentist, draft, ics, import, newest_snapshot, on, reference, reschedule_all,
    timed,
};

impl OnServer {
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
}

/// An Event with the UID `uid`, with a property FreeCal doesn't show.
fn titled(uid: &str, title: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\nX-CUSTOM;X-PARAM=1:kept as it is\nEND:VEVENT\n"
    ))
}

/// [`support::weekly_ics`] with Exceptions of its Occurrences on `days` of
/// October 2026.
fn weekly(days: &[u32]) -> Vec<u8> {
    let titles: Vec<_> = days
        .iter()
        .map(|day| (*day, format!("Moved {day}")))
        .collect();
    let exceptions: Vec<_> = (titles.iter())
        .map(|(day, title)| (*day, title.as_str()))
        .collect();
    support::weekly_ics("Weekly", &exceptions)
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
    on_server.delete_on_the_server("gone");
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
    on_server.delete_on_the_server("gone");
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
    ctrl_z(&on_server.core);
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
    on_server.delete_on_the_server("gone");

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

    delete();
    on_server.put("weekly", weekly(&[19]));
    on_server.sync_incoming_only();
    on_server.put("weekly", weekly(&[12, 19]));
    on_server.sync_incoming_only();
    assert_ne!(event_entry(), first);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 192 (ADR 0019): a change taken back before a sync leaves nothing to
/// send, by an Undo, which brings back the version the server holds, or by
/// the user's own edit, which writes the same content anew.
#[test]
fn a_change_taken_back_before_a_sync_sends_nothing() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server =
        OnServer::through(&proxy, &[("standup", titled("standup", "Standup"))]).writable();
    let unsent = |title: &str| {
        let waits = on_server.event(title).unsent_change.is_some();
        let since = on(&on_server.core, "2026-10-05").unsent_since;
        assert_eq!(since.is_some(), waits);
        (waits, on_server.unsent(on_server.work))
    };

    on_server.rename("Standup", "Standup moved");
    assert_eq!(unsent("Standup moved"), (true, 1));
    ctrl_z(&on_server.core);
    assert_eq!(unsent("Standup"), (false, 0));
    on_server.sync();

    on_server.rename("Standup", "Standup moved");
    on_server.rename("Standup moved", "Standup");
    assert_eq!(unsent("Standup"), (false, 0));
    on_server.sync();

    on_server.create_dentist();
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.delete("Dentist");
    assert_eq!(on_server.unsent(on_server.work), 0);
    on_server.sync();

    assert_eq!(proxy.requests_holding("BEGIN:VEVENT"), 0);
}

/// Ticket 192: of two UIDs, one isn't sent, as FreeCal has no ETag to send
/// it on. Only the other's marks move; the one not sent says why until it is
/// sent.
#[test]
fn after_a_partial_send_only_the_marks_of_what_was_sent_moved() {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("review", titled("review", "Review")),
    ])
    .writable();
    on_server.rename("Standup", "Standup moved");
    on_server.rename("Review", "Review moved");
    on_server
        .harness
        .arrange_local_store("UPDATE caldav_server_object SET etag = NULL WHERE uid = 'standup'");

    on_server.sync();

    assert_eq!(on_server.differing(), ["standup"]);
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.assert_marked_as_on_the_server();
    let failure = on_server.event("Standup moved").unsent_change.unwrap();
    assert_eq!(
        failure.send_failure,
        Some(SendFailure::WaitingForServerVersion)
    );
    assert_eq!(on_server.event("Review moved").unsent_change, None);

    on_server.sync();

    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
    on_server.rename("Standup moved", "Standup again");
    let unsent = on_server.event("Standup again").unsent_change.unwrap();
    assert_eq!(unsent.send_failure, None, "the last try sent it");
}

/// Ticket 192: a change made while the answer to the send is on its way is
/// sent by the next Outgoing Sync, on the ETag the first got.
#[test]
fn a_change_made_while_the_requests_run_is_sent_by_the_next_outgoing_sync() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server =
        OnServer::through(&proxy, &[("standup", titled("standup", "Standup"))]).writable();
    on_server.rename("Standup", "Standup sent");
    let held = proxy.hold_answer("SUMMARY:Standup sent");

    std::thread::scope(|scope| {
        let syncing = scope.spawn(|| on_server.sync());
        held.wait();
        on_server.rename("Standup sent", "Standup meanwhile");
        on_server.create_dentist();
        drop(held);
        syncing.join().unwrap();
    });

    assert!(on_server.on_the_server("standup").contains("Standup sent"));
    assert_eq!(on_server.unsent(on_server.work), 2);
    on_server.assert_marked_as_on_the_server();

    on_server.sync();

    let sent = on_server.on_the_server("standup");
    assert!(sent.contains("Standup meanwhile"), "{sent}");
    assert_eq!(on_server.unsent(on_server.work), 0);
    on_server.assert_marked_as_on_the_server();
}

/// The review of ticket 192: what the server took is recorded in the one
/// closing Database Transaction, not UID by UID: while the answer about the
/// second is on its way, the first still differs.
#[test]
fn an_outgoing_sync_records_nothing_before_its_last_answer() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", titled("standup", "Standup")),
            ("review", titled("review", "Review")),
        ],
    )
    .writable();
    on_server.rename("Standup", "First sent");
    on_server.rename("Review", "Second sent");
    // The UID whose Event Entry came first is sent first.
    let first: Vec<String> = on_server
        .harness
        .read_local_store("SELECT uid FROM event_entry ORDER BY id LIMIT 1");
    let second = match first[0].as_str() {
        "standup" => "SUMMARY:Second sent",
        _ => "SUMMARY:First sent",
    };
    let held = proxy.hold_answer(second);

    std::thread::scope(|scope| {
        let syncing = scope.spawn(|| on_server.sync());
        held.wait();
        assert_eq!(proxy.requests_holding("BEGIN:VEVENT"), 2);
        assert_eq!(on_server.differing(), ["review", "standup"]);
        drop(held);
        syncing.join().unwrap();
    });

    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// The review of ticket 192: the server deleted "Old", whose resource has the
/// address a new Event's UID gives, and FreeCal hasn't seen that yet. The new
/// Event is created there; the rest of the Outgoing Sync is recorded, and the
/// Incoming Sync after it takes in both.
#[test]
fn a_create_at_the_address_of_an_event_gone_from_the_server_is_taken_in_by_the_incoming_sync() {
    let on_server = OnServer::writable_with(&[
        ("new", titled("old", "Old")),
        ("standup", titled("standup", "Standup")),
    ]);
    on_server.delete_on_the_server("new");
    on_server.rename("Standup", "Standup moved");
    import(
        &on_server.core,
        on_server.work,
        titled("new", "New"),
        ExistingEvents::Update,
    );

    on_server.sync();

    let mut titles = on_server.titles();
    titles.sort();
    assert_eq!(titles, ["New", "Standup moved"]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 192 (ADR 0019, "An Outgoing Sync"): FreeCal stops after the
/// server took an update, a create and a delete, and before the closing
/// Database Transaction. All three still show as unsent, and the next
/// Incoming Sync finds them on the server, without a Snapshot.
#[test]
fn a_stop_before_the_closing_transaction_is_repaired_by_the_next_incoming_sync() {
    repairs_a_stop_before_the_closing_transaction(OnServer::sync_incoming_only);
}

/// As above, by a whole sync, whose Outgoing Sync comes first: the server
/// refuses all three, as it holds them, and the Incoming Sync after it ends
/// the Send Failures too.
#[test]
fn a_stop_before_the_closing_transaction_is_repaired_by_the_next_sync() {
    repairs_a_stop_before_the_closing_transaction(OnServer::sync);
}

/// Arranges the stop and lets `sync` repair it.
fn repairs_a_stop_before_the_closing_transaction(sync: impl Fn(&OnServer)) {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("gone", titled("gone", "Gone")),
    ])
    .writable();
    on_server.rename("Standup", "Standup moved");
    on_server.delete("Gone");
    on_server.create_dentist();
    let unsent = on_server.differing();
    on_server.harness.arrange_local_store(
        "CREATE TABLE entries_before AS SELECT id, server_version FROM event_entry; \
         CREATE TABLE objects_before AS SELECT * FROM caldav_server_object; \
         CREATE TABLE calendars_before AS SELECT id, sync_token FROM calendar",
    );
    on_server.sync();
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.harness.arrange_local_store(
        "UPDATE event_entry SET server_version = before.server_version \
         FROM entries_before AS before WHERE before.id = event_entry.id; \
         DELETE FROM caldav_server_object; \
         INSERT INTO caldav_server_object SELECT * FROM objects_before; \
         UPDATE calendar SET sync_token = before.sync_token \
         FROM calendars_before AS before WHERE before.id = calendar.id; \
         DROP TABLE entries_before; DROP TABLE objects_before; DROP TABLE calendars_before",
    );
    assert_eq!(on_server.differing(), unsent);
    assert_eq!(on_server.unsent(on_server.work), 3);
    let before = newest_snapshot(&on_server.harness);

    sync(&on_server);

    assert_eq!(newest_snapshot(&on_server.harness), before);
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.titles(), ["Standup moved", "Dentist"]);
    let failures: Vec<i64> = on_server
        .harness
        .read_local_store("SELECT COUNT(*) FROM send_failure");
    assert_eq!(failures, [0]);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 192: an Exception deleted and another made on its Occurrence
/// before the sync are sent as one replacement, and the mark moves from the
/// first to the second.
#[test]
fn an_exception_deleted_and_made_again_is_sent_as_one_replacement() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("weekly", weekly(&[12]))]).writable();
    let [first, second] = on_server.delete_and_make_again();
    let marked = |event_entry: EventEntryId| on_server.has_server_mark(event_entry);
    assert_eq!([marked(first), marked(second)], [true, false]);

    on_server.sync();

    assert_eq!(proxy.requests_holding("BEGIN:VEVENT"), 1);
    let sent = on_server.on_the_server("weekly");
    assert_eq!(sent.matches("RECURRENCE-ID").count(), 1, "{sent}");
    assert!(sent.contains("SUMMARY:Made again"), "{sent}");
    assert_eq!([marked(first), marked(second)], [false, true]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

impl OnServer {
    /// Creates the Dentist.
    fn create_dentist(&self) {
        self.core.create_event(dentist(self.work)).unwrap();
    }

    /// Whether the Event Entry has the server's Current-Version Mark.
    fn has_server_mark(&self, event_entry: EventEntryId) -> bool {
        self.harness.read_local_store(&format!(
            "SELECT server_version IS NOT NULL FROM event_entry WHERE id = {}",
            support::number(event_entry)
        ))[0]
    }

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

/// Tickets 282 and 189 (ADR 0019): an Exception deleted and made again here,
/// both sides giving it another title: the server's version goes on in the
/// first's Event Entry, and the user's second one ends before it.
#[test]
fn an_exception_deleted_and_made_again_here_is_replaced_in_the_first_ones_event_entry() {
    let on_server = OnServer::with(&[("weekly", weekly(&[12]))]).writable();
    let [first, second] = on_server.delete_and_make_again();

    let text = String::from_utf8(weekly(&[12])).unwrap();
    on_server.put(
        "weekly",
        text.replace("Moved 12", "Changed 12").into_bytes(),
    );
    on_server.sync_incoming_only();

    assert_eq!(on_server.event_entry("Changed 12"), first);
    assert!(!on_server.titles().contains(&"Made again".to_owned()));
    let newest = newest_snapshot(&on_server.harness).0;
    let spans = |event_entry: EventEntryId, bound: &str| {
        on_server.harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM entry_version_span \
             JOIN entry_version ON entry_version.id = entry_version_span.entry_version \
             WHERE entry_version.event_entry = {} AND \"{bound}\" = {newest}",
            support::number(event_entry)
        ))[0]
    };
    assert_eq!((spans(first, "begin"), spans(first, "end")), (1, 0));
    assert_eq!((spans(second, "begin"), spans(second, "end")), (0, 1));
    assert_eq!(on_server.differing(), [""; 0]);
    assert_eq!(on_server.unsent(on_server.work), 0);
    on_server.assert_marked_as_on_the_server();
}

/// Tickets 282 and 189 (ADR 0019): an Exception deleted and made again here,
/// and unchanged on the server, which changed another: the user's stays to be
/// sent, and the server's mark stays on the first.
#[test]
fn an_exception_made_again_here_stays_while_the_server_changes_another() {
    let on_server = OnServer::with(&[("weekly", weekly(&[12]))]).writable();
    let [_, second] = on_server.delete_and_make_again();

    on_server.put("weekly", weekly(&[12, 19]));
    on_server.sync_incoming_only();

    assert_eq!(on_server.titles(), ["Weekly", "Made again", "Moved 19"]);
    assert_eq!(on_server.event_entry("Made again"), second);
    assert_eq!(on_server.differing(), ["weekly"]);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 282 (ADR 0019, step 1): the send of an Exception deleted and made
/// again here reaches the server, but its answer is lost. The next Incoming
/// Sync finds the user's own content: it stays their Event Entry, and the
/// server's mark moves to it from the first's.
#[test]
fn an_exception_made_again_stays_its_event_entry_after_a_send_whose_answer_was_lost() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("weekly", weekly(&[12]))]).writable();
    let [first, second] = on_server.delete_and_make_again();
    let marked = |event_entry: EventEntryId| on_server.has_server_mark(event_entry);

    proxy.lose_answers_of_writes();
    let lost = on_server
        .core
        .sync_account(on_server.account, StartedBy::FreeCal);
    assert!(lost.is_err(), "the answer is lost");
    proxy.come_back();
    assert_eq!([marked(first), marked(second)], [true, false]);

    on_server.sync_incoming_only();

    assert_eq!(on_server.event_entry("Made again"), second);
    assert_eq!([marked(first), marked(second)], [false, true]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}
