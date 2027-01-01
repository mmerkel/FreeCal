mod support;

use support::reference;

use freecal_core::{
    Apart, CalendarId, CoreError, ErrorCode, EventDraft, ExistingEvents, OccurrenceKind, Signal,
    SnapshotId, StartedBy, SyncStatus,
};
use support::radicale::{NewCalendar, Radicale, RewritingProxy};
use support::{
    Harness, OnServer, add_loaded_calendars, captured_log, date, details, draft, event, ics,
    newest_snapshot, recurrence_id, write_files,
};

/// (new term, code only) What tells an Incoming Sync which resources changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToldBy {
    SyncToken,
    /// Those of the whole listing, as on a server that gives no sync token.
    ETags,
    /// Nothing, as after the server reset the sync token: all are fetched.
    FullFetch,
}

impl ToldBy {
    const ALL: [Self; 3] = [Self::SyncToken, Self::ETags, Self::FullFetch];
}

impl OnServer {
    /// Like [`OnServer::with_files`], through `proxy`.
    fn files_through(proxy: &RewritingProxy, files: &[(&str, Vec<u8>)]) -> Self {
        Self::arranged(
            Radicale::shared().user(),
            NewCalendar::default(),
            Radicale::create_calendar,
            Some(&proxy.url),
            write_files(files),
        )
    }

    /// The Log line for the resource `name` ignored as it holds `uid`,
    /// which the resource `kept_by` keeps.
    fn kept_line(&self, name: &str, uid: &str, kept_by: &str) -> String {
        let calendar = self.url.strip_prefix(&self.radicale.url()).unwrap();
        let href = |name: &str| format!("/{calendar}{name}.ics");
        format!(
            "Ignored the CalDAV resource {:?} of Calendar {}: it holds the UID {uid:?} \
             that the CalDAV resource {:?} holds, which RFC 4791 §4.1 forbids",
            href(name),
            self.work.0,
            href(kept_by),
        )
    }

    /// Writes the object `name` straight into the server's storage.
    fn write(&self, name: &str, ics: Vec<u8>) {
        self.radicale.write_event_file(&self.url, name, ics);
    }

    /// Has the Calendar's next sync learn what changed by `told_by`.
    fn next_sync(&self, told_by: ToldBy) {
        let token = match told_by {
            ToldBy::SyncToken => return,
            ToldBy::ETags => "NULL",
            ToldBy::FullFetch => "'http://radicale.org/ns/sync/unknown'",
        };
        self.harness.arrange_local_store(&format!(
            "UPDATE calendar SET sync_token = {token} WHERE id = {}",
            self.work.0
        ));
    }

    /// The address of the object the Event titled `title` is in.
    fn href(&self, title: &str) -> String {
        self.held(title).expect("an object").href
    }

    /// Syncs the Account, which has only this Calendar, and returns the
    /// Snapshot the Calendar's sync made, if any.
    fn sync(&self) -> Option<SnapshotId> {
        let before = newest_snapshot(&self.harness);
        let synced = self
            .core
            .sync_account(self.account, StartedBy::FreeCal)
            .unwrap();
        assert_eq!(synced, [self.work]);
        let after = newest_snapshot(&self.harness);
        assert!(after.0 - before.0 <= 1, "one Snapshot at most");
        (after != before).then_some(after)
    }

    /// The ETag the server serves the object `name` with.
    fn etag(&self, name: &str) -> String {
        self.radicale.get_event(&self.user, &self.url, name).0
    }

    fn held_etag(&self, title: &str) -> Option<String> {
        self.held(title).and_then(|server| server.etag)
    }

    fn changed_signals(&self) -> Vec<Signal> {
        vec![Signal::OccurrencesChanged {
            calendar_ids: vec![self.work],
        }]
    }
}

/// Ticket 353: what the answer to a `calendar-multiget` neither holds nor
/// reports as gone.
mod left_out_of_an_answer {
    use super::*;

    impl OnServer {
        fn sync_token(&self) -> Option<String> {
            self.harness
                .read_local_store("SELECT sync_token FROM calendar WHERE sync_token IS NOT NULL")
                .pop()
        }

        /// A sync whose answer leaves out the resource `name` fails as the
        /// Calendar's, and keeps its sync token, its Events and Snapshots.
        fn sync_leaving_out(&self, proxy: &RewritingProxy, name: &str) {
            let held = || {
                (
                    self.sync_token(),
                    self.sorted_titles(),
                    newest_snapshot(&self.harness),
                )
            };
            let before = held();
            proxy.leave_out(name);

            let synced = self.core.sync_account(self.account, StartedBy::FreeCal);

            assert!(
                matches!(&synced, Err(CoreError::ResourceLeftOut(href)) if href.contains(name)),
                "{synced:?}"
            );
            assert_eq!(
                self.status(self.work),
                SyncStatus::SyncError {
                    error: ErrorCode::ResourceLeftOut
                }
            );
            assert_eq!(held(), before);
            proxy.leave_out_nothing();
        }
    }

    /// One changed and one new, and another changed that the answer holds.
    #[test]
    fn a_listed_resource_fails_the_sync_and_comes_with_the_next_whole_answer() {
        for told_by in ToldBy::ALL {
            let proxy = RewritingProxy::passthrough(Radicale::shared());
            let on_server = OnServer::files_through(
                &proxy,
                &[
                    ("standup", titled("standup", "Standup", "20261005")),
                    ("review", titled("review", "Review", "20261006")),
                ],
            );
            on_server.next_sync(told_by);
            on_server.write("standup", titled("standup", "Standup moved", "20261005"));
            on_server.write("review", titled("review", "Review moved", "20261006"));
            on_server.write("lunch", titled("lunch", "Lunch", "20261007"));

            on_server.sync_leaving_out(&proxy, "review");
            on_server.sync_leaving_out(&proxy, "lunch");
            on_server.sync();

            assert_eq!(
                on_server.sorted_titles(),
                ["Lunch", "Review moved", "Standup moved"],
                "{told_by:?}"
            );
            assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
        }
    }

    /// Asked for though nothing listed it.
    #[test]
    fn a_resource_held_without_an_etag_fails_the_sync_and_isnt_gone() {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::files_through(
            &proxy,
            &[
                ("standup", titled("standup", "Standup", "20261005")),
                ("review", titled("review", "Review", "20261006")),
            ],
        );
        on_server.harness.arrange_local_store(
            "UPDATE caldav_server_object SET etag = NULL WHERE uid = 'review'",
        );

        on_server.sync_leaving_out(&proxy, "review");
        assert_eq!(on_server.held_etag("Review"), None);
        on_server.sync();

        assert_eq!(on_server.sorted_titles(), ["Review", "Standup"]);
        assert!(on_server.held_etag("Review").is_some());
    }

    /// Left out, the Ignored Resource would take nothing over, and the Event
    /// would go.
    #[test]
    fn a_resource_asked_for_by_a_takeover_fails_the_sync() {
        for told_by in ToldBy::ALL {
            let proxy = RewritingProxy::passthrough(Radicale::shared());
            let on_server = OnServer::files_through(&proxy, &two_standups());
            on_server.next_sync(told_by);
            on_server.delete_on_the_server("a-standup");

            on_server.sync_leaving_out(&proxy, "b-standup");
            assert_eq!(on_server.titles(), ["Standup A"], "{told_by:?}");
            on_server.sync();

            assert_eq!(on_server.titles(), ["Standup B"], "{told_by:?}");
        }
    }

    /// As one deleted on the server between the listing and the fetch is.
    #[test]
    fn a_resource_asked_for_by_a_takeover_and_reported_gone_takes_nothing_over() {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::files_through(&proxy, &two_standups());
        on_server.delete_on_the_server("a-standup");
        proxy.answer_instead(
            "calendar-multiget",
            "<multistatus xmlns=\"DAV:\"><response><href>b-standup.ics</href>\
             <status>HTTP/1.1 404 Not Found</status></response></multistatus>",
        );

        on_server.sync();

        assert_eq!(on_server.titles(), Vec::<String>::new());
        assert_eq!(on_server.status(on_server.work), SyncStatus::Synced);
    }

    /// The listing names the resource `a%40b.ics`, the answer `a@b.ics`: it is
    /// kept at the listing's address, so that the next one finds it there.
    #[test]
    fn a_resource_answered_in_another_form_of_its_address_is_kept_once() {
        for told_by in ToldBy::ALL {
            let proxy = RewritingProxy::passthrough(Radicale::shared());
            let on_server = OnServer::files_through(&proxy, &[]);
            on_server.write("a@b", titled("standup", "Standup", "20261005"));
            let calendar_data =
                String::from_utf8(titled("standup", "Standup", "20261005")).unwrap();
            let answer = format!(
                "<multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\"><response>\
                 <href>a@b.ics</href><propstat><prop><getetag>{}</getetag>\
                 <C:calendar-data>{calendar_data}</C:calendar-data></prop>\
                 <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>",
                on_server.etag("a%40b"),
            );
            proxy.answer_instead("calendar-multiget", &answer);

            on_server.sync();

            let href = on_server.href("Standup");
            assert!(href.ends_with("/a%40b.ics"), "{href}");
            on_server.next_sync(told_by);
            assert_eq!(on_server.sync(), None, "{told_by:?}");
            assert_eq!(on_server.titles(), ["Standup"]);
            assert_eq!(on_server.href("Standup"), href);
        }
    }

    /// A server may report several in one `response` (RFC 4918 §14.24).
    #[test]
    fn each_resource_reported_gone_in_one_response_is_gone() {
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        let on_server = OnServer::files_through(
            &proxy,
            &[
                ("standup", titled("standup", "Standup", "20261005")),
                ("review", titled("review", "Review", "20261006")),
            ],
        );
        on_server
            .harness
            .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");
        proxy.answer_instead(
            "calendar-multiget",
            "<multistatus xmlns=\"DAV:\"><response><href>review.ics</href>\
             <href>standup.ics</href><status>HTTP/1.1 404 Not Found</status>\
             </response></multistatus>",
        );

        on_server.sync();

        assert_eq!(on_server.titles(), Vec::<String>::new());
    }
}

/// The Log lines about Ignored Resources and resources FreeCal can't read
/// this thread wrote since [`captured_log::start`].
fn resource_log_lines() -> Vec<String> {
    captured_log::lines_starting(&[
        "Ignored the CalDAV resource",
        "Couldn't read the CalDAV resource",
    ])
    .into_iter()
    .map(|(_, line)| line)
    .collect()
}

/// The object of an Event on `day` (`YYYYMMDD`) from 07:00 to 08:00 UTC.
fn titled(uid: &str, title: &str, day: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nDTSTART:{day}T070000Z\n\
         DTEND:{day}T080000Z\nEND:VEVENT\n"
    ))
}

/// "Standup A" at `a-standup` and "Standup B" at `b-standup`, both with the
/// UID `standup`.
fn two_standups() -> [(&'static str, Vec<u8>); 2] {
    [
        ("a-standup", standup("Standup A")),
        ("b-standup", standup("Standup B")),
    ]
}

fn standup(title: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nSUMMARY:{title}\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\nEND:VEVENT\n"
    ))
}

#[test]
fn a_sync_pulls_an_event_created_on_the_server() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    synced.put(
        "review",
        ics(&event(
            "review",
            "DTSTART:20261006T070000Z",
            "DTEND:20261006T080000Z",
        )),
    );

    synced
        .core
        .sync_account(synced.account, StartedBy::FreeCal)
        .unwrap();

    assert_eq!(synced.titles(), ["Standup", "review"]);
    assert_eq!(
        synced.harness.signals.received_but_sync_status(),
        [Signal::OccurrencesChanged {
            calendar_ids: vec![synced.work]
        }]
    );
}

#[test]
fn a_sync_pulls_an_event_changed_on_the_server_with_its_new_etag() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    synced.put("standup", standup("Standup moved"));

    let snapshot = synced.sync();

    assert!(snapshot.is_some());
    assert_eq!(synced.titles(), ["Standup moved"]);
    assert_eq!(
        synced.held_etag("Standup moved"),
        Some(synced.etag("standup"))
    );
    assert_eq!(
        synced.harness.signals.received_but_sync_status(),
        synced.changed_signals()
    );
}

#[test]
fn a_sync_deletes_an_event_deleted_on_the_server_with_its_exceptions() {
    let synced = OnServer::with(&[
        ("standup", standup("Standup")),
        (
            "weekly",
            ics(
                "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
                 DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
                 BEGIN:VEVENT\nUID:weekly\nSUMMARY:Moved\nRECURRENCE-ID:20261012T080000Z\n\
                 DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n",
            ),
        ),
    ]);
    assert_eq!(synced.titles(), ["Standup", "Weekly", "Moved", "Weekly"]);
    synced.delete_on_the_server("weekly");

    synced.sync();

    assert_eq!(synced.titles(), ["Standup"]);
}

#[test]
fn why_an_exception_stands_apart_follows_a_sync_that_deletes_its_recurring_event() {
    let weekly = "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
                  DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n";
    let tuesday = "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Tuesday\nRECURRENCE-ID:20261013T080000Z\n\
                   DTSTART:20261013T090000Z\nDTEND:20261013T100000Z\nEND:VEVENT\n";
    let synced = OnServer::with(&[("weekly", ics(&format!("{weekly}{tuesday}")))]);
    assert_eq!(
        synced.event("Tuesday").apart,
        Some(Apart::NamesNoOccurrence)
    );
    assert_eq!(synced.event("Weekly").apart, None);

    synced.put("weekly", ics(tuesday));
    synced.sync();

    assert_eq!(synced.titles(), ["Tuesday"]);
    assert_eq!(synced.event("Tuesday").apart, Some(Apart::OfItsOwn));
}

/// ADR 0022: beside its Recurring Event, a synced Exception's recurrence ID
/// is stored in the Recurring Event's zone, whatever form the server gives.
#[test]
fn a_synced_exception_is_stored_in_its_recurring_events_zone() {
    let exception = |title: &str, recurrence_id: &str, day: &str| {
        format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
             DTSTART;TZID=Europe/Berlin:{day}T150000\nDTEND;TZID=Europe/Berlin:{day}T160000\n\
             END:VEVENT\n"
        )
    };
    let weekly = [
        "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\n\
         DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000\n\
         RRULE:FREQ=WEEKLY;COUNT=4\nEND:VEVENT\n"
            .to_owned(),
        exception("UTC", ":20261005T070000Z", "20261005"),
        exception(
            "New York",
            ";TZID=America/New_York:20261012T030000",
            "20261012",
        ),
        exception("Floating", ":20261019T090000", "20261019"),
        exception("Date", ";VALUE=DATE:20261026", "20261026"),
    ]
    .concat();

    let synced = OnServer::with(&[("weekly", ics(&weekly))]);

    for (title, day) in [
        ("UTC", "05"),
        ("New York", "12"),
        ("Floating", "19"),
        ("Date", "26"),
    ] {
        assert_eq!(
            synced
                .harness
                .stored_recurrence_id(synced.event(title).reference.identity.event),
            Some(recurrence_id(&format!(
                "2026-10-{day}T09:00:00[Europe/Berlin]"
            ))),
            "{title}"
        );
    }
}

/// Ticket 252: the server's `EXDATE` and recurrence ID naming in UTC the
/// instant of an Occurrence in the skipped hour, a rule's at 02:30 in
/// Berlin on 29 March 2026, shown at 03:30, name that Occurrence.
#[test]
fn a_synced_recurrence_id_in_utc_names_the_occurrence_in_the_skipped_hour() {
    let daily = |uid: &str, rest: &str| {
        ics(&format!(
            "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{uid}\n\
             DTSTART;TZID=Europe/Berlin:20260328T023000\n\
             DTEND;TZID=Europe/Berlin:20260328T033000\nRRULE:FREQ=DAILY;COUNT=3\n{rest}"
        ))
    };
    let synced = OnServer::with(&[
        (
            "cancelled",
            daily("cancelled", "EXDATE:20260329T013000Z\nEND:VEVENT\n"),
        ),
        (
            "changed",
            daily(
                "changed",
                "END:VEVENT\nBEGIN:VEVENT\nUID:changed\nSUMMARY:Changed\n\
                 RECURRENCE-ID:20260329T013000Z\n\
                 DTSTART:20260329T100000Z\nDTEND:20260329T110000Z\nEND:VEVENT\n",
            ),
        ),
    ]);

    let occurrences = (synced.core)
        .occurrences(date("2026-03-28"), date("2026-03-31"))
        .unwrap();
    let mut titles: Vec<_> = occurrences
        .iter()
        .map(|found| found.title.as_str())
        .collect();
    titles.sort();
    assert_eq!(
        titles,
        ["Changed", "cancelled", "cancelled", "changed", "changed"]
    );
    let changed = (occurrences.iter())
        .find(|found| found.title == "Changed")
        .unwrap();
    assert_eq!(
        synced
            .harness
            .stored_recurrence_id(changed.reference.identity.event),
        Some(recurrence_id("2026-03-29T02:30:00[Europe/Berlin]"))
    );
}

/// ADR 0022: the server's recurrence IDs are compared in their one form, so
/// a spelling in another zone alone is no change, and a changed Occurrence
/// spelled so replaces its Exception.
#[test]
fn a_sync_compares_a_recurrence_id_the_server_spells_in_another_zone_in_its_one_form() {
    let weekly = |moved: &str, recurrence_id: &str| {
        ics(&format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
             DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:weekly\nSUMMARY:{moved}\nRECURRENCE-ID{recurrence_id}\n\
             DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n"
        ))
    };
    let synced = OnServer::writable_with(&[("weekly", weekly("Moved", ":20261012T080000Z"))]);
    let id = synced.event("Moved").reference.identity.event;

    synced.put(
        "weekly",
        weekly("Moved", ";TZID=Europe/Berlin:20261012T100000"),
    );

    assert_eq!(synced.sync(), None, "no Snapshot");
    assert_eq!(synced.unsent(synced.work), 0);
    assert_eq!(synced.event("Moved").reference.identity.event, id);

    synced.put(
        "weekly",
        weekly("Moved again", ";TZID=America/New_York:20261012T040000"),
    );
    synced.sync();

    assert_eq!(synced.titles(), ["Weekly", "Moved again", "Weekly"]);
    assert_eq!(synced.event("Moved again").reference.identity.event, id);
    assert_eq!(synced.unsent(synced.work), 0);
}

/// ADR 0023: an Exception stays the same Event Entry when a change to its
/// Recurring Event's start re-forms its recurrence ID, and the server's
/// version of the Exception, its recurrence ID in the old form, is that Event
/// Entry too. As the user changed the Recurring Event, the server's change to
/// the Exception replaces the whole UID (ADR 0027).
#[test]
fn the_servers_version_of_an_exception_re_formed_by_an_unsent_change_is_the_same_event() {
    let weekly = |moved: &str| {
        ics(&format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
             DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
             BEGIN:VEVENT\nUID:weekly\nSUMMARY:{moved}\nRECURRENCE-ID:20261012T080000Z\n\
             DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n"
        ))
    };
    // The same instants, in another time zone.
    let in_berlin = ics("BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\n\
         DTSTART;TZID=Europe/Berlin:20261005T100000\n\
         DTEND;TZID=Europe/Berlin:20261005T110000\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:weekly\nSUMMARY:Moved\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261012T100000\n\
         DTSTART;TZID=Europe/Berlin:20261012T110000\n\
         DTEND;TZID=Europe/Berlin:20261012T120000\nEND:VEVENT\n");
    let synced = OnServer::writable_with(&[("weekly", weekly("Moved"))]);
    let exceptions = || {
        synced.harness.read_local_store::<String>(
            "SELECT event_entry || ' ' || recurrence_id FROM current_entry_version \
             WHERE recurrence_id IS NOT NULL",
        )
    };
    let before = exceptions();
    // No edit changes a time zone, so the import does.
    support::import(&synced.core, synced.work, in_berlin, ExistingEvents::Update);
    let re_formed = exceptions();
    assert_eq!(re_formed.len(), 1);
    assert_ne!(re_formed, before, "re-formed");
    assert_eq!(re_formed[0].split(' ').next(), before[0].split(' ').next());
    // The send waits for the server's version, which the Incoming Sync
    // brings.
    synced
        .harness
        .arrange_local_store("UPDATE caldav_server_object SET etag = NULL");
    synced.put("weekly", weekly("Moved on the server"));

    synced.sync();

    assert_eq!(
        synced.unsent(synced.work),
        0,
        "the user's Recurring Event is replaced too"
    );
    assert_eq!(
        synced.harness.read_local_store::<String>(
            "SELECT title FROM current_entry_version WHERE recurrence_id IS NOT NULL"
        ),
        ["Moved on the server"],
        "the server's version arrived"
    );
    assert_eq!(exceptions(), before);
}

/// Ticket 277 (ADR 0023): an Exception the server deletes and has again
/// later is a new Event Entry; one it only changes stays the same.
#[test]
fn an_exception_deleted_and_made_again_on_the_server_is_another_event_entry() {
    let weekly = |exception: Option<&str>| {
        let exception = exception.map_or(String::new(), |title| {
            format!(
                "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nRECURRENCE-ID:20261012T080000Z\n\
                 DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n"
            )
        });
        ics(&format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:Weekly\nDTSTART:20261005T080000Z\n\
             DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n{exception}"
        ))
    };
    let synced = OnServer::writable_with(&[("weekly", weekly(Some("Moved")))]);
    let event_entry = |title| synced.event(title).reference.identity.event;
    let first = event_entry("Moved");
    let sync = |exception| {
        synced.put("weekly", weekly(exception));
        synced.sync();
    };

    sync(Some("Moved again"));
    assert_eq!(event_entry("Moved again"), first);

    sync(None);
    sync(Some("Moved anew"));
    assert_ne!(event_entry("Moved anew"), first);
}

/// Ticket 282 (ADR 0019): an Exception changed on the server stays the same
/// Event Entry, also when its Recurring Event changed its zone.
#[test]
fn an_exception_changed_on_the_server_keeps_its_event_entry_in_another_zone() {
    let utc = |title| series("DTSTART:20261005T080000Z", &[(title, ":20261012T080000Z")]);
    let synced = OnServer::with(&[("series", utc("Moved"))]);
    let event_entry = |title| synced.event(title).reference.identity.event;
    let first = event_entry("Moved");

    synced.put("series", utc("Changed"));
    synced.sync();
    assert_eq!(event_entry("Changed"), first);

    let berlin = series(
        "DTSTART;TZID=Europe/Berlin:20261005T100000",
        &[("In Berlin", ";TZID=Europe/Berlin:20261012T100000")],
    );
    synced.put("series", berlin);
    synced.sync();
    assert_eq!(event_entry("In Berlin"), first);
}

/// Ticket 282 (ADR 0019): of two Exceptions on one day of a series the server
/// made all-day, the one that named an Occurrence of the rule goes on, though
/// the other is the older Event Entry. Where the server's text has two for
/// that day too, their order doesn't change that.
#[test]
fn of_two_exceptions_on_one_day_made_all_day_the_one_of_the_rule_goes_on() {
    let timed = series(
        "DTSTART:20261005T080000Z",
        &[
            ("Of no Occurrence", ":20261012T070000Z"),
            ("Of the rule", ":20261012T080000Z"),
        ],
    );
    let date = ";VALUE=DATE:20261012";
    for exceptions in [
        &[("Changed", date)][..],
        &[("Changed", date), ("Also changed", date)],
        &[("Also changed", date), ("Changed", date)],
    ] {
        let synced = OnServer::with_files(&[("series", timed.clone())]);
        let event_entry = |title| synced.event(title).reference.identity.event;
        let of_the_rule = event_entry("Of the rule");

        synced.write("series", series("DTSTART;VALUE=DATE:20261005", exceptions));
        synced.sync();

        assert_eq!(event_entry(exceptions[0].0), of_the_rule);
    }
}

/// A weekly Recurring Event with the line `start`, and Exceptions by their
/// title and what follows `RECURRENCE-ID`.
fn series(start: &str, exceptions: &[(&str, &str)]) -> Vec<u8> {
    let exceptions: String = (exceptions.iter())
        .map(|(title, recurrence_id)| {
            format!(
                "BEGIN:VEVENT\nUID:series\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
                 DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n"
            )
        })
        .collect();
    ics(&format!(
        "BEGIN:VEVENT\nUID:series\nSUMMARY:Series\n{start}\n\
         RRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n{exceptions}"
    ))
}

/// ADR 0023, "Snapshots": taking in a changed Server Object is one
/// Snapshot that replaces its Entry Version; a sync that changes nothing
/// makes none.
#[test]
fn a_sync_makes_one_snapshot_for_what_it_changes_and_none_for_nothing() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    let count = |sql: &str| synced.harness.read_local_store::<i64>(sql)[0];
    let before = count("SELECT COUNT(*) FROM snapshot");
    synced.put("standup", standup("Standup moved"));

    synced.sync();
    synced.sync();

    assert_eq!(count("SELECT COUNT(*) FROM snapshot"), before + 1);
    let newest = newest_snapshot(&synced.harness).0;
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"begin\" = {newest}"
        )),
        1
    );
    assert_eq!(
        count(&format!(
            "SELECT COUNT(*) FROM entry_version_span WHERE \"end\" = {newest}"
        )),
        1
    );
}

#[test]
fn a_sync_that_changes_nothing_makes_no_snapshot_and_sends_nothing() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);

    let snapshot = synced.sync();

    assert_eq!(snapshot, None);
    assert_eq!(synced.harness.signals.received_but_sync_status(), []);
}

#[test]
fn many_changes_send_one_occurrences_changed() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    synced.put("standup", standup("Standup moved"));
    for (uid, day) in [("a", "20261006"), ("b", "20261007"), ("c", "20261008")] {
        synced.put(uid, titled(uid, uid, day));
    }

    synced.sync();

    assert_eq!(synced.titles(), ["Standup moved", "a", "b", "c"]);
    assert_eq!(
        synced.harness.signals.received_but_sync_status(),
        synced.changed_signals()
    );
}

#[test]
fn each_calendar_syncs_as_a_snapshot_of_its_own_with_its_own_signal() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    let home_url = synced.radicale.create_calendar(
        &synced.user,
        NewCalendar {
            name: Some("Home"),
            ..NewCalendar::default()
        },
    );
    let urls = std::slice::from_ref(&home_url);
    let home = add_loaded_calendars(&synced.core, synced.account, urls)[0].id;
    synced.put("standup", standup("Standup moved"));
    synced
        .radicale
        .put_event(&synced.user, &home_url, "standup", standup("Dentist"));
    synced.harness.signals.clear();
    let before = newest_snapshot(&synced.harness);

    let synced_calendars = synced
        .core
        .sync_account(synced.account, StartedBy::FreeCal)
        .unwrap();

    assert_eq!(synced_calendars, [synced.work, home]);
    assert_eq!(newest_snapshot(&synced.harness).0, before.0 + 2);
    assert_eq!(
        synced.harness.signals.received_but_sync_status(),
        [
            Signal::OccurrencesChanged {
                calendar_ids: vec![synced.work]
            },
            Signal::OccurrencesChanged {
                calendar_ids: vec![home]
            },
        ]
    );
}

#[test]
fn a_sync_writes_into_a_read_only_calendar_and_records_it() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    // As every newly added server Calendar is, until 1.0.
    assert!(synced.core.list_calendars().unwrap()[0].read_only);
    synced.put("standup", standup("Standup moved"));

    let snapshot = synced.sync();

    assert!(snapshot.is_some());
    assert_eq!(synced.titles(), ["Standup moved"]);
}

/// Ticket 130: FreeCal reads whether the server lets the user change a
/// Calendar when it is added, and again only when it has a reason to think
/// that changed: a write the server refuses (a revocation), and a sync the
/// user starts or the one at launch, for Server read-only Calendars only (a
/// grant). Either change sends "Calendars changed" (spec: "Calendars
/// changed"). Radicale lets the user only read the Calendar; the proxy says
/// they may change it while it rewrites.
mod privileges {
    use super::*;
    use support::dentist;

    const PRIVILEGES: &str = "current-user-privilege-set";

    /// [`OnServer::read_only_through`] `proxy`, once it stopped rewriting:
    /// added Server read-only.
    fn server_read_only_through(proxy: &RewritingProxy) -> OnServer {
        proxy.stop_rewriting();
        OnServer::read_only_through(proxy)
    }

    /// The user's Read-only mark and Server read-only, as the Calendar
    /// shows them: `read_only` holds either.
    fn flags(on_server: &OnServer) -> (bool, bool) {
        let calendar = on_server.core.list_calendars().unwrap().pop().unwrap();
        (calendar.read_only, calendar.server_read_only)
    }

    /// Syncs the Account as started by `by`, and returns how that ended,
    /// with the Signals but "Sync status changed".
    fn try_sync(on_server: &OnServer, by: StartedBy) -> (Option<ErrorCode>, Vec<Signal>) {
        on_server.harness.signals.clear();
        let synced = on_server.core.sync_account(on_server.account, by);
        (
            synced.err().map(|error| error.code()),
            on_server.harness.signals.received_but_sync_status(),
        )
    }

    /// [`try_sync`] of a sync that succeeds.
    fn sync(on_server: &OnServer, by: StartedBy) -> Vec<Signal> {
        let (failed, signals) = try_sync(on_server, by);
        assert_eq!(failed, None);
        signals
    }

    #[test]
    fn a_poll_sends_no_privilege_request_nor_a_sync_the_user_starts_of_a_writable_calendar() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = OnServer::read_only_through(&proxy);
        let added = proxy.requests_holding(PRIVILEGES);

        sync(&on_server, StartedBy::FreeCal);
        sync(&on_server, StartedBy::User);

        assert_eq!(proxy.requests_holding(PRIVILEGES), added);
    }

    /// Adding a Calendar reads its privileges; the sync that follows, in
    /// its First Sync, which sends nothing, doesn't read them again.
    #[test]
    fn adding_a_server_read_only_calendar_reads_its_privileges_once() {
        let writable = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        OnServer::read_only_through(&writable);
        let server_read_only = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        server_read_only_through(&server_read_only);

        assert_eq!(
            server_read_only.requests_holding(PRIVILEGES),
            writable.requests_holding(PRIVILEGES)
        );
    }

    #[test]
    fn a_write_the_server_refuses_makes_the_calendar_server_read_only() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = OnServer::read_only_through(&proxy);
        assert_eq!(flags(&on_server), (false, false));
        on_server
            .core
            .create_event(dentist(on_server.work))
            .unwrap();
        proxy.stop_rewriting();

        assert_eq!(
            try_sync(&on_server, StartedBy::FreeCal),
            (
                Some(ErrorCode::WritesRefused),
                // A sync with Unsent Changes to send says the Occurrences
                // changed, as what the window shows of them may have
                // (ticket 18).
                vec![
                    Signal::CalendarsChanged,
                    Signal::OccurrencesChanged {
                        calendar_ids: vec![on_server.work]
                    }
                ]
            )
        );

        assert_eq!(flags(&on_server), (true, true));
        // The refused write stays the Calendar's Sync Error (ticket 124).
        assert_eq!(
            on_server.status(on_server.work),
            SyncStatus::SyncError {
                error: ErrorCode::WritesRefused
            }
        );
    }

    #[test]
    fn a_permission_granted_again_is_noticed_by_a_sync_the_user_starts_not_by_a_poll() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = server_read_only_through(&proxy);
        assert_eq!(flags(&on_server), (true, true));
        proxy.start_rewriting();
        let added = proxy.requests_holding(PRIVILEGES);

        assert_eq!(sync(&on_server, StartedBy::FreeCal), []);
        assert_eq!(flags(&on_server), (true, true));
        assert_eq!(proxy.requests_holding(PRIVILEGES), added);

        assert_eq!(
            sync(&on_server, StartedBy::User),
            [Signal::CalendarsChanged]
        );
        // The user's mark stayed as they left it.
        assert_eq!(flags(&on_server), (false, false));
    }

    /// Through the Sync Scheduler: the first Poll, due at launch, and sync
    /// now look; a later Poll doesn't.
    #[test]
    fn a_permission_granted_again_is_noticed_at_launch_and_by_sync_now() {
        let proxy = RewritingProxy::new(Radicale::shared(), "<read />", "<all />");
        let on_server = server_read_only_through(&proxy).relaunched();
        let run_scheduled_syncs = || {
            on_server.harness.signals.clear();
            on_server.core.run_scheduled_syncs();
            on_server.harness.signals.received_but_sync_status()
        };
        proxy.start_rewriting();

        assert_eq!(run_scheduled_syncs(), [Signal::CalendarsChanged]);
        assert_eq!(flags(&on_server), (false, false));

        // Revoked again meanwhile, as a refused write finds.
        on_server.harness.arrange_local_store(&format!(
            "UPDATE calendar SET server_read_only = 1 WHERE id = {}",
            on_server.work.0
        ));
        on_server.harness.clock.set("2026-10-03T12:05:00+02:00");
        assert_eq!(run_scheduled_syncs(), []);
        assert_eq!(flags(&on_server), (true, true));

        on_server.core.sync_now(Some(on_server.account));
        assert_eq!(run_scheduled_syncs(), [Signal::CalendarsChanged]);
        assert_eq!(flags(&on_server), (false, false));
    }
}

mod undo {
    use super::*;

    /// ADR 0027: such a sync leaves the Event's Entry Versions alone.
    #[test]
    fn is_not_blocked_by_a_sync_that_changed_only_the_object() {
        let synced = OnServer::writable_with(&[("standup", standup("Standup"))]);
        synced
            .core
            .delete_event(&synced.event("Standup").reference)
            .unwrap();
        support::ctrl_z(&synced.core);
        synced.sync();
        // A property outside the Event: a new ETag and data, the same Event.
        synced.put(
            "standup",
            ics(
                "X-UNKNOWN:new\nBEGIN:VEVENT\nUID:standup\nSUMMARY:Standup\n\
                 DTSTART:20261005T070000Z\nDTEND:20261005T073000Z\nEND:VEVENT\n",
            ),
        );

        assert_eq!(synced.sync(), None);
        assert_eq!(synced.held_etag("Standup"), Some(synced.etag("standup")));
        support::redo(&synced.core);

        assert_eq!(synced.titles(), Vec::<String>::new());
    }

    /// As a delete already sent would be: the Event counts as not yet on
    /// the server.
    #[test]
    fn of_a_delete_brings_back_an_event_without_the_object_the_server_removed_since() {
        let synced = OnServer::writable_with(&[("standup", standup("Standup"))]);
        synced
            .core
            .delete_event(&synced.event("Standup").reference)
            .unwrap();
        synced.delete_on_the_server("standup");
        synced.sync();

        support::ctrl_z(&synced.core);

        let id = synced.event("Standup").reference.identity.event;
        assert_eq!(synced.harness.held_object(id), None);
    }
}

mod floating_times {
    use super::*;

    fn floating_standup(title: &str) -> Vec<u8> {
        ics(&format!(
            "BEGIN:VEVENT\nUID:standup\nSUMMARY:{title}\nDTSTART:20261005T090000\n\
             DTEND:20261005T093000\nEND:VEVENT\n"
        ))
    }

    /// ADR 0007, rule 2.
    #[test]
    fn a_new_version_floating_at_both_ends_keeps_the_zone_pinned_before() {
        let synced = OnServer::with(&[("standup", floating_standup("Standup"))]);
        assert_eq!(
            synced.event("Standup").pinned_zone.as_deref(),
            Some("Europe/Berlin")
        );
        synced.harness.clock.set_time_zone("Asia/Tokyo");
        synced.put("standup", floating_standup("Standup renamed"));

        synced.sync();

        let standup = synced.event("Standup renamed");
        assert_eq!(standup.pinned_zone.as_deref(), Some("Europe/Berlin"));
        // 09:00 in Berlin, shown in Tokyo.
        assert_eq!(
            standup.shown_times,
            support::timed("2026-10-05T16:00:00", "2026-10-05T16:30:00")
        );
    }

    /// ADR 0007, rule 3.
    #[test]
    fn one_floating_end_of_a_new_version_gets_the_zone_of_the_other() {
        let synced = OnServer::with(&[("standup", floating_standup("Standup"))]);
        synced.put(
            "standup",
            ics("BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup\n\
                 DTSTART;TZID=America/New_York:20261005T090000\n\
                 DTEND:20261005T093000\nEND:VEVENT\n"),
        );

        synced.sync();

        let standup = synced.event("Standup");
        assert_eq!(standup.pinned_zone.as_deref(), Some("America/New_York"));
        assert_eq!(
            standup.shown_times,
            support::timed("2026-10-05T15:00:00", "2026-10-05T15:30:00")
        );
    }

    /// [`support::floating_daily`] without extra lines, then `more`.
    fn daily(title: &str, rule: &str, more: &str) -> Vec<u8> {
        ics(&(support::floating_daily(title, rule, "") + more))
    }

    /// The Calendar with `daily` synced while the Display Time Zone was in
    /// New York, west of Berlin, the zone the harness then returns to.
    fn pinned_in_new_york(daily: Vec<u8>) -> OnServer {
        let synced = OnServer::with(&[]);
        synced.harness.clock.set_time_zone("America/New_York");
        synced.put("daily", daily);
        synced.sync();
        synced.harness.clock.set_time_zone("Europe/Berlin");
        synced
    }

    /// The shown starts of the Occurrences titled `title`.
    fn starts(synced: &OnServer, title: &str) -> Vec<String> {
        support::october_starts(&synced.core, title)
    }

    /// ADR 0007, rule 2, for the rule's `UNTIL` (ticket 235).
    #[test]
    fn a_new_version_keeps_the_occurrence_its_until_names() {
        let rule = "FREQ=DAILY;UNTIL=20261007T090000";
        let synced = pinned_in_new_york(daily("Daily", rule, ""));
        synced.put("daily", daily("Daily renamed", rule, ""));

        synced.sync();

        // 09:00 in New York, shown in Berlin.
        assert_eq!(
            starts(&synced, "Daily renamed"),
            [
                "2026-10-05 15:00:00",
                "2026-10-06 15:00:00",
                "2026-10-07 15:00:00"
            ]
        );
        assert_eq!(
            synced
                .harness
                .read_local_store::<String>("SELECT rrule FROM current_entry_version"),
            ["FREQ=DAILY;UNTIL=20261007T130000Z"]
        );
    }

    #[test]
    fn a_new_version_whose_until_is_its_first_start_has_one_occurrence() {
        let rule = "FREQ=DAILY;UNTIL=20261005T090000";
        let synced = pinned_in_new_york(daily("Daily", rule, ""));
        synced.put("daily", daily("Daily renamed", rule, ""));

        synced.sync();

        assert_eq!(starts(&synced, "Daily renamed"), ["2026-10-05 15:00:00"]);
    }

    #[test]
    fn a_new_exception_gets_the_zone_of_its_recurring_event() {
        let rule = "FREQ=DAILY;COUNT=3";
        let synced = pinned_in_new_york(daily("Daily", rule, ""));
        synced.put("daily", daily("Daily", rule, support::FLOATING_DAILY_MOVED));

        synced.sync();

        assert_eq!(
            starts(&synced, "Daily"),
            ["2026-10-05 15:00:00", "2026-10-07 15:00:00"]
        );
        assert_eq!(starts(&synced, "Moved"), ["2026-10-06 17:00:00"]);
        assert_eq!(
            synced.event("Moved").pinned_zone.as_deref(),
            Some("America/New_York")
        );
    }
}

#[test]
fn a_sync_token_the_server_refuses_makes_the_sync_a_full_fetch() {
    let synced = OnServer::with(&[
        ("standup", standup("Standup")),
        (
            "review",
            ics(&event(
                "review",
                "DTSTART:20261006T070000Z",
                "DTEND:20261006T080000Z",
            )),
        ),
    ]);
    synced.next_sync(ToldBy::FullFetch);
    synced.delete_on_the_server("standup");
    synced.put("review", titled("review", "review moved", "20261006"));

    let snapshot = synced.sync();

    assert!(snapshot.is_some());
    assert_eq!(synced.titles(), ["review moved"]);
}

/// The round-trip check at fetch (ADR 0017, ticket 197): what of a CalDAV
/// resource FreeCal wouldn't write back is named in the Log, and its Event's
/// details say so.
mod round_trip {
    use super::*;

    /// An Event titled `title` whose start and end are `start` and `end`, as
    /// property lines.
    fn with_times(title: &str, start: &str, end: &str) -> Vec<u8> {
        ics(&format!(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:{title}\n{start}\n{end}\nEND:VEVENT\n"
        ))
    }

    /// One whose zone FreeCal doesn't know.
    fn in_an_unknown_zone(title: &str) -> Vec<u8> {
        with_times(
            title,
            "DTSTART;TZID=Nowhere Secret:20261005T090000",
            "DTEND;TZID=Nowhere Secret:20261005T100000",
        )
    }

    fn whole(title: &str) -> Vec<u8> {
        with_times(
            title,
            "DTSTART;TZID=Europe/Berlin:20261005T090000",
            "DTEND;TZID=Europe/Berlin:20261005T100000",
        )
    }

    fn loss_lines() -> Vec<(log::Level, String)> {
        captured_log::lines_starting(&["FreeCal wouldn't write back"])
    }

    /// The Log line names the Calendar, the resource and the parts, and holds no
    /// value.
    #[test]
    fn a_lost_time_zone_is_one_log_line_and_marks_the_event() {
        let lost = [
            (
                in_an_unknown_zone("Lossy"),
                r#""VEVENT.DTEND;TZID", "VEVENT.DTSTART;TZID""#,
            ),
            (
                with_times(
                    "Lossy",
                    "DTSTART:20261005T090000",
                    "DTEND;TZID=Europe/Berlin:20261005T100000",
                ),
                r#""VEVENT.DTEND;TZID""#,
            ),
        ];
        for (file, names) in lost {
            let synced = OnServer::with_files(&[("plain", titled("b", "Plain", "20261006"))]);
            synced.write("lossy", file);
            captured_log::start();

            synced.sync();

            assert!(synced.event("Lossy").round_trip_loss);
            assert!(!synced.event("Plain").round_trip_loss);
            let lines = loss_lines();
            let [(log::Level::Warn, line)] = &lines[..] else {
                panic!("{lines:?}");
            };
            let calendar = synced.url.strip_prefix(&synced.radicale.url()).unwrap();
            let expected = format!(
                "FreeCal wouldn't write back everything that the CalDAV resource \
                 \"/{calendar}lossy.ics\" of Calendar {} holds: {names}",
                synced.work.0
            );
            assert_eq!(*line, expected);
        }
    }

    /// A line that isn't a property, as a badly folded description leaves one:
    /// the piece of the text before its colon isn't shown as a name.
    #[test]
    fn a_line_that_isnt_a_property_marks_the_event_and_stays_out_of_the_log() {
        let proxy = RewritingProxy::new(Radicale::shared(), "X-MARK:1", "SECRET_ANNA:1");
        let marked = ics(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Lossy\nDTSTART:20261005T090000Z\n\
             DTEND:20261005T100000Z\nX-MARK:1\nEND:VEVENT\n",
        );
        captured_log::start();

        let on_server = OnServer::through(&proxy, &[("a", marked)]);

        assert!(on_server.event("Lossy").round_trip_loss);
        let lines = loss_lines();
        let [(_, line)] = &lines[..] else {
            panic!("{lines:?}");
        };
        assert!(
            line.ends_with(r#"holds: "VEVENT.(invalid name)""#),
            "{line}"
        );
        // The libraries' `debug` and `trace` lines never reach the Log.
        let mut kept = captured_log::lines();
        kept.retain(|(level, line)| *level <= log::Level::Info && line.contains("ANNA"));
        assert_eq!(kept, []);
    }

    #[test]
    fn a_resource_written_back_whole_has_no_log_line_and_no_mark() {
        captured_log::start();

        let synced = OnServer::with(&[("whole", whole("Whole"))]);

        assert!(!synced.event("Whole").round_trip_loss);
        assert_eq!(loss_lines(), []);
    }

    /// A Full Fetch reads the version FreeCal holds again: the mark stays, and
    /// the Log line was written before.
    #[test]
    fn a_held_resource_read_again_keeps_the_mark_without_a_second_log_line() {
        let synced = OnServer::with_files(&[("a", in_an_unknown_zone("Lossy"))]);
        synced.next_sync(ToldBy::FullFetch);
        captured_log::start();

        assert_eq!(synced.sync(), None);

        assert!(synced.event("Lossy").round_trip_loss);
        assert_eq!(loss_lines(), []);
    }

    /// Without an ETag nothing tells that it is the version FreeCal holds, but
    /// that it has the mark already.
    #[test]
    fn a_server_without_etags_has_one_log_line_and_not_one_at_each_sync() {
        let proxy = RewritingProxy::new(Radicale::shared(), "getetag>", "x-none>");
        captured_log::start();
        let on_server = OnServer::through(&proxy, &[("a", in_an_unknown_zone("Lossy"))]);
        let held = on_server.held("Lossy").expect("an object");
        assert_eq!(held.etag, None);
        assert_eq!(loss_lines().len(), 1);

        on_server.sync();

        assert!(on_server.event("Lossy").round_trip_loss);
        assert_eq!(loss_lines().len(), 1);
    }

    /// Only the mark changes, which the details show, so the window hears of it
    /// though no Snapshot is made.
    #[test]
    fn a_later_version_written_back_whole_clears_the_mark_and_the_window_hears_of_it() {
        // FreeCal pins the unknown zone to the system's, so that the same
        // times in that are the same Event.
        let synced = OnServer::with_files(&[("a", in_an_unknown_zone("Standup"))]);
        let pinned = synced.event("Standup").pinned_zone.expect("a Pinned Zone");
        assert!(synced.event("Standup").round_trip_loss);
        synced.write(
            "a",
            with_times(
                "Standup",
                "DTSTART:20261005T090000",
                "DTEND:20261005T100000",
            ),
        );

        assert_eq!(synced.sync(), None, "the Event is the same");

        assert_eq!(synced.event("Standup").pinned_zone, Some(pinned));
        assert!(!synced.event("Standup").round_trip_loss);
        assert_eq!(
            synced.harness.signals.received_but_sync_status(),
            synced.changed_signals()
        );
    }

    /// After FreeCal sent its own text, the server holds nothing FreeCal
    /// wouldn't write.
    #[test]
    fn a_marked_event_can_be_edited_and_deleted() {
        let synced = OnServer::with_files(&[("a", in_an_unknown_zone("Lossy"))]).writable();
        let lossy = synced.event("Lossy");
        assert!(lossy.round_trip_loss);

        let edited = EventDraft {
            title: "Edited".to_owned(),
            ..draft(synced.work, "", lossy.shown_times)
        };
        synced.core.edit_event(&lossy.reference, edited).unwrap();
        assert!(synced.event("Edited").round_trip_loss, "until it is sent");
        synced.sync();

        assert!(synced.on_the_server("a").contains("SUMMARY:Edited"));
        assert!(!synced.event("Edited").round_trip_loss);

        synced.write("a", in_an_unknown_zone("Lossy"));
        synced.sync();
        let lossy = synced.event("Lossy");
        assert!(lossy.round_trip_loss);
        synced.core.delete_event(&lossy.reference).unwrap();
        synced.sync();

        assert_eq!(synced.titles(), Vec::<String>::new());
        let (_harness, other, calendar) = synced.another_client(&synced.url);
        assert_eq!(support::titles(&other, calendar), Vec::<String>::new());
    }
}

#[test]
fn the_local_account_has_nothing_to_sync() {
    let harness = Harness::new();
    let core = harness.open();
    let local = core.list_accounts().unwrap()[0].id;

    assert_eq!(
        core.sync_account(local, StartedBy::FreeCal).unwrap(),
        Vec::<CalendarId>::new()
    );
}

/// ADR 0021: a Known Server Resource's href that FreeCal won't follow now,
/// as `put` won't either, is an answer not from a CalDAV server, which the
/// Calendar shows as a Sync Error, where it was a failure no one saw.
#[test]
fn a_stored_href_freecal_wont_follow_is_a_sync_error() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    synced.harness.arrange_local_store(&format!(
        "UPDATE caldav_server_object SET href = 'ftp://elsewhere/standup.ics' \
         WHERE calendar_id = {}",
        synced.work.0
    ));

    let failed = synced.core.sync_account(synced.account, StartedBy::FreeCal);

    assert_eq!(failed.unwrap_err().code(), ErrorCode::NotCalDavServer);
    let statuses = synced.core.sync_statuses().unwrap();
    let work = statuses
        .calendars
        .iter()
        .find(|calendar| calendar.calendar_id == synced.work)
        .unwrap();
    assert_eq!(
        work.report.status,
        SyncStatus::SyncError {
            error: ErrorCode::NotCalDavServer
        }
    );
}

#[test]
fn an_event_whose_object_moved_to_another_address_stays_the_same_event() {
    let synced = OnServer::with(&[("standup", standup("Standup"))]);
    let id = synced.event("Standup").reference.identity.event;
    synced.delete_on_the_server("standup");
    synced.put("standup-moved", standup("Standup moved"));

    synced.sync();

    let moved = synced.event("Standup moved");
    assert_eq!(moved.reference.identity.event, id);
    let server = synced.harness.held_object(id).unwrap();
    assert!(
        server.href.ends_with("/standup-moved.ics"),
        "{}",
        server.href
    );
}

/// ADR 0015: sync matches Server Objects by address, and each one changes
/// only its own Events.
mod server_objects {
    use super::*;

    fn weekly(title: &str) -> Vec<u8> {
        ics(&recurring(title))
    }

    /// A weekly Recurring Event with three Occurrences, from 5 October.
    fn recurring(title: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nDTSTART:20261005T080000Z\n\
             DTEND:20261005T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\n"
        )
    }

    /// An Exception of `weekly`'s second Occurrence.
    fn moved(title: &str) -> String {
        format!(
            "BEGIN:VEVENT\nUID:weekly\nSUMMARY:{title}\nRECURRENCE-ID:20261012T080000Z\n\
             DTSTART:20261012T090000Z\nDTEND:20261012T100000Z\nEND:VEVENT\n"
        )
    }

    /// As Google keeps a Recurring Event: each Exception is a Server Object
    /// of its own.
    fn google_like() -> OnServer {
        OnServer::with_files(&[
            ("weekly", weekly("Weekly")),
            ("weekly-moved", ics(&moved("Moved"))),
        ])
    }

    /// ADR 0017: what another client wrote outside the Events isn't kept,
    /// and the Log names it, once per resource.
    #[test]
    fn what_a_resource_holds_outside_its_events_is_one_log_line() {
        let level = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Secret\r\nCOLOR:red\r\n";
        let file = String::from_utf8(titled("a", "Standup", "20261005")).unwrap();
        let file = file.replace("BEGIN:VCALENDAR\r\n", level).into_bytes();
        let synced = OnServer::with_files(&[("plain", titled("b", "Plain", "20261006"))]);
        synced.write("standup", file);
        captured_log::start();

        synced.sync();

        assert_eq!(synced.titles(), ["Standup", "Plain"]);
        let lines: Vec<_> = (captured_log::lines().into_iter())
            .filter(|(_, line)| line.contains("holds outside its Events"))
            .collect();
        let [(log::Level::Warn, line)] = &lines[..] else {
            panic!("{lines:?}");
        };
        let expected = "/standup.ics\" holds outside its Events what FreeCal doesn't keep: \
                        \"COLOR\", \"X-WR-CALNAME\"";
        assert!(line.ends_with(expected), "{line}");
    }

    /// A resource holding only tasks is remembered with its ETag, so a server
    /// without sync tokens is asked for it again only once it changed, or in a
    /// Full Fetch. The Log says nothing of it (ADR 0017), neither that it is
    /// ignored, nor what it holds at the calendar level, nor its RFC
    /// violations.
    #[test]
    fn a_resource_without_events_is_fetched_once_and_writes_no_log_line() {
        let tasks = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n\
                     CALSCALE:JULIAN\r\nCOLOR:red\r\nBEGIN:VTODO\r\nUID:todo\r\n\
                     DTSTAMP:20261001T000000Z\r\nSUMMARY:Todo\r\nEND:VTODO\r\n\
                     END:VCALENDAR\r\n";
        let files = [
            ("todo", tasks.as_bytes().to_vec()),
            ("standup", standup("Standup")),
        ];
        let proxy = RewritingProxy::passthrough(Radicale::shared());
        captured_log::start();

        let synced = OnServer::files_through(&proxy, &files);
        let sync = |told_by| {
            synced.next_sync(told_by);
            let fetches = proxy.requests_holding("todo.ics");
            synced.sync();
            proxy.requests_holding("todo.ics") - fetches
        };
        for told_by in ToldBy::ALL {
            let again = usize::from(told_by == ToldBy::FullFetch);
            assert_eq!(sync(told_by), again, "{told_by:?}");
        }
        for told_by in ToldBy::ALL {
            synced.write(
                "todo",
                tasks.replace("Todo", &format!("{told_by:?}")).into_bytes(),
            );
            assert_eq!(sync(told_by), 1, "changed, {told_by:?}");
        }

        assert_eq!(synced.titles(), ["Standup"]);
        let lines: Vec<_> = (captured_log::lines().into_iter())
            .filter(|(_, line)| line.contains("todo.ics"))
            .collect();
        assert_eq!(lines, []);

        for told_by in ToldBy::ALL {
            synced.write("todo", titled("todo", "Now an Event", "20261006"));
            assert_eq!(sync(told_by), 1, "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup", "Now an Event"], "{told_by:?}");
            synced.write("todo", tasks.as_bytes().to_vec());
            assert_eq!(sync(told_by), 1, "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"], "{told_by:?}");
        }
        synced.delete_on_the_server("todo");
        for told_by in ToldBy::ALL {
            assert_eq!(sync(told_by), 0, "gone, {told_by:?}");
        }
    }

    /// A Full Fetch reads every Server Object again, but the Log line of one
    /// whose ETag is the same was written before.
    #[test]
    fn a_held_resource_read_again_in_a_full_fetch_writes_no_second_log_line() {
        let held = String::from_utf8(standup("Standup B")).unwrap();
        let held = held.replace("BEGIN:VCALENDAR\r\n", "BEGIN:VCALENDAR\r\nCOLOR:red\r\n");
        assert!(held.contains("COLOR"));
        let synced = OnServer::with_files(&[("b-standup", held.into_bytes())]);
        synced.next_sync(ToldBy::FullFetch);
        captured_log::start();

        assert_eq!(synced.sync(), None);

        assert_eq!(synced.titles(), ["Standup B"]);
        let mut lines = captured_log::lines().into_iter();
        assert_eq!(lines.find(|(_, line)| line.contains("COLOR")), None);
    }

    /// A `RECURRENCE-ID` FreeCal can't read, a UTC time with a zone, which
    /// Radicale takes, makes the resource one FreeCal can't read, as an
    /// unreadable start does, not a second Event of the UID (ticket 215).
    #[test]
    fn a_resource_with_a_recurrence_id_freecal_cannot_read_is_not_read() {
        let unreadable = moved("Moved").replace(
            "RECURRENCE-ID:20261012T080000Z",
            "RECURRENCE-ID;TZID=Europe/Berlin:20261012T080000Z",
        );
        captured_log::start();

        let synced = OnServer::with_files(&[(
            "weekly",
            ics(&format!("{}{unreadable}", recurring("Weekly"))),
        )]);

        assert_eq!(synced.titles(), Vec::<String>::new());
        assert_eq!(resource_log_lines().len(), 1);
    }

    /// ADR 0015: of two resources alike holding one UID, the First Sync
    /// keeps the lower href; the other is an Ignored Resource, whose
    /// changes change no Event.
    #[test]
    fn of_two_objects_with_one_uid_a_first_sync_keeps_the_lower_href() {
        for told_by in ToldBy::ALL {
            let synced = OnServer::with_files(&[
                ("b-standup", standup("Standup B")),
                ("a-standup", standup("Standup A")),
            ]);
            synced.next_sync(told_by);
            assert_eq!(synced.titles(), ["Standup A"]);
            assert!(synced.href("Standup A").ends_with("/a-standup.ics"));
            assert_eq!(synced.sync(), None);

            synced.write("b-standup", standup("Standup elsewhere"));
            assert_eq!(synced.sync(), None, "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup A"]);

            synced.write("a-standup", standup("Standup moved"));
            assert!(synced.sync().is_some());
            assert_eq!(synced.titles(), ["Standup moved"]);
        }
    }

    /// The one holding the Recurring Event comes first in one Incoming
    /// Sync; one arriving later never pushes out the one keeping the UID.
    #[test]
    fn the_object_holding_the_recurring_event_keeps_the_uid_unless_it_came_later() {
        let together = google_like();
        let recurring_first = OnServer::with_files(&[("weekly", weekly("Weekly"))]);
        recurring_first.write("weekly-moved", ics(&moved("Moved")));
        assert_eq!(recurring_first.sync(), None);
        for synced in [together, recurring_first] {
            assert_eq!(synced.titles(), ["Weekly", "Weekly", "Weekly"]);
            assert!(synced.href("Weekly").ends_with("/weekly.ics"));
        }

        let exception_first = OnServer::with_files(&[("weekly-moved", ics(&moved("Moved")))]);
        exception_first.write("weekly", weekly("Weekly"));
        assert_eq!(exception_first.sync(), None);
        assert_eq!(exception_first.titles(), ["Moved"]);
    }

    #[test]
    fn an_ignored_object_that_changes_changes_no_event() {
        let synced = google_like();
        synced.write("weekly-moved", ics(&moved("Moved again")));

        assert_eq!(synced.sync(), None);

        assert_eq!(synced.titles(), ["Weekly", "Weekly", "Weekly"]);
    }

    /// ADR 0015: the Ignored Resource holding the UID of a removed Server
    /// Object is fetched again in the same Incoming Sync and takes over,
    /// whatever tells of the change; the Event stays shown,
    /// with its content.
    #[test]
    fn an_ignored_object_takes_over_when_the_kept_one_goes() {
        for told_by in ToldBy::ALL {
            let synced = OnServer::writable_with(&[]);
            synced.write("weekly", weekly("Weekly"));
            synced.write("weekly-moved", ics(&moved("Moved")));
            synced.sync();
            synced.next_sync(told_by);
            synced.delete_on_the_server("weekly");

            synced.sync().unwrap();

            assert_eq!(synced.titles(), ["Moved"], "{told_by:?}");
            assert!(synced.href("Moved").ends_with("/weekly-moved.ics"));
            assert_eq!(synced.sync(), None, "{told_by:?}");
        }
    }

    /// The same for the kept one's UID changing, with or without a sync
    /// token: the Event of the old UID stays, in the other object.
    #[test]
    fn an_ignored_object_takes_over_when_the_kept_ones_uid_changes() {
        for told_by in ToldBy::ALL {
            let synced = OnServer::with_files(&two_standups());
            synced.next_sync(told_by);
            let id = synced.event("Standup A").reference.identity.event;
            synced.write("a-standup", titled("review", "Review", "20261006"));

            synced.sync();

            assert_eq!(synced.titles(), ["Standup B", "Review"], "{told_by:?}");
            assert_eq!(synced.event("Standup B").reference.identity.event, id);
            assert!(synced.href("Standup B").ends_with("/b-standup.ics"));
        }
    }

    /// Of two resources with one UID in a First Sync, the first by the fixed
    /// order keeps it: the one holding the Recurring Event, else the lower
    /// href. The other is ignored, and written to the Log once.
    #[test]
    fn a_first_sync_keeps_the_first_by_the_fixed_order() {
        let weekly_moved = ("a-weekly-moved", ics(&moved("Moved")));
        // The resources, the one keeping the UID, the one ignored, the UID,
        // and the titles shown.
        let cases = [
            (
                two_standups(),
                "a-standup",
                "b-standup",
                "standup",
                ["Standup A"].as_slice(),
            ),
            (
                [weekly_moved, ("z-weekly", weekly("Weekly"))],
                "z-weekly",
                "a-weekly-moved",
                "weekly",
                &["Weekly", "Weekly", "Weekly"],
            ),
        ];
        for (files, kept, ignored, uid, titles) in cases {
            captured_log::start();

            let synced = OnServer::with_files(&files);

            assert_eq!(synced.titles(), titles, "{kept} kept");
            assert!(synced.href(titles[0]).ends_with(&format!("/{kept}.ics")));
            assert_eq!(resource_log_lines(), [synced.kept_line(ignored, uid, kept)]);
            assert_eq!(synced.sync(), None);
        }
    }

    /// The user deleted the Recurring Event before a Full Fetch: its resource
    /// still keeps the UID, so the delete reaches it and not the resource
    /// holding only an Exception, which would otherwise take it over.
    #[test]
    fn a_full_fetch_keeps_the_resource_of_an_event_the_user_deleted_meanwhile() {
        let synced = OnServer::writable_with(&[("z-weekly", weekly("Weekly"))]);
        let id = synced.event("Weekly").reference.identity.event;
        (synced.core)
            .delete_event(&reference(&synced.core, id))
            .unwrap();
        synced.next_sync(ToldBy::FullFetch);
        synced.write("a-weekly-moved", ics(&moved("Moved")));

        synced.sync();

        assert_eq!(synced.radicale.event_names(&synced.url), ["a-weekly-moved"]);
    }

    /// The kept one and an Ignored Resource holding its UID both change in
    /// one Incoming Sync: the kept one keeps the UID.
    #[test]
    fn the_kept_resource_changed_beside_an_ignored_resource_keeps_the_uid() {
        let synced = OnServer::with_files(&two_standups());
        let id = synced.event("Standup A").reference.identity.event;
        synced.write("a-standup", standup("Standup A changed"));
        synced.write("b-standup", standup("Standup B changed"));

        synced.sync();

        assert_eq!(synced.titles(), ["Standup A changed"]);
        assert_eq!(
            synced.event("Standup A changed").reference.identity.event,
            id
        );
    }

    /// ADR 0015's amendment for ticket 108: a CalDAV Server Object is its
    /// Calendar and UID, so the kept resource moved to another href is a
    /// takeover, and competes with the Ignored Resources holding its UID by
    /// the fixed order, whatever tells of the change. The Event stays.
    #[test]
    fn a_kept_resource_moved_to_another_href_competes_with_the_ignored_resources_by_the_fixed_order()
     {
        // The href it moves to, and the resource then keeping the UID with
        // its title.
        let cases = [
            ("z-standup", ("b-standup", "Standup B")),
            ("0-standup", ("0-standup", "Standup moved")),
        ];
        for (told_by, (to, (kept, title))) in ToldBy::ALL
            .into_iter()
            .flat_map(|told_by| cases.map(|case| (told_by, case)))
        {
            let synced = OnServer::with_files(&two_standups());
            synced.next_sync(told_by);
            let id = synced.event("Standup A").reference.identity.event;
            synced.delete_on_the_server("a-standup");
            synced.write(to, standup("Standup moved"));

            synced.sync();

            assert_eq!(synced.titles(), [title], "{told_by:?}, to {to}");
            assert_eq!(synced.event(title).reference.identity.event, id);
            assert!(synced.href(title).ends_with(&format!("/{kept}.ics")));
            assert_eq!(synced.sync(), None, "{told_by:?}, to {to}");
        }
    }

    /// A takeover costs no second request: the Ignored Resources it may need
    /// are fetched in the same request as the rest, with or without a sync
    /// token. The kept one comes to hold another UID, or nothing FreeCal
    /// keeps.
    #[test]
    fn a_takeover_fetches_everything_in_one_request() {
        let todo = ics("BEGIN:VTODO\nUID:todo\nSUMMARY:Todo\nEND:VTODO\n");
        let cases = [
            (
                titled("review", "Review", "20261006"),
                ["Standup B", "Review"].as_slice(),
            ),
            (todo, &["Standup B"]),
        ];
        for told_by in ToldBy::ALL {
            for (holds, titles) in &cases {
                let proxy = RewritingProxy::passthrough(Radicale::shared());
                let synced = OnServer::files_through(&proxy, &two_standups());
                synced.next_sync(told_by);
                let id = synced.event("Standup A").reference.identity.event;
                synced.write("a-standup", holds.clone());
                let multigets = proxy.requests_holding("calendar-multiget");

                synced.sync();

                assert_eq!(synced.titles(), *titles, "{told_by:?}");
                assert_eq!(synced.event("Standup B").reference.identity.event, id);
                assert_eq!(
                    proxy.requests_holding("calendar-multiget") - multigets,
                    1,
                    "{told_by:?}"
                );
            }
        }
    }

    /// The one holding the Recurring Event first, else the lowest href.
    #[test]
    fn of_several_ignored_resources_taking_over_the_fixed_order_decides() {
        let synced = OnServer::with_files(&[
            ("a-standup", standup("Standup A")),
            ("c-standup", standup("Standup C")),
        ]);
        synced.write("b-standup", standup("Standup B"));
        assert_eq!(synced.sync(), None);
        synced.delete_on_the_server("a-standup");

        synced.sync();

        assert_eq!(synced.titles(), ["Standup B"]);

        let synced = OnServer::with_files(&[("m-weekly-moved", ics(&moved("Moved")))]);
        synced.write("z-weekly", weekly("Weekly"));
        synced.write("a-weekly-moved", ics(&moved("Moved again")));
        assert_eq!(synced.sync(), None);
        synced.delete_on_the_server("m-weekly-moved");

        synced.sync();

        assert_eq!(synced.titles(), ["Weekly", "Weekly", "Weekly"]);
        assert!(synced.href("Weekly").ends_with("/z-weekly.ics"));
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

    /// With no Ignored Resource readable when the kept one goes, the UID's
    /// Events go; once one reads, it keeps the UID.
    #[test]
    fn with_no_ignored_resource_readable_on_takeover_the_event_goes() {
        let synced = OnServer::with_files(&two_standups());
        synced.write("b-standup", unreadable_standup("Standup B"));
        synced.sync();
        synced.delete_on_the_server("a-standup");

        synced.sync();

        assert_eq!(synced.titles(), Vec::<String>::new());
        synced.write("b-standup", standup("Standup B"));
        synced.sync();
        assert_eq!(synced.titles(), ["Standup B"]);
    }

    /// A kept one that becomes unreadable keeps the UID and its Events,
    /// though an Ignored Resource holding the UID changes in the same
    /// Incoming Sync.
    #[test]
    fn a_kept_resource_that_becomes_unreadable_keeps_the_uid_beside_an_ignored_resource() {
        let synced = OnServer::with_files(&two_standups());
        let id = synced.event("Standup A").reference.identity.event;
        synced.write("a-standup", unreadable_standup("Standup A moved"));
        synced.write("b-standup", standup("Standup B changed"));

        assert_eq!(synced.sync(), None);

        assert_eq!(synced.titles(), ["Standup A"]);
        assert_eq!(synced.event("Standup A").reference.identity.event, id);
        assert!(synced.href("Standup A").ends_with("/a-standup.ics"));
        assert_eq!(synced.held_etag("Standup A"), None, "fetched again");
    }

    #[test]
    fn a_removed_ignored_object_changes_no_event() {
        let synced = google_like();
        synced.delete_on_the_server("weekly-moved");

        assert_eq!(synced.sync(), None);

        assert_eq!(synced.titles(), ["Weekly", "Weekly", "Weekly"]);
    }

    #[test]
    fn of_two_exceptions_for_one_occurrence_in_an_object_the_highest_sequence_is_kept() {
        let with_sequence = |sequence: u32, title: &str| {
            moved(title).replace("END:VEVENT", &format!("SEQUENCE:{sequence}\nEND:VEVENT"))
        };
        let synced = OnServer::with_files(&[(
            "weekly",
            ics(&format!(
                "{}{}{}",
                recurring("Weekly"),
                with_sequence(1, "Older"),
                with_sequence(2, "Latest"),
            )),
        )]);

        assert_eq!(synced.titles(), ["Weekly", "Latest", "Weekly"]);
    }

    /// When the Server Object keeping the UID goes, the Ignored Resource's
    /// Exception takes over, an Event of its own as if it had come alone
    /// (ticket 88).
    #[test]
    fn of_two_objects_with_an_exception_for_one_occurrence_the_recurring_events_shows() {
        let synced = OnServer::with_files(&[
            (
                "weekly",
                ics(&format!("{}{}", recurring("Weekly"), moved("Moved"))),
            ),
            ("weekly-moved", ics(&moved("Moved elsewhere"))),
        ]);
        assert_eq!(synced.titles(), ["Weekly", "Moved", "Weekly"]);

        synced.delete_on_the_server("weekly");
        synced.sync();

        assert_eq!(synced.titles(), ["Moved elsewhere"]);
    }

    /// ADR 0015: an Event the server doesn't have yet belongs to the
    /// Server Object holding its UID.
    #[test]
    fn a_new_exception_not_yet_sent_belongs_to_the_object_of_its_recurring_event() {
        let synced = OnServer::writable_with(&[("weekly", weekly("Weekly"))]);
        let second = support::on(&synced.core, "2026-10-12");

        synced
            .core
            .reschedule_occurrence(
                &reference(&synced.core, &second.reference.identity),
                freecal_core::ScopeChoice::This,
                support::timed("2026-10-12T12:00:00", "2026-10-12T13:00:00"),
            )
            .unwrap();

        let moved = support::on(&synced.core, "2026-10-12");
        assert_ne!(
            moved.reference.identity.event, second.reference.identity.event,
            "an Exception"
        );
        let held = (synced.harness).held_object(moved.reference.identity.event);
        assert!(held.is_some());
        assert_eq!(held, synced.held("Weekly"));
    }

    #[test]
    fn an_object_freecal_can_no_longer_read_keeps_its_last_readable_version() {
        let synced = OnServer::with(&[("standup", standup("Standup"))]);
        let held = synced.held("Standup");
        // Radicale takes a UTC time with a zone; FreeCal can't read it.
        synced.put(
            "standup",
            ics("BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup moved\n\
                 DTSTART;TZID=Europe/Berlin:20261005T070000Z\n\
                 DTEND;TZID=Europe/Berlin:20261005T073000Z\nEND:VEVENT\n"),
        );

        assert_eq!(synced.sync(), None);

        assert_eq!(synced.titles(), ["Standup"]);
        let id = synced.event("Standup").reference.identity.event;
        let kept = synced.harness.held_object(id).unwrap();
        let held = held.unwrap();
        assert_eq!(kept.href, held.href);
        assert_eq!(kept.etag, None, "fetched again");
        synced.put("standup", standup("Standup moved"));
        synced.sync();
        assert_eq!(synced.titles(), ["Standup moved"]);
        assert_eq!(synced.event("Standup moved").reference.identity.event, id);
    }

    /// Exceptions without their Recurring Event, such as an invitation to
    /// one Occurrence, are Events of their own until it arrives (ticket 88).
    mod exceptions_alone {
        use super::*;

        /// `moved`, its recurrence ID given in New York's time: 04:00 there
        /// is 08:00 UTC, the Occurrence's start.
        fn moved_in_new_york(title: &str) -> String {
            moved(title).replace(
                "RECURRENCE-ID:20261012T080000Z",
                "RECURRENCE-ID;TZID=America/New_York:20261012T040000",
            )
        }

        /// The Calendar's Occurrences in October 2026, each with its title
        /// and whether it is one of a Recurring Event.
        fn shown(synced: &OnServer) -> Vec<(String, bool)> {
            synced
                .core
                .occurrences(date("2026-10-01"), date("2026-11-01"))
                .unwrap()
                .into_iter()
                .map(|occurrence| {
                    let event = details(&synced.core, occurrence.reference.identity.event);
                    let of_recurring = occurrence.reference.kind != OccurrenceKind::Single
                        || event.apart == Some(Apart::NamesNoOccurrence);
                    (occurrence.title, of_recurring)
                })
                .collect()
        }

        fn alone(title: &str) -> Vec<(String, bool)> {
            vec![(title.to_owned(), false)]
        }

        fn weekly_with(title: &str) -> Vec<(String, bool)> {
            ["Weekly", title, "Weekly"]
                .into_iter()
                .map(|title| (title.to_owned(), true))
                .collect()
        }

        #[test]
        fn shows_at_its_own_time_in_its_object() {
            let synced =
                OnServer::with_files(&[("weekly-moved", ics(&moved_in_new_york("Moved")))]);

            assert_eq!(shown(&synced), alone("Moved"));
            let moved = synced.event("Moved");
            assert_eq!(
                moved.shown_times,
                support::timed("2026-10-12T11:00:00", "2026-10-12T12:00:00")
            );
            // With no Recurring Event to take the zone from, it is in UTC
            // (ADR 0022).
            assert_eq!(
                synced
                    .harness
                    .stored_recurrence_id(moved.reference.identity.event),
                Some(recurrence_id("2026-10-12T08:00:00[UTC]"))
            );
            assert!(synced.href("Moved").ends_with("/weekly-moved.ics"));
        }

        /// ADR 0015: in one Incoming Sync, the object holding the Recurring
        /// Event keeps the UID and the other is ignored; once that goes, the
        /// other takes over, its recurrence IDs in UTC (ADR 0022).
        #[test]
        fn is_ignored_beside_its_recurring_event_in_another_object_until_that_goes() {
            let synced = OnServer::with_files(&[
                ("weekly-moved", ics(&moved_in_new_york("Moved"))),
                ("weekly", weekly("Weekly")),
            ]);
            assert_eq!(shown(&synced), weekly_with("Weekly"));

            synced.delete_on_the_server("weekly");
            synced.sync();

            assert_eq!(shown(&synced), alone("Moved"));
            assert!(synced.href("Moved").ends_with("/weekly-moved.ics"));
            // As if it had come alone, so that its next version pairs with it.
            let moved = synced.event("Moved");
            assert_eq!(
                synced
                    .harness
                    .stored_recurrence_id(moved.reference.identity.event),
                Some(recurrence_id("2026-10-12T08:00:00[UTC]"))
            );
            synced.write("weekly-moved", ics(&moved_in_new_york("Moved again")));
            synced.sync();
            assert_eq!(
                synced.event("Moved again").reference.identity.event,
                moved.reference.identity.event
            );
        }

        /// ADR 0022: with its Recurring Event, it changes the Occurrence it
        /// names, in another zone or in the Recurring Event's, and takes the
        /// Recurring Event's form.
        #[test]
        fn joins_its_recurring_event_when_its_object_comes_to_hold_it() {
            for again in [moved_in_new_york("Moved again"), moved("Moved again")] {
                let synced = OnServer::with_files(&[("weekly", ics(&moved_in_new_york("Moved")))]);
                let id = synced.event("Moved").reference.identity.event;
                synced.write("weekly", ics(&format!("{}{again}", recurring("Weekly"))));

                synced.sync();

                assert_eq!(shown(&synced), weekly_with("Moved again"), "{again}");
                let joined = synced.event("Moved again");
                assert_eq!(details(&synced.core, id), joined);
                assert_eq!(
                    synced
                        .harness
                        .stored_recurrence_id(joined.reference.identity.event),
                    Some(recurrence_id("2026-10-12T08:00:00[UTC]"))
                );
            }
        }

        /// Imports the `.ics` file holding `body` into the Calendar,
        /// updating the Events it has.
        fn import(synced: &OnServer, body: &str) {
            let file = freecal_core::ImportFile::new("weekly.ics", ics(body));
            let preview = synced.core.preview_import(&file, synced.work).unwrap();
            synced
                .core
                .run_import(&preview, freecal_core::ExistingEvents::Update)
                .unwrap();
        }

        /// ADR 0022: importing its Recurring Event with an Exception for its
        /// Occurrence, in another zone, pairs them by Occurrence.
        #[test]
        fn importing_its_recurring_event_with_it_pairs_it_by_occurrence() {
            let synced = OnServer::writable_with(&[("weekly", ics(&moved_in_new_york("Moved")))]);
            let id = synced.event("Moved").reference.identity.event;

            import(
                &synced,
                &format!("{}{}", recurring("Weekly"), moved("Moved")),
            );

            assert_eq!(shown(&synced), weekly_with("Moved"));
            assert_eq!(synced.event("Moved").reference.identity.event, id);
        }

        /// Changing its Recurring Event, imported with it, keeps it on its
        /// Occurrence, in the form of the Recurring Event's start; a move
        /// of the time ends it, as its original start names no Occurrence
        /// any more (ticket 259, ADR 0022).
        #[test]
        fn changing_its_recurring_event_keeps_it_on_its_occurrence_until_the_time_moves() {
            for (hours, recurrence_id) in [(0, Some("2026-10-12T08:00:00[UTC]")), (1, None)] {
                let synced =
                    OnServer::writable_with(&[("weekly", ics(&moved_in_new_york("Moved")))]);
                import(
                    &synced,
                    &format!("{}{}", recurring("Weekly"), moved("Moved")),
                );
                let first = support::on(&synced.core, "2026-10-05");
                let event = details(&synced.core, first.reference.identity.event);
                let freecal_core::ShownTimes::Timed { start, end } = event.shown_times else {
                    panic!("a timed Event");
                };
                let shift = chrono::TimeDelta::hours(hours);
                let draft = freecal_core::EventDraft {
                    repeat: event.repeat,
                    shown_times: freecal_core::ShownTimes::Timed {
                        start: start + shift,
                        end: end + shift,
                    },
                    ..support::draft(synced.work, "Renamed", event.shown_times)
                };

                synced
                    .core
                    .edit_occurrence(
                        &reference(&synced.core, &first.reference.identity),
                        crate::support::choice(
                            &synced.core,
                            &first.reference.identity,
                            freecal_core::Scope::All,
                            false,
                        ),
                        draft,
                    )
                    .unwrap();

                let Some(recurrence_id) = recurrence_id else {
                    assert_eq!(synced.titles(), ["Renamed"; 3], "{hours} hours");
                    continue;
                };
                assert_eq!(
                    synced.titles(),
                    ["Renamed", "Moved", "Renamed"],
                    "{hours} hours"
                );
                let moved = synced.event("Moved");
                assert_eq!(
                    synced
                        .harness
                        .stored_recurrence_id(moved.reference.identity.event),
                    Some(support::recurrence_id(recurrence_id))
                );
            }
        }

        #[test]
        fn a_known_object_that_comes_to_hold_only_it_keeps_it() {
            let synced = OnServer::with_files(&[(
                "weekly",
                ics(&format!("{}{}", recurring("Weekly"), moved("Moved"))),
            )]);
            let id = synced.event("Moved").reference.identity.event;
            synced.write("weekly", ics(&moved("Moved again")));

            synced.sync();

            assert_eq!(shown(&synced), alone("Moved again"));
            assert_eq!(synced.event("Moved again").reference.identity.event, id);
        }

        #[test]
        fn one_that_matches_no_occurrence_stays_after_its_recurring_event_arrives() {
            let odd = moved("Odd").replace("20261012T080000Z", "20261013T080000Z");
            let synced = OnServer::with_files(&[("weekly", ics(&odd))]);
            synced.write("weekly", ics(&format!("{}{odd}", recurring("Weekly"))));

            synced.sync();

            let shown = shown(&synced);
            // Still its Recurring Event's, with its recurrence ID (ADR
            // 0022).
            assert_eq!(shown[2], ("Odd".to_owned(), true));
            assert_eq!(shown.len(), 4);
        }
    }

    /// With a sync token, which lists only what changed since.
    #[test]
    fn an_object_freecal_couldnt_read_is_fetched_again_on_each_sync_until_it_reads() {
        let synced = OnServer::with(&[("standup", standup("Standup"))]);
        // As if FreeCal couldn't read the version the server has, and held
        // an earlier one.
        synced.harness.arrange_local_store(&format!(
            "UPDATE caldav_server_object SET etag = NULL WHERE calendar_id = {0};
             UPDATE entry_version SET title = 'Earlier'
               WHERE event_entry IN (SELECT id FROM event_entry WHERE calendar_id = {0});",
            synced.work.0
        ));

        assert!(synced.sync().is_some());

        assert_eq!(synced.titles(), ["Standup"]);
        assert_eq!(synced.sync(), None, "it read, so it isn't fetched again");
    }
}

/// ADR 0015: a CalDAV resource holding several UIDs, which RFC 4791 §4.1
/// forbids, is an Ignored Resource, written to the Log again and, but in a
/// Full Fetch, fetched again only when it changes. Each version of it fetched
/// writes one Log line. A resource FreeCal
/// can't read is fetched on every Incoming Sync until it reads, with one Log
/// line when it becomes unreadable.
mod ignored_resources {
    use super::*;

    /// The line that [`SECOND_UID`] replaces in what the server answers.
    const MARKER: &str = "X-TEST-SECOND-UID:b";

    /// What the proxy puts in place of [`MARKER`]: the end of its Event and
    /// the start of another, with the UID `b`.
    const SECOND_UID: &str = "X-TEST-SPLIT:1\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\n\
        SUMMARY:B\r\nDTSTART:20261007T070000Z\r\nDTEND:20261007T080000Z";

    /// The Event `a` titled `title`, which the proxy shows as a resource
    /// holding the UIDs `a` and `b`.
    fn two_uids(title: &str) -> Vec<u8> {
        ics(&format!(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:{title}\nDTSTART:20261006T070000Z\n\
             DTEND:20261006T080000Z\n{MARKER}\nEND:VEVENT\n"
        ))
    }

    /// A Calendar holding the Event "Standup", synced through a proxy that
    /// shows [`two_uids`] as holding two UIDs.
    fn through_proxy() -> (OnServer, RewritingProxy) {
        let proxy = RewritingProxy::new(Radicale::shared(), MARKER, SECOND_UID);
        let synced = OnServer::through(&proxy, &[("standup", standup("Standup"))]);
        (synced, proxy)
    }

    /// Syncs, told by `told_by` what changed, and returns how many
    /// times it fetched the resource `name` and how many Log lines
    /// [`resource_log_lines`] counts it wrote.
    fn sync_and_count(
        synced: &OnServer,
        proxy: &RewritingProxy,
        name: &str,
        told_by: ToldBy,
    ) -> (usize, usize) {
        synced.next_sync(told_by);
        let path = format!("{name}.ics");
        let fetched = proxy.requests_holding(&path);
        captured_log::start();
        synced.sync();
        (
            proxy.requests_holding(&path) - fetched,
            resource_log_lines().len(),
        )
    }

    /// (new term, code only) What [`sync_and_count`] returns for a resource
    /// unchanged since the last sync: only a Full Fetch fetches it again, and it
    /// writes no Log line.
    fn unchanged(told_by: ToldBy) -> (usize, usize) {
        (usize::from(told_by == ToldBy::FullFetch), 0)
    }

    #[test]
    fn is_fetched_and_logged_once_until_it_changes_and_kept_once_it_holds_one_uid() {
        for told_by in ToldBy::ALL {
            let (synced, proxy) = through_proxy();
            let sync = || sync_and_count(&synced, &proxy, "two", told_by);
            synced.put("two", two_uids("A"));

            assert_eq!(sync(), (1, 1), "{told_by:?}");
            assert_eq!(sync(), unchanged(told_by), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"]);

            synced.put("two", two_uids("A changed"));
            assert_eq!(sync(), (1, 1), "{told_by:?}");
            assert_eq!(sync(), unchanged(told_by), "{told_by:?}");

            synced.put("two", titled("a", "A alone", "20261006"));
            assert_eq!(sync(), (1, 0), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup", "A alone"]);
            assert!(synced.href("A alone").ends_with("/two.ics"));
            assert_eq!(sync(), unchanged(told_by), "{told_by:?}");

            synced.put("two", two_uids("A again"));
            assert_eq!(sync(), (1, 1), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"], "its Event goes");
        }
    }

    /// "Once", which doesn't repeat, with an "Exception" titled `exception`,
    /// or alone without one.
    fn once(exception: Option<&str>) -> Vec<u8> {
        let exception = exception.map_or(String::new(), |title| {
            format!(
                "BEGIN:VEVENT\nUID:once\nSUMMARY:{title}\n\
                 RECURRENCE-ID:20261006T070000Z\nDTSTART:20261006T100000Z\n\
                 DTEND:20261006T110000Z\nEND:VEVENT\n"
            )
        });
        ics(&format!(
            "BEGIN:VEVENT\nUID:once\nSUMMARY:Once\nDTSTART:20261005T070000Z\n\
             DTEND:20261005T080000Z\nEND:VEVENT\n{exception}"
        ))
    }

    /// RFC 5545 gives Exceptions only to a Recurring Event (ADR 0022).
    #[test]
    fn an_event_that_does_not_repeat_with_an_exception_is_stored_and_sent_not_until_it_has_none() {
        for told_by in ToldBy::ALL {
            let (synced, proxy) = through_proxy();
            let sync = || sync_and_count(&synced, &proxy, "once", told_by);
            synced.put("once", once(Some("Moved")));

            assert_eq!(sync(), (1, 1), "{told_by:?}");
            assert_eq!(sync(), unchanged(told_by), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"], "{told_by:?}");
            assert_eq!(synced.unsent(synced.work), 0, "{told_by:?}");
            assert_eq!(proxy.requests_holding("SUMMARY:Once"), 0, "nothing is sent");

            synced.put("once", once(None));
            assert_eq!(sync(), (1, 0), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup", "Once"], "{told_by:?}");

            synced.put("once", once(Some("Moved")));
            assert_eq!(sync(), (1, 1), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"], "its Event goes");
            assert_eq!(synced.unsent(synced.work), 0, "{told_by:?}");
        }
    }

    /// A kept resource coming to hold several UIDs: the Ignored Resource
    /// holding its UID takes over.
    #[test]
    fn an_ignored_resource_takes_over_once_the_kept_one_holds_several_uids() {
        for told_by in ToldBy::ALL {
            let proxy = RewritingProxy::new(Radicale::shared(), MARKER, SECOND_UID);
            let synced = OnServer::files_through(&proxy, &two_standups());
            synced.next_sync(told_by);
            let id = synced.event("Standup A").reference.identity.event;
            let several = ics(&format!(
                "BEGIN:VEVENT\nUID:standup\nSUMMARY:Standup A\nDTSTART:20261005T070000Z\n\
                 DTEND:20261005T073000Z\n{MARKER}\nEND:VEVENT\n"
            ));
            synced.write("a-standup", several);

            synced.sync();

            assert_eq!(synced.titles(), ["Standup B"], "{told_by:?}");
            assert_eq!(synced.event("Standup B").reference.identity.event, id);
        }
    }

    /// In a First Sync too, beside the resource keeping one of its UIDs,
    /// whichever comes first.
    #[test]
    fn beside_the_resource_keeping_one_of_its_uids_it_is_ignored_in_a_first_sync() {
        for (first, second) in [("a-alone", "two"), ("two", "a-alone")] {
            let proxy = RewritingProxy::new(Radicale::shared(), MARKER, SECOND_UID);
            let file = |name| match name {
                "two" => (name, two_uids("A")),
                _ => (name, titled("a", "A alone", "20261006")),
            };
            let files = [file(first), file(second)];
            captured_log::start();

            let synced = OnServer::files_through(&proxy, &files);

            assert_eq!(synced.titles(), ["A alone"]);
            assert!(synced.href("A alone").ends_with("/a-alone.ics"));
            assert_eq!(resource_log_lines().len(), 1);
        }
    }

    /// An Ignored Resource fetched again with an unchanged ETag, as for a
    /// takeover when the Server Object keeping its UID changes but keeps
    /// it, writes no Log line.
    #[test]
    fn fetched_again_unchanged_it_writes_no_log_line() {
        for told_by in ToldBy::ALL {
            let proxy = RewritingProxy::passthrough(Radicale::shared());
            let synced = OnServer::files_through(&proxy, &two_standups());
            synced.write("a-standup", standup("Standup A changed"));

            assert_eq!(
                sync_and_count(&synced, &proxy, "b-standup", told_by),
                (1, 0),
                "{told_by:?}"
            );
            assert_eq!(synced.titles(), ["Standup A changed"]);
        }
    }

    /// Once removed from the server, it is forgotten: put back as it was,
    /// it is fetched and logged again.
    #[test]
    fn is_forgotten_once_removed_from_the_server() {
        for told_by in ToldBy::ALL {
            let (synced, proxy) = through_proxy();
            let sync = || sync_and_count(&synced, &proxy, "two", told_by);
            synced.put("two", two_uids("A"));
            assert_eq!(sync(), (1, 1), "{told_by:?}");

            synced.delete_on_the_server("two");
            assert_eq!(sync(), (0, 0), "{told_by:?}");
            assert_eq!(synced.titles(), ["Standup"]);

            synced.put("two", two_uids("A"));
            assert_eq!(sync(), (1, 1), "{told_by:?}");
        }
    }

    /// ADR 0015: a resource FreeCal can't read has no stored ETag, so that
    /// it is fetched on every Incoming Sync until it reads, though a sync
    /// token doesn't list it again. A proxy shows [`late`] with a start
    /// FreeCal can't read until it stops rewriting, as if an update of
    /// FreeCal could read it.
    mod unreadable {
        use super::*;

        /// The start of [`late`] as Radicale keeps it.
        const READABLE_START: &str = "DTSTART;TZID=Europe/Berlin:20261007T090000";

        /// What the proxy shows instead: a UTC time with a zone, which
        /// FreeCal can't read.
        const UNREADABLE_START: &str = "DTSTART;TZID=Europe/Berlin:20261007T090000Z";

        /// An Event with the UID `uid` titled `title` on 7 October, from
        /// 07:00 UTC, which the proxy shows unreadable.
        fn late(uid: &str, title: &str) -> Vec<u8> {
            ics(&format!(
                "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\n{READABLE_START}\n\
                 DTEND;TZID=Europe/Berlin:20261007T100000\nEND:VEVENT\n"
            ))
        }

        /// A Calendar holding the Event "Standup", synced through a proxy
        /// that shows [`late`] unreadable.
        fn through_proxy() -> (OnServer, RewritingProxy) {
            let proxy = RewritingProxy::new(Radicale::shared(), READABLE_START, UNREADABLE_START);
            let synced = OnServer::through(&proxy, &[("standup", standup("Standup"))]);
            (synced, proxy)
        }

        #[test]
        fn a_new_one_is_fetched_on_each_sync_until_it_reads_and_its_event_then_shows() {
            for told_by in ToldBy::ALL {
                let (synced, proxy) = through_proxy();
                let sync = || sync_and_count(&synced, &proxy, "late", told_by);
                synced.put("late", late("late", "Late"));

                assert_eq!(sync(), (1, 1), "{told_by:?}");
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                assert_eq!(synced.titles(), ["Standup"]);

                proxy.stop_rewriting();
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                assert_eq!(synced.titles(), ["Standup", "Late"]);
                assert_eq!(sync(), unchanged(told_by), "{told_by:?}");
            }
        }

        /// It keeps its UID, and takes over once it reads and the Server
        /// Object keeping the UID goes.
        #[test]
        fn an_ignored_resource_is_fetched_on_each_sync_until_it_reads() {
            for told_by in ToldBy::ALL {
                let (synced, proxy) = through_proxy();
                let sync = || sync_and_count(&synced, &proxy, "copy", told_by);
                // Radicale refuses a second resource holding a UID.
                synced.write("copy", titled("standup", "Copy", "20261008"));
                assert_eq!(sync(), (1, 1), "{told_by:?}");
                assert_eq!(sync(), unchanged(told_by), "{told_by:?}");

                synced.write("copy", late("standup", "Copy"));
                assert_eq!(sync(), (1, 1), "{told_by:?}");
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                assert_eq!(synced.titles(), ["Standup"]);

                proxy.stop_rewriting();
                assert_eq!(sync(), (1, 1), "ignored as it reads, {told_by:?}");
                assert_eq!(sync(), unchanged(told_by), "{told_by:?}");
                synced.delete_on_the_server("standup");
                synced.sync();
                assert_eq!(synced.titles(), ["Copy"]);
            }
        }

        #[test]
        fn a_server_object_keeps_its_uid_and_events_and_is_fetched_until_it_reads() {
            for told_by in ToldBy::ALL {
                let (synced, proxy) = through_proxy();
                let sync = || sync_and_count(&synced, &proxy, "late", told_by);
                synced.put("late", titled("late", "Late", "20261007"));
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                let id = synced.event("Late").reference.identity.event;

                synced.put("late", late("late", "Late moved"));
                assert_eq!(sync(), (1, 1), "{told_by:?}");
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                assert_eq!(synced.titles(), ["Standup", "Late"]);
                assert_eq!(synced.event("Late").reference.identity.event, id);

                proxy.stop_rewriting();
                assert_eq!(sync(), (1, 0), "{told_by:?}");
                assert_eq!(synced.titles(), ["Standup", "Late moved"]);
                assert_eq!(synced.event("Late moved").reference.identity.event, id);
                assert_eq!(sync(), unchanged(told_by), "{told_by:?}");
            }
        }
    }
}
