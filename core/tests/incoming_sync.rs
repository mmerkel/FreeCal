//! What an Incoming Sync does with Events the server, the user or both
//! changed (ticket 189; ADR 0019, "An Incoming Sync"; ADR 0027: the server's
//! version wins), through the core interface against Radicale. Each case of
//! the comparison is a unit test of the Incoming Sync Plan.

mod support;

use freecal_core::{
    BlockedReason, EventDraft, Scope, ScopeChoice, Signal, SnapshotId, StartedBy, UndoReply,
};
use support::radicale::{NewCalendar, Radicale, RewritingProxy};
use support::{
    OnServer, blocked, choice, ctrl_z, draft, ics, newest_snapshot, on, put_events, reference,
    timed,
};

impl OnServer {
    /// Renames the Event titled `title`, which doesn't repeat.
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

    /// Creates an Event titled `title`.
    fn create(&self, title: &str) {
        let times = timed("2026-10-07T09:00:00", "2026-10-07T10:00:00");
        self.core
            .create_event(draft(self.work, title, times))
            .unwrap();
    }

    /// Gives the Occurrence on `date` of [`weekly`] the title `title`, in
    /// `scope`.
    fn rename_on(&self, date: &str, scope: Scope, title: &str) {
        let occurrence = on(&self.core, date);
        let identity = &occurrence.reference.identity;
        let chosen = match scope {
            Scope::This => ScopeChoice::This,
            wider => choice(&self.core, identity, wider, false),
        };
        self.core
            .edit_occurrence(
                &occurrence.reference,
                chosen,
                EventDraft {
                    title: title.to_owned(),
                    repeat: support::details(&self.core, identity.event).repeat,
                    ..draft(self.work, "", occurrence.shown_times)
                },
            )
            .unwrap();
    }

    fn delete_on_the_server(&self, name: &str) {
        self.radicale.delete_event(&self.user, &self.url, name);
    }

    /// The iCalendar object `name` the server holds.
    fn on_the_server(&self, name: &str) -> String {
        self.radicale.get_event(&self.user, &self.url, name).1
    }

    /// Syncs without sending, and gives back the Snapshot made, if any.
    fn take_in(&self) -> Option<SnapshotId> {
        let before = newest_snapshot(&self.harness);
        self.sync_incoming_only();
        let after = newest_snapshot(&self.harness);
        assert!(after.0 - before.0 <= 1, "one Snapshot at most");
        (after != before).then_some(after)
    }

    fn sync(&self) {
        self.core
            .sync_account(self.account, StartedBy::FreeCal)
            .unwrap();
    }

    /// Syncs, and runs `meanwhile` once the server answered with the changed
    /// resources, before FreeCal has the answer.
    fn during_a_fetch<T>(&self, proxy: &RewritingProxy, meanwhile: impl FnOnce() -> T) -> T {
        let held = proxy.hold_answer("calendar-multiget");
        std::thread::scope(|scope| {
            let syncing = scope.spawn(|| self.sync());
            held.wait();
            let done = meanwhile();
            drop(held);
            syncing.join().unwrap();
            done
        })
    }

    /// The Calendar's titles, in the alphabet's order.
    fn sorted_titles(&self) -> Vec<String> {
        let mut titles = self.titles();
        titles.sort();
        titles
    }

    /// Asserts that the Calendar holds `titles`, sorted, all as on the server, and
    /// that the next sync sends nothing and makes no Snapshot.
    fn assert_follows_the_server(&self, titles: &[&str]) {
        assert_eq!(self.sorted_titles(), titles);
        assert_eq!(self.unsent(self.work), 0);
        assert_eq!(self.differing(), [""; 0]);
        self.assert_marked_as_on_the_server();
        let held = self.radicale.event_names(&self.url);
        let objects = || -> Vec<_> {
            held.iter()
                .map(|name| self.radicale.get_event(&self.user, &self.url, name))
                .collect()
        };
        let (snapshot, before) = (newest_snapshot(&self.harness), objects());
        self.sync();
        assert_eq!(self.radicale.event_names(&self.url), held);
        assert_eq!(objects(), before, "nothing is sent");
        assert_eq!(newest_snapshot(&self.harness), snapshot);
    }

    /// Asserts that the Calendar holds `titles`, with `unsent` Unsent
    /// Changes, the server's marks on what the server holds, and that the
    /// next sync sends them.
    fn assert_still_to_be_sent(&self, titles: &[&str], unsent: u32) {
        assert_eq!(self.titles(), titles);
        assert_eq!(self.unsent(self.work), unsent);
        self.assert_marked_as_on_the_server();
        self.sync();
        assert_eq!(self.titles(), titles);
        assert_eq!(self.unsent(self.work), 0);
        assert_eq!(self.differing(), [""; 0]);
        self.assert_marked_as_on_the_server();
    }

    /// How many Version Spans have `bound`, `begin` or `end`, at `snapshot`.
    fn spans(&self, bound: &str, snapshot: SnapshotId) -> i64 {
        self.harness.read_local_store::<i64>(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"{bound}\" = {}",
            snapshot.0
        ))[0]
    }
}

/// An Event with the UID `uid` on 5 October 2026, holding the lines `more`.
fn with_lines(uid: &str, title: &str, more: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\n{more}END:VEVENT\n"
    ))
}

fn titled(uid: &str, title: &str) -> Vec<u8> {
    with_lines(uid, title, "")
}

/// A Recurring Event on 5, 12 and 19 October 2026 titled `title`, with an
/// Exception of each day in `exceptions`, a title each.
fn weekly(title: &str, exceptions: &[(u32, &str)]) -> Vec<u8> {
    let exceptions: String = (exceptions.iter())
        .map(|(day, title)| {
            format!(
                "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\n\
                 RECURRENCE-ID:202610{day:02}T080000Z\nDTSTART:202610{day:02}T090000Z\n\
                 DTEND:202610{day:02}T100000Z\nEND:VEVENT\n"
            )
        })
        .collect();
    ics(&format!(
        "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nDTSTART:20261005T080000Z\n\
         DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n{exceptions}"
    ))
}

/// "Weekly" with the Exceptions "Twelve" and "Nineteen", writable.
fn with_two_exceptions() -> OnServer {
    let exceptions = [(12, "Twelve"), (19, "Nineteen")];
    OnServer::with(&[("weekly", weekly("Weekly", &exceptions))]).writable()
}

/// "Standup" alone, writable.
fn with_standup() -> OnServer {
    OnServer::with(&[("standup", titled("standup", "Standup"))]).writable()
}

/// Events titled `titles`, writable, and the proxy FreeCal reaches the server
/// through.
fn through_a_proxy(titles: &[&str]) -> (OnServer, RewritingProxy) {
    let proxy = RewritingProxy::passthrough(Radicale::shared());
    let events: Vec<_> = (titles.iter())
        .map(|title| (title.to_lowercase(), title))
        .collect();
    let events: Vec<_> = (events.iter())
        .map(|(name, title)| (name.as_str(), titled(name, title)))
        .collect();
    let on_server = OnServer::arranged(
        Radicale::shared().user(),
        NewCalendar::default(),
        Radicale::create_calendar,
        Some(&proxy.url),
        put_events(&events),
    );
    (on_server.writable(), proxy)
}

#[test]
fn what_the_server_alone_changed_is_taken_in() {
    let on_server = OnServer::with(&[
        ("edited", titled("edited", "Edited")),
        ("gone", titled("gone", "Gone")),
    ])
    .writable();
    on_server.put("edited", titled("edited", "Edited there"));
    on_server.put("created", titled("created", "Created there"));
    on_server.delete_on_the_server("gone");

    let snapshot = on_server.take_in().expect("a Snapshot");

    assert_eq!(on_server.spans("begin", snapshot), 2);
    assert_eq!(on_server.spans("end", snapshot), 2);
    let recorded = on_server.harness.read_local_store::<i64>(&format!(
        "SELECT COUNT(*) FROM incoming_entry_version WHERE snapshot = {}",
        snapshot.0
    ));
    assert_eq!(recorded, [2], "each version taken in");
    on_server.assert_follows_the_server(&["Created there", "Edited there"]);
}

#[test]
fn what_the_user_alone_changed_stays_to_be_sent() {
    let on_server = OnServer::with(&[
        ("edited", titled("edited", "Edited")),
        ("gone", titled("gone", "Gone")),
    ])
    .writable();
    on_server.rename("Edited", "Edited here");
    on_server.delete("Gone");
    on_server.create("Created here");

    assert_eq!(on_server.take_in(), None);

    on_server.assert_still_to_be_sent(&["Edited here", "Created here"], 3);
}

/// An edit on both sides, one against a deletion on the server, and a
/// deletion against an edit there.
#[test]
fn what_both_changed_differently_is_replaced_by_the_servers_version() {
    let on_server = OnServer::with(&[
        ("both", titled("both", "Both")),
        ("gone", titled("gone", "Gone there")),
        ("deleted", titled("deleted", "Deleted here")),
    ])
    .writable();
    on_server.rename("Both", "Both here");
    on_server.rename("Gone there", "Gone there but edited here");
    on_server.delete("Deleted here");
    on_server.put("both", titled("both", "Both there"));
    on_server.delete_on_the_server("gone");
    on_server.put(
        "deleted",
        titled("deleted", "Deleted here but edited there"),
    );
    let users = on_server
        .harness
        .current_entry_version_id(on_server.event("Both here").reference.identity.event);

    let snapshot = on_server.take_in().expect("a Snapshot");

    let ended = on_server.harness.read_local_store::<i64>(&format!(
        "SELECT \"end\" FROM entry_version_span WHERE entry_version = {users}"
    ));
    assert_eq!(ended, [snapshot.0], "the User's Version ends, uncopied");
    assert_eq!(on_server.spans("begin", snapshot), 2);
    assert_eq!(on_server.spans("end", snapshot), 2);
    on_server.assert_follows_the_server(&["Both there", "Deleted here but edited there"]);
}

/// Each side created an Event with one UID: the user's, not sent yet, is
/// imported.
#[test]
fn an_event_created_on_both_sides_is_the_servers() {
    let on_server = OnServer::with(&[]).writable();
    support::import(
        &on_server.core,
        on_server.work,
        titled("standup", "Standup here"),
        freecal_core::ExistingEvents::Update,
    );
    assert_eq!(on_server.titles(), ["Standup here"]);
    on_server.put("standup", titled("standup", "Standup there"));

    assert!(on_server.take_in().is_some());

    on_server.assert_follows_the_server(&["Standup there"]);
}

/// As above with one content: the server's mark goes on the user's row.
#[test]
fn an_event_created_alike_on_both_sides_makes_no_snapshot() {
    let on_server = OnServer::with(&[]).writable();
    support::import(
        &on_server.core,
        on_server.work,
        titled("standup", "Standup"),
        freecal_core::ExistingEvents::Update,
    );
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.put("standup", titled("standup", "Standup"));

    assert_eq!(on_server.take_in(), None);

    on_server.assert_follows_the_server(&["Standup"]);
}

#[test]
fn an_event_deleted_on_both_sides_makes_no_snapshot() {
    let on_server = with_standup();
    on_server.delete("Standup");
    on_server.delete_on_the_server("standup");

    assert_eq!(on_server.take_in(), None);

    on_server.assert_follows_the_server(&[]);
}

/// The window shows what waits to be sent, so marks that move without a
/// Snapshot send the Signal where they end an Unsent Change, and only there.
#[test]
fn unsent_changes_that_end_without_a_snapshot_send_the_signal() {
    let on_server = with_standup();
    let signals = || {
        let received = on_server.harness.signals.received_but_sync_status();
        on_server.harness.signals.clear();
        received
    };
    on_server.rename("Standup", "Standup moved");
    on_server.put("standup", titled("standup", "Standup moved"));
    signals();

    assert_eq!(on_server.take_in(), None);

    let changed = Signal::OccurrencesChanged {
        calendar_ids: vec![on_server.work],
    };
    let received = signals();
    assert!(!received.is_empty() && received.iter().all(|signal| *signal == changed));
    assert_eq!(on_server.unsent(on_server.work), 0);
    assert_eq!(on_server.take_in(), None);
    assert_eq!(signals(), []);
}

/// An Unsent Change made while an Incoming Sync fetches, which the sync ends
/// without a Snapshot, as it is what the server holds: the window is told.
#[test]
fn a_change_made_during_an_incoming_sync_that_it_ends_sends_the_signal() {
    let (on_server, proxy) = through_a_proxy(&["Standup"]);
    on_server.put("standup", titled("standup", "Standup moved"));

    let made = on_server.during_a_fetch(&proxy, || {
        on_server.rename("Standup", "Standup moved");
        assert_eq!(on_server.unsent(on_server.work), 1);
        on_server.harness.signals.clear();
        newest_snapshot(&on_server.harness)
    });

    assert_eq!(newest_snapshot(&on_server.harness), made);
    let changed = Signal::OccurrencesChanged {
        calendar_ids: vec![on_server.work],
    };
    let received = on_server.harness.signals.received_but_sync_status();
    assert_eq!(received, [changed]);
    on_server.assert_follows_the_server(&["Standup moved"]);
}

/// The user's side is read once the server's is fetched, so what the user
/// changes meanwhile is kept, or replaced, as if changed before the sync.
#[test]
fn changes_made_during_an_incoming_sync_are_compared_like_earlier_ones() {
    let (on_server, proxy) = through_a_proxy(&["Lunch", "Standup"]);
    on_server.put("lunch", titled("lunch", "Lunch there"));

    on_server.during_a_fetch(&proxy, || {
        on_server.rename("Lunch", "Lunch here");
        on_server.rename("Standup", "Standup here");
        on_server.create("Created here");
    });

    on_server.assert_still_to_be_sent(&["Standup here", "Lunch there", "Created here"], 2);
}

/// A property FreeCal doesn't show counts like any field: changed there
/// alone it is followed, and the user's edit alone is sent with it.
#[test]
fn unimplemented_fields_changed_on_one_side() {
    let custom =
        |title: &str, value: &str| with_lines("standup", title, &format!("X-CUSTOM:{value}\n"));
    let on_server = OnServer::with(&[("standup", custom("Standup", "old"))]).writable();
    on_server.put("standup", custom("Standup", "new"));

    assert!(on_server.take_in().is_some());
    on_server.assert_follows_the_server(&["Standup"]);

    on_server.rename("Standup", "Standup moved");
    assert_eq!(on_server.take_in(), None);
    on_server.assert_still_to_be_sent(&["Standup moved"], 1);
    let sent = on_server.on_the_server("standup");
    assert!(sent.contains("X-CUSTOM:new"), "{sent}");
    assert!(sent.contains("SUMMARY:Standup moved"), "{sent}");
}

/// The user changes such a property by an import.
#[test]
fn unimplemented_fields_changed_on_both_sides_are_the_servers() {
    let custom = |value: &str| with_lines("standup", "Standup", &format!("X-CUSTOM:{value}\n"));
    let on_server = OnServer::with(&[("standup", custom("old"))]).writable();
    support::import(
        &on_server.core,
        on_server.work,
        custom("here"),
        freecal_core::ExistingEvents::Update,
    );
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.put("standup", custom("there"));

    assert!(on_server.take_in().is_some());

    on_server.assert_follows_the_server(&["Standup"]);
    assert!(
        on_server
            .on_the_server("standup")
            .contains("X-CUSTOM:there")
    );
}

/// Whichever side changed the Recurring Event, and the other one Occurrence.
#[test]
fn the_recurring_event_against_an_occurrence_replaces_the_whole_uid() {
    let on_server = with_two_exceptions();
    on_server.rename_on("2026-10-05", Scope::All, "Weekly here");
    let there = weekly("Weekly", &[(12, "Twelve there"), (19, "Nineteen")]);
    on_server.put("weekly", there);

    assert!(on_server.take_in().is_some());
    on_server.assert_follows_the_server(&["Nineteen", "Twelve there", "Weekly"]);

    on_server.rename_on("2026-10-19", Scope::This, "Nineteen here");
    let there = weekly("Weekly there", &[(12, "Twelve there"), (19, "Nineteen")]);
    on_server.put("weekly", there);

    assert!(on_server.take_in().is_some());
    on_server.assert_follows_the_server(&["Nineteen", "Twelve there", "Weekly there"]);
}

/// An Occurrence the user deletes is an Excluded Date of the Recurring Event.
#[test]
fn an_occurrence_deleted_here_against_another_changed_there_comes_back() {
    let on_server = OnServer::with(&[("weekly", weekly("Weekly", &[]))]).writable();
    on_server
        .core
        .delete_occurrence(&on(&on_server.core, "2026-10-12").reference)
        .unwrap();
    assert_eq!(on_server.titles(), ["Weekly", "Weekly"]);
    on_server.put("weekly", weekly("Weekly", &[(19, "Nineteen there")]));

    assert!(on_server.take_in().is_some());

    on_server.assert_follows_the_server(&["Nineteen there", "Weekly", "Weekly"]);
}

#[test]
fn changes_to_different_exceptions_are_both_kept() {
    let on_server = with_two_exceptions();
    on_server.rename_on("2026-10-12", Scope::This, "Twelve here");
    let there = weekly("Weekly", &[(12, "Twelve"), (19, "Nineteen there")]);
    on_server.put("weekly", there);

    assert!(on_server.take_in().is_some());

    on_server.assert_still_to_be_sent(&["Weekly", "Twelve here", "Nineteen there"], 1);
}

#[test]
fn of_two_exceptions_changed_here_only_the_one_changed_there_too_is_replaced() {
    let on_server = with_two_exceptions();
    on_server.rename_on("2026-10-12", Scope::This, "Twelve here");
    on_server.rename_on("2026-10-19", Scope::This, "Nineteen here");
    let there = weekly("Weekly", &[(12, "Twelve there"), (19, "Nineteen")]);
    on_server.put("weekly", there);

    let snapshot = on_server.take_in().expect("a Snapshot");

    assert_eq!(on_server.spans("begin", snapshot), 1);
    assert_eq!(on_server.spans("end", snapshot), 1);
    on_server.assert_still_to_be_sent(&["Weekly", "Twelve there", "Nineteen here"], 1);
}

/// The Unsent Changes that stay keep their time and the reason of the failed
/// send; the one replaced goes.
#[test]
fn an_unsent_change_that_stays_keeps_its_time_and_reason() {
    let on_server = with_two_exceptions();
    on_server.rename_on("2026-10-12", Scope::This, "Twelve here");
    on_server.rename_on("2026-10-19", Scope::This, "Nineteen here");
    on_server.harness.arrange_local_store(
        "UPDATE unsent_change SET since = 7, send_failure = '{\"kind\":\"serverChanged\"}'",
    );
    let there = weekly("Weekly", &[(12, "Twelve there"), (19, "Nineteen")]);
    on_server.put("weekly", there);

    on_server.take_in();

    let unsent = on_server.harness.read_local_store::<String>(
        "SELECT title || ' ' || since || ' ' || send_failure FROM unsent_change \
         JOIN current_entry_version USING (event_entry)",
    );
    assert_eq!(unsent, ["Nineteen here 7 {\"kind\":\"serverChanged\"}"]);
}

/// An Undo waits to be sent like any change, and doesn't hold back what the
/// server changed in other Events.
#[test]
fn an_undo_not_yet_sent_is_replaced_by_a_further_change_on_the_server() {
    let on_server = OnServer::with(&[
        ("standup", titled("standup", "Standup")),
        ("review", titled("review", "Review")),
    ])
    .writable();
    on_server.rename("Standup", "Standup here");
    on_server.sync();
    ctrl_z(&on_server.core);
    assert_eq!(on_server.unsent(on_server.work), 1);
    on_server.put("review", titled("review", "Review there"));

    assert!(on_server.take_in().is_some());
    assert_eq!(on_server.sorted_titles(), ["Review there", "Standup"]);
    assert_eq!(on_server.unsent(on_server.work), 1);

    on_server.put("standup", titled("standup", "Standup there"));
    assert!(on_server.take_in().is_some());

    on_server.assert_follows_the_server(&["Review there", "Standup there"]);
}

#[test]
fn a_second_change_on_the_server_is_followed_like_the_first() {
    let on_server = with_standup();
    for title in ["Standup moved", "Standup moved again"] {
        on_server.put("standup", titled("standup", title));
        assert!(on_server.take_in().is_some());
        on_server.assert_follows_the_server(&[title]);
    }
}

#[test]
fn one_snapshot_holds_every_replacement_and_what_the_server_alone_changed() {
    let uids = ["a", "b", "c"];
    let events = uids.map(|uid| (uid, titled(uid, uid)));
    let on_server = OnServer::with(&events).writable();
    on_server.rename("a", "a here");
    on_server.rename("b", "b here");
    for uid in uids {
        on_server.put(uid, titled(uid, &format!("{uid} there")));
    }

    let snapshot = on_server.take_in().expect("a Snapshot");

    assert_eq!(on_server.spans("begin", snapshot), 3);
    assert_eq!(on_server.spans("end", snapshot), 3);
    on_server.assert_follows_the_server(&["a there", "b there", "c there"]);
}

/// The only change being a replacement, its Snapshot is made, and Ctrl+Z on
/// the replaced edit is blocked and leaves nothing to send.
#[test]
fn ctrl_z_on_a_replaced_edit_is_blocked_and_sends_nothing() {
    let on_server = with_standup();
    on_server.rename("Standup", "Standup here");
    on_server.put("standup", titled("standup", "Standup there"));
    let snapshot = on_server.take_in();
    assert!(snapshot.is_some());

    let reply: UndoReply = on_server.core.ctrl_z().unwrap();

    let title = "Standup there".to_owned();
    assert_eq!(blocked(reply), BlockedReason::ChangedOnServer { title });
    assert_eq!(Some(newest_snapshot(&on_server.harness)), snapshot);
    on_server.assert_follows_the_server(&["Standup there"]);
}

/// "Changed" compares content: the user's edits that end at what the server
/// had are no change.
#[test]
fn an_edit_back_by_hand_follows_the_server() {
    let on_server = with_standup();
    on_server.rename("Standup", "Standup here");
    on_server.rename("Standup here", "Standup");
    on_server.put("standup", titled("standup", "Standup there"));

    assert!(on_server.take_in().is_some());

    on_server.assert_follows_the_server(&["Standup there"]);
}

/// A sync that sends first: the server refuses the send of what it changed
/// itself, and the Incoming Sync of the same sync replaces it.
#[test]
fn a_whole_sync_replaces_an_edit_the_server_refused_as_it_changed_the_event() {
    let on_server = with_standup();
    on_server.rename("Standup", "Standup here");
    on_server.put("standup", titled("standup", "Standup there"));

    on_server.sync();

    on_server.assert_follows_the_server(&["Standup there"]);
}
