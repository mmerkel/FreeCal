//! The CalDAV Sender: the Outgoing Sync of a CalDAV Calendar, which sends
//! its Unsent Changes, what differs between the two Current-Version Marks
//! (ADR 0019). CalDAV sends one resource per UID (RFC 4791 §4.1), so the
//! Unsent Changes of a UID are sent together, whatever Events they are of
//! (ADR 0022). For each UID, the Sender asks whether it
//! has Events and a CalDAV Server Object, found by Calendar and UID:
//! Events and a Server Object are an update, Events alone a create and
//! a Server Object alone a delete. What
//! it sends is written from the Events' Entry Versions alone, their Managed
//! Fields and Unimplemented Fields (ADR 0017), whether the resource exists
//! on the server or not. Each
//! write is conditional, so that it never writes over a version FreeCal
//! hasn't read: an update or a delete on the ETag the CalDAV table holds,
//! and a create on nothing being at its address.
//!
//! Past the Mass-Change Guard's thresholds it sends nothing, and the Calendar
//! is Paused, unless the user chose "Send" ([`mass_change_guard::check`]).
//! What to send is read once, at the start, and recorded as the UIDs'
//! Unconfirmed Sent Changes; the requests run while the Local Store is free;
//! and one closing Database Transaction records what became of them all. A UID
//! the server took gets its new ETag and the server's Current-Version Marks on
//! the Entry Versions sent, so a change the user made meanwhile differs still,
//! and is sent by the next Outgoing Sync. One it didn't take differs as before,
//! and the Incoming Sync compares it with what the server holds, which may
//! replace it (ADRs 0019 and 0027). Where a request may have reached the server
//! and no answer says what became of it, or FreeCal stops before the closing
//! Database Transaction, its Unconfirmed Sent Change stays, by which the next
//! Incoming Sync, which fetches what the server took as its ETag changed, tells
//! it from a change on the server.
//!
//! A write answered with an ETag was stored unchanged (RFC 4791 §5.3.4). One
//! answered without is read back after the requests, and its closing Database
//! Transaction takes in what the server holds as an Incoming Sync does, once
//! the server's marks are on what was sent (ADR 0019). So the Sender makes no
//! Snapshot of its own, as the Calendar History holds every change since it was
//! made, but an Incoming Sync Snapshot where the server stored another form,
//! or someone else has changed the Event since.

use std::sync::Mutex;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use sha2::{Digest, Sha256};

use super::incoming::keep_and_take_in;
use super::{CheckedResource, ResourceVersion, deleted_by_sender, ignored_to_fetch, keep_object};
use crate::event::Loaded;
use crate::history::{SnapshotOrigin, events_to_send, server_took};
use crate::ical::write::{LeftOut, write_resource};
use crate::logged::logged;
use crate::mass_change_guard::{self, ServerChanges};
use crate::remote::{Fetched, Precondition, Remote, WriteOutcome};
use crate::store::{CalendarToSync, DatabaseTransaction, Store};
use crate::sync::{Recorder, SendFailure, WRITE_PERMISSION};
use crate::sync_status::about_account;
use crate::{CalendarId, CoreError, Result};

/// Sends the Unsent Changes of the CalDAV Calendar `calendar` through its
/// Account's server `remote`, UID by UID, writing them with `now` as their
/// time of revision, reads back those the server took without an ETag
/// ([`read_back`]), `display` the zone of floating times where the Calendar has
/// none, and then records what became of them all in one Database Transaction,
/// through `record`. The Calendar has no Unconfirmed Sent Changes, as
/// [`crate::sync::sync_calendar`] runs an Incoming Sync before where it had
/// any; where a UID to send still has one, recording fails and nothing is sent.
///
/// Unless `approved`, as the user chose "Send", the Mass-Change Guard is asked
/// first, in one hold of the Local Store with reading what to send: past its
/// thresholds nothing is recorded or sent, and what it held back is returned;
/// none otherwise.
///
/// Neither a Calendar that hasn't finished a sync nor a Server read-only
/// one gets here: [`crate::sync::sync_calendar`] sends nothing of them. A
/// failure about the whole Account stops it and is returned, and so does the
/// server refusing writes to the Calendar; what was sent before is recorded.
/// Any other failure of one UID leaves its Unsent Changes waiting and the
/// others are still sent, and the first is returned.
pub(crate) fn send(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    &CalendarToSync {
        id: calendar_id,
        ref url,
        ..
    }: &CalendarToSync,
    now: DateTime<Utc>,
    display: Tz,
    record: Recorder,
    approved: bool,
) -> Result<Option<ServerChanges>> {
    let uids = {
        let store = store.lock().unwrap();
        if !approved && let Some(held_back) = mass_change_guard::check(&store, calendar_id)? {
            return Ok(Some(held_back));
        }
        ToSend::all_recorded(&store, calendar_id, url)?
    };
    if uids.is_empty() {
        return Ok(None);
    }
    // What became of the UIDs in order, as far as they were tried.
    let mut tried = Vec::new();
    let mut failed = None;
    for to_send in &uids {
        match to_send.send(remote, now) {
            Ok(became) => tried.push(became),
            Err(error) => {
                let stops = beyond_uid(&error);
                let send_failure = (!stops).then(|| SendFailure::Failed {
                    error: error.code(),
                });
                tried.push(if surely_not_taken(&error) {
                    Tried::NotSent(send_failure)
                } else {
                    Tried::Unconfirmed(send_failure)
                });
                if stops {
                    failed = Some(error);
                    break;
                }
                failed.get_or_insert(error);
            }
        }
    }
    let mut read = None;
    // After a failure about the whole Account, the read-back is the next
    // Incoming Sync's, as the resource is kept without an ETag.
    if !failed.as_ref().is_some_and(about_account) {
        match read_back(remote, store, calendar_id, url, &tried, display) {
            Ok(fetched) => read = fetched,
            Err(error) if about_account(&error) => {
                if let Some(failed) = failed.replace(error) {
                    log::warn!("Sending to Calendar {} failed: {failed}", calendar_id.0);
                }
            }
            Err(error) => log::warn!(
                "Reading back what was sent to Calendar {} failed, so the Incoming Sync \
                 fetches it: {error}",
                calendar_id.0
            ),
        }
    }
    let read = read.map(|read| {
        let objects = CheckedResource::all(read.objects, read.zone);
        (objects, read.gone, read.zone)
    });
    let recorded = record(SnapshotOrigin::IncomingSync, &mut |snapshot_writer| {
        let database_transaction = snapshot_writer.database_transaction();
        for untried in &uids[tried.len()..] {
            untried.remove_unconfirmed_sent_change(database_transaction)?;
        }
        (uids.iter().zip(&tried))
            .try_for_each(|(to_send, became)| to_send.record(database_transaction, became))?;
        // The server's marks are on what was sent now, the base of this.
        match &read {
            Some((objects, gone, zone)) => {
                keep_and_take_in(snapshot_writer, calendar_id, objects, gone, *zone)
            }
            None => Ok(()),
        }
    });
    if let Err(error) = recorded {
        // One error is returned, so the send's own goes to the Log.
        if let Some(failed) = failed {
            log::warn!("Sending to Calendar {} failed: {failed}", calendar_id.0);
        }
        return Err(error);
    }
    failed.map_or(Ok(None), Err)
}

/// (new term, code only) Fetches the resources of the Calendar `calendar_id` at
/// `url` that the server took without giving an ETag, by what became of the
/// UIDs `tried`; none where it gave each one. The Ignored Resources a takeover
/// may need come with them, as in an Incoming Sync ([`ignored_to_fetch`]).
fn read_back(
    remote: &dyn Remote,
    store: &Mutex<Store>,
    calendar_id: CalendarId,
    url: &str,
    tried: &[Tried],
    display: Tz,
) -> Result<Option<Fetched>> {
    let mut hrefs: Vec<String> = (tried.iter())
        .filter_map(|became| match became {
            Tried::Written(ResourceVersion { href, etag: None }) => Some(href.clone()),
            _ => None,
        })
        .collect();
    if hrefs.is_empty() {
        return Ok(None);
    }
    let known = store.lock().unwrap().known_server_resources(calendar_id)?;
    hrefs.extend(ignored_to_fetch(&known, &hrefs));
    remote.fetch(url, &hrefs, display).map(Some)
}

/// Whether `error` is about more than the UID whose send met it: about the
/// whole Account, or the server refusing writes to the whole Calendar. It
/// stops the Calendar's Outgoing Sync and is no Send Failure.
fn beyond_uid(error: &CoreError) -> bool {
    about_account(error) || matches!(error, CoreError::WritesRefused)
}

/// (new term, code only) Whether a write that failed with `error` surely
/// left the server as it was: it never left this computer, or the server
/// refused it. Its answer being lost, or an answer that the server or a
/// gateway before it gives while the write may still go through, a 408 or a
/// 5xx, doesn't tell.
fn surely_not_taken(error: &CoreError) -> bool {
    match error {
        CoreError::ServerUnreachable { connected, .. } => !connected,
        CoreError::ServerRefused { status, .. } => (400..500).contains(status) && *status != 408,
        CoreError::SecureConnectionFailed(_)
        | CoreError::WrongCredentials
        | CoreError::WritesRefused
        | CoreError::InvalidServerUrl
        | CoreError::ServerUrlWithLogin => true,
        _ => false,
    }
}

/// A UID with Unsent Changes of the CalDAV Calendar `calendar_id` at `url`,
/// as it was when the Outgoing Sync began.
struct ToSend<'a> {
    calendar_id: CalendarId,
    url: &'a str,
    events: Loaded,
    /// Its CalDAV Server Object, none when the server has none.
    held: Option<ResourceVersion>,
}

/// (new term, code only) What became of a UID the Sender tried to send.
enum Tried {
    /// The server holds this version of its Server Object.
    Written(ResourceVersion),
    /// The server holds no Server Object of the UID any more.
    Deleted,
    /// The server didn't take it; the Send Failure unless the failure is
    /// [`beyond_uid`].
    NotSent(Option<SendFailure>),
    /// (new term, code only) The request failed without telling whether the
    /// server took it ([`surely_not_taken`]), as when only its answer was
    /// lost; the Send Failure as in [`Tried::NotSent`].
    Unconfirmed(Option<SendFailure>),
}

impl<'a> ToSend<'a> {
    /// (new term, code only) Each UID with Unsent Changes of the Calendar
    /// `calendar_id` at `url`, recorded as its Unconfirmed Sent Change.
    fn all_recorded(store: &Store, calendar_id: CalendarId, url: &'a str) -> Result<Vec<Self>> {
        let uids: Vec<Self> = (events_to_send(store, calendar_id)?.into_iter())
            .map(|events| {
                let held = store.server_object(calendar_id, events.uid())?;
                Ok(Self {
                    calendar_id,
                    url,
                    events,
                    held,
                })
            })
            .collect::<Result<_>>()?;
        if !uids.is_empty() {
            store.write(|database_transaction| {
                uids.iter().try_for_each(|to_send| {
                    database_transaction.set_unconfirmed_sent_change(
                        WRITE_PERMISSION,
                        calendar_id,
                        to_send.events.uid(),
                        to_send.events.current_versions(),
                    )
                })
            })?;
        }
        Ok(uids)
    }

    /// Removes the UID's Unconfirmed Sent Change: whether the server took it is
    /// known.
    fn remove_unconfirmed_sent_change(
        &self,
        database_transaction: &DatabaseTransaction,
    ) -> Result<()> {
        database_transaction.delete_unconfirmed_sent_change(
            WRITE_PERMISSION,
            self.calendar_id,
            self.events.uid(),
        )
    }

    /// Sends the UID's Events as one CalDAV resource, written from their
    /// Entry Versions ([`write_resource`]), or deletes the Server Object when
    /// it has no Events. An update or a delete waits while
    /// FreeCal holds no ETag of the Server Object (ADR 0015's amendment),
    /// and so does a UID whose resource can't be written, a problem of its
    /// Events, written to the Log. A request that failed is an error.
    fn send(&self, remote: &dyn Remote, now: DateTime<Utc>) -> Result<Tried> {
        let contents = self.events.contents();
        let written = if contents.is_empty() {
            None
        } else {
            match write_resource(self.events.uid(), &contents, now) {
                Ok(written) => Some(written),
                Err(error) => {
                    log::warn!("{}", self.unbuilt_line(&error.to_string()));
                    return Ok(Tried::NotSent(Some(SendFailure::Unbuildable)));
                }
            }
        };
        let outcome = match (&written, &self.held) {
            // No state FreeCal writes: an Event Entry with the server's mark
            // has a Server Object (the Store Check's
            // `server_marks_have_a_server_object`), and a deleted one without
            // it doesn't differ. A bug, so FreeCal stops (ADR 0021).
            (None, None) => unreachable!("a UID to send has neither Events nor a Server Object"),
            (Some(written), None) => {
                let name = new_resource_name(self.events.uid());
                remote
                    .put(self.url, &name, &written.text, Precondition::Absent)?
                    .map(|put| {
                        Tried::Written(ResourceVersion {
                            href: put.href,
                            etag: put.etag,
                        })
                    })
            }
            (written, Some(ResourceVersion { href, etag })) => {
                let Some(etag) = etag else {
                    return Ok(Tried::NotSent(Some(SendFailure::WaitingForServerVersion)));
                };
                match written {
                    Some(written) => remote
                        .put(self.url, href, &written.text, Precondition::Matches(etag))?
                        .map(|put| {
                            Tried::Written(ResourceVersion {
                                href: href.clone(),
                                etag: put.etag,
                            })
                        }),
                    None => remote
                        .delete(self.url, href, etag)?
                        .map(|()| Tried::Deleted),
                }
            }
        };
        Ok(match outcome {
            WriteOutcome::Done(tried) => {
                if let (Some(written), Tried::Written(object)) = (&written, &tried)
                    && !written.left_out.is_empty()
                {
                    log::warn!("{}", left_out_line(&object.href, &written.left_out));
                }
                tried
            }
            WriteOutcome::ServerChanged if self.held.is_none() => {
                Tried::NotSent(Some(SendFailure::AddressTaken))
            }
            WriteOutcome::ServerChanged => Tried::NotSent(Some(SendFailure::ServerChanged)),
        })
    }

    /// Records `tried` in the closing Database Transaction
    /// `database_transaction`: of a UID the server took, the CalDAV table's
    /// row and the server's Current-Version Marks together, so that the table
    /// never holds the ETag of a version without those marks, or the other way
    /// round; of any other why it wasn't sent, its Send Failure. The UID's
    /// Unconfirmed Sent Change goes, unless it is [`Tried::Unconfirmed`]. A Server
    /// Object written without an ETag is fetched by the next Incoming Sync (ADR
    /// 0015), unless it was read back; so are the Ignored Resources holding the
    /// UID of a deleted one, one of which takes it over
    /// ([`deleted_by_sender`]). A Server Object created at the address where
    /// another UID's is still kept, which the server must have deleted since,
    /// isn't recorded, as if FreeCal had stopped here, so its Unconfirmed Sent
    /// Change stays: the next Incoming Sync finds its ETag changed and takes in
    /// both UIDs.
    fn record(&self, database_transaction: &DatabaseTransaction, tried: &Tried) -> Result<()> {
        let (calendar_id, uid) = (self.calendar_id, self.events.uid());
        match tried {
            Tried::Written(object) => {
                let kept = database_transaction.uid_at(calendar_id, &object.href)?;
                if kept.is_some_and(|kept| kept != uid) {
                    return Ok(());
                }
                keep_object(database_transaction, calendar_id, object, uid, false)?;
            }
            Tried::Deleted => deleted_by_sender(database_transaction, calendar_id, uid)?,
            Tried::NotSent(send_failure) => {
                self.remove_unconfirmed_sent_change(database_transaction)?;
                return (send_failure.iter())
                    .try_for_each(|why| self.record_send_failure(database_transaction, why));
            }
            Tried::Unconfirmed(send_failure) => {
                return (send_failure.iter())
                    .try_for_each(|why| self.record_send_failure(database_transaction, why));
            }
        }
        self.remove_unconfirmed_sent_change(database_transaction)?;
        let sent = self.events.current_versions();
        server_took(database_transaction, calendar_id, uid, sent)
    }

    /// (new term, code only) Keeps `send_failure` as the UID's.
    fn record_send_failure(
        &self,
        database_transaction: &DatabaseTransaction,
        send_failure: &SendFailure,
    ) -> Result<()> {
        database_transaction.set_send_failure(
            WRITE_PERMISSION,
            self.calendar_id,
            self.events.uid(),
            &send_failure.stored(),
        )
    }

    /// The Log line for a UID whose resource couldn't be built, because of
    /// `why`. The UID and `why`, which may quote a stored field, are
    /// untrusted, so each is [`logged`].
    fn unbuilt_line(&self, why: &str) -> String {
        format!(
            "Couldn't send the Events of UID {} in Calendar {}: {}; their Unsent \
             Changes wait",
            logged(self.events.uid()),
            self.calendar_id.0,
            logged(why)
        )
    }
}

/// (new term, code only) The Log line for what the writer left out of the
/// resource at `href` the server took (ADR 0021, case 2). The address is
/// untrusted, so it is [`logged`]; a [`LeftOut`] names nothing of the content.
fn left_out_line(href: &str, left_out: &[LeftOut]) -> String {
    let left_out: Vec<String> = left_out.iter().map(LeftOut::to_string).collect();
    format!(
        "Sent the CalDAV resource {} without what iCalendar can't hold: {}",
        logged(href),
        left_out.join("; ")
    )
}

/// The most characters of a UID that [`new_resource_name`] takes as it is.
const NAMED_UID_LENGTH: usize = 100;

/// The name of a new CalDAV resource holding the UID `uid`, relative to its
/// Calendar: the UID itself when it is at most [`NAMED_UID_LENGTH`]
/// characters of those no server or client encodes in an address, else
/// the SHA-256 of it in hex, so that an untrusted UID never makes an
/// address of its own. Either way with `.ics`. One UID always gets the same
/// name, so that a create of a UID the server holds already, unknown to
/// FreeCal, fails its precondition rather than making a second resource, and
/// the Incoming Sync keeps the first.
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

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chrono_tz::Tz;

    use super::*;
    use crate::comparison::EntryVersionContent;
    use crate::event::{EventFields, EventSchedule, EventTimes, Source};
    use crate::history::{SnapshotOrigin, SnapshotRead, SnapshotWriter, write_snapshot};
    use crate::logged::LOGGED_LENGTH;
    use crate::remote::{Changes, FetchToo, KnownVersions, Put, StillWanted};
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
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let uid = format!("a\n{}", "x".repeat(LOGGED_LENGTH));
        let to_send = ToSend {
            calendar_id: CalendarId(7),
            url: "/user/work/",
            events: Loaded::of_uid(&store, CalendarId(7), &uid).unwrap(),
            held: None,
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

    #[test]
    fn the_log_line_of_what_was_left_out_names_each_once_and_escapes_the_address() {
        let line = left_out_line("/cal/a\n.ics", &[LeftOut::Quote, LeftOut::NotAName]);

        assert_eq!(
            line,
            "Sent the CalDAV resource \"/cal/a\\n.ics\" without what iCalendar can't hold: \
             quotes in a parameter value; \
             a name with characters other than letters, digits and dashes"
        );
    }

    fn dentist(calendar_id: CalendarId, title: &str) -> StoredEvent {
        StoredEvent {
            calendar_id,
            content: EntryVersionContent::of_fields(EventFields {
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
                recurrence_id: None,
            }),
        }
    }

    /// A server that gives every write the answer `answer` makes, and runs
    /// `meanwhile` during the first, as another thread may change the Local
    /// Store while a request runs. A create's name is taken relative to
    /// the Calendar, as a CalDAV server does.
    struct Answering<'a> {
        answer: Box<dyn Fn() -> Result<WriteOutcome<()>> + 'a>,
        meanwhile: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
        /// The texts it was sent, in order.
        puts: RefCell<Vec<String>>,
    }

    impl<'a> Answering<'a> {
        fn new(answer: impl Fn() -> Result<WriteOutcome<()>> + 'a) -> Self {
            Self {
                answer: Box::new(answer),
                meanwhile: RefCell::new(None),
                puts: RefCell::default(),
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

        fn changes(
            &self,
            _: &str,
            _: Option<&str>,
            _: &KnownVersions,
            _: Tz,
            _: FetchToo,
            _: StillWanted,
        ) -> Result<Changes> {
            unreachable!()
        }

        fn fetch(&self, _: &str, _: &[String], _: Tz) -> Result<Fetched> {
            unreachable!()
        }

        fn put(
            &self,
            calendar: &str,
            href: &str,
            text: &str,
            precondition: Precondition,
        ) -> Result<WriteOutcome<Put>> {
            self.puts.borrow_mut().push(text.to_owned());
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
    /// an Unsent Change. With `held`, the CalDAV table holds a Server Object of
    /// its UID with that ETag, if any, which makes the send an update.
    fn with_dentist(held: Option<Option<&str>>) -> (tempfile::TempDir, Mutex<Store>, CalendarId) {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let calendar_id = store.writable_server_calendar();
        write_snapshot(
            &store,
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| {
                snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist"))?;
                Ok(())
            },
        )
        .unwrap();
        if let Some(etag) = held {
            let object = ResourceVersion {
                href: "/user/work/dentist.ics".to_owned(),
                etag: etag.map(str::to_owned),
            };
            store
                .write(|database_transaction| {
                    keep_object(database_transaction, calendar_id, &object, "dentist", false)
                })
                .unwrap();
        }
        (directory, Mutex::new(store), calendar_id)
    }

    /// The Calendar `calendar_id`, after its First Sync.
    fn calendar_to_sync(calendar_id: CalendarId) -> CalendarToSync {
        CalendarToSync {
            id: calendar_id,
            url: "/user/work/".to_owned(),
            sync_token: None,
            has_synced: true,
        }
    }

    /// Sends the Unsent Changes of `calendar` to `server`.
    fn send_to(server: &Answering, store: &Mutex<Store>, calendar: &CalendarToSync) -> Result<()> {
        send(
            server,
            store,
            calendar,
            Utc::now(),
            Tz::UTC,
            &|origin, change| {
                let read = SnapshotRead::NothingReadBefore;
                write_snapshot(&store.lock().unwrap(), origin, 0, read, change).map(|_| ())
            },
            false,
        )
        .map(|held_back| assert_eq!(held_back, None))
    }

    /// Makes the user's change `change` in `store`.
    fn change<T>(store: &Mutex<Store>, change: impl FnOnce(&mut SnapshotWriter) -> Result<T>) -> T {
        write_snapshot(
            &store.lock().unwrap(),
            SnapshotOrigin::EDITED,
            0,
            SnapshotRead::NothingReadBefore,
            change,
        )
        .unwrap()
        .value
    }

    /// Sends the Unsent Changes of the Local Store `store`'s Calendar
    /// through `server`, and returns how the send ended, with the Send
    /// Failure of each UID with Unsent Changes left.
    fn send_failures(
        server: &Answering<'_>,
        store: &Mutex<Store>,
        calendar_id: CalendarId,
    ) -> (Result<()>, Vec<Option<SendFailure>>) {
        let calendar = calendar_to_sync(calendar_id);
        let sent = send_to(server, store, &calendar);
        let store = store.lock().unwrap();
        let unsent = store.uids_to_send(calendar_id).unwrap();
        let failures = (unsent.iter())
            .map(|uid| store.send_failure(calendar_id, uid).unwrap())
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

    /// The server unreachable, where a connection was made if `connected`.
    fn unreachable_once(connected: bool) -> CoreError {
        CoreError::ServerUnreachable {
            why: "gone".to_owned(),
            connected,
        }
    }

    /// Ticket 349: what was sent is kept for the next Incoming Sync only where
    /// the server may have taken it. Otherwise a deletion tried while offline
    /// and undone, and later made by someone else, would look like the user's
    /// own, and the Event would be made on the server again.
    #[test]
    fn only_a_write_the_server_may_have_taken_stays_unconfirmed() {
        let refused = |status| CoreError::ServerRefused {
            status,
            message: String::new(),
        };
        let stays = |error: fn() -> CoreError| {
            let (_directory, store, calendar_id) = with_dentist(None);
            let (sent, _) = send_failures(&Answering::new(|| Err(error())), &store, calendar_id);
            assert!(sent.is_err());
            store
                .lock()
                .unwrap()
                .has_unconfirmed_sent_changes(calendar_id)
                .unwrap()
        };

        assert!(stays(|| unreachable_once(true)));
        assert!(stays(|| CoreError::NotCalDavServer));
        assert!(!stays(|| unreachable_once(false)));
        assert!(!stays(|| CoreError::SecureConnectionFailed(String::new())));
        assert!(!stays(|| CoreError::WrongCredentials));
        assert!(!stays(|| CoreError::WritesRefused));
        for (status, taken) in [(408, true), (413, false), (504, true), (507, true)] {
            assert_eq!(surely_not_taken(&refused(status)), !taken, "{status}");
        }
    }

    /// Being Offline is the Account's Sync Status, not the UID's.
    #[test]
    fn a_failure_about_the_account_keeps_no_send_failure() {
        let (_directory, store, calendar_id) = with_dentist(None);
        let unreachable = || Err(unreachable_once(true));

        let (sent, failures) = send_failures(&Answering::new(unreachable), &store, calendar_id);

        assert!(matches!(sent, Err(CoreError::ServerUnreachable { .. })));
        assert_eq!(failures, [None]);
    }

    #[test]
    fn a_send_that_succeeds_removes_the_send_failure() {
        let (_directory, store, calendar_id) = with_dentist(None);
        send_failures(&Answering::new(server_changed), &store, calendar_id)
            .0
            .unwrap();

        let (sent, failures) = send_failures(&Answering::new(done), &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, []);
        let failure = store.lock().unwrap().send_failure(calendar_id, "dentist");
        assert_eq!(failure.unwrap(), None);
    }

    /// Ticket 192: a failure about the whole Account stops the Outgoing
    /// Sync, and the closing Database Transaction still records what the
    /// server took before it; the UID it met, and those after it, weren't
    /// refused themselves.
    #[test]
    fn what_was_sent_before_a_stop_is_recorded() {
        let (_directory, store, calendar_id) = with_dentist(None);
        for uid in ["lunch", "yoga"] {
            change(&store, |snapshot_writer| {
                snapshot_writer.create(uid, &dentist(calendar_id, uid))
            });
        }
        let answers = Cell::new(0);
        let server = Answering::new(|| {
            answers.set(answers.get() + 1);
            match answers.get() {
                1 => done(),
                _ => Err(unreachable_once(true)),
            }
        });

        let (sent, failures) = send_failures(&server, &store, calendar_id);

        assert!(matches!(sent, Err(CoreError::ServerUnreachable { .. })));
        assert_eq!(answers.get(), 2, "the third isn't tried");
        let store = store.lock().unwrap();
        assert_eq!(store.uids_to_send(calendar_id).unwrap(), ["lunch", "yoga"]);
        assert_eq!(failures, [None, None]);
        let held = store.server_object(calendar_id, "dentist").unwrap();
        assert!(held.is_some());
        // Ticket 349: only of the one it met isn't it known what became of it.
        let unconfirmed = |uid| {
            store
                .unconfirmed_sent_change(calendar_id, uid)
                .unwrap()
                .is_some()
        };
        assert_eq!(
            ["dentist", "lunch", "yoga"].map(unconfirmed),
            [false, true, false]
        );
    }

    /// The review of ticket 192: of two UIDs the server refuses the first and
    /// takes the second. Only the second's has a server's mark afterwards, and
    /// only the first a Send Failure.
    #[test]
    fn a_refused_uid_differs_still_beside_one_the_server_took() {
        let (_directory, store, calendar_id) = with_dentist(None);
        change(&store, |snapshot_writer| {
            snapshot_writer.create("lunch", &dentist(calendar_id, "Lunch"))
        });
        let answers = Cell::new(0);
        let server = Answering::new(|| {
            answers.set(answers.get() + 1);
            match answers.get() {
                1 => Err(CoreError::ServerRefused {
                    status: 507,
                    message: "Full".to_owned(),
                }),
                _ => done(),
            }
        });

        let (sent, failures) = send_failures(&server, &store, calendar_id);

        assert!(matches!(
            sent,
            Err(CoreError::ServerRefused { status: 507, .. })
        ));
        assert!(matches!(failures[..], [Some(SendFailure::Failed { .. })]));
        let store = store.lock().unwrap();
        assert_eq!(store.uids_to_send(calendar_id).unwrap(), ["dentist"]);
        let held = |uid| store.server_object(calendar_id, uid).unwrap().is_some();
        assert_eq!([held("dentist"), held("lunch")], [false, true]);
    }

    /// Ticket 192: the user takes the change back while the server refuses
    /// it: nothing differs, so no Send Failure is kept.
    #[test]
    fn a_change_taken_back_while_it_is_refused_keeps_no_send_failure() {
        let (_directory, store, calendar_id) = with_dentist(None);
        let server = Answering {
            meanwhile: RefCell::new(Some(Box::new(|| {
                change(&store, |snapshot_writer| {
                    let event = &snapshot_writer.events_with_uid(calendar_id, "dentist")?[0];
                    snapshot_writer.delete(event.event_entry)
                });
            }))),
            ..Answering::new(server_changed)
        };

        let (sent, failures) = send_failures(&server, &store, calendar_id);

        sent.unwrap();
        assert_eq!(failures, []);
        let failure = store.lock().unwrap().send_failure(calendar_id, "dentist");
        assert_eq!(failure.unwrap(), None);
    }

    /// Ticket 188: a write the server refuses, or answers with a failed
    /// precondition, leaves the server's mark on the version it took last.
    #[test]
    fn a_send_that_fails_moves_no_server_mark() {
        let (_directory, store, calendar_id) = with_dentist(None);
        let marked = || -> Vec<String> {
            let store = store.lock().unwrap();
            let mut titles = store
                .connection()
                .prepare(
                    "SELECT title FROM event_entry \
                     JOIN entry_version ON entry_version.id = server_version",
                )
                .unwrap();
            let titles = titles.query_map([], |row| row.get(0)).unwrap();
            titles.map(rusqlite::Result::unwrap).collect()
        };
        let create = Answering::new(server_changed);
        send_failures(&create, &store, calendar_id).0.unwrap();
        assert_eq!(marked(), [""; 0]);
        send_failures(&Answering::new(done), &store, calendar_id)
            .0
            .unwrap();
        assert_eq!(marked(), ["Dentist"]);
        change(&store, |snapshot_writer| {
            let id = snapshot_writer.events_with_uid(calendar_id, "dentist")?[0].event_entry;
            snapshot_writer.replace(id, &dentist(calendar_id, "Dentist, moved"))
        });

        let answers: [fn() -> Result<WriteOutcome<()>>; 2] =
            [server_changed, || Err(CoreError::WritesRefused)];
        for answer in answers {
            let (_, failures) = send_failures(&Answering::new(answer), &store, calendar_id);
            assert_eq!(failures.len(), 1, "it stays unsent");
            assert_eq!(marked(), ["Dentist"]);
        }
    }

    /// Not visible through the core interface, as a change can't be made
    /// while a request runs there, so not a seam test.
    #[test]
    fn a_change_made_while_its_uid_is_sent_stays_unsent() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Mutex::new(Store::open(&directory.path().join("freecal.sqlite3")).unwrap());
        let calendar_id = store.lock().unwrap().writable_server_calendar();
        let id = change(&store, |snapshot_writer| {
            snapshot_writer.create("dentist", &dentist(calendar_id, "Dentist"))
        });
        let server = Answering {
            answer: Box::new(done),
            meanwhile: RefCell::new(Some(Box::new(|| {
                change(&store, |snapshot_writer| {
                    snapshot_writer.replace(id, &dentist(calendar_id, "Dentist, moved"))
                });
            }))),
            puts: RefCell::default(),
        };
        let calendar = calendar_to_sync(calendar_id);

        send_to(&server, &store, &calendar).unwrap();

        let puts = server.puts.borrow();
        assert_eq!(puts.len(), 1);
        assert!(puts[0].contains("SUMMARY:Dentist\r\n"));
        let store = store.lock().unwrap();
        let held = store
            .server_object(calendar_id, "dentist")
            .unwrap()
            .unwrap();
        assert_eq!(held.href, "/user/work/dentist.ics");
        assert_eq!(store.uids_to_send(calendar_id).unwrap(), ["dentist"]);
        // Ticket 188: the server holds the version sent, not the current one.
        let marked: String = store
            .connection()
            .query_row(
                "SELECT title FROM event_entry \
                 JOIN entry_version ON entry_version.id = server_version",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(marked, "Dentist");
    }
}
