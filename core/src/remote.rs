//! The Provider interface (spec: "Provider interface"): what the Sync
//! Engine asks of a server Account's server, whatever its Provider. CalDAV
//! is the first; Google, Microsoft Graph and ICS feeds implement it too, and
//! the Sync Engine doesn't change for them. It is internal and not a test
//! seam: tests run against real servers, or fakes of them.

use std::collections::HashMap;

use chrono_tz::Tz;

use crate::{AvailableCalendar, CalDavLogin, Provider, Result, ServerLogin, caldav};

/// The Known Server Resources of a Calendar as the Provider interface takes
/// them: each one's address as the server gave it, with the ETag of the
/// version FreeCal holds; none if the server gave none or FreeCal couldn't
/// read the server's version, so that it is fetched on every Incoming Sync
/// (ADR 0015).
pub(crate) type KnownVersions = HashMap<String, Option<String>>;

/// A Server Object (ADR 0015) as fetched: what a server stores as one piece
/// and FreeCal writes back, one CalDAV resource at its href. FreeCal reads
/// its Events from it and keeps nothing of its text. A read-only feed has no
/// Server Objects, because FreeCal never writes to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServerObject {
    /// The object's address on the server, as the server gave it.
    pub href: String,
    /// The object's ETag, which names its version; none if the server gave
    /// none.
    pub etag: Option<String>,
    /// The object as received, such as a CalDAV iCalendar object.
    pub data: String,
}

/// (new term, code only) What a server holds at the addresses it was asked for
/// ([`Remote::fetch`]).
#[derive(Debug, Clone)]
pub(crate) struct Fetched {
    /// The Server Objects, each with the address as it was asked for.
    pub objects: Vec<ServerObject>,
    /// The addresses, as they were asked for, where the server says it holds
    /// nothing.
    pub gone: Vec<String>,
    /// The zone floating times are pinned to (ADR 0007).
    pub zone: Tz,
}

/// What changed in a Calendar on its server.
#[derive(Debug, Clone)]
pub(crate) struct Changes {
    /// Each Server Object fetched, as received: those new or changed, and
    /// the Known Server Resources asked for with them.
    pub changed: Vec<ServerObject>,
    /// The addresses of the Known Server Resources that are gone, as
    /// FreeCal holds them.
    pub removed: Vec<String>,
    /// What its server gave to ask for the changes after these, such as a
    /// CalDAV sync token (RFC 6578); none if it gives none, so that the next
    /// Incoming Sync compares the ETags of all the Calendar holds.
    pub sync_token: Option<String>,
    /// The zone floating times are pinned to (ADR 0007), for those of the
    /// objects FreeCal holds already as well.
    pub zone: Tz,
}

/// Given the addresses of the Known Server Resources an Incoming Sync is
/// about to fetch or report removed, the addresses of other Known Server
/// Resources to fetch with them, in the same request.
pub(crate) type FetchToo<'a> = &'a dyn Fn(&[String]) -> Vec<String>;

/// (new term, code only) Asked before each page of a fetch: an error ends the
/// fetch with it, as once its Calendar is removed.
pub(crate) type StillWanted<'a> = &'a dyn Fn() -> Result<()>;

/// The condition a write of a Server Object holds on, so that it never
/// writes over a version FreeCal hasn't read (ADR 0015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Precondition<'a> {
    /// Nothing is at its address yet: a create (`If-None-Match: *`).
    Absent,
    /// The server holds the version with this ETag, the one the CalDAV table
    /// holds (`If-Match`).
    Matches(&'a str),
}

/// How a conditional write of a Server Object went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WriteOutcome<T> {
    /// The server took it.
    Done(T),
    /// Its precondition failed: the server's version changed since FreeCal
    /// read it, or it is gone. Finding that change is an Incoming Sync's.
    ServerChanged,
}

impl<T> WriteOutcome<T> {
    /// What it was done with, made by `done`.
    pub(crate) fn map<U>(self, done: impl FnOnce(T) -> U) -> WriteOutcome<U> {
        match self {
            WriteOutcome::Done(value) => WriteOutcome::Done(done(value)),
            WriteOutcome::ServerChanged => WriteOutcome::ServerChanged,
        }
    }
}

/// A Server Object the server took from a `PUT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Put {
    /// Its address as the server lists it.
    pub href: String,
    /// The ETag of what the server stored, if it gave one that names the
    /// text sent: none when it gave none, or a weak one, as when it changed
    /// the text (RFC 4791 §5.3.4).
    pub etag: Option<String>,
}

/// A server Account's server, logged in.
pub(crate) trait Remote {
    /// The Account's Provider, which [`connect`] logged in to; never the
    /// Local Provider, which has no server.
    fn provider(&self) -> Provider;

    /// The Calendars the Account has on its server that take Events.
    fn discover(&self) -> Result<Vec<AvailableCalendar>>;

    /// Whether the server doesn't let the user change the Events of the
    /// Calendar at `url`, as it says now.
    fn server_read_only(&self, url: &str) -> Result<bool>;

    /// What changed in the Calendar at `url` since `token`, compared with
    /// `known_server_resources`, its Known Server Resources by address with
    /// their versions. With a token the server refuses, as after a reset, or
    /// where FreeCal holds no resource with an ETag, as in a First Sync or on a
    /// server that gives none, it is a Full Fetch (ADR 0019): every resource of
    /// the Calendar is fetched. Otherwise, also without a token, a resource
    /// whose ETag FreeCal holds already isn't fetched again; one FreeCal holds
    /// without an ETag is fetched on every Incoming Sync, listed as changed or
    /// not. A Known Server Resource that is gone is among the removed. Those
    /// that `fetch_too` asks for are fetched with the rest, changed or not.
    /// One asked for that the server neither gives nor says is gone fails it all
    /// ([`crate::CoreError::ResourceLeftOut`]), so that the old token stays.
    /// `still_wanted` can end it between two pages. Floating times are pinned to
    /// the zone in [`Changes`] (ADR 0007): the Calendar's own time zone if the
    /// server gives one, otherwise `display`. The new token is as of before
    /// anything was fetched, so that a change made meanwhile comes with the next
    /// Incoming Sync.
    fn changes(
        &self,
        url: &str,
        token: Option<&str>,
        known_server_resources: &KnownVersions,
        display: Tz,
        fetch_too: FetchToo,
        still_wanted: StillWanted,
    ) -> Result<Changes>;

    /// Fetches the Server Objects at `hrefs` in the Calendar at `calendar`,
    /// addresses as the server gave them. Their floating times are pinned to
    /// the Calendar's zone, otherwise to `display`. One the server neither gives
    /// nor says is gone fails it all, as in [`Remote::changes`].
    fn fetch(&self, calendar: &str, hrefs: &[String], display: Tz) -> Result<Fetched>;

    /// Writes `data` as the Server Object at `href` in the Calendar at
    /// `calendar`, an address as the server gave it, or a name for a new
    /// one, if `precondition` holds.
    fn put(
        &self,
        calendar: &str,
        href: &str,
        data: &str,
        precondition: Precondition,
    ) -> Result<WriteOutcome<Put>>;

    /// Deletes the Server Object at `href` in the Calendar at `calendar`,
    /// an address as the server gave it, if the server holds the version
    /// with the ETag `etag`.
    fn delete(&self, calendar: &str, href: &str, etag: &str) -> Result<WriteOutcome<()>>;
}

impl Remote for caldav::Client {
    fn provider(&self) -> Provider {
        Provider::CalDav
    }

    fn discover(&self) -> Result<Vec<AvailableCalendar>> {
        caldav::Client::discover(self).map(|discovered| discovered.calendars)
    }

    fn server_read_only(&self, url: &str) -> Result<bool> {
        caldav::Client::server_read_only(self, url)
    }

    fn changes(
        &self,
        url: &str,
        token: Option<&str>,
        known_server_resources: &KnownVersions,
        display: Tz,
        fetch_too: FetchToo,
        still_wanted: StillWanted,
    ) -> Result<Changes> {
        caldav::Client::changes(
            self,
            url,
            token,
            known_server_resources,
            display,
            fetch_too,
            still_wanted,
        )
    }

    fn fetch(&self, calendar: &str, hrefs: &[String], display: Tz) -> Result<Fetched> {
        caldav::Client::fetch(self, calendar, hrefs, display)
    }

    fn put(
        &self,
        calendar: &str,
        href: &str,
        data: &str,
        precondition: Precondition,
    ) -> Result<WriteOutcome<Put>> {
        caldav::Client::put(self, calendar, href, data, precondition)
    }

    fn delete(&self, calendar: &str, href: &str, etag: &str) -> Result<WriteOutcome<()>> {
        caldav::Client::delete(self, calendar, href, etag)
    }
}

/// Logs in to the server of an Account of `provider` with `password`; none
/// for the Local Provider, which has no server.
pub(crate) fn connect(
    provider: Provider,
    server: ServerLogin,
    password: String,
) -> Result<Option<Box<dyn Remote>>> {
    match provider {
        Provider::Local => Ok(None),
        Provider::CalDav => Ok(Some(Box::new(caldav::Client::new(&CalDavLogin {
            url: server.url,
            username: server.username,
            password,
        })?))),
    }
}
