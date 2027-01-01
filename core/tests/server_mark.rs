//! The server's Current-Version Mark (ticket 188, ADR 0023): which Entry
//! Versions FreeCal records as what the server holds, after Incoming Syncs
//! and after sends. Tested against Radicale, by what a second FreeCal
//! reads from it. The core interface doesn't show the marks, so the tests
//! read them in the Local Store.

mod support;

use freecal_core::{
    BlockedReason, ErrorCode, EventDraft, EventEntryId, ExistingEvents, Scope, ScopeChoice,
    SendFailure, Signal, StartedBy, SyncStatus,
};
use support::radicale::{Radicale, RewritingProxy};
use support::{
    OnServer, blocked, choice, ctrl_z, dentist, draft, ics, import, newest_snapshot, on, reference,
    reschedule_all, timed,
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

    fn sync_failing(&self) {
        let failed = self.core.sync_account(self.account, StartedBy::FreeCal);
        assert!(failed.is_err());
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

/// The review of ticket 193: as above, and the user edits the new Event while
/// its create runs. Its Unconfirmed Sent Change, which stays as the create isn't
/// recorded, tells the Incoming Sync and the read-back what was sent, so the
/// edit isn't replaced but sent next.
#[test]
fn an_edit_made_while_a_create_at_a_kept_address_ran_is_sent_next() {
    for with_etags in [true, false] {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::through(&proxy, &[("new", titled("old", "Old"))]).writable();
        if !with_etags {
            proxy.drop_etags_of_writes();
        }
        on_server.delete_on_the_server("new");
        import(
            &on_server.core,
            on_server.work,
            titled("new", "New"),
            ExistingEvents::Update,
        );

        on_server.sync_meanwhile(&proxy, "SUMMARY:New", || {
            on_server.rename("New", "Meanwhile");
        });

        assert_eq!(on_server.titles(), ["Meanwhile"], "ETags: {with_etags}");
        assert_eq!(on_server.unsent(on_server.work), 1);
        assert_eq!(on_server.unconfirmed_sent_changes(), 0);
        on_server.assert_marked_as_on_the_server();
        on_server.sync_keeping(&["Meanwhile"]);
    }
}

/// Ticket 192 (ADR 0019, "An Outgoing Sync"): FreeCal stops after the
/// server took an update, a create and a delete, and before the closing
/// Database Transaction. All three still show as unsent, and the next
/// Incoming Sync finds them on the server, without a Snapshot.
#[test]
fn a_stop_before_the_closing_transaction_is_repaired_by_the_next_incoming_sync() {
    repairs_a_stop_before_the_closing_transaction(OnServer::sync_incoming_only);
}

/// As above, by a whole sync: it sends none of the three again.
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
    on_server.sync_stopping_before_the_closing_transaction();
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
    on_server.sync_failing();
    proxy.come_back();
    assert_eq!([marked(first), marked(second)], [true, false]);

    on_server.sync_incoming_only();

    assert_eq!(on_server.event_entry("Made again"), second);
    assert_eq!([marked(first), marked(second)], [false, true]);
    assert_eq!(on_server.differing(), [""; 0]);
    on_server.assert_marked_as_on_the_server();
}

/// Ticket 349 (ADR 0019, "An Outgoing Sync"): what was sent before its
/// answers were lost is known as the user's own.
impl OnServer {
    /// A sync whose answers to its writes `proxy` loses, after the server
    /// took them.
    fn sync_losing_the_answers(&self, proxy: &RewritingProxy) {
        proxy.lose_answers_of_writes();
        self.sync_failing();
        proxy.come_back();
    }

    /// A sync in which FreeCal stops after the requests, before the closing
    /// Database Transaction.
    fn sync_stopping_before_the_closing_transaction(&self) {
        self.harness.arrange_local_store(
            "CREATE TRIGGER stop BEFORE DELETE ON unconfirmed_sent_change \
             BEGIN SELECT RAISE(ABORT, 'FreeCal stops here'); END",
        );
        self.sync_failing();
        self.harness.arrange_local_store("DROP TRIGGER stop");
        assert!(self.unconfirmed_sent_changes() > 0);
    }

    fn unconfirmed_sent_changes(&self) -> i64 {
        (self.harness).read_local_store("SELECT COUNT(*) FROM unconfirmed_sent_change")[0]
    }

    /// Syncs, and checks that both sides agree on `titles` and that the sync
    /// made no Snapshot, so replaced nothing.
    fn sync_keeping(&self, titles: &[&str]) {
        let before = newest_snapshot(&self.harness);
        self.sync();
        assert_eq!(newest_snapshot(&self.harness), before);
        self.assert_agreed_on(titles);
    }

    fn assert_agreed_on(&self, titles: &[&str]) {
        assert_eq!(self.titles(), titles);
        let (_harness, other, calendar) = self.another_client(&self.url);
        assert_eq!(support::titles(&other, calendar), titles);
        assert_eq!(self.unconfirmed_sent_changes(), 0);
        assert_eq!(self.unsent(self.work), 0);
        assert_eq!(self.differing(), [""; 0]);
        self.assert_marked_as_on_the_server();
    }
}

fn with_standup(proxy: &RewritingProxy) -> OnServer {
    OnServer::through(proxy, &[("standup", titled("standup", "Standup"))]).writable()
}

/// The window hears of the Unsent Change the sync found and sent.
#[test]
fn an_edit_undone_after_its_answer_was_lost_stays_undone() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    assert!(on_server.on_the_server("standup").contains("SUMMARY:Sent"));
    ctrl_z(&on_server.core);
    on_server.harness.signals.clear();

    on_server.sync_keeping(&["Standup"]);

    let changed = Signal::OccurrencesChanged {
        calendar_ids: vec![on_server.work],
    };
    assert!(on_server.harness.signals.received().contains(&changed));
}

#[test]
fn an_edit_edited_back_after_its_answer_was_lost_stays_edited_back() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    on_server.rename("Sent", "Standup");

    on_server.sync_keeping(&["Standup"]);
}

#[test]
fn an_event_deleted_after_the_answer_to_its_create_was_lost_stays_deleted() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.create_dentist();
    on_server.sync_losing_the_answers(&proxy);
    on_server.delete("Dentist");

    on_server.sync_keeping(&["Standup"]);
}

#[test]
fn a_deletion_undone_after_its_answer_was_lost_stays_undone() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.delete("Standup");
    on_server.sync_losing_the_answers(&proxy);
    ctrl_z(&on_server.core);

    on_server.sync_keeping(&["Standup"]);
}

#[test]
fn an_edit_edited_further_after_its_answer_was_lost_is_sent() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    on_server.rename("Sent", "Newer");

    on_server.sync_keeping(&["Newer"]);
}

#[test]
fn someone_elses_change_after_a_lost_answer_wins() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    on_server.rename("Sent", "Newer");
    on_server.put("standup", titled("standup", "Theirs"));

    on_server.sync();

    on_server.assert_agreed_on(&["Theirs"]);
}

#[test]
fn an_edit_unchanged_since_its_answer_was_lost_is_agreed_without_a_snapshot() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);

    on_server.sync_keeping(&["Sent"]);

    assert_eq!(proxy.requests_holding("SUMMARY:Sent"), 1, "sent once");
}

/// Ticket 194: where the server gives no sync token, and the ETags tell what
/// changed, what was sent before its answers were lost is known too.
#[test]
fn changes_after_a_lost_answer_stay_on_a_server_without_sync_tokens() {
    type Step = fn(&OnServer);
    let sent: Step = |on_server| on_server.rename("Standup", "Sent");
    let deleted: Step = |on_server| on_server.delete("Standup");
    let undone: Step = |on_server| {
        ctrl_z(&on_server.core);
    };
    let cases: [(&str, Step, Step, &str); 7] = [
        ("an edit kept", sent, |_| {}, "Sent"),
        ("an edit undone", sent, undone, "Standup"),
        (
            "an edit edited back",
            sent,
            |on_server| on_server.rename("Sent", "Standup"),
            "Standup",
        ),
        (
            "an edit edited further",
            sent,
            |on_server| on_server.rename("Sent", "Newer"),
            "Newer",
        ),
        (
            "a create deleted",
            OnServer::create_dentist,
            |on_server| on_server.delete("Dentist"),
            "Standup",
        ),
        ("a deletion undone", deleted, undone, "Standup"),
        (
            "an edit of a resource without an ETag",
            sent,
            |on_server| {
                on_server
                    .harness
                    .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");
                on_server.rename("Sent", "Newer");
            },
            "Newer",
        ),
    ];
    for (case, send, then, title) in cases {
        let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
        let on_server = with_standup(&proxy);
        send(&on_server);
        on_server.sync_losing_the_answers(&proxy);
        then(&on_server);
        let before = newest_snapshot(&on_server.harness);

        on_server.sync();

        assert_eq!(newest_snapshot(&on_server.harness), before, "{case}");
        assert_eq!(on_server.titles(), [title], "{case}");
        on_server.assert_agreed_on(&[title]);
        assert_eq!(proxy.requests_holding("sync-collection"), 0);
    }
}

/// Ticket 194: where the ETags tell what changed, an edit of a resource the
/// server didn't change is sent and isn't fetched again; the server's version
/// wins where both changed it; and someone else's change after a send whose
/// answer was lost wins too.
#[test]
fn an_edit_on_a_server_without_sync_tokens_is_sent_unless_the_server_changed_the_event() {
    let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Edited");
    let fetches = proxy.requests_holding("calendar-multiget");
    on_server.sync_keeping(&["Edited"]);
    on_server.sync_keeping(&["Edited"]);
    assert_eq!(proxy.requests_holding("calendar-multiget"), fetches);

    on_server.rename("Edited", "Mine");
    on_server.put("standup", titled("standup", "Theirs"));
    on_server.sync();
    on_server.assert_agreed_on(&["Theirs"]);

    on_server.rename("Theirs", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    on_server.put("standup", titled("standup", "Theirs again"));
    on_server.sync();
    on_server.assert_agreed_on(&["Theirs again"]);
}

/// Ticket 194: where the ETags tell what changed, a resource kept without one
/// is fetched though it is unchanged, its unsent edit waits for its ETag, and
/// one the listing doesn't name is gone. The others aren't fetched.
#[test]
fn a_resource_without_an_etag_on_a_server_without_sync_tokens_is_fetched_or_gone() {
    let proxy = RewritingProxy::without_sync_tokens(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", titled("standup", "Standup")),
            ("review", titled("review", "Review")),
            ("lunch", titled("lunch", "Lunch")),
        ],
    )
    .writable();
    on_server.rename("Standup", "Edited");
    on_server.harness.arrange_local_store(
        "UPDATE caldav_server_object SET etag = NULL WHERE uid <> 'review';
         UPDATE caldav_server_object SET href = replace(href, 'lunch', 'came-and-went')
           WHERE uid = 'lunch'",
    );
    on_server.delete_on_the_server("lunch");
    let fetches = |name: &str| proxy.requests_holding(&format!("/{name}.ics"));
    let before = ["standup", "review"].map(fetches);

    on_server.sync();

    assert_eq!(
        ["standup", "review"].map(fetches),
        [before[0] + 1, before[1]]
    );
    let mut titles = on_server.titles();
    titles.sort();
    assert_eq!(titles, ["Edited", "Review"]);
    assert_eq!(on_server.unsent(on_server.work), 1, "it waited");

    on_server.sync();

    let mut titles = on_server.titles();
    titles.sort();
    assert_eq!(titles, ["Edited", "Review"]);
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert!(on_server.on_the_server("standup").contains("Edited"));
    on_server.assert_marked_as_on_the_server();
}

/// The Incoming Sync that ends the same sync removes the record of a write
/// that failed with a 5xx, so the next sync starts as always.
#[test]
fn a_refused_send_leaves_no_unconfirmed_sent_change() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Refused");
    proxy.refuse_writes();

    on_server.sync_failing();

    assert_eq!(on_server.unconfirmed_sent_changes(), 0);
    assert_eq!(on_server.unsent(on_server.work), 1);
    assert_eq!(on_server.titles(), ["Refused"]);
}

/// A stop of FreeCal loses the answers too, of a whole send.
#[test]
fn changes_after_a_stop_before_the_closing_transaction_stay() {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("lunch", titled("lunch", "Lunch")),
    ])
    .writable();
    on_server.rename("Standup", "Sent");
    on_server.rename("Lunch", "Lunch sent");
    on_server.create_dentist();
    on_server.sync_stopping_before_the_closing_transaction();
    on_server.rename("Sent", "Standup");
    on_server.delete("Lunch sent");
    on_server.delete("Dentist");

    on_server.sync_keeping(&["Standup"]);
}

/// The record stays while an Incoming Sync fails, which holds back what the
/// user changed since, and the next one that succeeds still tells what was
/// sent from a change on the server.
#[test]
fn a_failed_incoming_sync_keeps_what_was_sent_known_as_the_users() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    on_server.rename("Sent", "Standup");
    proxy.go_away();

    on_server.sync_failing();

    assert_eq!(on_server.unconfirmed_sent_changes(), 1);
    assert_eq!(proxy.requests_holding("SUMMARY:Standup"), 0, "held back");
    proxy.come_back();
    on_server.sync_keeping(&["Standup"]);
}

#[test]
fn an_edit_of_a_recurring_event_with_an_exception_undone_after_its_answer_was_lost_stays_undone() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("weekly", weekly(&[12]))]).writable();
    let titles = on_server.titles();
    let all = on_server.event_entry("Weekly");
    let times = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
    reschedule_all(&on_server.core, all, times).unwrap();
    on_server.sync_losing_the_answers(&proxy);
    assert!(!on_server.on_the_server("weekly").contains("Moved 12"));
    ctrl_z(&on_server.core);

    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    on_server.sync_keeping(&titles);
}

/// Ticket 18: a change taken back after a send whose answer was lost differs
/// no more between the marks, but the server may hold it, so the Unsent Mark
/// and the sidebar's count show it until the next sync.
#[test]
fn an_edit_undone_after_its_answer_was_lost_counts_as_unsent_until_the_next_sync() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    assert_eq!(on_server.unsent(on_server.work), 1, "not taken back yet");

    ctrl_z(&on_server.core);

    assert_eq!(on_server.differing(), [""; 0]);
    assert_eq!(on_server.unsent(on_server.work), 1);
    assert!(on_server.event("Standup").unsent_change.is_some());
    assert!(on(&on_server.core, "2026-10-05").unsent_since.is_some());

    on_server.sync_keeping(&["Standup"]);

    assert_eq!(on_server.event("Standup").unsent_change, None);
    assert_eq!(on(&on_server.core, "2026-10-05").unsent_since, None);
}

/// Ticket 18: where the user may no longer change the Calendar, the sync that
/// finds the server holding the edit taken back says so at once, so the quit
/// dialog gives that as the reason.
#[test]
fn an_edit_undone_after_its_answer_was_lost_is_refused_by_a_server_read_only_calendar() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);
    ctrl_z(&on_server.core);

    on_server.sync_incoming_only();

    assert_eq!(on_server.unsent(on_server.work), 1);
    assert_eq!(
        on_server.status(on_server.work),
        SyncStatus::SyncError {
            error: ErrorCode::WritesRefused
        }
    );
}

/// Ticket 18: an edit back by hand makes another Entry Version than the one
/// with the server's mark, and a further edit differs from both.
#[test]
fn an_event_edited_after_its_answer_was_lost_counts_as_unsent_once() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.rename("Standup", "Sent");
    on_server.sync_losing_the_answers(&proxy);

    on_server.rename("Sent", "Newer");
    assert_eq!(on_server.unsent(on_server.work), 1);

    on_server.rename("Newer", "Standup");
    assert_eq!(on_server.unsent(on_server.work), 1);
}

/// Ticket 18: no Event shows a create that was taken back, but the server may
/// hold it, so the Calendar counts it.
#[test]
fn creates_and_deletions_taken_back_after_a_lost_answer_count_as_unsent() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    on_server.create_dentist();
    on_server.sync_losing_the_answers(&proxy);
    on_server.delete("Dentist");

    assert_eq!(on_server.differing(), [""; 0]);
    assert_eq!(on_server.unsent(on_server.work), 1);

    on_server.sync_keeping(&["Standup"]);
    on_server.delete("Standup");
    on_server.sync_losing_the_answers(&proxy);
    ctrl_z(&on_server.core);

    assert_eq!(on_server.differing(), [""; 0]);
    assert_eq!(on_server.unsent(on_server.work), 1);
    assert!(on_server.event("Standup").unsent_change.is_some());
}

/// Ticket 18: the record names the Exceptions sent along too, of which one the
/// user never changed is no Unsent Change.
#[test]
fn an_unchanged_exception_sent_along_doesnt_count_as_unsent() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("weekly", weekly(&[12]))]).writable();
    let weekly = on_server.event("Weekly");
    on_server
        .core
        .edit_occurrence(
            &weekly.reference,
            choice(
                &on_server.core,
                &weekly.reference.identity,
                Scope::All,
                false,
            ),
            EventDraft {
                // The Exception has a title of its own, which it keeps.
                title: "Sent".to_owned(),
                repeat: weekly.repeat,
                ..draft(on_server.work, "", weekly.shown_times)
            },
        )
        .unwrap();
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.sync_losing_the_answers(&proxy);
    assert_eq!(on_server.unconfirmed_sent_changes(), 2);
    assert_eq!(on_server.unsent(on_server.work), 1);

    ctrl_z(&on_server.core);

    assert_eq!(on_server.unsent(on_server.work), 1);
    assert!(on(&on_server.core, "2026-10-05").unsent_since.is_some());
    assert_eq!(on(&on_server.core, "2026-10-12").unsent_since, None);
}

/// An Event without a time zone that was sent is read back in the zone it was
/// pinned to then, also where the user has deleted it since or given it a time
/// with a zone.
#[test]
fn a_floating_event_changed_after_its_answer_was_lost_keeps_the_change() {
    for deletes in [true, false] {
        let floating = ics("BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup\n\
             DTSTART:20261005T090000\nDTEND:20261005T093000\nEND:VEVENT\n");
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::through(&proxy, &[("standup", floating)]).writable();
        on_server.harness.clock.set_time_zone("Asia/Tokyo");
        on_server.rename("Standup", "Sent");
        on_server.sync_losing_the_answers(&proxy);
        assert!((on_server.on_the_server("standup")).contains("DTSTART:20261005T090000"));
        if deletes {
            on_server.delete("Sent");
            on_server.sync_keeping(&[]);
        } else {
            let times = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
            let sent = on_server.event("Sent").reference.identity.event;
            (on_server.core)
                .edit_event(
                    &reference(&on_server.core, sent),
                    draft(on_server.work, "Sent", times),
                )
                .unwrap();
            on_server.sync_keeping(&["Sent"]);
            assert_eq!(on_server.event("Sent").shown_times, times);
        }
    }
}

/// Ticket 193: a write answered without an ETag is read back, and what the
/// server holds is taken in, compared with what was sent, in the closing
/// Database Transaction.
impl OnServer {
    /// How many Entry Versions the Local Store holds.
    fn entry_versions(&self) -> i64 {
        (self.harness).read_local_store("SELECT COUNT(*) FROM entry_version")[0]
    }

    /// The origins of the Snapshots made after the Snapshot `before`.
    fn origins_since(&self, before: freecal_core::SnapshotId) -> Vec<String> {
        (self.harness).read_local_store(&format!(
            "SELECT origin FROM snapshot WHERE id > {} ORDER BY id",
            before.0
        ))
    }

    /// Syncs while `meanwhile` runs between the server's taking of the write
    /// holding `text` and its answer.
    fn sync_meanwhile(&self, proxy: &RewritingProxy, text: &str, meanwhile: impl FnOnce()) {
        let held = proxy.hold_answer(text);
        std::thread::scope(|scope| {
            let syncing = scope.spawn(|| self.sync());
            held.wait();
            meanwhile();
            drop(held);
            syncing.join().unwrap();
        });
    }
}

#[test]
fn a_server_adding_only_what_it_manages_makes_no_snapshot_and_undo_works() {
    for managed in [
        ("DTSTAMP:20", "DTSTAMP:19"),
        ("ORGANIZER:", "ORGANIZER;SCHEDULE-STATUS=1.2:"),
        ("ATTENDEE:", "ATTENDEE;SCHEDULE-STATUS=1.1:"),
    ] {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::through(&proxy, &[]).writable();
        // The user is the one attendee, so the Event has no Guests.
        let user = &on_server.user.name;
        on_server.put(
            "standup",
            ics(&format!(
                "BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup\nDTSTART:20261005T070000Z\n\
                 DTEND:20261005T073000Z\nORGANIZER:/{user}/\nATTENDEE:/{user}/\nEND:VEVENT\n"
            )),
        );
        on_server.sync();
        proxy.store_another_form(managed.0, managed.1);
        on_server.rename("Standup", "Sent");

        on_server.sync_keeping(&["Sent"]);

        let stored = on_server.on_the_server("standup");
        assert!(stored.contains(managed.1), "{stored}");
        ctrl_z(&on_server.core);
        on_server.sync_keeping(&["Standup"]);
    }
}

#[test]
fn a_servers_form_that_differs_is_an_incoming_sync_snapshot() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    proxy.store_another_form("SUMMARY:Sent", "SUMMARY:Stored");
    on_server.rename("Standup", "Sent");
    let before = newest_snapshot(&on_server.harness);
    let versions = on_server.entry_versions();

    on_server.sync();

    assert_eq!(on_server.origins_since(before), ["incoming_sync"]);
    assert_eq!(on_server.entry_versions(), versions + 1);
    on_server.assert_agreed_on(&["Stored"]);
    let (etag, _) = (on_server.radicale).get_event(&on_server.user, &on_server.url, "standup");
    assert_eq!(on_server.held("Stored").unwrap().etag, Some(etag));

    let writes = proxy.requests_holding("BEGIN:VEVENT");
    on_server.sync_keeping(&["Stored"]);
    assert_eq!(proxy.requests_holding("BEGIN:VEVENT"), writes);
}

#[test]
fn an_undo_after_a_servers_form_that_differs_is_blocked_and_writes_nothing() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    proxy.store_another_form("SUMMARY:Sent", "SUMMARY:Stored");
    on_server.rename("Standup", "Sent");
    on_server.sync();
    let before = newest_snapshot(&on_server.harness);

    let reason = blocked(on_server.core.ctrl_z().unwrap());

    assert!(
        matches!(reason, BlockedReason::ChangedOnServer { .. }),
        "{reason:?}"
    );
    assert_eq!(newest_snapshot(&on_server.harness), before);
    on_server.assert_agreed_on(&["Stored"]);
}

#[test]
fn a_change_made_while_a_write_stored_unchanged_ran_is_sent_next() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    proxy.drop_etags_of_writes();
    on_server.rename("Standup", "Sent");

    on_server.sync_meanwhile(&proxy, "SUMMARY:Sent", || {
        on_server.rename("Sent", "Meanwhile");
    });

    assert_eq!(on_server.titles(), ["Meanwhile"]);
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.assert_marked_as_on_the_server();
    on_server.sync_keeping(&["Meanwhile"]);
}

#[test]
fn a_change_made_while_a_write_the_server_rewrote_ran_is_replaced_by_its_form() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    proxy.store_another_form("SUMMARY:Sent", "SUMMARY:Stored");
    on_server.rename("Standup", "Sent");

    on_server.sync_meanwhile(&proxy, "SUMMARY:Sent", || {
        on_server.rename("Sent", "Meanwhile");
    });

    on_server.assert_agreed_on(&["Stored"]);
}

#[test]
fn someone_elses_change_in_the_read_back_is_in_the_same_snapshot() {
    // After the other one, so that the titles have one order.
    let review = |title| {
        ics(&format!(
            "BEGIN:VEVENT\nUID:review\nSUMMARY:{title}\nDTSTART:20261005T080000Z\n\
             DTEND:20261005T083000Z\nEND:VEVENT\n"
        ))
    };
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", titled("standup", "Standup")),
            ("review", review("Review")),
        ],
    )
    .writable();
    proxy.store_another_form("SUMMARY:First sent", "SUMMARY:First stored");
    on_server.rename("Standup", "First sent");
    on_server.rename("Review", "Second sent");
    let before = newest_snapshot(&on_server.harness);

    on_server.sync_meanwhile(&proxy, "SUMMARY:Second sent", || {
        on_server.put("review", review("Someone else's"));
    });

    assert_eq!(on_server.origins_since(before), ["incoming_sync"]);
    on_server.assert_agreed_on(&["First stored", "Someone else's"]);
}

#[test]
fn someone_elses_deletion_found_in_the_read_back_is_in_the_same_snapshot() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", titled("standup", "Standup")),
            ("review", titled("review", "Review")),
        ],
    )
    .writable();
    proxy.store_another_form("SUMMARY:First sent", "SUMMARY:First stored");
    on_server.rename("Standup", "First sent");
    on_server.rename("Review", "Second sent");
    let before = newest_snapshot(&on_server.harness);

    on_server.sync_meanwhile(&proxy, "SUMMARY:Second sent", || {
        on_server.delete_on_the_server("review");
    });

    assert_eq!(on_server.origins_since(before), ["incoming_sync"]);
    on_server.assert_agreed_on(&["First stored"]);
}

/// A sync token needn't tell of a resource that came and went since. One kept
/// without an ETag is asked for at each Incoming Sync, which finds it gone.
#[test]
fn a_resource_without_an_etag_the_server_doesnt_hold_is_gone() {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("review", titled("review", "Review")),
    ]);
    on_server.harness.arrange_local_store(
        "UPDATE caldav_server_object SET etag = NULL, \
         href = replace(href, 'standup', 'came-and-went') WHERE uid = 'standup'",
    );

    on_server.sync();

    assert_eq!(on_server.titles(), ["Review"]);
    assert_eq!(on_server.marked().len(), 1);
}

/// The resource is kept without an ETag, so the next Incoming Sync fetches it
/// and compares it with what was sent, also where it is gone by then.
#[test]
fn a_read_back_that_fails_is_left_to_the_next_incoming_sync() {
    for about_account in [true, false] {
        for gone in [true, false] {
            let proxy = RewritingProxy::new(Radicale::shared(), "calendar-data", "no-data");
            proxy.stop_rewriting();
            let on_server = OnServer::through(&proxy, &[]).writable();
            proxy.drop_etags_of_writes();
            on_server.create_dentist();

            let held = proxy.hold_answer("SUMMARY:Dentist");
            std::thread::scope(|scope| {
                let syncing = scope.spawn(|| on_server.sync_failing());
                held.wait();
                match about_account {
                    true => proxy.go_away(),
                    false => proxy.start_rewriting(),
                }
                drop(held);
                syncing.join().unwrap();
            });
            proxy.come_back();
            proxy.stop_rewriting();

            assert_eq!(on_server.held("Dentist").unwrap().etag, None);
            assert_eq!(on_server.unsent(on_server.work), 0);
            if gone {
                on_server.radicale.delete_event(
                    &on_server.user,
                    &on_server.url,
                    &on_server.radicale.event_names(&on_server.url)[0],
                );
                on_server.sync();
                on_server.assert_agreed_on(&[]);
            } else {
                on_server.sync_keeping(&["Dentist"]);
            }
        }
    }
}

/// Ticket 353: a resource the answer to the read-back leaves out isn't gone.
/// The read-back counts as failed, so that it is kept without an ETag and the
/// Incoming Sync right after asks for it again, with what was sent as the base.
#[test]
fn a_read_back_that_leaves_out_what_was_sent_deletes_nothing() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(
        &proxy,
        &[
            ("standup", titled("standup", "Standup")),
            ("review", titled("review", "Review")),
        ],
    )
    .writable();
    proxy.store_another_form("X-CUSTOM", "X-STORED");
    on_server.rename("Standup", "Standup sent");
    on_server.rename("Review", "Review sent");
    let before = newest_snapshot(&on_server.harness);
    let fetches = proxy.requests_holding("calendar-multiget");
    proxy.leave_out("review");

    on_server.sync_failing();

    assert_eq!(
        proxy.requests_holding("calendar-multiget") - fetches,
        2,
        "the read-back and the Incoming Sync after it"
    );
    let titles = || {
        let mut titles = on_server.titles();
        titles.sort();
        titles
    };
    assert_eq!(titles(), ["Review sent", "Standup sent"]);
    assert_eq!(newest_snapshot(&on_server.harness), before);
    for title in ["Review sent", "Standup sent"] {
        assert_eq!(on_server.held(title).unwrap().etag, None, "{title}");
    }
    assert_eq!(on_server.unsent(on_server.work), 0);

    proxy.leave_out_nothing();
    on_server.sync();

    assert_eq!(titles(), ["Review sent", "Standup sent"]);
    assert_eq!(on_server.origins_since(before), ["incoming_sync"]);
    on_server.assert_marked_as_on_the_server();
}

/// Removing a Calendar doesn't wait for its sync activity.
#[test]
fn a_calendar_removed_while_a_write_ran_ends_its_sync_without_an_error() {
    for etags in [true, false] {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = with_standup(&proxy);
        if !etags {
            proxy.drop_etags_of_writes();
        }
        on_server.rename("Standup", "Sent");

        on_server.sync_meanwhile(&proxy, "SUMMARY:Sent", || {
            on_server.core.remove_calendar(on_server.work).unwrap();
        });

        assert!(on_server.core.list_calendars().unwrap().is_empty());
    }
}

/// The stop is at the Snapshot, after the marks and the ETag were written.
#[test]
fn a_stop_inside_the_closing_transaction_leaves_nothing_of_it() {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = with_standup(&proxy);
    proxy.store_another_form("SUMMARY:Sent", "SUMMARY:Stored");
    on_server.rename("Standup", "Sent");
    let before = newest_snapshot(&on_server.harness);
    let (held, marked) = (on_server.held("Sent").unwrap().etag, on_server.marked());
    on_server.harness.arrange_local_store(
        "CREATE TRIGGER stop BEFORE INSERT ON snapshot \
         BEGIN SELECT RAISE(ABORT, 'FreeCal stops here'); END",
    );

    on_server.sync_failing();

    on_server.harness.arrange_local_store("DROP TRIGGER stop");
    assert!(on_server.on_the_server("standup").contains("Stored"));
    assert_eq!(on_server.titles(), ["Sent"]);
    assert_eq!(on_server.held("Sent").unwrap().etag, held);
    assert_eq!(on_server.marked(), marked);
    assert_eq!(on_server.unconfirmed_sent_changes(), 1);

    on_server.sync();

    assert_eq!(on_server.origins_since(before), ["incoming_sync"]);
    on_server.assert_agreed_on(&["Stored"]);
}

/// A floating Event is read back in the zone it was pinned to.
#[test]
fn a_floating_event_is_read_back_in_its_pinned_zone() {
    let floating = ics("BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup\n\
         DTSTART:20261005T090000\nDTEND:20261005T093000\nEND:VEVENT\n");
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let on_server = OnServer::through(&proxy, &[("standup", floating)]).writable();
    on_server.harness.clock.set_time_zone("Asia/Tokyo");
    proxy.drop_etags_of_writes();
    on_server.rename("Standup", "Sent");
    let before = newest_snapshot(&on_server.harness);

    on_server.sync_meanwhile(&proxy, "SUMMARY:Sent", || on_server.delete("Sent"));

    assert_eq!(on_server.titles(), [""; 0]);
    on_server.sync();
    assert_eq!(on_server.origins_since(before), ["user"]);
    on_server.assert_agreed_on(&[]);
}

/// Whoever starts it, a sync of a Calendar waits for the one running: neither
/// reads or writes the Calendar on the server meanwhile.
#[test]
fn an_incoming_and_an_outgoing_sync_of_a_calendar_never_overlap() {
    const INCOMING: &str = "sync-collection";
    const WRITE: &str = "BEGIN:VEVENT";
    // (the request whose answer is held, what the other sync would do)
    for (held_request, other) in [("SUMMARY:Sent", INCOMING), (INCOMING, WRITE)] {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = with_standup(&proxy);
        if other == INCOMING {
            on_server.rename("Standup", "Sent");
        }
        let held = proxy.hold_answer(held_request);

        std::thread::scope(|scope| {
            let first = scope.spawn(|| on_server.sync());
            held.wait();
            if other == WRITE {
                on_server.rename("Standup", "Sent");
            }
            let before = proxy.requests_holding(other);
            let second = scope.spawn(|| {
                (on_server.core)
                    .sync_account(on_server.account, StartedBy::User)
                    .unwrap();
            });
            std::thread::sleep(std::time::Duration::from_millis(500));
            assert_eq!(proxy.requests_holding(other), before, "{other}");
            assert!(!second.is_finished());
            drop(held);
            first.join().unwrap();
            second.join().unwrap();
            assert!(proxy.requests_holding(other) > before, "{other}");
        });

        assert_eq!(proxy.requests_holding(WRITE), 1);
        on_server.assert_agreed_on(&["Sent"]);
    }
}
