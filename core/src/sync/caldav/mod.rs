//! The CalDAV part of the Sync Engine (ADR 0015): CalDAV's Incoming Sync
//! ([`incoming`]), its Outgoing Sync, the Sender ([`sender`]), its writes of
//! the CalDAV table, by Calendar and UID, its rules for which resource keeps
//! a UID: the fixed order among resources holding one UID
//! ([`fixed_order`]), whether a Server Object still keeps its UID
//! ([`Holds::keeps`]) and the Ignored Resources fetched again for a
//! takeover ([`ignored_to_fetch`]), the CalDAV resources it doesn't keep,
//! the Ignored Resources: remembering them and their Log lines
//! ([`ignore`], [`ignore_without_events`]), and the resources it can't read
//! ([`unreadable`]).

pub(crate) mod incoming;
pub(crate) mod sender;

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono_tz::Tz;

use super::WRITE_PERMISSION;

use crate::history::SnapshotWriter;
use crate::ical::read::{
    PinningZones, ReadFile, log_left_out_of_calendar_level, log_violations, read_events,
};
use crate::ical::roundtrip;
use crate::logged::{logged, logged_list};
use crate::remote::ServerObject;
use crate::store::DatabaseTransaction;
use crate::{CalendarId, ImportedEvent, Result};

/// (new term, code only) Which version of a CalDAV resource the server holds,
/// as FreeCal last knew it: all that the Local Store keeps of the resource
/// but its UID and the mark of a Round-Trip Loss (ADR 0019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceVersion {
    /// The resource's address on the server, as the server gave it.
    pub href: String,
    /// The ETag of the version; none if the server gave none, or FreeCal
    /// couldn't read the one it holds now.
    pub etag: Option<String>,
}

impl ResourceVersion {
    /// That of `object`, a resource as fetched.
    fn of(object: &ServerObject) -> Self {
        Self {
            href: object.href.clone(),
            etag: object.etag.clone(),
        }
    }
}

/// A Known Server Resource of a CalDAV Calendar as the CalDAV Sync Engine
/// keeps it: a Server Object or an Ignored Resource, at an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownServerResource {
    /// The ETag of the version FreeCal holds; none if the server gave none,
    /// FreeCal couldn't read the server's version, or the Sender deleted the
    /// Server Object keeping the UID an Ignored Resource holds
    /// ([`deleted_by_sender`]), so that it is fetched on every Incoming Sync until
    /// it reads (ADR 0015).
    pub etag: Option<String>,
    /// The UID it holds as FreeCal last read it: the one a Server Object
    /// keeps, or the one an Ignored Resource holds that a Server Object
    /// keeps; none for an Ignored Resource holding several or no Events, or
    /// not read.
    pub uid: Option<String>,
    /// Whether it is an Ignored Resource.
    pub ignored: bool,
}

/// The addresses of the Ignored Resources among `known`, a Calendar's
/// Known Server Resources by address, to fetch with `asked`, the addresses
/// of those an Incoming Sync fetches or finds removed, or an Outgoing Sync
/// reads back, for a takeover (ADR 0015): those holding a UID that a Server
/// Object among `asked` keeps, whether or not it still keeps it once fetched.
/// Which resource keeps the UID is decided inside the Snapshot Writer;
/// fetching them in the same request needs no second one, at the price of
/// fetching them when the Server Object still keeps its UID, and of failing
/// with them where the answer leaves one out.
fn ignored_to_fetch(known: &HashMap<String, KnownServerResource>, asked: &[String]) -> Vec<String> {
    let asked_set: HashSet<&str> = asked.iter().map(String::as_str).collect();
    let kept: HashSet<&str> = asked
        .iter()
        .filter_map(|href| known.get(href))
        .filter(|resource| !resource.ignored)
        .filter_map(|resource| resource.uid.as_deref())
        .collect();
    let mut hrefs: Vec<String> = known
        .iter()
        .filter(|(href, resource)| {
            resource.ignored
                && resource
                    .uid
                    .as_deref()
                    .is_some_and(|uid| kept.contains(uid))
                && !asked_set.contains(href.as_str())
        })
        .map(|(href, _)| href.clone())
        .collect();
    hrefs.sort();
    hrefs
}

/// Where the CalDAV resource at `href`, holding Events of one UID, stands in
/// the fixed order among the resources of one Incoming Sync holding that
/// UID (ADR 0019): one holding the single Event or the Recurring Event
/// before those holding only Exceptions, as `only_exceptions` says, then the
/// lowest href, by byte comparison. The lowest key comes first.
fn fixed_order(href: &str, only_exceptions: bool) -> (bool, &str) {
    (only_exceptions, href)
}

/// What a CalDAV resource holds of what FreeCal keeps, as the CalDAV
/// Incoming Sync reads it (ADR 0015). RFC 4791 §4.1 allows one UID per
/// resource, so the Sync Engine never sees several, unlike the file import.
#[derive(Debug, Clone)]
enum Holds {
    /// FreeCal can't read it.
    Unreadable,
    /// No Events, such as only tasks: an Ignored Resource.
    NoEvents,
    /// Events of several UIDs, in the order of its Events, which RFC 4791
    /// §4.1 forbids: an Ignored Resource.
    SeveralUids(Vec<String>),
    /// The UID `uid` with an Event that doesn't repeat and Exceptions,
    /// which RFC 5545 forbids: an Ignored Resource (ADR 0022).
    ExceptionsOfASingleEvent(String),
    /// The Events of one UID, never none, Exceptions as Events of their
    /// own, not yet paired with their Recurring Events.
    OneUid {
        uid: String,
        events: Vec<ImportedEvent>,
    },
}

impl Holds {
    /// What a CalDAV resource holds whose text reads as `read`.
    fn of(read: ReadFile) -> Self {
        let single = read.events.iter().any(|event| event.rule().is_none());
        let has_exceptions = !read.exceptions.is_empty();
        let events: Vec<ImportedEvent> = read.events.into_iter().chain(read.exceptions).collect();
        let mut uids: Vec<String> = Vec::new();
        for event in &events {
            if !uids.contains(&event.uid) {
                uids.push(event.uid.clone());
            }
        }
        match <[String; 1]>::try_from(uids) {
            Ok([uid]) if single && has_exceptions => Holds::ExceptionsOfASingleEvent(uid),
            Ok([uid]) => Holds::OneUid { uid, events },
            Err(uids) if uids.is_empty() => Holds::NoEvents,
            Err(uids) => Holds::SeveralUids(uids),
        }
    }

    /// Whether a Server Object keeping `uid`, an Ambiguous UID or not, still
    /// keeps it, holding this (ADR 0015): one FreeCal can't read keeps its
    /// UID, and one holding no Events, several UIDs or another stops keeping
    /// it.
    fn keeps(&self, uid: &str) -> bool {
        match self {
            Holds::Unreadable => true,
            Holds::NoEvents | Holds::SeveralUids(_) | Holds::ExceptionsOfASingleEvent(_) => false,
            Holds::OneUid { uid: holds, .. } => holds == uid,
        }
    }
}

/// (new term, code only) A CalDAV resource as fetched, with the Round-Trip
/// Losses of its text ([`roundtrip::losses`]): none where it doesn't hold the
/// Events of one UID.
pub(super) struct CheckedResource {
    object: ServerObject,
    losses: BTreeSet<String>,
}

impl CheckedResource {
    /// Checks `fetched`, before the Database Transaction that takes them in:
    /// the check takes longer than the rest of the reading, and every read
    /// and change of the user waits for the Local Store meanwhile. Floating
    /// times are read in `zone` for it, whatever their Pinned Zone, as the
    /// check compares two texts read in one zone.
    fn all(fetched: Vec<ServerObject>, zone: Tz) -> Vec<Self> {
        let pinning = PinningZones::to(zone);
        let check = |object: ServerObject| {
            let read = read_events(&object.href, object.data.as_bytes(), &pinning);
            let losses = match read.map(Holds::of) {
                Ok(Holds::OneUid { uid, events }) => roundtrip::losses(&object.data, &uid, &events),
                _ => BTreeSet::new(),
            };
            Self { object, losses }
        };
        fetched.into_iter().map(check).collect()
    }
}

/// What `resource`, a CalDAV resource of the Calendar `calendar_id`, holds, its
/// Events read as the file import reads files ([`read_events`]), those that
/// aren't Exceptions first, with floating times pinned by `pinning`. Writes to
/// the Log what the reader reports and its Round-Trip Losses
/// ([`round_trip_loss_line`]), so it is called once per fetched resource;
/// nothing of the version FreeCal holds already, by the ETag of `known`, the
/// Known Server Resource at its address, as a Full Fetch fetches it again
/// though it was read, or is what FreeCal sent; no losses again of one without
/// an ETag, where they are known of ([`losses_known`], with the UIDs `marked`);
/// and nothing of one without Events, such as one holding only tasks: it gets
/// no row in the CalDAV table ([`Holds::NoEvents`]), so FreeCal never writes it
/// and nothing of it is lost (ADR 0017).
fn read_caldav_resource(
    calendar_id: CalendarId,
    CheckedResource { object, losses }: &CheckedResource,
    known: Option<&KnownServerResource>,
    marked: &BTreeSet<String>,
    pinning: &PinningZones,
) -> Holds {
    let Ok(read) = read_events(&object.href, object.data.as_bytes(), pinning) else {
        return Holds::Unreadable;
    };
    let held = object.etag.is_some() && known.is_some_and(|known| known.etag == object.etag);
    if !held && (!read.events.is_empty() || !read.exceptions.is_empty()) {
        log_violations(&object.href, &read.violations);
        log_left_out_of_calendar_level(&object.href, &read.left_out_of_calendar_level);
    }
    if !held && !losses.is_empty() && !losses_known(object, known, marked) {
        log::warn!(
            "{}",
            round_trip_loss_line(calendar_id, &object.href, losses)
        );
    }
    Holds::of(read)
}

/// (new term, code only) Whether the Round-Trip Losses of `object`, which has
/// some, were written to the Log at an earlier fetch though it has no ETag to
/// tell its version by, so that a server without ETags doesn't repeat the line
/// at every Poll (ADR 0021, "Once per finding"): `known`, the Known Server
/// Resource at its address, is the Server Object of one of the UIDs `marked`
/// with a loss, or an Ignored Resource FreeCal has read.
fn losses_known(
    object: &ServerObject,
    known: Option<&KnownServerResource>,
    marked: &BTreeSet<String>,
) -> bool {
    let known_uid = known.and_then(|known| Some((known.ignored, known.uid.as_ref()?)));
    object.etag.is_none() && known_uid.is_some_and(|(ignored, uid)| ignored || marked.contains(uid))
}

/// (new term, code only) The most Round-Trip Losses a Log line lists.
const LOGGED_LOSSES: usize = 20;

/// (new term, code only) The Log line of the CalDAV resource at `href` in a
/// Calendar with the Round-Trip Losses `losses`, which it names without any
/// value. The address and the names are untrusted, so each is [`logged`], and
/// the line is kept short: the first [`LOGGED_LOSSES`] names and a count of the
/// others.
fn round_trip_loss_line(calendar_id: CalendarId, href: &str, losses: &BTreeSet<String>) -> String {
    format!(
        "FreeCal wouldn't write back everything that the CalDAV resource {} of Calendar {} \
         holds: {}",
        logged(href),
        calendar_id.0,
        logged_list(losses, LOGGED_LOSSES)
    )
}

/// The most UIDs a Log line of [`ignore`] lists.
const LOGGED_UIDS: usize = 5;

/// Why the Sync Engine ignored a CalDAV resource (ADR 0015).
#[derive(Debug, Clone, Copy)]
enum Ignored<'a> {
    /// It holds several UIDs, these.
    SeveralUids(&'a [String]),
    /// It holds the UID `uid` with an Event that doesn't repeat and
    /// Exceptions.
    ExceptionsOfASingleEvent { uid: &'a str },
    /// It holds the Ambiguous UID `uid`, which the CalDAV Server Object at
    /// `kept_by` keeps.
    UidKept { uid: &'a str, kept_by: &'a str },
}

/// The Log line of [`ignore`]. Addresses and UIDs are untrusted, so each
/// is [`logged`], and the line is kept short: the first [`LOGGED_UIDS`]
/// UIDs and a count of the others.
fn ignored_line(calendar_id: CalendarId, href: &str, why: Ignored) -> String {
    let reason = match why {
        Ignored::SeveralUids(uids) => format!(
            "it holds several UIDs, which RFC 4791 §4.1 forbids: {}",
            logged_list(uids, LOGGED_UIDS)
        ),
        Ignored::UidKept { uid, kept_by } => format!(
            "it holds the UID {} that the CalDAV resource {} holds, \
             which RFC 4791 §4.1 forbids",
            logged(uid),
            logged(kept_by)
        ),
        Ignored::ExceptionsOfASingleEvent { uid } => format!(
            "its UID {} has an Event that doesn't repeat and Exceptions, \
             which RFC 5545 forbids",
            logged(uid)
        ),
    };
    format!(
        "Ignored the CalDAV resource {} of Calendar {}: {reason}",
        logged(href),
        calendar_id.0
    )
}

/// (new term, code only) Keeps `object`, which the server holds now, as the
/// version of the CalDAV Server Object of a Calendar and the UID `uid`, address
/// included (ADR 0019), in `database_transaction`: an Incoming Sync's, or the
/// Sender's after the server took a write; with whether it has a Round-Trip
/// Loss, as the Event's details say: the Sender says it has none, as the server
/// then holds what FreeCal wrote, until a read-back finds another. An Ignored
/// Resource at its address is forgotten in the same Database Transaction.
fn keep_object(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    object: &ResourceVersion,
    uid: &str,
    round_trip_loss: bool,
) -> Result<()> {
    database_transaction.write_object(WRITE_PERMISSION, calendar_id, object, uid, round_trip_loss)
}

/// Records that FreeCal couldn't read what the server holds now at `href` in
/// a Calendar by forgetting its ETag, so that it is fetched on every
/// Incoming Sync until it reads (ADR 0015). A Server Object there keeps its
/// UID, the Events of the last version it could read and whether that has a
/// Round-Trip Loss; an Ignored Resource keeps its UID; a new resource becomes
/// an Ignored Resource holding no UID. Writes to the Log when it becomes
/// unreadable, not on each fetch while it stays so.
fn unreadable(snapshot_writer: &SnapshotWriter, calendar_id: CalendarId, href: &str) -> Result<()> {
    if snapshot_writer
        .database_transaction()
        .forget_etag(WRITE_PERMISSION, calendar_id, href)?
    {
        log::warn!("{}", unreadable_line(calendar_id, href));
    }
    Ok(())
}

/// The Log line of [`unreadable`]. The address is untrusted, so it is
/// [`logged`].
fn unreadable_line(calendar_id: CalendarId, href: &str) -> String {
    format!(
        "Couldn't read the CalDAV resource {} of Calendar {}: it is fetched on every \
         Incoming Sync until it reads",
        logged(href),
        calendar_id.0
    )
}

/// Removes the Server Object of a Calendar and the UID `uid` from the
/// CalDAV table, in `database_transaction`, as an Incoming Sync finds it gone
/// from the server or no longer keeping its UID, or the Sender deleted it
/// ([`deleted_by_sender`]). The Events of its UID stay: the Incoming Sync
/// compares them with what the Server Object taking over holds, or with none.
fn remove_object(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    uid: &str,
) -> Result<()> {
    database_transaction.delete_object(WRITE_PERMISSION, calendar_id, uid)
}

/// Removes the CalDAV Server Object of a Calendar and the UID `uid` from
/// the CalDAV table once the Sender deleted it on the server, and hands the UID on
/// to the Ignored Resources holding it, in `database_transaction`: their
/// ETags are forgotten, so that the next Incoming Sync fetches them, and the
/// first by the [`fixed_order`] takes over, as after a removal that Incoming
/// Sync finds itself (`keep` in [`incoming`]). Their Events come back as it
/// writes them, so they are no Unsent Changes. With none readable, the UID
/// stays without Events. Kept in the Local Store rather than fetched by
/// the Sender, a takeover survives FreeCal stopping, or the Incoming Sync
/// failing, before it happens.
fn deleted_by_sender(
    database_transaction: &DatabaseTransaction,
    calendar_id: CalendarId,
    uid: &str,
) -> Result<()> {
    remove_object(database_transaction, calendar_id, uid)?;
    database_transaction.forget_etags_holding(WRITE_PERMISSION, calendar_id, uid)
}

/// Remembers `object`, a CalDAV resource of a Calendar that an Incoming Sync
/// fetched and doesn't keep, as an Ignored Resource with its ETag, so that only
/// a Full Fetch fetches it again before it changes, and with the UID it holds
/// that a Server Object keeps, so that it is fetched again when that one stops
/// keeping it; none if it holds several or breaks a rule of its own. Writes to
/// the Log that it is ignored, and `why`: RFC 4791 §4.1 or RFC 5545 forbids it.
/// One fetched with an unchanged ETag, as for a takeover that didn't happen,
/// writes no Log line. No Server Object is at its address any more.
fn ignore(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    object: &ResourceVersion,
    why: Ignored,
) -> Result<()> {
    // One that breaks a rule of its own isn't fetched again when another
    // resource stops keeping its UID: it can't take over until it changes.
    let uid = match why {
        Ignored::SeveralUids(_) | Ignored::ExceptionsOfASingleEvent { .. } => None,
        Ignored::UidKept { uid, .. } => Some(uid),
    };
    if snapshot_writer.database_transaction().ignore_resource(
        WRITE_PERMISSION,
        calendar_id,
        object,
        uid,
    )? {
        log::warn!("{}", ignored_line(calendar_id, &object.href, why));
    }
    Ok(())
}

/// (new term, code only) Remembers `object`, a CalDAV resource of a Calendar
/// without Events, such as one holding only tasks, as an Ignored Resource, as
/// [`ignore`] does, so that a server without sync tokens isn't asked for it at
/// every Incoming Sync (ADR 0019). It breaks no rule and FreeCal loses nothing
/// of it, so there is nothing to write to the Log (ADR 0017).
fn ignore_without_events(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    object: &ResourceVersion,
) -> Result<()> {
    (snapshot_writer.database_transaction())
        .ignore_resource(WRITE_PERMISSION, calendar_id, object, None)
        .map(drop)
}

/// Forgets the Ignored Resource at `href` in a Calendar, if there is one,
/// as an Incoming Sync finds it gone from the server. Keeping a resource
/// forgets it too ([`keep_object`]).
fn forget_ignored(
    snapshot_writer: &SnapshotWriter,
    calendar_id: CalendarId,
    href: &str,
) -> Result<()> {
    snapshot_writer
        .database_transaction()
        .forget_ignored_resource(WRITE_PERMISSION, calendar_id, href)
}

#[cfg(test)]
mod tests {
    use chrono_tz::Tz;

    use super::*;
    use crate::history::SnapshotOrigin;
    use crate::history::{self, SnapshotRead, write_snapshot};
    use crate::logged::LOGGED_LENGTH;
    use crate::store::Store;

    /// RFC 4791 §4.1: a CalDAV resource holds the components of one UID, so
    /// one holding several holds nothing FreeCal keeps, unlike a file to
    /// import.
    #[test]
    fn a_caldav_resource_holds_one_uid_or_nothing() {
        let holds = |body: &str| {
            let object = ServerObject {
                href: "/one.ics".to_owned(),
                etag: None,
                data: format!("BEGIN:VCALENDAR\r\n{body}END:VCALENDAR\r\n"),
            };
            let [resource] = &CheckedResource::all(vec![object], Tz::UTC)[..] else {
                unreachable!("one resource")
            };
            let pinning = PinningZones::to(Tz::UTC);
            read_caldav_resource(CalendarId(7), resource, None, &BTreeSet::new(), &pinning)
        };
        let event = |uid: &str, extra: &str| {
            format!(
                "BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTART:20261005T070000Z\r\n{extra}END:VEVENT\r\n"
            )
        };
        let weekly = event("weekly", "RRULE:FREQ=WEEKLY\r\n");
        let moved = event("weekly", "RECURRENCE-ID:20261012T070000Z\r\n");

        let Holds::OneUid { uid, events } = holds(&format!("{moved}{weekly}")) else {
            panic!("one UID");
        };
        assert_eq!(uid, "weekly");
        assert_eq!(events.len(), 2);
        assert!(
            events[0].recurrence_id.is_none(),
            "the Recurring Event first"
        );
        assert!(matches!(
            holds(&format!("{moved}{}{weekly}", event("other", ""))),
            Holds::SeveralUids(uids) if uids == ["other", "weekly"]
        ));
        assert!(matches!(
            holds("BEGIN:VTODO\r\nUID:task\r\nEND:VTODO\r\n"),
            Holds::NoEvents
        ));
        assert!(matches!(
            holds("BEGIN:VEVENT\r\nUID:no-start\r\nEND:VEVENT\r\n"),
            Holds::Unreadable
        ));
    }

    /// Not visible through the core interface, so not a seam test.
    #[test]
    fn deleting_its_calendar_deletes_an_ignored_resource() {
        let directory = tempfile::TempDir::new().unwrap();
        let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
        let calendar_id = store.writable_server_calendar();
        let object = ResourceVersion {
            href: "/two.ics".to_owned(),
            etag: Some("1".to_owned()),
        };
        let uids = ["a".to_owned(), "b".to_owned()];
        write_snapshot(
            &store,
            SnapshotOrigin::IncomingSync,
            0,
            SnapshotRead::NothingReadBefore,
            |snapshot_writer| {
                ignore(
                    snapshot_writer,
                    calendar_id,
                    &object,
                    Ignored::SeveralUids(&uids),
                )
            },
        )
        .unwrap();
        assert_eq!(store.known_server_resources(calendar_id).unwrap().len(), 1);

        history::delete_calendar(&store, calendar_id).unwrap();

        assert!(
            store
                .known_server_resources(calendar_id)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_log_line_of_a_caldav_resource_holding_several_uids_escapes_and_cuts_what_the_server_gave()
     {
        let long = "x".repeat(LOGGED_LENGTH + 1);
        let uids: Vec<String> = ["a\nforged line", long.as_str(), "c", "d", "e", "f", "g"]
            .map(str::to_owned)
            .into();

        let line = ignored_line(CalendarId(7), "/two\r\n.ics", Ignored::SeveralUids(&uids));

        assert_eq!(
            line,
            format!(
                "Ignored the CalDAV resource \"/two\\r\\n.ics\" of Calendar 7: it holds several \
                 UIDs, which RFC 4791 §4.1 forbids: \"a\\nforged line\", \"{}\", \"c\", \"d\", \
                 \"e\" and 2 more",
                "x".repeat(LOGGED_LENGTH)
            )
        );
        assert!(!line.contains('\n') && !line.contains('\r'));
    }

    #[test]
    fn the_log_line_of_round_trip_losses_escapes_and_cuts_what_the_server_gave() {
        let losses: BTreeSet<String> = (0..LOGGED_LOSSES + 2)
            .map(|n| format!("VEVENT.X-{n:02}\n"))
            .collect();

        let line = round_trip_loss_line(CalendarId(7), "/lossy\r\n.ics", &losses);

        let start = "FreeCal wouldn't write back everything that the CalDAV resource \
                     \"/lossy\\r\\n.ics\" of Calendar 7 holds: \"VEVENT.X-00\\n\", ";
        assert!(line.starts_with(start), "{line}");
        assert!(line.ends_with("\"VEVENT.X-19\\n\" and 2 more"), "{line}");
        assert!(!line.contains('\n') && !line.contains('\r'));
    }

    #[test]
    fn the_log_line_of_an_unreadable_caldav_resource_escapes_its_address() {
        let line = unreadable_line(CalendarId(7), "/late\r\n.ics");

        assert_eq!(
            line,
            "Couldn't read the CalDAV resource \"/late\\r\\n.ics\" of Calendar 7: it is \
             fetched on every Incoming Sync until it reads"
        );
        assert!(!line.contains('\n') && !line.contains('\r'));
    }

    #[test]
    fn the_log_line_of_a_caldav_resource_cuts_its_address() {
        let long = format!("/{}", "x".repeat(LOGGED_LENGTH));

        let line = unreadable_line(CalendarId(7), &long);

        assert!(line.contains(&format!("\"/{}\"", "x".repeat(LOGGED_LENGTH - 1))));
        assert!(!line.contains(&long));
    }

    #[test]
    fn the_log_line_of_a_caldav_resource_with_exceptions_of_a_single_event_escapes() {
        let line = ignored_line(
            CalendarId(7),
            "/once\n.ics",
            Ignored::ExceptionsOfASingleEvent { uid: "on\nce" },
        );

        assert_eq!(
            line,
            "Ignored the CalDAV resource \"/once\\n.ics\" of Calendar 7: its UID \"on\\nce\" \
             has an Event that doesn't repeat and Exceptions, which RFC 5545 forbids"
        );
    }

    #[test]
    fn the_log_line_of_a_caldav_resource_holding_a_uid_kept_by_another_escapes_and_cuts() {
        let long = format!("a\n{}", "x".repeat(LOGGED_LENGTH));

        let line = ignored_line(
            CalendarId(7),
            "/copy\n.ics",
            Ignored::UidKept {
                uid: &long,
                kept_by: "/kept\n.ics",
            },
        );

        assert_eq!(
            line,
            format!(
                "Ignored the CalDAV resource \"/copy\\n.ics\" of Calendar 7: it holds the UID \
                 \"a\\n{}\" that the CalDAV resource \"/kept\\n.ics\" holds, which RFC 4791 \
                 §4.1 forbids",
                "x".repeat(LOGGED_LENGTH - 2)
            )
        );
        assert!(!line.contains('\n'));
    }
}
