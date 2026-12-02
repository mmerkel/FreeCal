//! The CalDAV Sender: the Outgoing Sync of a CalDAV Calendar, which sends
//! its Unsent Changes (ADR 0015). CalDAV sends one resource per
//! UID (RFC 4791 §4.1), so Unsent Changes are merged per UID, whatever
//! their recurrence IDs (ADR 0012). For each UID, the Sender compares its
//! Event Rows with its CalDAV Server Object, found by Calendar and UID:
//! Event Rows and a Server Object are an update, Event Rows alone a create,
//! a Server Object alone a delete, and neither leaves nothing to send. Each
//! write is conditional, so that it never writes over a version FreeCal
//! hasn't read: an update or a delete on the ETag the Mirror holds, and a
//! create on nothing being at its address. A success updates the Mirror and
//! removes the UID's Unsent Changes; a server change met while sending
//! leaves them in place, for the Incoming Sync to find (ADR 0014). The
//! Sender makes no Snapshot: the Calendar History holds every change since
//! it was made.

use std::sync::Mutex;

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use super::resource::resource_to_send;
use super::{deleted_by_sender, mirror};
use crate::event::{Loaded, ServerObject};
use crate::logged::logged;
use crate::remote::{Precondition, Remote, WriteOutcome};
use crate::store::{CalendarToSync, DatabaseTransaction, Store, Uid};
use crate::sync::{SendFailure, WRITE_PERMISSION};
use crate::sync_status::about_account;
use crate::{CalendarId, CoreError, EventId, Result};

/// Sends the Unsent Changes of the CalDAV Calendar `calendar` through its
/// Account's server `remote`, UID by UID, in the order they were first
/// changed, building new `VEVENT`s with `now` as their time of revision.
/// Neither a Calendar whose First Sync is unfinished nor a Server read-only
/// one gets here: [`crate::sync::sync_calendar`] sends nothing of them. A
/// failure about the whole Account stops it, and so does the server
/// refusing writes to the Calendar. Any other failure of one UID leaves its
/// Unsent Changes in place and the others are still sent, and the first is
/// returned.
pub(crate) fn send(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    &(calendar_id, ref url, _): &CalendarToSync,
    now: DateTime<Utc>,
) -> Result<()> {
    let uids = store.lock().unwrap().unsent_uids(calendar_id)?;
    let mut failed = None;
    for uid in uids {
        let to_send = ToSend {
            calendar_id,
            url,
            uid: &uid,
        };
        if let Some(error) = to_send.send(remote, store, now)? {
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Whether `error` is about more than the UID whose send met it: about the
/// whole Account, or the server refusing writes to the whole Calendar. It
/// stops the Calendar's Outgoing Sync and is no Send Failure.
fn beyond_uid(error: &CoreError) -> bool {
    about_account(error) || matches!(error, CoreError::WritesRefused)
}

/// The UID `uid` of the CalDAV Calendar `calendar_id` at `url`, whose
/// Unsent Changes the Sender sends.
struct ToSend<'a> {
    calendar_id: CalendarId,
    url: &'a str,
    uid: &'a str,
}

/// What the Mirror takes once the server took a write.
enum Mirrored {
    /// Nothing was sent, as there was nothing to send: the server's
    /// version stays as the Mirror holds it.
    NothingSent,
    /// The server holds this Server Object now.
    Written(ServerObject),
    /// The server holds no Server Object of the UID now.
    Deleted,
}

impl ToSend<'_> {
    /// Sends the UID's Event Rows as [`ToSend::try_send`] does. When they
    /// aren't sent, keeps why with the UID's Unsent Changes, its Send
    /// Failure, but for a failure about the whole Account or Calendar
    /// ([`beyond_uid`]), which is that one's Sync Status and is returned as
    /// an error. A failed request of the UID alone is returned as `Some`.
    fn send(
        &self,
        remote: &dyn Remote,
        store: &Mutex<Store>,
        now: DateTime<Utc>,
    ) -> Result<Option<CoreError>> {
        let (send_failure, failed) = match self.try_send(remote, store, now) {
            Ok(None) => return Ok(None),
            Ok(Some(send_failure)) => (send_failure, None),
            Err(error) if beyond_uid(&error) => return Err(error),
            Err(error) => (
                SendFailure::Failed {
                    error: error.code(),
                },
                Some(error),
            ),
        };
        store.lock().unwrap().write(|database_transaction| {
            not_sent(
                database_transaction,
                self.calendar_id,
                self.uid,
                &send_failure,
            )
        })?;
        Ok(failed)
    }

    /// Sends the UID's Event Rows as one CalDAV resource, built on its
    /// Server Object's text ([`resource_to_send`]), or deletes the Server
    /// Object when it has no Event Rows. With neither, its Unsent Changes
    /// are about Events gone before they were sent, or about a Combined
    /// Event Key no Event Row holds any more, and are dropped; so are those
    /// of Event Rows that build the Server Object's text unchanged. An
    /// update or a delete waits while the Mirror holds no ETag of the Server
    /// Object (ADR 0015's amendment), and so does a UID whose resource can't
    /// be built, a problem of its Events, written to the Log. No network
    /// request runs while the Local Store is locked. Returns why they
    /// weren't sent, none once they are.
    fn try_send(
        &self,
        remote: &dyn Remote,
        store: &Mutex<Store>,
        now: DateTime<Utc>,
    ) -> Result<Option<SendFailure>> {
        let (loaded, held, sending) = {
            let store = store.lock().unwrap();
            let loaded = Loaded::of_uid(&*store, self.calendar_id, self.uid)?;
            let held = store.server_object(self.calendar_id, self.uid)?;
            let sending = sending(&store, self.calendar_id, self.uid)?;
            (loaded, held, sending)
        };
        let built = resource_to_send(&loaded, held.as_ref().map(|held| held.data.as_str()), now);
        let built = match built {
            Ok(built) => built,
            Err(error) => {
                log::warn!("{}", self.unbuilt_line(&error.to_string()));
                return Ok(Some(SendFailure::Unbuildable));
            }
        };
        let creating = held.is_none();
        let outcome = match (built, held) {
            (None, None) => WriteOutcome::Done(Mirrored::NothingSent),
            (Some(text), Some(held)) if text == held.data => {
                WriteOutcome::Done(Mirrored::NothingSent)
            }
            (Some(text), None) => {
                let name = new_resource_name(self.uid);
                remote
                    .put(self.url, &name, &text, Precondition::Absent)?
                    .map(|put| {
                        Mirrored::Written(ServerObject {
                            href: put.href,
                            etag: put.etag,
                            data: text,
                        })
                    })
            }
            (built, Some(held)) => {
                let Some(etag) = &held.etag else {
                    return Ok(Some(SendFailure::WaitingForServerVersion));
                };
                match built {
                    Some(text) => remote
                        .put(self.url, &held.href, &text, Precondition::Matches(etag))?
                        .map(|put| {
                            Mirrored::Written(ServerObject {
                                href: held.href,
                                etag: put.etag,
                                data: text,
                            })
                        }),
                    None => remote
                        .delete(self.url, &held.href, etag)?
                        .map(|()| Mirrored::Deleted),
                }
            }
        };
        match outcome {
            WriteOutcome::Done(mirrored) => self.sent(store, &mirrored, &sending).map(|()| None),
            WriteOutcome::ServerChanged if creating => Ok(Some(SendFailure::AddressTaken)),
            WriteOutcome::ServerChanged => Ok(Some(SendFailure::ServerChanged)),
        }
    }

    /// Writes `mirrored` to the Mirror and records that `sending` was sent,
    /// in one Database Transaction, so that the Mirror never holds a
    /// version whose Unsent Changes are still there to send, or the other
    /// way round. A Server Object written without an ETag is fetched by the
    /// next Incoming Sync (ADR 0015); so are the Ignored Resources holding
    /// the UID of a deleted one, one of which takes it over
    /// ([`deleted_by_sender`]).
    fn sent(
        &self,
        store: &Mutex<Store>,
        mirrored: &Mirrored,
        sending: &SentEventRows,
    ) -> Result<()> {
        store.lock().unwrap().write(|database_transaction| {
            match mirrored {
                Mirrored::NothingSent => {}
                Mirrored::Written(object) => {
                    mirror(database_transaction, self.calendar_id, object, self.uid)?;
                }
                Mirrored::Deleted => {
                    deleted_by_sender(database_transaction, self.calendar_id, self.uid)?
                }
            }
            sent(database_transaction, sending)
        })
    }

    /// The Log line for a UID whose resource couldn't be built, because of
    /// `why`. The UID and `why`, which may quote a stored field, are
    /// untrusted, so each is [`logged`].
    fn unbuilt_line(&self, why: &str) -> String {
        format!(
            "Couldn't send the Events of UID {} in Calendar {}: {}; their Unsent \
             Changes wait",
            logged(self.uid),
            self.calendar_id.0,
            logged(why)
        )
    }
}

/// The most characters of a UID that [`new_resource_name`] takes as it is.
const NAMED_UID_LENGTH: usize = 100;

/// The name of a new CalDAV resource holding the UID `uid`, relative to its
/// Calendar: the UID itself when it is at most [`NAMED_UID_LENGTH`]
/// characters of those no server or client encodes in an address, else
/// the SHA-256 of it in hex, so that an untrusted UID never makes an
/// address of its own. Either way with `.ics`. One UID always gets the same
/// name, so that a create sent again, as after FreeCal stopped before
/// storing its success, fails its precondition rather than making a second
/// resource, and the Incoming Sync mirrors the first.
fn new_resource_name(uid: &str) -> String {
    let plain = !uid.is_empty()
        && uid.len() <= NAMED_UID_LENGTH
        && uid
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if plain {
        return format!("{uid}.ics");
    }
    let hash: String = Sha256::digest(uid.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{hash}.ics")
}

/// The Event Rows of one Calendar and UID as the Sender read them to send
/// them, the Sent Event Rows, each by its Event Version's row ID, so that
/// [`sent`] can tell whether they changed while it sent them: an Event
/// Version never changes, so a change gives a new row. Goes with the Unsent
/// Changes in ticket 192.
struct SentEventRows {
    calendar_id: CalendarId,
    uid: String,
    versions: Vec<EventId>,
}

/// The Event Rows of the UID `uid` in the Calendar `calendar_id` as they
/// are now, which the Sender is about to send.
fn sending(store: &Store, calendar_id: CalendarId, uid: &str) -> Result<SentEventRows> {
    let versions = store
        .events_with_uid(Uid::In(calendar_id, uid))?
        .into_iter()
        .map(|event_row| event_row.id)
        .collect();
    Ok(SentEventRows {
        calendar_id,
        uid: uid.to_owned(),
        versions,
    })
}

/// Records that the Sender sent `sent`, with the Mirror's writes in the
/// Database Transaction `database_transaction`: the Unsent Changes of its
/// Calendar and UID go, whatever their recurrence IDs, unless its Event
/// Rows changed since they were read, as a change made while they were
/// sent is sent with the next Outgoing Sync.
fn sent(database_transaction: &DatabaseTransaction, sent: &SentEventRows) -> Result<()> {
    let current = sending(database_transaction, sent.calendar_id, &sent.uid)?;
    if current.versions != sent.versions {
        return Ok(());
    }
    database_transaction.delete_unsent_changes(WRITE_PERMISSION, sent.calendar_id, &sent.uid)
}

/// Records that the Sender tried to send the Unsent Changes of the UID
/// `uid` in the Calendar `calendar_id` and didn't, because of
/// `send_failure`: it is kept with them, in place of the last one, until
/// a send succeeds and they go.
fn not_sent(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    uid: &str,
    send_failure: &SendFailure,
) -> Result<()> {
    database_transaction.set_send_failure(
        WRITE_PERMISSION,
        calendar_id,
        uid,
        &send_failure.stored(),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chrono_tz::Tz;

    use super::*;
    use crate::event::{EventFields, EventSchedule, EventTimes, ExcludedDates};
    use crate::history::{SnapshotOrigin, SnapshotWriter, write_snapshot};
    use crate::logged::LOGGED_LENGTH;
    use crate::remote::{Changes, FetchToo, KnownVersions, Put, SyncPoint};
    use crate::store::StoredEvent;
    use crate::{AvailableCalendar, ErrorCode, Provider};

    #[test]
    fn a_new_resource_is_named_after_its_uid_only_when_no_one_encodes_it() {
        assert_eq!(new_resource_name("4f0c-9a1b_x.y"), "4f0c-9a1b_x.y.ics");
        let hashed = |uid: &str| {
            let name = new_resource_name(uid);
            assert_eq!(name.len(), 64 + 4, "{uid:?}");
            assert!(name.ends_with(".ics"));
            assert!(name[..64].bytes().all(|byte| byte.is_ascii_hexdigit()));
            name
        };
        for uid in ["", "a/b", "../up", "a b", "a@b", "ü", "a\nb", "%2F"] {
            hashed(uid);
        }
        hashed(&"x".repeat(NAMED_UID_LENGTH + 1));
        assert_eq!(
            new_resource_name(&"x".repeat(NAMED_UID_LENGTH)).len(),
            NAMED_UID_LENGTH + 4
        );
        assert_ne!(hashed("a/b"), hashed("a/c"));
    }

    #[test]
    fn the_log_line_of_a_uid_that_cant_be_sent_escapes_and_cuts_it() {
        let uid = format!("a\n{}", "x".repeat(LOGGED_LENGTH));
        let to_send = ToSend {
            calendar_id: CalendarId(7),
            url: "/user/work/",
            uid: &uid,
        };

        let why = format!("bad\n{}", "y".repeat(LOGGED_LENGTH));

        let line = to_send.unbuilt_line(&why);

        assert_eq!(
            line,
            format!(
                "Couldn't send the Events of UID \"a\\n{}\" in Calendar 7: \"bad\\n{}\"; \
                 their Unsent Changes wait",
                "x".repeat(LOGGED_LENGTH - 2),
                "y".repeat(LOGGED_LENGTH - 4)
            )
        );
        assert!(!line.contains('\n'));
    }

    fn dentist(calendar_id: CalendarId, title: &str) -> StoredEvent {
        StoredEvent {
            calendar_id,
            fields: EventFields {
                title: title.to_owned(),
                schedule: EventSchedule::once(EventTimes::timed_in(
                    "2026-10-05T09:00:00",
                    "2026-10-05T10:00:00",
                    "Europe/Berlin",
                )),
                location: String::new(),
                description: String::new(),
                description_html: false,
                zone_pinned: false,
                exdates: ExcludedDates::default(),
                recurrence_id: None,
            },
        }
    }

    /// A server that gives every write the answer `answer` makes, and runs
    /// `meanwhile` during the first, as another thread may change the Local
    /// Store while a request runs. A create's name is taken relative to
    /// the Calendar, as a CalDAV server does.
    struct Answering<'a> {
        answer: fn() -> Result<WriteOutcome<()>>,
        meanwhile: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }

    impl Answering<'_> {
        fn new(answer: fn() -> Result<WriteOutcome<()>>) -> Self {
            Self {
                answer,
                meanwhile: RefCell::new(None),
            }
        }

        fn answer(&self) -> Result<WriteOutcome<()>> {
            if let Some(meanwhile) = self.meanwhile.borrow_mut().take() {
                meanwhile();
            }
            (self.answer)()
        }
    }

    impl Remote for Answering<'_> {
        fn provider(&self) -> Provider {
            Provider::CalDav
        }

        fn discover(&self) -> Result<Vec<AvailableCalendar>> {
            unreachable!()
        }

        fn server_read_only(&self, _: &str) -> Result<bool> {
            unreachable!()
        }

        fn all_events(
            &self,
            _: &str,
            _: Tz,
            _: &mut dyn FnMut(Vec<ServerObject>, Tz) -> Result<()>,
        ) -> Result<SyncPoint> {
            unreachable!()
        }

        fn changes(
            &self,
            _: &str,
            _: Option<&str>,
            _: &KnownVersions,
            _: Tz,
            _: FetchToo,
        ) -> Result<Changes> {
            unreachable!()
        }

        fn put(
            &self,
            calendar: &str,
            href: &str,
            _: &str,
            precondition: Precondition,
        ) -> Result<WriteOutcome<Put>> {
            let href = match precondition {
                Precondition::Absent => format!("{calendar}{href}"),
                Precondition::Matches(_) => href.to_owned(),
            };
            Ok(self.answer()?.map(|()| Put {
                href,
                etag: Some("\"2\"".to_owned()),
            }))
        }

        fn delete(&self, _: &str, _: &str, _: &str) -> Result<WriteOutcome<()>> {
            self.answer()
        }
    }

    /// A Local Store with a writable CalDAV Calendar holding "Dentist" as
    /// an Unsent Change. With `held`, the Mirror holds a Server Object of
    /// its UID with that ETag, if any, which makes the send an update.
    fn with_dentist(held: Option<Option<&str>>) -> (tempfile::TempDir, Mutex<Store>, CalendarId) {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let calendar_id = store.writable_server_calendar();
        write_snapshot(&store, SnapshotOrigin::EDITED, 0, |snapshot_writer| {
            snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist"))?;
            Ok(())
        })
        .unwrap();
        if let Some(etag) = held {
            let object = ServerObject {
                href: "/user/work/dentist.ics".to_owned(),
                etag: etag.map(str::to_owned),
                data: "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Other//EN\r\n\
                       BEGIN:VEVENT\r\nUID:dentist\r\nDTSTAMP:20261001T000000Z\r\n\
                       SUMMARY:Dentist on the server\r\nDTSTART:20261005T070000Z\r\n\
                       DTEND:20261005T080000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
                    .to_owned(),
            };
            store
                .write(|database_transaction| {
                    mirror(database_transaction, calendar_id, &object, "dentist")
                })
                .unwrap();
        }
        (directory, Mutex::new(store), calendar_id)
    }

    /// Sends the Unsent Changes of the Local Store `store`'s Calendar
    /// through `server`, and returns how the send ended, with the Send
    /// Failure of each Unsent Change left.
    fn send_failures(
        server: &Answering<'_>,
        store: &Mutex<Store>,
        calendar_id: CalendarId,
    ) -> (Result<()>, Vec<Option<SendFailure>>) {
        let calendar = (
            calendar_id,
            "/user/work/".to_owned(),
            Some(SyncPoint { token: None }),
        );
        let sent = send(server, store, &calendar, Utc::now());
        let failures = store
            .lock()
            .unwrap()
            .send_failures(calendar_id)
            .unwrap()
            .into_iter()
            .map(|(_, stored)| SendFailure::from_stored(&stored?))
            .collect();
        (sent, failures)
    }

    fn done() -> Result<WriteOutcome<()>> {
        Ok(WriteOutcome::Done(()))
    }

    fn server_changed() -> Result<WriteOutcome<()>> {
        Ok(WriteOutcome::ServerChanged)
    }

    #[test]
    fn a_create_meeting_something_at_its_address_keeps_why() {
        let (_directory, store, calendar_id) = with_dentist(None);

        let (sent, failures) = send_failures(&Answering::new(server_changed), &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, [Some(SendFailure::AddressTaken)]);
    }

    #[test]
    fn an_update_meeting_a_newer_server_version_keeps_why() {
        let (_directory, store, calendar_id) = with_dentist(Some(Some("\"1\"")));

        let (sent, failures) = send_failures(&Answering::new(server_changed), &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, [Some(SendFailure::ServerChanged)]);
    }

    #[test]
    fn an_update_without_a_stored_etag_keeps_why_it_waits() {
        let (_directory, store, calendar_id) = with_dentist(Some(None));

        let (sent, failures) =
            send_failures(&Answering::new(|| unreachable!()), &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, [Some(SendFailure::WaitingForServerVersion)]);
    }

    #[test]
    fn a_refused_write_keeps_the_servers_refusal_and_returns_it() {
        let (_directory, store, calendar_id) = with_dentist(None);
        let refused = || {
            Err(CoreError::ServerRefused {
                status: 507,
                message: "Full".to_owned(),
            })
        };

        let (sent, failures) = send_failures(&Answering::new(refused), &store, calendar_id);

        assert!(matches!(
            sent,
            Err(CoreError::ServerRefused { status: 507, .. })
        ));
        assert_eq!(
            failures,
            [Some(SendFailure::Failed {
                error: ErrorCode::ServerRefused {
                    status: 507,
                    message: "Full".to_owned()
                }
            })]
        );
    }

    /// A server refusing writes is the Calendar's Sync Error, not the
    /// UID's.
    #[test]
    fn writes_refused_keep_no_send_failure() {
        let (_directory, store, calendar_id) = with_dentist(None);

        let (sent, failures) = send_failures(
            &Answering::new(|| Err(CoreError::WritesRefused)),
            &store,
            calendar_id,
        );

        assert!(matches!(sent, Err(CoreError::WritesRefused)));
        assert_eq!(failures, [None]);
    }

    /// Being Offline is the Account's Sync Status, not the UID's.
    #[test]
    fn a_failure_about_the_account_keeps_no_send_failure() {
        let (_directory, store, calendar_id) = with_dentist(None);
        let unreachable = || Err(CoreError::ServerUnreachable("gone".to_owned()));

        let (sent, failures) = send_failures(&Answering::new(unreachable), &store, calendar_id);

        assert!(matches!(sent, Err(CoreError::ServerUnreachable(_))));
        assert_eq!(failures, [None]);
    }

    #[test]
    fn a_send_that_succeeds_takes_the_send_failure_with_its_unsent_changes() {
        let (_directory, store, calendar_id) = with_dentist(None);
        send_failures(&Answering::new(server_changed), &store, calendar_id)
            .0
            .unwrap();

        let (sent, failures) = send_failures(&Answering::new(done), &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, []);
    }

    #[test]
    fn a_stored_send_failure_is_read_back_untrusted() {
        let failure = SendFailure::Failed {
            error: ErrorCode::ServerRefused {
                status: 500,
                message: "No".to_owned(),
            },
        };
        assert_eq!(SendFailure::from_stored(&failure.stored()), Some(failure));
        assert_eq!(
            SendFailure::from_stored(
                r#"{"kind":"failed","error":{"code":"serverRefused","status":500,"message":"a\nb"}}"#
            ),
            Some(SendFailure::Failed {
                error: ErrorCode::ServerRefused {
                    status: 500,
                    message: "a b".to_owned()
                }
            })
        );
        assert_eq!(SendFailure::from_stored("{\"kind\":\"other\"}"), None);
        assert_eq!(SendFailure::from_stored("not json"), None);
    }

    /// Not visible through the core interface, as a change can't be made
    /// while a request runs there, so not a seam test.
    #[test]
    fn a_change_made_while_its_uid_is_sent_stays_unsent() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Mutex::new(Store::open(&directory.path().join("freecal.sqlite3")).unwrap());
        let calendar_id = store.lock().unwrap().writable_server_calendar();
        let change = |change: &dyn Fn(&mut SnapshotWriter) -> Result<()>| {
            write_snapshot(
                &store.lock().unwrap(),
                SnapshotOrigin::EDITED,
                0,
                |snapshot_writer| change(snapshot_writer),
            )
            .unwrap();
        };
        let mut id = None;
        write_snapshot(
            &store.lock().unwrap(),
            SnapshotOrigin::EDITED,
            0,
            |snapshot_writer| {
                id = Some(snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist"))?);
                Ok(())
            },
        )
        .unwrap();
        let id = id.unwrap();
        let server = Answering {
            answer: done,
            meanwhile: RefCell::new(Some(Box::new(|| {
                change(&|snapshot_writer| {
                    snapshot_writer
                        .replace(id, &dentist(calendar_id, "Dentist, moved"))
                        .map(drop)
                });
            }))),
        };
        let calendar = (
            calendar_id,
            "/user/work/".to_owned(),
            Some(SyncPoint { token: None }),
        );

        send(&server, &store, &calendar, Utc::now()).unwrap();

        let store = store.lock().unwrap();
        let held = store
            .server_object(calendar_id, "dentist")
            .unwrap()
            .unwrap();
        assert_eq!(held.href, "/user/work/dentist.ics");
        assert!(held.data.contains("SUMMARY:Dentist\r\n"));
        assert_eq!(store.unsent_uids(calendar_id).unwrap(), ["dentist"]);
    }
}
