//! The CalDAV client: WebDAV requests (RFC 4918) to a CalDAV server
//! (RFC 4791). Request bodies are written with an XML writer and answers
//! read with a namespace-aware XML reader, never built or searched as
//! strings. Everything a server sends is untrusted.

use std::collections::{HashMap, HashSet};

use chrono_tz::Tz;
use percent_encoding::percent_decode_str;
use quick_xml::events::{BytesStart, BytesText, Event as XmlEvent};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::{NsReader, Writer};
use url::Url;

use crate::remote::{
    Changes, FetchToo, Fetched, KnownVersions, Precondition, Put, ServerObject, StillWanted,
    WriteOutcome,
};
use crate::{AvailableCalendar, CalDavLogin, Colour, CoreError, Result};
use authorized_agent::{AuthorizedAgent, check_address, has_login};

const DAV: &str = "DAV:";
const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
/// Apple's namespace, in which servers keep a Calendar's colour.
const APPLE_ICAL: &str = "http://apple.com/ns/ical/";

/// How deep a `PROPFIND` reaches: the resource alone, or with its members.
#[derive(Debug, Clone, Copy)]
enum Depth {
    Zero,
    One,
}

impl Depth {
    fn header(self) -> &'static str {
        match self {
            Depth::Zero => "0",
            Depth::One => "1",
        }
    }
}

/// (new term, code only) The most resources one `calendar-multiget` asks for.
pub const FETCH_PAGE: usize = 50;

/// How many redirects within the server one request follows.
const MAX_REDIRECTS: usize = 5;

/// The longest server text passed on in an error, in characters.
const MAX_MESSAGE: usize = 200;

/// A WebDAV property: its namespace and name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Property {
    namespace: &'static str,
    name: &'static str,
}

/// The URL of the principal of the user who is logged in (RFC 5397).
const CURRENT_USER_PRINCIPAL: Property = Property {
    namespace: DAV,
    name: "current-user-principal",
};

/// Where the user's Calendars live (RFC 4791).
const CALENDAR_HOME_SET: Property = Property {
    namespace: CALDAV,
    name: "calendar-home-set",
};

/// The addresses that name the user as an attendee (RFC 6638 §2.4.1).
const CALENDAR_USER_ADDRESS_SET: Property = Property {
    namespace: CALDAV,
    name: "calendar-user-address-set",
};

const RESOURCETYPE: Property = Property {
    namespace: DAV,
    name: "resourcetype",
};

const DISPLAYNAME: Property = Property {
    namespace: DAV,
    name: "displayname",
};

/// The kinds of entry a Calendar takes, such as Events or tasks.
const SUPPORTED_CALENDAR_COMPONENT_SET: Property = Property {
    namespace: CALDAV,
    name: "supported-calendar-component-set",
};

const CALENDAR_COLOR: Property = Property {
    namespace: APPLE_ICAL,
    name: "calendar-color",
};

/// A Calendar's own time zone, for its floating times (RFC 4791).
const CALENDAR_TIMEZONE: Property = Property {
    namespace: CALDAV,
    name: "calendar-timezone",
};

/// What the user who is logged in may do with a resource (RFC 3744).
const CURRENT_USER_PRIVILEGE_SET: Property = Property {
    namespace: DAV,
    name: "current-user-privilege-set",
};

/// The ETag of a member, which names its version.
const GETETAG: Property = Property {
    namespace: DAV,
    name: "getetag",
};

/// A collection's sync token (RFC 6578), which names its state.
const SYNC_TOKEN: Property = Property {
    namespace: DAV,
    name: "sync-token",
};

/// An Event's iCalendar object, as the server holds it (RFC 4791).
const CALENDAR_DATA: Property = Property {
    namespace: CALDAV,
    name: "calendar-data",
};

/// What [`Client::discover`] finds on the server.
pub(crate) struct Discovered {
    /// The Calendars that take Events, by name.
    pub calendars: Vec<AvailableCalendar>,
    /// The principal's `calendar-user-address-set`, as the server gave it.
    pub user_addresses: Vec<String>,
}

/// Keeps the username and password where only [`AuthorizedAgent::run`] can
/// read them, so that the compiler holds that no request with them is sent
/// past [`check_address`].
mod authorized_agent {
    use std::time::Duration;

    use base64::Engine;
    use url::Url;

    use crate::{CalDavLogin, CoreError, Result};

    /// Sends requests with one Account's username and password, to
    /// addresses [`check_address`] takes.
    pub(super) struct AuthorizedAgent {
        agent: ureq::Agent,
        authorization: String,
    }

    impl AuthorizedAgent {
        pub(super) fn new(login: &CalDavLogin) -> Self {
            let credentials = format!("{}:{}", login.username, login.password);
            let agent = ureq::Agent::config_builder()
                // Answers with an error status are read, not failed.
                .http_status_as_error(false)
                // WebDAV's methods, such as PROPFIND, aren't HTTP's own.
                .allow_non_standard_methods(true)
                // `Client::send` follows a redirect itself, once it has checked
                // where it leads.
                .max_redirects(0)
                // A new connection for each request: ureq would reuse one that
                // an HTTP/1.0 server, such as Radicale on its own, closes after
                // answering.
                .max_idle_connections(0)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_global(Some(Duration::from_secs(60)))
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .provider(ureq::tls::TlsProvider::NativeTls)
                        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                        .build(),
                )
                .build();
            let agent = super::not_connected::agent(agent);
            Self {
                agent,
                authorization: format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(credentials)
                ),
            }
        }

        /// Sends `request` with `body` to `url`, with the username and
        /// password. Follows no redirect. A request that can't be written,
        /// as with a line break in the ETag the server gave, is the server
        /// answering not as a CalDAV server.
        pub(super) fn run(
            &self,
            url: &Url,
            request: ureq::http::request::Builder,
            body: Vec<u8>,
        ) -> Result<ureq::http::Response<ureq::Body>> {
            check_address(url)?;
            let request = request
                .uri(url.as_str())
                .header("Authorization", &self.authorization)
                .body(body)
                .map_err(|_| CoreError::NotCalDavServer)?;
            let sent = if url.scheme() == "http" {
                // To this computer itself, so not through the proxy that the
                // environment may name: it could be another computer, and
                // would read the password.
                let direct = self.agent.configure_request(request).proxy(None).build();
                self.agent.run(direct)
            } else {
                self.agent.run(request)
            };
            sent.map_err(super::transport_error)
        }

        /// As if the environment named the proxy at `proxy`.
        #[cfg(test)]
        pub(super) fn use_proxy(&mut self, proxy: &str) {
            let agent = ureq::Agent::config_builder()
                .allow_non_standard_methods(true)
                .timeout_global(Some(Duration::from_secs(5)))
                .proxy(Some(ureq::Proxy::new(proxy).unwrap()))
                .build();
            self.agent = super::not_connected::agent(agent);
        }
    }

    /// Refuses an address FreeCal never sends the username and password to:
    /// one with a login inside it, or one that isn't `https://`, where anyone on
    /// the way could read them. The one exception is `http://` to this computer
    /// itself. The errors don't hold the address, as it may hold a password.
    pub(super) fn check_address(url: &Url) -> Result<()> {
        if has_login(url) {
            return Err(CoreError::ServerUrlWithLogin);
        }
        match url.scheme() {
            "https" if url.has_host() => Ok(()),
            "http" if on_this_computer(url) => Ok(()),
            _ => Err(CoreError::InvalidServerUrl),
        }
    }

    /// Whether `url` has a username or a password inside it.
    pub(super) fn has_login(url: &Url) -> bool {
        !url.username().is_empty() || url.password().is_some()
    }

    /// Whether the host of `url`, as parsed, is this computer itself:
    /// `localhost`, `127.0.0.1` or `::1`.
    fn on_this_computer(url: &Url) -> bool {
        match url.host() {
            Some(url::Host::Domain(domain)) => domain == "localhost",
            Some(url::Host::Ipv4(address)) => address == std::net::Ipv4Addr::LOCALHOST,
            Some(url::Host::Ipv6(address)) => address == std::net::Ipv6Addr::LOCALHOST,
            None => false,
        }
    }
}

/// A connection to one CalDAV server, logged in as one user.
pub(crate) struct Client {
    agent: AuthorizedAgent,
    url: Url,
}

impl Client {
    pub fn new(login: &CalDavLogin) -> Result<Self> {
        let url = Url::parse(login.url.trim()).map_err(|_| CoreError::InvalidServerUrl)?;
        check_address(&url)?;
        // Basic authentication splits at the first colon, so a username
        // with one would log in as someone else, or no one.
        if login.username.contains(':') {
            return Err(CoreError::WrongCredentials);
        }
        Ok(Self {
            agent: AuthorizedAgent::new(login),
            url,
        })
    }

    /// The server's URL, as given.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// The Calendars the user has on the server that take Events, by name,
    /// with the addresses the server gives for the user. Finding them
    /// checks the username and password first.
    pub fn discover(&self) -> Result<Discovered> {
        let principal = self.current_user_principal()?;
        let (answer, principal) = self.propfind(
            &principal,
            Depth::Zero,
            &[CALENDAR_HOME_SET, CALENDAR_USER_ADDRESS_SET],
        )?;
        // As given: they are compared with attendees, which name the user
        // as a client wrote them, not resolved against the server.
        let user_addresses = answer
            .property(CALENDAR_USER_ADDRESS_SET)
            .map(|set| {
                set.children(DAV, "href")
                    .map(|href| href.text.clone())
                    .collect()
            })
            .unwrap_or_default();
        // A home FreeCal won't follow would hide its Calendars.
        let homes: Vec<Url> = match answer.property(CALENDAR_HOME_SET) {
            Some(set) => set
                .children(DAV, "href")
                .map(|href| follow_href(&principal, &href.text))
                .collect::<Option<_>>()
                .ok_or(CoreError::NotCalDavServer)?,
            None => Vec::new(),
        };
        if homes.is_empty() {
            return Err(CoreError::NotCalDavServer);
        }
        let mut calendars = Vec::new();
        for home in homes {
            let (answer, home) = self.propfind(
                &home,
                Depth::One,
                &[
                    RESOURCETYPE,
                    DISPLAYNAME,
                    CALENDAR_COLOR,
                    SUPPORTED_CALENDAR_COMPONENT_SET,
                    CURRENT_USER_PRIVILEGE_SET,
                ],
            )?;
            for response in answer.children(DAV, "response") {
                calendars.extend(available_calendar(&home, response)?);
            }
        }
        calendars
            .sort_by(|a, b| (a.name.to_lowercase(), &a.url).cmp(&(b.name.to_lowercase(), &b.url)));
        // Home sets may overlap.
        calendars.dedup_by(|a, b| a.url == b.url);
        Ok(Discovered {
            calendars,
            user_addresses,
        })
    }

    /// Whether the server doesn't let the user change the Events of the
    /// Calendar at `calendar`, by its `current-user-privilege-set`.
    pub fn server_read_only(&self, calendar: &str) -> Result<bool> {
        let (answer, _) = self.propfind(
            &stored_url(&self.url, calendar)?,
            Depth::Zero,
            &[CURRENT_USER_PRIVILEGE_SET],
        )?;
        Ok(server_read_only(
            answer.property(CURRENT_USER_PRIVILEGE_SET),
        ))
    }

    /// What changed in the Calendar at `calendar` since `token`, asked with
    /// `sync-collection` (RFC 6578). Objects whose ETag FreeCal holds, by
    /// `known_server_resources`, the Known Server Resources by their address as
    /// the server gave it, are left out; the others, and every Known Server
    /// Resource without a stored ETag, listed or not, are fetched with
    /// `calendar-multiget` (RFC 4791), together with those `fetch_too` asks
    /// for, as long as `still_wanted`. Without a token, as on a server that
    /// gives none, the whole Calendar is listed instead and its ETags compared
    /// the same way, and a Known Server Resource not listed is gone. With none
    /// known, as in a First Sync, that fetches every member, so it is a Full
    /// Fetch. So is a sync whose token the server refuses, or where no Known
    /// Server Resource has an ETag: every member listed is fetched, whatever
    /// its ETag. One the server then says it doesn't hold is gone too; one it
    /// says nothing of fails it all ([`Client::multiget`]).
    pub fn changes(
        &self,
        calendar: &str,
        token: Option<&str>,
        known_server_resources: &KnownVersions,
        display: Tz,
        fetch_too: FetchToo,
        still_wanted: StillWanted,
    ) -> Result<Changes> {
        let calendar = stored_url(&self.url, calendar)?;
        let without_etags = !known_server_resources.is_empty()
            && known_server_resources.values().all(Option::is_none);
        let since = match token.filter(|_| !without_etags) {
            // A server that refuses the token, as when it expired, or the
            // report, gets a Full Fetch instead; one that can't answer now
            // isn't asked for more.
            Some(token) => match self.sync_collection(&calendar, token) {
                Err(CoreError::ServerRefused { status, .. }) if !only_for_now(status) => None,
                listed => Some(listed?),
            },
            None => None,
        };
        let (listing, removed) = match since {
            Some((listing, removed)) => (listing, Some(removed)),
            None => (self.listing(&calendar, display)?, None),
        };
        // The server refused the token, or gives no ETags. Without a token the
        // ETags are compared.
        let full_fetch = token.is_some() && removed.is_none();
        // An href the server gave once that isn't a member's now, as
        // [`Client::put`] won't write to it either.
        let path =
            |href: &str| member_url(&listing.calendar, href).map(|url| url.path().to_owned());
        // What FreeCal holds, by the path `member` gives each object.
        let held: HashMap<String, (&String, &Option<String>)> = known_server_resources
            .iter()
            .map(|(href, etag)| Ok((path(href)?, (href, etag))))
            .collect::<Result<_>>()?;
        // The paths of the Known Server Resources that are gone: one the
        // server lists as removed that FreeCal doesn't hold is no news.
        let removed_paths: HashSet<String> = match removed {
            Some(removed) => removed
                .into_iter()
                .filter(|path| held.contains_key(path))
                .collect(),
            // In a whole listing, an object it doesn't list is gone.
            None => {
                let listed: HashSet<&String> =
                    listing.members.iter().map(|(path, _)| path).collect();
                held.keys()
                    .filter(|path| !listed.contains(path))
                    .cloned()
                    .collect()
            }
        };
        let mut removed: Vec<String> = removed_paths
            .iter()
            .map(|path| held[path].0.clone())
            .collect();
        removed.sort();
        let mut fetch: Vec<String> = listing
            .members
            .into_iter()
            .filter(|(path, etag)| {
                full_fetch || etag.is_none() || held.get(path).is_none_or(|(_, held)| *held != etag)
            })
            .map(|(path, _)| path)
            .collect();
        let mut fetching: HashSet<String> = fetch.iter().cloned().collect();
        // Adds a path not fetched yet nor removed.
        let mut add = |fetch: &mut Vec<String>, path: String| {
            if !removed_paths.contains(&path) && fetching.insert(path.clone()) {
                fetch.push(path);
            }
        };
        // Without a stored ETag, it is fetched whether listed or not, as a
        // sync token lists only what changed since.
        let mut without_etag: Vec<&String> = held
            .iter()
            .filter(|(_, (_, etag))| etag.is_none())
            .map(|(path, _)| path)
            .collect();
        without_etag.sort();
        for path in without_etag {
            add(&mut fetch, path.clone());
        }
        // A path to fetch that FreeCal doesn't hold is new to it.
        let asked: Vec<String> = fetch
            .iter()
            .filter_map(|path| held.get(path).map(|(href, _)| (*href).clone()))
            .chain(removed.iter().cloned())
            .collect();
        for href in fetch_too(&asked) {
            add(&mut fetch, path(&href)?);
        }
        // A removed Server Object's Events may go to another holding its
        // UID, read from what FreeCal holds of it.
        let zone = match listing.zone {
            _ if fetch.is_empty() && removed.is_empty() => display,
            Some(zone) => zone,
            None => self.zone_of(&listing.calendar, display)?.0,
        };
        let (changed, gone) = self.multiget_all(&listing.calendar, &fetch, still_wanted)?;
        // The server may not say again that one is gone, as when it came and
        // went since `token`.
        for gone in gone {
            removed.extend(held.get(&path(&gone)?).map(|(href, _)| (*href).clone()));
        }
        Ok(Changes {
            changed,
            removed,
            sync_token: listing.token,
            zone,
        })
    }

    /// What the Calendar at `calendar` holds at `hrefs`, addresses as the server
    /// gave them, with its `calendar-timezone`, otherwise `display`. An address
    /// the server says nothing of fails it all ([`Client::multiget`]).
    pub fn fetch(&self, calendar: &str, hrefs: &[String], display: Tz) -> Result<Fetched> {
        let calendar = stored_url(&self.url, calendar)?;
        let (zone, calendar) = self.zone_of(&calendar, display)?;
        let (objects, gone) = self.multiget_all(&calendar, hrefs, &|| Ok(()))?;
        let asked: HashSet<&String> = hrefs.iter().collect();
        if (objects.iter().map(|object| &object.href))
            .chain(&gone)
            .any(|href| !asked.contains(href))
        {
            return Err(CoreError::NotCalDavServer);
        }
        Ok(Fetched {
            objects,
            gone,
            zone,
        })
    }

    /// (new term, code only) The zone of the Calendar at `calendar`, as
    /// [`calendar_zone`] reads it, with the address that answered.
    fn zone_of(&self, calendar: &Url, display: Tz) -> Result<(Tz, Url)> {
        let (answer, calendar) = self.propfind(calendar, Depth::Zero, &[CALENDAR_TIMEZONE])?;
        Ok((calendar_zone(&answer, display)?, calendar))
    }

    /// (new term, code only) [`Client::multiget`] of any number of `hrefs`,
    /// asked for [`FETCH_PAGE`] at a time, each page only if `still_wanted`.
    fn multiget_all(
        &self,
        calendar: &Url,
        hrefs: &[String],
        still_wanted: StillWanted,
    ) -> Result<(Vec<ServerObject>, Vec<String>)> {
        let (mut objects, mut gone) = (Vec::new(), Vec::new());
        for hrefs in hrefs.chunks(FETCH_PAGE) {
            still_wanted()?;
            let (held, missing) = self.multiget(calendar, hrefs)?;
            objects.extend(held);
            gone.extend(missing);
        }
        Ok((objects, gone))
    }

    /// Writes `data` as the object at `href` in the Calendar at `calendar`
    /// with a conditional `PUT` (RFC 4791 §5.3.2): an address as the server
    /// gave it, or a name relative to the Calendar for a new object.
    /// Returns its path and its ETag if the answer gives a strong one.
    pub fn put(
        &self,
        calendar: &str,
        href: &str,
        data: &str,
        precondition: Precondition,
    ) -> Result<WriteOutcome<Put>> {
        let url = self.object_url(calendar, href)?;
        let (name, value) = match precondition {
            Precondition::Absent => ("If-None-Match", "*"),
            Precondition::Matches(etag) => ("If-Match", etag),
        };
        let request = ureq::http::Request::builder()
            .method(ureq::http::Method::PUT)
            .header("Content-Type", "text/calendar; charset=utf-8")
            .header(name, value);
        let written = self.write(&url, request, data.as_bytes().to_vec())?;
        Ok(written.map(|response| Put {
            href: url.path().to_owned(),
            etag: response
                .headers()
                .get("ETag")
                .and_then(|value| value.to_str().ok())
                .and_then(strong_etag),
        }))
    }

    /// Deletes the object at `href` in the Calendar at `calendar`, an
    /// address as the server gave it, if the server holds the version with
    /// the ETag `etag`.
    pub fn delete(&self, calendar: &str, href: &str, etag: &str) -> Result<WriteOutcome<()>> {
        let url = self.object_url(calendar, href)?;
        let request = ureq::http::Request::builder()
            .method(ureq::http::Method::DELETE)
            .header("If-Match", etag);
        Ok(self.write(&url, request, Vec::new())?.map(drop))
    }

    /// The URL of the object at `href` in the Calendar at `calendar`, as
    /// [`Client::put`] takes them. An href the server gave that FreeCal
    /// won't follow is the server answering not as a CalDAV server.
    fn object_url(&self, calendar: &str, href: &str) -> Result<Url> {
        let mut calendar = stored_url(&self.url, calendar)?;
        // A collection's members are below it, whether or not its address
        // was given with the closing slash.
        if !calendar.path().ends_with('/') {
            calendar.set_path(&format!("{}/", calendar.path()));
        }
        member_url(&calendar, href)
    }

    /// Sends a conditional write, `request` with `body`, to `url`, following
    /// no redirect: a failed precondition, or an object gone, is
    /// [`WriteOutcome::ServerChanged`], and a refusal for want of
    /// privileges [`CoreError::WritesRefused`] ([`write_refusal`]).
    fn write(
        &self,
        url: &Url,
        request: ureq::http::request::Builder,
        body: Vec<u8>,
    ) -> Result<WriteOutcome<ureq::http::Response<ureq::Body>>> {
        let response = self.agent.run(url, request, body)?;
        match response.status().as_u16() {
            200..=299 => Ok(WriteOutcome::Done(response)),
            404 | 412 => Ok(WriteOutcome::ServerChanged),
            403 => Err(write_refusal(
                &response.into_body().read_to_string().unwrap_or_default(),
            )),
            _ => Err(refusal(response)),
        }
    }

    /// Lists the whole Calendar at `calendar`: its members with their
    /// ETags, its sync token and its time zone, `display` if it has none.
    /// Fails on an answer that isn't the whole listing ([`check_whole`]).
    fn listing(&self, calendar: &Url, display: Tz) -> Result<Listing> {
        let (answer, calendar) = self.propfind(
            calendar,
            Depth::One,
            &[RESOURCETYPE, GETETAG, CALENDAR_TIMEZONE, SYNC_TOKEN],
        )?;
        check_whole(&answer)?;
        let members = answer
            .children(DAV, "response")
            .filter_map(|response| {
                member(&calendar, response)
                    .map(|path| path.map(|path| (path, etag(response))))
                    .transpose()
            })
            .collect::<Result<_>>()?;
        Ok(Listing {
            members,
            token: answer.property(SYNC_TOKEN).map(token_text),
            zone: Some(calendar_zone(&answer, display)?),
            calendar,
        })
    }

    /// Asks the Calendar at `calendar` what changed since `token` with
    /// `sync-collection` (RFC 6578): a listing of the members new or
    /// changed, without the Calendar's time zone, and the paths of those
    /// removed.
    fn sync_collection(&self, calendar: &Url, token: &str) -> Result<(Listing, Vec<String>)> {
        let (answer, calendar) = self.send(
            b"REPORT",
            calendar,
            Depth::Zero,
            sync_collection_body(token),
        )?;
        let mut members = Vec::new();
        let mut removed = Vec::new();
        for response in answer.children(DAV, "response") {
            // The Calendar itself or another collection: no object.
            let Some(path) = member(&calendar, response)? else {
                continue;
            };
            match response.child(DAV, "status") {
                Some(status) if status_code(status) == Some("404") => removed.push(path),
                _ => members.push((path, etag(response))),
            }
        }
        let listing = Listing {
            members,
            token: answer.child(DAV, "sync-token").map(token_text),
            zone: None,
            calendar,
        };
        Ok((listing, removed))
    }

    /// The objects at `hrefs` in the Calendar at `calendar`, fetched with
    /// `calendar-multiget` (RFC 4791), and the addresses of those gone, each
    /// named as in `hrefs` ([`name_as_asked`]). Fails with
    /// [`CoreError::ResourceLeftOut`] where the answer says nothing of one: it
    /// needn't be gone, as when a server cuts a long answer short.
    fn multiget(
        &self,
        calendar: &Url,
        hrefs: &[String],
    ) -> Result<(Vec<ServerObject>, Vec<String>)> {
        let (answer, _) = self.send(
            b"REPORT",
            calendar,
            Depth::One,
            calendar_multiget_body(hrefs),
        )?;
        let (mut objects, mut gone) = (Vec::new(), Vec::new());
        for response in answer.children(DAV, "response") {
            match fetched(calendar, response)? {
                Some(object) => objects.push(object),
                // One response may name several (RFC 4918 §14.24).
                None => gone.extend(response.children(DAV, "href").map(|href| href.text.clone())),
            }
        }
        let answered = (objects.iter_mut().map(|object| &mut object.href)).chain(&mut gone);
        name_as_asked(calendar, hrefs, answered)?;
        Ok((objects, gone))
    }

    /// The URL of the principal of the user who is logged in. Asking for it
    /// checks the username and password, and that the server speaks WebDAV.
    /// Where the server's URL doesn't lead to it, as when it is a web page,
    /// asks at `/.well-known/caldav` on the same server (RFC 6764).
    fn current_user_principal(&self) -> Result<Url> {
        let principal_at = |url: &Url| {
            let (answer, url) = self.propfind(url, Depth::Zero, &[CURRENT_USER_PRINCIPAL])?;
            answer
                .property(CURRENT_USER_PRINCIPAL)
                .and_then(|principal| principal.child(DAV, "href"))
                .and_then(|href| follow_href(&url, &href.text))
                .ok_or(CoreError::NotCalDavServer)
        };
        // A failure that may only mean that the principal is found elsewhere.
        let may_be_elsewhere = |error: &CoreError| {
            matches!(
                error,
                CoreError::NotCalDavServer
                    | CoreError::RedirectedElsewhere(_)
                    | CoreError::ServerRefused {
                        status: 404 | 405 | 501,
                        ..
                    }
            )
        };
        match principal_at(&self.url) {
            Err(error) if may_be_elsewhere(&error) => {
                let well_known = self
                    .url
                    .join("/.well-known/caldav")
                    .expect("an absolute path joins any http(s) URL");
                match principal_at(&well_known) {
                    // The first answer says more about the URL the user gave.
                    Err(other) if may_be_elsewhere(&other) => Err(error),
                    result => result,
                }
            }
            result => result,
        }
    }

    /// Asks for `properties` of the resource at `url` and, at
    /// [`Depth::One`], of its members. Returns what [`Client::send`] does.
    fn propfind(&self, url: &Url, depth: Depth, properties: &[Property]) -> Result<(Element, Url)> {
        self.send(b"PROPFIND", url, depth, propfind_body(properties))
    }

    /// Sends a WebDAV request whose answer is a `multistatus`, such as a
    /// `PROPFIND` or a `REPORT`, with the XML `body`. Follows redirects
    /// [`may_redirect`] allows. Returns the answer and the URL that gave it.
    fn send(
        &self,
        method: &[u8],
        url: &Url,
        depth: Depth,
        body: Vec<u8>,
    ) -> Result<(Element, Url)> {
        let method = ureq::http::Method::from_bytes(method).expect("a WebDAV method is a token");
        let mut url = url.clone();
        let mut redirects = 0;
        loop {
            let request = ureq::http::Request::builder()
                .method(method.clone())
                .header("Depth", depth.header())
                .header("Content-Type", "application/xml; charset=utf-8");
            let response = self.agent.run(&url, request, body.clone())?;
            let status = response.status().as_u16();
            let location = response
                .headers()
                .get("Location")
                .and_then(|value| value.to_str().ok())
                .and_then(|location| url.join(location.trim()).ok());
            match location {
                Some(to) if matches!(status, 301 | 302 | 303 | 307 | 308) => {
                    if !may_redirect(&url, &to) {
                        return Err(told_redirect(to)
                            .map_or(CoreError::NotCalDavServer, CoreError::RedirectedElsewhere));
                    }
                    if redirects < MAX_REDIRECTS {
                        redirects += 1;
                        url = to;
                        continue;
                    }
                }
                _ => {}
            }
            return read_multistatus(response).map(|answer| (answer, url));
        }
    }
}

/// A Calendar's members as a server listed them.
struct Listing {
    /// The Calendar's URL, as it answered.
    calendar: Url,
    /// Each member's path, as [`member`] gives it, with its ETag.
    members: Vec<(String, Option<String>)>,
    token: Option<String>,
    /// The time zone for its floating times; none when not asked for.
    zone: Option<Tz>,
}

/// A Calendar's address as FreeCal stores it, which is untrusted too: one
/// FreeCal won't follow is refused for the rule it breaks.
fn stored_url(server: &Url, calendar: &str) -> Result<Url> {
    let url = join_href(server, calendar).ok_or(CoreError::NotCalDavServer)?;
    check_address(&url)?;
    follow_href(server, calendar).ok_or(CoreError::InvalidServerUrl)
}

/// The time zone of a Calendar whose `calendar-timezone` a `multistatus`
/// may give, otherwise `display`. One FreeCal can't read is the server
/// answering not as a CalDAV server: `display` in its place would move the
/// Calendar's floating times.
fn calendar_zone(answer: &Element, display: Tz) -> Result<Tz> {
    match answer.property(CALENDAR_TIMEZONE) {
        Some(zone) => {
            crate::ical::read::calendar_zone(&zone.text).ok_or(CoreError::NotCalDavServer)
        }
        None => Ok(display),
    }
}

/// The object a `response` of a `calendar-multiget` of the Calendar at
/// `calendar` holds, its href as the server gave it; none if it is gone
/// since it was listed or written (status 404).
/// Any other error status is the server refusing it. A response without the
/// object's data or a status that says why, or without an href of the
/// Calendar's server FreeCal follows ([`member_url`]), is the server answering
/// not as a CalDAV server.
fn fetched(calendar: &Url, response: &Element) -> Result<Option<ServerObject>> {
    let href = response_href(response)?;
    member_url(calendar, href)?;
    if let Some(data) = response.found(CALENDAR_DATA) {
        return Ok(Some(ServerObject {
            href: href.to_owned(),
            etag: etag(response),
            data: data.text.clone(),
        }));
    }
    let status = (response.child(DAV, "status"))
        .and_then(status_code)
        .and_then(|code| code.parse().ok());
    match status {
        Some(404) => Ok(None),
        Some(status @ 400..=599) => Err(CoreError::ServerRefused {
            status,
            message: String::new(),
        }),
        _ => Err(CoreError::NotCalDavServer),
    }
}

/// (new term, code only) Gives each address of `answered`, as an answer from
/// the Calendar at `calendar` names it, the form it was asked for in, by
/// `asked`: a server may name a resource in another form than its listing does,
/// and the same resource must not be stored at two addresses. The same URL is
/// the same resource. Beside those, two that differ only in what they
/// percent-encode ([`decoded_path`]) are, unless several left unanswered would
/// fit. One not asked for stays as it is. Fails with
/// [`CoreError::ResourceLeftOut`] for the first of `asked` not answered.
fn name_as_asked<'a>(
    calendar: &Url,
    asked: &[String],
    answered: impl Iterator<Item = &'a mut String>,
) -> Result<()> {
    let urls: Vec<Url> = (asked.iter())
        .map(|href| member_url(calendar, href))
        .collect::<Result<_>>()?;
    let as_asked: HashMap<&Url, &String> = urls.iter().zip(asked).collect();
    let mut unanswered: HashSet<&Url> = urls.iter().collect();
    let mut others = Vec::new();
    for href in answered {
        let url = member_url(calendar, href)?;
        match as_asked.get(&url) {
            Some(asked) => {
                unanswered.remove(&url);
                href.clone_from(asked);
            }
            None => others.push((url, href)),
        }
    }
    let mut by_decoded_path: HashMap<_, Vec<&Url>> = HashMap::new();
    for url in &unanswered {
        by_decoded_path
            .entry(decoded_path(url))
            .or_default()
            .push(url);
    }
    for (url, href) in others {
        if let Some([asked]) = by_decoded_path.get(&decoded_path(&url)).map(Vec::as_slice) {
            unanswered.remove(asked);
            href.clone_from(as_asked[asked]);
        }
    }
    match (urls.iter().zip(asked)).find(|(url, _)| unanswered.contains(url)) {
        Some((_, href)) => Err(CoreError::ResourceLeftOut(href.clone())),
        None => Ok(()),
    }
}

/// (new term, code only) The parts of `url`'s path, decoded, with its query:
/// equal for `%40` and `@` and for `%2f` and `%2F`, but not for `%2F` and `/`.
/// RFC 3986 (§2.2) lets a server tell `%40` from `@`, so equal ones are only
/// likely the same resource.
fn decoded_path(url: &Url) -> (Vec<Vec<u8>>, Option<&str>) {
    let parts = (url.path().split('/'))
        .map(|part| percent_decode_str(part).collect())
        .collect();
    (parts, url.query())
}

/// The ETag a `response` gives, if any.
fn etag(response: &Element) -> Option<String> {
    response.found(GETETAG).map(|etag| etag.text.clone())
}

/// A `sync-token` element's token.
fn token_text(token: &Element) -> String {
    token.text.trim().to_owned()
}

/// The code of a WebDAV `status`, such as `404` in `HTTP/1.1 404 Not Found`.
fn status_code(status: &Element) -> Option<&str> {
    status.text.split_whitespace().nth(1)
}

/// Reads an answer to a `PROPFIND`: its `multistatus`, or why there is none.
fn read_multistatus(response: ureq::http::Response<ureq::Body>) -> Result<Element> {
    match response.status().as_u16() {
        207 => parse(&response.into_body().read_to_string().unwrap_or_default())
            .filter(|root| root.is(DAV, "multistatus"))
            .ok_or(CoreError::NotCalDavServer),
        200..=299 => Err(CoreError::NotCalDavServer),
        _ => Err(refusal(response)),
    }
}

/// Why the server answered a write with 403 (Forbidden), by the answer's
/// `body`. A server may refuse so for want of privileges (RFC 3744 §7.1.1),
/// which is the Calendar refusing writes, [`CoreError::WritesRefused`].
/// It also refuses so a resource whose content breaks a CalDAV
/// precondition, such as `valid-calendar-data` (RFC 4791 §5.3.2.1), named
/// in a `DAV:error` body: that is about the one resource, not the
/// Calendar. A 403 naming nothing counts as the privileges', as most
/// servers name neither.
fn write_refusal(body: &str) -> CoreError {
    let about_content = parse(body).is_some_and(|root| {
        root.is(DAV, "error") && root.children.iter().any(|child| child.namespace == CALDAV)
    });
    if about_content {
        CoreError::ServerRefused {
            status: 403,
            message: String::new(),
        }
    } else {
        CoreError::WritesRefused
    }
}

/// Why the server refused a request, by the status of its answer
/// `response`, which isn't a success: the login, or its own reason, with
/// the server's text if it is plain.
fn refusal(response: ureq::http::Response<ureq::Body>) -> CoreError {
    let status = response.status().as_u16();
    if status == 401 {
        return CoreError::WrongCredentials;
    }
    let plain_text = response
        .headers()
        .get("Content-Type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.trim_start().starts_with("text/plain"));
    let body = response.into_body().read_to_string().unwrap_or_default();
    CoreError::ServerRefused {
        status,
        message: if plain_text {
            plain_message(&body)
        } else {
            String::new()
        },
    }
}

/// (new term, code only) Whether a refusal with `status` says only that the
/// server, or one before it, can't answer now: a timeout, too many requests,
/// or overloaded (RFC 9110 §15, RFC 6585 §4). 500 isn't one, as a server may
/// answer a sync token it doesn't know so, each time.
fn only_for_now(status: u16) -> bool {
    matches!(status, 408 | 429 | 502..=504)
}

/// The ETag an `ETag` header `value` gives, if it is strong. A weak one
/// (`W/"…"`) doesn't name the exact text, so `If-Match` can't use it, and
/// RFC 4791 §5.3.4 has a server that changed the text it stored give no
/// strong one.
fn strong_etag(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty() && !value.starts_with("W/")).then(|| value.to_owned())
}

/// The address `to` of a redirect FreeCal doesn't follow, as it is told to
/// the user: without the username and password inside it. None without a
/// host, as `bob:secret@example.org` reads: that is no server's address, and
/// a login in it couldn't be told from the rest.
pub(crate) fn told_redirect(mut to: Url) -> Option<Url> {
    if !to.has_host() {
        return None;
    }
    if has_login(&to) {
        to.set_username("").ok()?;
        to.set_password(None).ok()?;
    }
    Some(to)
}

/// Whether a redirect from `from` to `to` stays with the server the user
/// named, so that the password may go along: an address [`check_address`]
/// takes, on the same host and port, or on the same host moving from `http`
/// to `https` on their usual ports.
fn may_redirect(from: &Url, to: &Url) -> bool {
    check_address(to).is_ok()
        && from.host_str() == to.host_str()
        && ((from.scheme() == to.scheme() && from.port() == to.port())
            || (from.scheme() == "http"
                && to.scheme() == "https"
                && from.port().is_none()
                && to.port().is_none()))
}

/// The URL that `href`, from an answer from `base`, names, unchecked.
fn join_href(base: &Url, href: &str) -> Option<Url> {
    base.join(href.trim()).ok()
}

/// The URL that `href`, from an answer from `base`, names: one FreeCal may
/// send the password to. That rules out what [`check_address`] refuses, and
/// moving from `https` to `http`, also on this computer. Unlike a redirect,
/// it may name another host, as iCloud's calendar homes do: the server it
/// comes from has the password already.
fn follow_href(base: &Url, href: &str) -> Option<Url> {
    join_href(base, href).filter(|url| {
        check_address(url).is_ok() && !(base.scheme() == "https" && url.scheme() == "http")
    })
}

/// The Calendar a `response` of a calendar home describes, if it is one that
/// takes Events: another resource of the home is none. A response FreeCal
/// can't follow is the server answering not as a CalDAV server
/// ([`answered_href`]).
fn available_calendar(home: &Url, response: &Element) -> Result<Option<AvailableCalendar>> {
    let url = answered_href(home, response)?;
    // Without the property, a Calendar takes every kind of entry.
    let takes_events = response
        .found(SUPPORTED_CALENDAR_COMPONENT_SET)
        .is_none_or(|components| {
            components.children(CALDAV, "comp").any(|component| {
                component
                    .attribute("name")
                    .is_some_and(|name| name.eq_ignore_ascii_case("VEVENT"))
            })
        });
    if !is_calendar(response) || !takes_events {
        return Ok(None);
    }
    let name = response
        .found(DISPLAYNAME)
        .map(|name| name.text.trim())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| last_segment(&url));
    let colour = response
        .found(CALENDAR_COLOR)
        .and_then(|colour| calendar_colour(&colour.text));
    Ok(Some(AvailableCalendar {
        url: url.to_string(),
        name,
        colour,
        read_only: server_read_only(response.found(CURRENT_USER_PRIVILEGE_SET)),
    }))
}

/// Whether a Calendar whose `current-user-privilege-set` is `privileges`
/// doesn't let the user change its Events. A server that doesn't say may
/// well allow it; should it refuse a change, that becomes a Sync Error
/// (ticket 124).
fn server_read_only(privileges: Option<&Element>) -> bool {
    privileges.is_some_and(|privileges| !may_change_events(privileges))
}

/// Whether a Calendar's `current-user-privilege-set` (RFC 3744) lets the
/// user create, change and delete its Events: `all` or `write`, or else
/// each of `bind`, `unbind` and `write-content`, which `write` holds.
fn may_change_events(privileges: &Element) -> bool {
    let held: HashSet<&str> = privileges
        .children(DAV, "privilege")
        .flat_map(|privilege| &privilege.children)
        .filter(|privilege| privilege.namespace == DAV)
        .map(|privilege| privilege.name.as_str())
        .collect();
    ["all", "write"].iter().any(|name| held.contains(name))
        || ["bind", "unbind", "write-content"]
            .iter()
            .all(|name| held.contains(name))
}

/// (new term, code only) Refuses an answer to a `PROPFIND` of a Calendar and
/// its members that shows it isn't whole, as a member it leaves out counts as
/// gone from the server: one with a 507 (Insufficient Storage), by which a
/// server says that it cut a listing short, or without the Calendar itself,
/// which every such answer holds (RFC 4918 §9.1). That one leaves out a member
/// and says nothing of it can't be told.
fn check_whole(answer: &Element) -> Result<()> {
    let cut_short = answer.children(DAV, "response").any(|response| {
        (response.child(DAV, "status")).is_some_and(|status| status_code(status) == Some("507"))
    });
    if cut_short {
        return Err(CoreError::ServerRefused {
            status: 507,
            message: String::new(),
        });
    }
    // By its type, as `available_calendar` found it: the server may spell its
    // address another way, and no Calendar holds another (RFC 4791 §4.2).
    let holds_calendar = (answer.children(DAV, "response")).any(is_calendar);
    holds_calendar
        .then_some(())
        .ok_or(CoreError::NotCalDavServer)
}

/// (new term, code only) Whether a `response` describes a Calendar.
fn is_calendar(response: &Element) -> bool {
    (response.found(RESOURCETYPE)).is_some_and(|kind| kind.child(CALDAV, "calendar").is_some())
}

/// The path of the member of the Calendar at `calendar` that a `response`
/// of a `PROPFIND` of it describes, if it is one that may hold an Event: not
/// the Calendar itself or another collection. A response without an href,
/// or with one that isn't a [`member_url`], is the server answering not as
/// a CalDAV server: an object it can't fetch is one it would lose.
fn member(calendar: &Url, response: &Element) -> Result<Option<String>> {
    let url = member_url(calendar, response_href(response)?)?;
    let collection = response
        .found(RESOURCETYPE)
        .is_some_and(|kind| kind.child(DAV, "collection").is_some());
    Ok((url != *calendar && !collection).then(|| url.path().to_owned()))
}

/// The URL of a member of the Calendar at `calendar` that a server's
/// `href` names: one FreeCal won't follow or on another server is the
/// server answering not as a CalDAV server.
fn member_url(calendar: &Url, href: &str) -> Result<Url> {
    follow_href(calendar, href)
        .filter(|url| url.origin() == calendar.origin())
        .ok_or(CoreError::NotCalDavServer)
}

/// The URL a `response` from `base` names by its href, which every
/// response has; one without, or with an href FreeCal won't follow, is the
/// server answering not as a CalDAV server.
fn answered_href(base: &Url, response: &Element) -> Result<Url> {
    follow_href(base, response_href(response)?).ok_or(CoreError::NotCalDavServer)
}

/// The href of a `response`, which every response has: one without is the
/// server answering not as a CalDAV server.
fn response_href(response: &Element) -> Result<&str> {
    response
        .child(DAV, "href")
        .map(|href| href.text.as_str())
        .ok_or(CoreError::NotCalDavServer)
}

/// The last part of a URL's path, decoded, to name a Calendar without a name.
fn last_segment(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut segments| segments.rfind(|segment| !segment.is_empty()))
        .map(|segment| {
            percent_decode_str(segment)
                .decode_utf8_lossy()
                .trim()
                .to_owned()
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| url.to_string())
}

/// A Calendar's colour as servers keep it, `#rrggbb` or `#rrggbbaa`; the
/// alpha is left out.
fn calendar_colour(text: &str) -> Option<Colour> {
    let text = text.trim();
    let alpha = text.get(7..).unwrap_or_default();
    if !matches!(alpha.len(), 0 | 2) || !alpha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Colour::parse(text.get(..7)?).ok()
}

/// (new term, code only) Tells a request that failed before a connection to
/// the server was made from one that may have arrived. ureq's own errors don't:
/// a failed name lookup and a connection that broke are both I/O errors. Its
/// resolver and connector are in `ureq::unversioned`, which a minor release of
/// ureq may change; the compiler then says so.
mod not_connected {
    use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
    use ureq::unversioned::transport::{
        ConnectionDetails, Connector, DefaultConnector, NextTimeout,
    };

    /// (new term, code only) The failure to make a connection.
    #[derive(Debug)]
    pub(super) struct NotConnected(pub(super) ureq::Error);

    impl std::fmt::Display for NotConnected {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.0.fmt(f)
        }
    }

    impl std::error::Error for NotConnected {}

    fn not_connected(error: ureq::Error) -> ureq::Error {
        ureq::Error::Other(Box::new(NotConnected(error)))
    }

    /// ureq's own `T`, whose errors are [`NotConnected`].
    #[derive(Debug, Default)]
    struct Marking<T>(T);

    impl Resolver for Marking<DefaultResolver> {
        fn resolve(
            &self,
            uri: &ureq::http::Uri,
            config: &ureq::config::Config,
            timeout: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, ureq::Error> {
            (self.0.resolve(uri, config, timeout)).map_err(not_connected)
        }
    }

    impl Connector for Marking<DefaultConnector> {
        type Out = <DefaultConnector as Connector>::Out;

        fn connect(
            &self,
            details: &ConnectionDetails,
            chained: Option<()>,
        ) -> Result<Option<Self::Out>, ureq::Error> {
            self.0.connect(details, chained).map_err(not_connected)
        }
    }

    /// An agent as `config` says, whose errors tell.
    pub(super) fn agent(config: ureq::config::Config) -> ureq::Agent {
        ureq::Agent::with_parts(
            config,
            Marking::<DefaultConnector>::default(),
            Marking::<DefaultResolver>::default(),
        )
    }
}

/// A failure before the server answered: being offline, a secure connection
/// that couldn't be made, or an answer that was lost.
fn transport_error(error: ureq::Error) -> CoreError {
    let (error, connected) = match error {
        ureq::Error::Other(other) => match other.downcast::<not_connected::NotConnected>() {
            Ok(not_connected) => (not_connected.0, false),
            Err(other) => (ureq::Error::Other(other), true),
        },
        error => (error, true),
    };
    match error {
        ureq::Error::Tls(_) | ureq::Error::NativeTls(_) | ureq::Error::Der(_) => {
            CoreError::SecureConnectionFailed(error.to_string())
        }
        ureq::Error::Protocol(_) | ureq::Error::Http(_) => CoreError::NotCalDavServer,
        error => CoreError::ServerUnreachable {
            why: error.to_string(),
            connected,
        },
    }
}

/// A server's own text, made safe to pass on: control and bidi formatting
/// characters become spaces, whitespace runs one space, and it is cut to
/// [`MAX_MESSAGE`] characters. It stays untrusted text.
pub(crate) fn plain_message(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| match c {
            '\u{200e}'
            | '\u{200f}'
            | '\u{061c}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    spaced
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_MESSAGE)
        .collect()
}

/// A `PROPFIND` request body asking for `properties`.
fn propfind_body(properties: &[Property]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer
        .create_element("propfind")
        .with_attribute(("xmlns", DAV))
        .write_inner_content(|writer| {
            writer
                .create_element("prop")
                .write_inner_content(|writer| {
                    for (index, property) in properties.iter().enumerate() {
                        // Each property declares its own namespace on a
                        // prefix of its own.
                        let prefix = format!("p{index}");
                        writer
                            .create_element(format!("{prefix}:{}", property.name))
                            .with_attribute((
                                format!("xmlns:{prefix}").as_str(),
                                property.namespace,
                            ))
                            .write_empty()?;
                    }
                    Ok(())
                })?;
            Ok(())
        })
        .expect("writing to memory doesn't fail");
    let mut body = br#"<?xml version="1.0" encoding="utf-8"?>"#.to_vec();
    body.extend(writer.into_inner());
    body
}

/// A `calendar-multiget` request body (RFC 4791) asking for the iCalendar
/// objects at `hrefs`.
fn calendar_multiget_body(hrefs: &[String]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer
        .create_element("C:calendar-multiget")
        .with_attribute(("xmlns:D", DAV))
        .with_attribute(("xmlns:C", CALDAV))
        .write_inner_content(|writer| {
            writer
                .create_element("D:prop")
                .write_inner_content(|writer| {
                    writer.create_element("D:getetag").write_empty()?;
                    writer.create_element("C:calendar-data").write_empty()?;
                    Ok(())
                })?;
            for href in hrefs {
                writer
                    .create_element("D:href")
                    .write_text_content(BytesText::new(href))?;
            }
            Ok(())
        })
        .expect("writing to memory doesn't fail");
    let mut body = br#"<?xml version="1.0" encoding="utf-8"?>"#.to_vec();
    body.extend(writer.into_inner());
    body
}

/// A `sync-collection` request body (RFC 6578) asking for the ETags of the
/// members changed since `token`.
fn sync_collection_body(token: &str) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer
        .create_element("D:sync-collection")
        .with_attribute(("xmlns:D", DAV))
        .write_inner_content(|writer| {
            writer
                .create_element("D:sync-token")
                .write_text_content(BytesText::new(token))?;
            writer
                .create_element("D:sync-level")
                .write_text_content(BytesText::new("1"))?;
            writer
                .create_element("D:prop")
                .write_inner_content(|writer| {
                    writer.create_element("D:getetag").write_empty()?;
                    Ok(())
                })?;
            Ok(())
        })
        .expect("writing to memory doesn't fail");
    let mut body = br#"<?xml version="1.0" encoding="utf-8"?>"#.to_vec();
    body.extend(writer.into_inner());
    body
}

/// An XML element as read from an answer, with its namespace resolved.
#[derive(Debug, Default, PartialEq)]
struct Element {
    namespace: String,
    name: String,
    /// Its text, without that of its children.
    text: String,
    /// Its attributes without a namespace prefix, by name.
    attributes: Vec<(String, String)>,
    children: Vec<Element>,
}

impl Element {
    fn is(&self, namespace: &str, name: &str) -> bool {
        self.namespace == namespace && self.name == name
    }

    fn child(&self, namespace: &str, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.is(namespace, name))
    }

    fn children<'a>(
        &'a self,
        namespace: &'a str,
        name: &'a str,
    ) -> impl Iterator<Item = &'a Element> {
        self.children
            .iter()
            .filter(move |child| child.is(namespace, name))
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// In a `multistatus`, the first value of `property` that a response
    /// found.
    fn property(&self, property: Property) -> Option<&Element> {
        self.children(DAV, "response")
            .find_map(|response| response.found(property))
    }

    /// In a `response`, the value of `property` if the server found it
    /// (status 200).
    fn found(&self, property: Property) -> Option<&Element> {
        self.children(DAV, "propstat")
            .filter(|propstat| {
                propstat
                    .child(DAV, "status")
                    .is_some_and(|status| status_code(status) == Some("200"))
            })
            .filter_map(|propstat| propstat.child(DAV, "prop"))
            .find_map(|prop| prop.child(property.namespace, property.name))
    }
}

/// Reads an answer into its root element, or nothing if it isn't
/// well-formed XML.
fn parse(xml: &str) -> Option<Element> {
    let mut reader = NsReader::from_str(xml);
    let mut open: Vec<Element> = Vec::new();
    let element = |namespace: ResolveResult, start: &BytesStart| {
        let mut attributes = Vec::new();
        for attribute in start.attributes() {
            let attribute = attribute.ok()?;
            if attribute.key.prefix().is_none() && attribute.key.as_ref() != b"xmlns" {
                attributes.push((
                    String::from_utf8_lossy(attribute.key.local_name().as_ref()).into_owned(),
                    attribute.unescape_value().ok()?.into_owned(),
                ));
            }
        }
        Some(Element {
            namespace: match namespace {
                ResolveResult::Bound(Namespace(namespace)) => {
                    String::from_utf8_lossy(namespace).into_owned()
                }
                _ => String::new(),
            },
            name: String::from_utf8_lossy(start.local_name().as_ref()).into_owned(),
            attributes,
            ..Element::default()
        })
    };
    loop {
        let (namespace, event) = reader.read_resolved_event().ok()?;
        match event {
            XmlEvent::Start(start) => open.push(element(namespace, &start)?),
            XmlEvent::Empty(empty) => {
                let child = element(namespace, &empty)?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(child),
                    None => return Some(child),
                }
            }
            XmlEvent::End(_) => {
                let closed = open.pop()?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(closed),
                    None => return Some(closed),
                }
            }
            // Text outside the root element, such as the line break after
            // the XML declaration, is left out.
            XmlEvent::Text(text) => {
                if let Some(parent) = open.last_mut() {
                    parent.text.push_str(&text.decode().ok()?);
                }
            }
            XmlEvent::CData(data) => {
                if let Some(parent) = open.last_mut() {
                    parent.text.push_str(&data.decode().ok()?);
                }
            }
            // Only character references and XML's five entities: an answer
            // can't declare entities of its own.
            XmlEvent::GeneralRef(reference) => {
                let parent = open.last_mut()?;
                match reference.resolve_char_ref().ok()? {
                    Some(character) => parent.text.push(character),
                    None => parent.text.push_str(quick_xml::escape::resolve_xml_entity(
                        &reference.decode().ok()?,
                    )?),
                }
            }
            XmlEvent::Eof => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    #[test]
    fn a_write_refused_for_its_content_is_no_refusal_of_writes() {
        assert!(matches!(
            write_refusal(
                r#"<D:error xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
                   <C:valid-calendar-data/></D:error>"#
            ),
            CoreError::ServerRefused { status: 403, .. }
        ));
        for privileges in [
            r#"<D:error xmlns:D="DAV:"><D:need-privileges><D:resource>
               <D:href>/work/</D:href><D:privilege><D:bind/></D:privilege>
               </D:resource></D:need-privileges></D:error>"#,
            "Access to the requested resource forbidden.",
            "",
        ] {
            assert!(matches!(
                write_refusal(privileges),
                CoreError::WritesRefused
            ));
        }
    }

    #[test]
    fn a_propfind_body_names_each_property_in_its_namespace() {
        let body = String::from_utf8(propfind_body(&[CURRENT_USER_PRINCIPAL])).unwrap();

        let root = parse(&body).unwrap();

        assert!(root.is(DAV, "propfind"));
        let prop = root.child(DAV, "prop").unwrap();
        assert_eq!(prop.children.len(), 1);
        assert!(prop.children[0].is(DAV, "current-user-principal"));
    }

    #[test]
    fn answers_are_read_by_namespace_whatever_their_prefixes() {
        for answer in [
            r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/</d:href><d:propstat>
               <d:prop><d:current-user-principal><d:href>/alice/</d:href></d:current-user-principal></d:prop>
               <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#,
            r#"<multistatus xmlns="DAV:"><response><href>/</href><propstat>
               <prop><current-user-principal><href>/alice/</href></current-user-principal></prop>
               <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#,
        ] {
            let root = parse(answer).unwrap();

            let principal = root.property(CURRENT_USER_PRINCIPAL).unwrap();

            assert_eq!(principal.child(DAV, "href").unwrap().text, "/alice/");
        }
    }

    #[test]
    fn an_answer_may_start_with_an_xml_declaration() {
        let root = parse("<?xml version='1.0' encoding='utf-8'?>\n<multistatus xmlns=\"DAV:\"/>\n")
            .unwrap();

        assert!(root.is(DAV, "multistatus"));
    }

    #[test]
    fn a_property_the_server_didnt_find_isnt_read() {
        let root = parse(
            r#"<multistatus xmlns="DAV:"><response><href>/</href><propstat>
               <prop><current-user-principal><href>/alice/</href></current-user-principal></prop>
               <status>HTTP/1.1 404 Not Found</status></propstat></response></multistatus>"#,
        )
        .unwrap();

        assert_eq!(root.property(CURRENT_USER_PRINCIPAL), None);
    }

    #[test]
    fn the_same_name_in_another_namespace_isnt_the_property() {
        let root = parse(
            r#"<multistatus xmlns="DAV:" xmlns:x="urn:other"><response><href>/</href><propstat>
               <prop><x:current-user-principal><href>/alice/</href></x:current-user-principal></prop>
               <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#,
        )
        .unwrap();

        assert_eq!(root.property(CURRENT_USER_PRINCIPAL), None);
    }

    #[test]
    fn text_is_unescaped() {
        let root = parse("<a xmlns='DAV:'>x &amp; y &#x3c;z&gt;</a>").unwrap();

        assert_eq!(root.text, "x & y <z>");
    }

    #[test]
    fn a_propfind_body_declares_each_propertys_own_namespace() {
        let body = String::from_utf8(propfind_body(&[DISPLAYNAME, CALENDAR_COLOR])).unwrap();

        let root = parse(&body).unwrap();

        let prop = root.child(DAV, "prop").unwrap();
        assert!(prop.children[0].is(DAV, "displayname"));
        assert!(prop.children[1].is(APPLE_ICAL, "calendar-color"));
    }

    #[test]
    fn attributes_are_read_unescaped_without_namespace_declarations() {
        let root = parse(r#"<comp xmlns="urn:x" xmlns:y="urn:y" y:other="1" name="V&amp;EVENT"/>"#)
            .unwrap();

        assert_eq!(
            root.attributes,
            vec![("name".to_owned(), "V&EVENT".to_owned())]
        );
    }

    #[test]
    fn a_redirect_stays_on_the_same_host_and_port_or_moves_to_https() {
        let url = |text| Url::parse(text).unwrap();
        let from = url("http://localhost/");

        assert!(may_redirect(&from, &url("http://localhost/dav/")));
        assert!(may_redirect(&from, &url("https://localhost/dav/")));
        assert!(!may_redirect(&from, &url("http://127.0.0.1/dav/")));
        assert!(!may_redirect(&from, &url("http://localhost:8080/")));
        assert!(!may_redirect(&url("https://localhost/"), &from));
        let from = url("https://dav.example.org/");
        assert!(may_redirect(&from, &url("https://dav.example.org/dav/")));
        assert!(!may_redirect(&from, &url("https://evil.example.org/dav/")));
        assert!(!may_redirect(&from, &url("http://dav.example.org/")));
        assert!(!may_redirect(
            &from,
            &url("https://alice:pw@dav.example.org/dav/")
        ));
        // Never there, even between two addresses without encryption.
        let unencrypted = url("http://dav.example.org/");
        assert!(!may_redirect(&unencrypted, &unencrypted));
    }

    #[test]
    fn a_server_address_is_https_or_on_this_computer() {
        let check = |text| check_address(&Url::parse(text).unwrap());
        for taken in [
            "https://dav.example.org/",
            "https://192.168.1.5:5232/",
            "http://localhost/",
            "http://LOCALHOST:5232/dav/",
            "http://127.0.0.1:5232/",
            "http://[::1]:5232/",
        ] {
            assert!(check(taken).is_ok(), "{taken}");
        }
        for refused in [
            "http://dav.example.org/",
            "http://localhost.example.org/",
            "http://127.0.0.1.example.org/",
            "http://192.168.1.5:5232/",
            "http://0.0.0.0/",
            "http://[fe80::1]/",
            "ftp://localhost/",
            "file:///etc/passwd",
        ] {
            assert!(
                matches!(check(refused), Err(CoreError::InvalidServerUrl)),
                "{refused}"
            );
        }
        for with_login in [
            "https://alice@dav.example.org/",
            "https://:pw@dav.example.org/",
            "https://alice:pw@dav.example.org/",
            "http://alice:pw@localhost/",
            "http://localhost:pw@dav.example.org/",
        ] {
            assert!(
                matches!(check(with_login), Err(CoreError::ServerUrlWithLogin)),
                "{with_login}"
            );
        }
    }

    /// Each request is checked once more as it is sent, whichever way its
    /// address came there.
    #[test]
    fn no_request_goes_to_an_address_freecal_refuses() {
        let listener = std::net::TcpListener::bind("127.0.0.2:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();

        let result = client("https://dav.example.org/").propfind(&url, Depth::Zero, &[GETETAG]);

        assert!(matches!(result, Err(CoreError::InvalidServerUrl)));
        assert_nobody_connected(&listener);
    }

    /// Ticket 349: only a request that may have arrived can have been taken.
    /// The name of RFC 6761 never resolves, offline or not.
    #[test]
    fn a_request_that_never_left_differs_from_one_whose_answer_was_lost() {
        let closes = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", closes.local_addr().unwrap());
        let server = std::thread::spawn(move || drop(closes.accept().unwrap()));
        let connected = |url: &str| {
            let url = Url::parse(url).unwrap();
            match client(url.as_str()).propfind(&url, Depth::Zero, &[GETETAG]) {
                Err(CoreError::ServerUnreachable { connected, .. }) => connected,
                other => panic!("{:?}", other.map(drop)),
            }
        };

        assert!(connected(&address));
        server.join().unwrap();
        // Nothing listens there any more.
        assert!(!connected(&address));
        assert!(!connected("https://freecal.invalid/"));
    }

    #[test]
    fn a_request_to_this_computer_goes_through_no_proxy() {
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
        // Nothing listens on the server's port.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", closed.local_addr().unwrap())).unwrap();
        drop(closed);
        let mut client = client(url.as_str());
        client.agent.use_proxy(&proxy_url);

        let result = client.propfind(&url, Depth::Zero, &[GETETAG]);

        assert!(matches!(
            result,
            Err(CoreError::ServerUnreachable {
                connected: false,
                ..
            })
        ));
        assert_nobody_connected(&proxy);
    }

    fn client(url: &str) -> Client {
        Client::new(&crate::CalDavLogin {
            url: url.to_owned(),
            username: "alice".to_owned(),
            password: "secret".to_owned(),
        })
        .unwrap()
    }

    /// That no connection waits at `listener`, which doesn't block.
    fn assert_nobody_connected(listener: &std::net::TcpListener) {
        let waiting = listener.accept().map_err(|error| error.kind());
        assert!(
            matches!(waiting, Err(std::io::ErrorKind::WouldBlock)),
            "{waiting:?}"
        );
    }

    #[test]
    fn a_stored_calendar_address_is_refused_for_the_rule_it_breaks() {
        let server = Url::parse("https://dav.example.org/").unwrap();
        let code = |calendar| stored_url(&server, calendar).unwrap_err().code();

        assert_eq!(
            code("https://bob:pw@dav.example.org/work/"),
            ErrorCode::ServerUrlWithLogin
        );
        assert_eq!(
            code("http://dav.example.org/work/"),
            ErrorCode::InvalidServerUrl
        );
        assert_eq!(code("http://localhost/work/"), ErrorCode::InvalidServerUrl);
        assert_eq!(code("https://[work/"), ErrorCode::NotCalDavServer);
    }

    /// The server gave the ETag, so the Account's address isn't at fault.
    #[test]
    fn an_etag_no_request_can_carry_is_the_servers_fault() {
        let deleted =
            client("https://dav.example.org/").delete("/work/", "/work/a.ics", "\"a\nb\"");

        assert!(matches!(deleted, Err(CoreError::NotCalDavServer)));
    }

    #[test]
    fn an_href_never_leads_to_another_scheme_a_login_or_from_https_to_http() {
        let base = Url::parse("https://dav.example.org/dav/").unwrap();

        assert_eq!(
            follow_href(&base, " calendars/alice/ ").map(String::from),
            Some("https://dav.example.org/dav/calendars/alice/".to_owned())
        );
        assert!(follow_href(&base, "https://p01-caldav.example.com/home/").is_some());
        assert!(follow_href(&base, "http://dav.example.org/").is_none());
        assert!(follow_href(&base, "file:///etc/passwd").is_none());
        assert!(follow_href(&base, "javascript:alert(1)").is_none());
        assert!(follow_href(&base, "https://alice:pw@dav.example.org/").is_none());
        assert!(follow_href(&base, "http://localhost/").is_none());

        let base = Url::parse("http://localhost:5232/").unwrap();
        assert!(follow_href(&base, "/alice/").is_some());
        assert!(follow_href(&base, "https://dav.example.org/").is_some());
        assert!(follow_href(&base, "http://dav.example.org/").is_none());
        assert!(follow_href(&base, "http://192.168.1.5/").is_none());
    }

    #[test]
    fn events_may_change_with_all_write_or_bind_unbind_and_write_content() {
        let may_change = |privileges: &str| {
            let xml = format!(
                r#"<d:current-user-privilege-set xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">{privileges}</d:current-user-privilege-set>"#
            );
            may_change_events(&parse(&xml).unwrap())
        };
        let privilege = |name: &str| format!("<d:privilege><{name}/></d:privilege>");
        let held = |names: &[&str]| names.iter().map(|name| privilege(name)).collect::<String>();

        assert!(may_change(&held(&["d:read", "d:all"])));
        assert!(may_change(&held(&["d:read", "d:write"])));
        assert!(may_change(&held(&[
            "d:read",
            "d:bind",
            "d:unbind",
            "d:write-content"
        ])));
        assert!(!may_change(&held(&["d:read", "c:read-free-busy"])));
        assert!(!may_change(&held(&["d:read", "d:write-content"])));
        assert!(!may_change(&held(&[
            "d:bind",
            "d:unbind",
            "d:write-properties"
        ])));
        // Only DAV's own privileges count.
        assert!(!may_change(&held(&["c:write", "c:all"])));
        assert!(!may_change(""));
    }

    #[test]
    fn calendar_colours_may_have_alpha_but_must_be_colours() {
        let colour = |text: &str| calendar_colour(text).map(|colour| colour.as_str().to_owned());

        assert_eq!(colour("#3366CC"), Some("#3366cc".to_owned()));
        assert_eq!(colour(" #3366ccff\n"), Some("#3366cc".to_owned()));
        assert_eq!(colour("#3366ccf"), None);
        assert_eq!(colour("#3366ccgg"), None);
        assert_eq!(colour("red"), None);
        assert_eq!(colour("#33é6cc"), None);
        assert_eq!(colour(""), None);
    }

    #[test]
    fn a_calendar_without_a_name_takes_the_last_part_of_its_address() {
        let url = |text| Url::parse(text).unwrap();

        assert_eq!(
            last_segment(&url("https://x.org/cal/my%20work/")),
            "my work"
        );
        assert_eq!(last_segment(&url("https://x.org/cal/home")), "home");
        assert_eq!(last_segment(&url("https://x.org/")), "https://x.org/");
    }

    /// A Server Object's text is read as the server sent it, line breaks
    /// included.
    #[test]
    fn calendar_data_keeps_its_line_breaks_and_references() {
        let answer = parse(
            "<multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">\
             <response><href>/a.ics</href><propstat><prop>\
             <C:calendar-data>BEGIN:VCALENDAR\r\nX-A:&lt;b&gt;&#13;\nEND:VCALENDAR\r\n\
             </C:calendar-data></prop><status>HTTP/1.1 200 OK</status></propstat>\
             </response></multistatus>",
        )
        .unwrap();

        assert_eq!(
            answer.property(CALENDAR_DATA).unwrap().text,
            "BEGIN:VCALENDAR\r\nX-A:<b>\r\nEND:VCALENDAR\r\n"
        );
    }

    #[test]
    fn a_calendar_multiget_body_names_each_href_as_text() {
        let hrefs = ["/alice/work/a.ics".to_owned(), "/x/<b>&amp;.ics".to_owned()];

        let body = String::from_utf8(calendar_multiget_body(&hrefs)).unwrap();

        let root = parse(&body).unwrap();
        assert!(root.is(CALDAV, "calendar-multiget"));
        let prop = root.child(DAV, "prop").unwrap();
        assert!(prop.children[0].is(DAV, "getetag"));
        assert!(prop.children[1].is(CALDAV, "calendar-data"));
        let named: Vec<_> = root
            .children(DAV, "href")
            .map(|href| href.text.as_str())
            .collect();
        assert_eq!(named, hrefs);
    }

    #[test]
    fn a_sync_collection_body_names_the_token_as_text() {
        let token = "http://x.org/sync/<1>&2";

        let body = String::from_utf8(sync_collection_body(token)).unwrap();

        let root = parse(&body).unwrap();
        assert!(root.is(DAV, "sync-collection"));
        assert_eq!(root.child(DAV, "sync-token").unwrap().text, token);
        assert_eq!(root.child(DAV, "sync-level").unwrap().text, "1");
        let prop = root.child(DAV, "prop").unwrap();
        assert_eq!(prop.children.len(), 1);
        assert!(prop.children[0].is(DAV, "getetag"));
    }

    #[test]
    fn a_calendars_members_leave_out_itself_and_collections() {
        let calendar = Url::parse("https://dav.example.org/alice/work/").unwrap();
        let answer = parse(
            r#"<multistatus xmlns="DAV:">
               <response><href>/alice/work/</href><propstat><prop><resourcetype>
                 <collection/></resourcetype></prop><status>HTTP/1.1 200 OK</status></propstat></response>
               <response><href>/alice/work/inner/</href><propstat><prop><resourcetype>
                 <collection/></resourcetype></prop><status>HTTP/1.1 200 OK</status></propstat></response>
               <response><href>a%20b.ics</href><propstat><prop><resourcetype/></prop>
                 <status>HTTP/1.1 200 OK</status></propstat></response>
               <response><href>/alice/work/d.ics</href></response>
               </multistatus>"#,
        )
        .unwrap();

        let members: Vec<_> = answer
            .children(DAV, "response")
            .map(|response| member(&calendar, response).unwrap())
            .collect();

        assert_eq!(
            members,
            [
                None,
                None,
                Some("/alice/work/a%20b.ics".to_owned()),
                Some("/alice/work/d.ics".to_owned())
            ]
        );
    }

    /// A `multistatus` with the one `response` `inner`.
    fn one_response(inner: &str) -> Element {
        parse(&format!(
            r#"<multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><response>{inner}</response></multistatus>"#
        ))
        .unwrap()
    }

    /// The first `response` of a `multistatus`.
    fn first(answer: &Element) -> &Element {
        answer.children(DAV, "response").next().unwrap()
    }

    #[test]
    fn a_member_freecal_cant_follow_is_an_answer_not_from_a_caldav_server() {
        let calendar = Url::parse("https://dav.example.org/alice/work/").unwrap();
        for response in [
            "<href>https://evil.example.org/x.ics</href>",
            "<href>http://dav.example.org/alice/work/c.ics</href>",
            "<href>https://bob:pw@dav.example.org/alice/work/c.ics</href>",
            "<propstat><prop><resourcetype/></prop><status>HTTP/1.1 200 OK</status></propstat>",
        ] {
            assert!(
                matches!(
                    member(&calendar, first(&one_response(response))),
                    Err(CoreError::NotCalDavServer)
                ),
                "{response}"
            );
        }
    }

    #[test]
    fn a_calendar_in_a_home_that_freecal_cant_follow_is_an_answer_not_from_a_caldav_server() {
        let home = Url::parse("https://dav.example.org/alice/").unwrap();
        for href in ["", "<href>http://dav.example.org/alice/work/</href>"] {
            let response = one_response(&format!(
                "{href}<propstat><prop><resourcetype><collection/><C:calendar/></resourcetype></prop>\
                 <status>HTTP/1.1 200 OK</status></propstat>"
            ));
            assert!(
                matches!(
                    available_calendar(&home, first(&response)),
                    Err(CoreError::NotCalDavServer)
                ),
                "{href}"
            );
        }
    }

    #[test]
    fn a_homes_other_collections_are_no_calendars() {
        let home = Url::parse("https://dav.example.org/alice/").unwrap();
        let response = one_response(
            "<href>/alice/</href><propstat><prop><resourcetype><collection/></resourcetype></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
        );

        assert!(matches!(
            available_calendar(&home, first(&response)),
            Ok(None)
        ));
    }

    #[test]
    fn a_fetched_object_is_read_or_gone_or_an_answer_not_from_a_caldav_server() {
        let calendar = Url::parse("https://dav.example.org/alice/work/").unwrap();
        let found = one_response(
            "<href>/alice/work/a.ics</href><propstat><prop><getetag>\"1\"</getetag>\
             <C:calendar-data>BEGIN:VCALENDAR</C:calendar-data></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
        );
        let gone =
            one_response("<href>/alice/work/a.ics</href><status>HTTP/1.1 404 Not Found</status>");

        assert_eq!(
            fetched(&calendar, first(&found)).unwrap(),
            Some(ServerObject {
                href: "/alice/work/a.ics".to_owned(),
                etag: Some("\"1\"".to_owned()),
                data: "BEGIN:VCALENDAR".to_owned(),
            })
        );
        assert_eq!(fetched(&calendar, first(&gone)).unwrap(), None);
        for unreadable in [
            "<propstat><prop><C:calendar-data>BEGIN:VCALENDAR</C:calendar-data></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
            "<href>http://dav.example.org/alice/work/a.ics</href><propstat><prop>\
             <C:calendar-data>BEGIN:VCALENDAR</C:calendar-data></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
            "<href>/alice/work/a.ics</href><propstat><prop><getetag>\"1\"</getetag></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
            "<href>https://elsewhere.example/alice/work/a.ics</href><propstat><prop>\
             <C:calendar-data>BEGIN:VCALENDAR</C:calendar-data></prop>\
             <status>HTTP/1.1 200 OK</status></propstat>",
        ] {
            assert!(
                matches!(
                    fetched(&calendar, first(&one_response(unreadable))),
                    Err(CoreError::NotCalDavServer)
                ),
                "{unreadable}"
            );
        }
        for status in [403, 503, 507] {
            let refused = one_response(&format!(
                "<href>/alice/work/a.ics</href><status>HTTP/1.1 {status} No</status>"
            ));
            assert!(matches!(
                fetched(&calendar, first(&refused)),
                Err(CoreError::ServerRefused { status: told, .. }) if told == status
            ));
        }
    }

    /// What [`name_as_asked`] makes of `answered`, or the address left out.
    fn named(asked: &[&str], answered: &[&str]) -> std::result::Result<Vec<String>, String> {
        let calendar = Url::parse("https://dav.example.org/alice/work/").unwrap();
        let owned = |hrefs: &[&str]| hrefs.iter().map(|&href| href.to_owned()).collect();
        let (asked, mut answered): (Vec<String>, Vec<String>) = (owned(asked), owned(answered));
        match name_as_asked(&calendar, &asked, answered.iter_mut()) {
            Ok(()) => Ok(answered),
            Err(CoreError::ResourceLeftOut(href)) => Err(href),
            Err(error) => panic!("{error:?}"),
        }
    }

    #[test]
    fn a_resource_answered_in_another_form_of_its_address_is_the_one_asked_for() {
        for (asked, answered) in [
            ("/alice/work/a%40b.ics", "/alice/work/a@b.ics"),
            ("/alice/work/a@b.ics", "/alice/work/a%40b.ics"),
            ("/alice/work/a%2Fb.ics", "/alice/work/a%2fb.ics"),
            ("/alice/work/%61~.ics", "/alice/work/a%7E.ics"),
            ("/alice/work/a%20b.ics", "/alice/work/a b.ics"),
            ("/alice/work/%C3%BC.ics", "/alice/work/ü.ics"),
            (
                "/alice/work/a.ics",
                "https://DAV.example.org:443/alice/work/a.ics",
            ),
        ] {
            assert_eq!(named(&[asked], &[answered]).unwrap(), [asked]);
        }
    }

    #[test]
    fn a_resource_at_another_address_isnt_the_one_asked_for() {
        for (asked, answered) in [
            ("/alice/work/a%2Fb.ics", "/alice/work/a/b.ics"),
            ("/alice/work/a%2540b.ics", "/alice/work/a%40b.ics"),
            ("/alice/work/a+b.ics", "/alice/work/a%20b.ics"),
            ("/alice/work/a%3Fb.ics", "/alice/work/a?b.ics"),
            ("/alice/work/a.ics", "/alice/work/A.ics"),
        ] {
            assert_eq!(named(&[asked], &[answered]), Err(asked.to_owned()));
        }
    }

    /// A server may tell two forms apart: each answer is then the resource
    /// at just that address, and one that could be either is none of them.
    #[test]
    fn two_resources_whose_addresses_differ_in_what_is_encoded_stay_two() {
        let both = ["/alice/work/a%40b.ics", "/alice/work/a@b.ics"];
        let swapped = [both[1], both[0]];
        assert_eq!(named(&both, &swapped).unwrap(), swapped);
        assert_eq!(named(&both, &both[..1]), Err(both[1].to_owned()));
        assert_eq!(
            named(&both, &["/alice/work/%61@b.ics"]),
            Err(both[0].to_owned())
        );
    }

    /// A stored href is read by the rule of the answer it came from: one
    /// FreeCal won't follow or on another server isn't written to, where it
    /// was sent the write, with the password.
    #[test]
    fn a_stored_href_of_another_server_is_written_to_by_no_request() {
        let client = client("https://dav.example.org/");
        assert_eq!(
            client.object_url("/alice/work", "a.ics").unwrap().as_str(),
            "https://dav.example.org/alice/work/a.ics"
        );
        for href in [
            "https://elsewhere.example/alice/work/a.ics",
            "http://dav.example.org/alice/work/a.ics",
            "ftp://dav.example.org/alice/work/a.ics",
        ] {
            assert!(
                matches!(
                    client.object_url("/alice/work/", href),
                    Err(CoreError::NotCalDavServer)
                ),
                "{href}"
            );
        }
    }

    #[test]
    fn a_calendar_zone_freecal_cant_read_is_an_answer_not_from_a_caldav_server() {
        let zone = |text: &str| {
            parse(&format!(
                r#"<multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><response>
                   <propstat><prop><C:calendar-timezone>{text}</C:calendar-timezone></prop>
                   <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#
            ))
            .unwrap()
        };
        let without = parse(r#"<multistatus xmlns="DAV:"><response/></multistatus>"#).unwrap();
        let berlin = "BEGIN:VCALENDAR\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\nEND:VTIMEZONE\r\nEND:VCALENDAR\r\n";

        assert_eq!(
            calendar_zone(&without, chrono_tz::UTC).unwrap(),
            chrono_tz::UTC
        );
        assert_eq!(
            calendar_zone(&zone(berlin), chrono_tz::UTC).unwrap(),
            chrono_tz::Europe::Berlin
        );
        assert!(matches!(
            calendar_zone(&zone("not a calendar"), chrono_tz::UTC),
            Err(CoreError::NotCalDavServer)
        ));
    }

    #[test]
    fn only_a_strong_etag_names_the_text_written() {
        assert_eq!(strong_etag(" \"1-a\" "), Some("\"1-a\"".to_owned()));
        assert_eq!(strong_etag("W/\"1-a\""), None);
        assert_eq!(strong_etag(""), None);
    }

    #[test]
    fn malformed_xml_is_nothing() {
        assert_eq!(parse("<a><b></a>"), None);
        assert_eq!(parse("<html>Welcome"), None);
    }
}
