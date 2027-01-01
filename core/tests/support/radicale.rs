//! A real Radicale CalDAV server, started once per test run, and stand-ins
//! for servers that misbehave in ways Radicale doesn't.
//!
//! Radicale 3.6 to 3.8 must be installed for `python3`
//! (`pip install --user 'radicale>=3.6,<3.9'`), or for the Python that
//! `FREECAL_RADICALE_PYTHON` names. 3.9 refuses `hosts = 127.0.0.1:0`, by
//! which the tests get a free port; 3.5 answers 400 to an Event with
//! floating times.
//!
//! Tests that failed now and then with "Connection reset by peer" had more
//! connections open than Radicale took; [`RUN_RADICALE`] says how the server
//! is set up against that.

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use base64::Engine;
use quick_xml::Writer;
use tempfile::TempDir;

/// Runs Radicale and exits as soon as its standard input closes, which
/// happens when the test run ends, however it ends. So no server outlives
/// the run. Parallel tests open many connections at once: Radicale serves
/// them all (`max_connections = 0` in the config), and its listen queue
/// holds as many as the kernel allows, not Python's 5, past which a
/// connection was reset before Radicale read it.
const RUN_RADICALE: &str = "
import os, sys, threading, runpy, socket, socketserver
threading.Thread(target=lambda: (sys.stdin.read(), os._exit(0)), daemon=True).start()
socketserver.TCPServer.request_queue_size = socket.SOMAXCONN
sys.argv = ['radicale'] + sys.argv[1:]
runpy.run_module('radicale', run_name='__main__')
";

pub struct Radicale {
    dir: TempDir,
    url: String,
    /// How many users there are. Held while adding one, so that tests
    /// adding users at the same time don't mix up their lines.
    users: Mutex<usize>,
    /// Kept open: closing it stops the server.
    _stdin: Mutex<ChildStdin>,
    _process: Child,
}

/// A Radicale user, with a password of its own.
pub struct User {
    pub name: String,
    pub password: String,
}

impl Radicale {
    /// The server of this test run, started by the first test that needs it.
    /// Tests share it and keep apart by each using users of their own.
    pub fn shared() -> &'static Radicale {
        static SHARED: OnceLock<Radicale> = OnceLock::new();
        SHARED.get_or_init(Radicale::start)
    }

    fn start() -> Self {
        let dir = TempDir::new().expect("create Radicale's directory");
        std::fs::write(
            dir.path().join("users"),
            format!("{ADMIN}:{ADMIN_PASSWORD}\n"),
        )
        .unwrap();
        std::fs::write(dir.path().join("rights"), RIGHTS).unwrap();
        let config = dir.path().join("config");
        std::fs::write(
            &config,
            format!(
                "[server]\nhosts = 127.0.0.1:0\nmax_connections = 0\n\
                 [auth]\ntype = htpasswd\nhtpasswd_filename = {users}\n\
                 htpasswd_encryption = plain\ndelay = 0\n\
                 [rights]\ntype = from_file\nfile = {rights}\n\
                 [storage]\nfilesystem_folder = {storage}\n\
                 [logging]\nlevel = info\n",
                users = dir.path().join("users").display(),
                rights = dir.path().join("rights").display(),
                storage = dir.path().join("storage").display(),
            ),
        )
        .unwrap();
        let python =
            std::env::var("FREECAL_RADICALE_PYTHON").unwrap_or_else(|_| "python3".to_owned());
        let mut process = Command::new(&python)
            .args(["-c", RUN_RADICALE, "--config"])
            .arg(&config)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("start Radicale with {python}: {error}"));
        let stdin = process.stdin.take().unwrap();
        let mut log = BufReader::new(process.stderr.take().unwrap()).lines();
        // Radicale chose a free port and names it as it starts listening.
        let mut output = String::new();
        let address = loop {
            let line = log.next().and_then(Result::ok).unwrap_or_else(|| {
                panic!(
                    "Radicale didn't start; is a version from 3.6 to 3.8 installed for \
                     {python}? (pip install --user 'radicale>=3.6,<3.9') Its output:\n{output}"
                )
            });
            output.push_str(&line);
            output.push('\n');
            if let Some((_, rest)) = line.split_once("Listening on '") {
                break rest.split('\'').next().unwrap().to_owned();
            }
        };
        // Keep reading its log, so that Radicale never blocks writing it.
        std::thread::spawn(move || log.for_each(drop));
        Self {
            dir,
            url: format!("http://{address}/"),
            users: Mutex::new(0),
            _stdin: Mutex::new(stdin),
            _process: process,
        }
    }

    /// The server's root, which is also its CalDAV context path.
    pub fn url(&self) -> String {
        self.url.clone()
    }

    /// A new user, who can log in straight away.
    pub fn user(&self) -> User {
        self.user_named(|number| format!("user{number}"))
    }

    /// A new user whose name is an email address, `user<n>@example.com`.
    pub fn user_with_address(&self) -> User {
        self.user_named(|number| format!("user{number}@example.com"))
    }

    /// A new user named by `name` from a number no other user has.
    fn user_named(&self, name: impl Fn(usize) -> String) -> User {
        let mut users = self.users.lock().unwrap();
        *users += 1;
        let user = User {
            name: name(*users),
            password: format!("secret-of-user{users}"),
        };
        OpenOptions::new()
            .append(true)
            .open(self.dir.path().join("users"))
            .unwrap()
            .write_all(format!("{}:{}\n", user.name, user.password).as_bytes())
            .unwrap();
        user
    }
}

/// What a Calendar created on the server is like.
pub struct NewCalendar<'a> {
    /// Its name; none leaves the server's `displayname` unset.
    pub name: Option<&'a str>,
    pub colour: Option<&'a str>,
    /// The components it takes, such as `VEVENT`.
    pub components: &'a [&'a str],
    /// Its `calendar-timezone` (RFC 4791): an iCalendar object with one
    /// `VTIMEZONE`.
    pub timezone: Option<&'a str>,
}

impl Default for NewCalendar<'_> {
    fn default() -> Self {
        Self {
            name: None,
            colour: None,
            components: &["VEVENT"],
            timezone: None,
        }
    }
}

impl Radicale {
    /// Creates a Calendar for `user` on the server, as another app would,
    /// and returns its URL.
    pub fn create_calendar(&self, user: &User, calendar: NewCalendar) -> String {
        let url = format!(
            "{}{}/{}/",
            self.url,
            user.name,
            uuid::Uuid::new_v4().simple()
        );
        let status = self.request(user, "MKCALENDAR", &url, XML, mkcalendar_body(&calendar));
        assert_eq!(status, 201, "create a Calendar on Radicale");
        url
    }

    /// Creates a Calendar for `user` on the server that they may only read,
    /// and returns its URL.
    pub fn create_read_only_calendar(&self, user: &User, calendar: NewCalendar) -> String {
        // Logging in makes the user's principal, which holds their Calendars.
        let principal = format!("{}{}/", self.url, user.name);
        let status = self.request(user, "PROPFIND", &principal, XML, Vec::new());
        assert_eq!(status, 207, "log in to Radicale");
        let url = format!("{principal}read-only-{}/", uuid::Uuid::new_v4().simple());
        let admin = User {
            name: ADMIN.to_owned(),
            password: ADMIN_PASSWORD.to_owned(),
        };
        let status = self.request(&admin, "MKCALENDAR", &url, XML, mkcalendar_body(&calendar));
        assert_eq!(status, 201, "create a read-only Calendar on Radicale");
        url
    }

    /// Puts an Event, an iCalendar object, into a Calendar of `user` on the
    /// server, as another app would, under the name `name`, replacing any
    /// it holds there.
    pub fn put_event(&self, user: &User, calendar_url: &str, name: &str, ics: Vec<u8>) {
        let url = format!("{calendar_url}{name}.ics");
        let status = self.request(user, "PUT", &url, "text/calendar; charset=utf-8", ics);
        assert!(
            matches!(status, 201 | 204),
            "put an Event on Radicale: {status}"
        );
    }

    /// Writes an Event, an iCalendar object, straight into Radicale's
    /// storage as the object `name` of the Calendar at `calendar_url`,
    /// replacing any it holds there. So it holds what a server that checks
    /// less would take and Radicale refuses, such as a second object with a
    /// UID, or an object whose UID changed.
    pub fn write_event_file(&self, calendar_url: &str, name: &str, ics: Vec<u8>) {
        let path = calendar_url
            .strip_prefix(&self.url)
            .expect("a Calendar on this server");
        let file = self
            .dir
            .path()
            .join("storage/collection-root")
            .join(path)
            .join(format!("{name}.ics"));
        std::fs::write(file, ics).expect("write into Radicale's storage");
    }

    /// The names of the resources the Calendar at `calendar_url` holds in
    /// Radicale's storage, sorted, without `.ics`.
    pub fn event_names(&self, calendar_url: &str) -> Vec<String> {
        let path = calendar_url
            .strip_prefix(&self.url)
            .expect("a Calendar on this server");
        let dir = self.dir.path().join("storage/collection-root").join(path);
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("read Radicale's storage")
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().unwrap();
                name.strip_suffix(".ics").map(str::to_owned)
            })
            .collect();
        names.sort();
        names
    }

    /// The ETag and the iCalendar object of the Event `name` in a Calendar
    /// of `user`, as the server serves it.
    pub fn get_event(&self, user: &User, calendar_url: &str, name: &str) -> (String, String) {
        let url = format!("{calendar_url}{name}.ics");
        let mut response = self.send(user, "GET", &url, "text/plain", Vec::new());
        assert_eq!(response.status(), 200, "get an Event from Radicale");
        let etag = response.headers()["ETag"].to_str().unwrap().to_owned();
        (etag, response.body_mut().read_to_string().unwrap())
    }

    /// Deletes the Event `name` from a Calendar of `user` on the server, as
    /// another app would.
    pub fn delete_event(&self, user: &User, calendar_url: &str, name: &str) {
        let url = format!("{calendar_url}{name}.ics");
        let status = self.request(user, "DELETE", &url, XML, Vec::new());
        assert_eq!(status, 200, "delete an Event on Radicale");
    }

    /// The status the server answers a `GET` of `url` by `user` with.
    pub fn status_of(&self, user: &User, url: &str) -> u16 {
        self.request(user, "GET", url, "text/plain", Vec::new())
    }

    /// Deletes a Calendar of `user` on the server.
    pub fn delete_calendar(&self, user: &User, url: &str) {
        let status = self.request(user, "DELETE", url, XML, Vec::new());
        assert_eq!(status, 200, "delete a Calendar on Radicale");
    }

    fn request(
        &self,
        user: &User,
        method: &str,
        url: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> u16 {
        self.send(user, method, url, content_type, body)
            .status()
            .as_u16()
    }

    fn send(
        &self,
        user: &User,
        method: &str,
        url: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> ureq::http::Response<ureq::Body> {
        let credentials = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", user.name, user.password));
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .allow_non_standard_methods(true)
            .build()
            .new_agent();
        let request = ureq::http::Request::builder()
            .method(ureq::http::Method::from_bytes(method.as_bytes()).unwrap())
            .uri(url)
            .header("Authorization", format!("Basic {credentials}"))
            .header("Content-Type", content_type)
            .body(body)
            .unwrap();
        agent.run(request).unwrap()
    }
}

/// The user who may change every Calendar, to make those another user may
/// only read.
const ADMIN: &str = "admin";
const ADMIN_PASSWORD: &str = "secret-of-admin";

/// Radicale's `owner_only` rights, except that a user may only read their
/// own Calendars whose names start with `read-only-`, and the admin may do
/// anything.
const RIGHTS: &str = "\
[admin]
user: admin
collection: .*
permissions: RWrw

[root]
user: .+
collection:
permissions: R

[principal]
user: .+
collection: {user}
permissions: RW

[read-only]
user: .+
collection: {user}/read-only-[^/]+
permissions: r

[calendars]
user: .+
collection: {user}/[^/]+
permissions: rw
";

const XML: &str = "application/xml; charset=utf-8";

/// A `MKCALENDAR` request body (RFC 4791), written with the XML writer like
/// FreeCal's own requests, so that any name stays text.
fn mkcalendar_body(calendar: &NewCalendar) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer
        .create_element("C:mkcalendar")
        .with_attribute(("xmlns:D", "DAV:"))
        .with_attribute(("xmlns:C", "urn:ietf:params:xml:ns:caldav"))
        .with_attribute(("xmlns:I", "http://apple.com/ns/ical/"))
        .write_inner_content(|writer| {
            writer
                .create_element("D:set")
                .write_inner_content(|writer| {
                    writer
                        .create_element("D:prop")
                        .write_inner_content(|writer| {
                            if let Some(name) = calendar.name {
                                writer
                                    .create_element("D:displayname")
                                    .write_text_content(quick_xml::events::BytesText::new(name))?;
                            }
                            if let Some(colour) = calendar.colour {
                                writer
                                    .create_element("I:calendar-color")
                                    .write_text_content(quick_xml::events::BytesText::new(
                                        colour,
                                    ))?;
                            }
                            if let Some(timezone) = calendar.timezone {
                                writer
                                    .create_element("C:calendar-timezone")
                                    .write_text_content(quick_xml::events::BytesText::new(
                                        timezone,
                                    ))?;
                            }
                            writer
                                .create_element("C:supported-calendar-component-set")
                                .write_inner_content(|writer| {
                                    for component in calendar.components {
                                        writer
                                            .create_element("C:comp")
                                            .with_attribute(("name", *component))
                                            .write_empty()?;
                                    }
                                    Ok(())
                                })?;
                            Ok(())
                        })?;
                    Ok(())
                })?;
            Ok(())
        })
        .unwrap();
    writer.into_inner()
}

/// A server that answers every request with `response`, a whole HTTP
/// response as it goes over the wire. Returns its URL.
pub fn http_stub(response: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let response = response.to_owned();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            read_request(&mut stream);
            reply(&mut stream, response.as_bytes());
        }
    });
    url
}

/// A stand-in server that answers by path, from whole HTTP responses as
/// they go over the wire, and 404 for any other path. It records the
/// requests it gets.
pub struct RoutingStub {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl RoutingStub {
    pub fn new(routes: &[(&str, String)]) -> Self {
        Self::at("127.0.0.1", routes)
    }

    /// A stand-in server at `address`, an IP address of this computer.
    /// `127.0.0.2` stands for another computer: FreeCal takes it for one,
    /// and a request sent there by mistake is recorded.
    pub fn at(address: &str, routes: &[(&str, String)]) -> Self {
        let address: std::net::IpAddr = address.parse().unwrap();
        let listener = TcpListener::bind((address, 0)).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let routes: Vec<(String, String)> = routes
            .iter()
            .map(|(path, response)| (path.to_string(), response.clone()))
            .collect();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let request = read_request(&mut stream);
                let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                recorded.lock().unwrap().push(request);
                let response = routes
                    .iter()
                    .find(|(route, _)| *route == path)
                    .map(|(_, response)| response.as_str())
                    .unwrap_or("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                reply(&mut stream, response.as_bytes());
            }
        });
        Self { url, requests }
    }

    /// The request lines it got, such as `PROPFIND /dav/ HTTP/1.1`.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// A `207 Multi-Status` answer with `body`, a WebDAV `multistatus`.
pub fn multistatus(body: &str) -> String {
    format!(
        "HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

/// A redirect to `location`.
pub fn redirect(location: &str) -> String {
    format!("HTTP/1.1 301 Moved Permanently\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n")
}

/// Reads a whole request, so that closing the connection after answering
/// doesn't reset it, and returns its request line.
fn read_request(stream: &mut impl Read) -> String {
    read_whole_request(stream).0
}

/// The URL of a server that isn't there: nothing listens on its port.
pub fn closed_port_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);
    url
}

/// A stand-in for a server that keeps what Radicale refuses, such as a
/// resource holding several UIDs: a proxy in front of Radicale that passes
/// each request through and the answer back, with every `marker` in an
/// answer replaced by `replacement` except between
/// [`RewritingProxy::stop_rewriting`] and [`RewritingProxy::start_rewriting`].
/// It records the bodies of the requests it gets. Between
/// [`RewritingProxy::go_away`] and [`RewritingProxy::come_back`] it closes
/// each connection unanswered, as a server that can't be reached. After
/// [`RewritingProxy::drop_etags_of_writes`] it answers a `PUT` without the
/// ETag, as RFC 4791 §5.3.4 lets a server that changed the text it stored.
/// Between [`RewritingProxy::lose_answers_of_writes`] and
/// [`RewritingProxy::come_back`] it passes a `PUT` or `DELETE` on and
/// closes the connection unanswered, as one that breaks once the server has
/// written. After [`RewritingProxy::refuse_writes`] it refuses them itself.
/// [`RewritingProxy::hold_answer`] has it keep one answer back, as a slow
/// server's, and [`RewritingProxy::overload`] has it refuse some requests. After
/// [`RewritingProxy::store_another_form`] it changes the text
/// of a `PUT`, as a server that stores another form of what it gets.
/// [`RewritingProxy::answer_instead`] has it give an answer of the test's, and
/// [`RewritingProxy::leave_out`] has it leave a resource out of its answers.
pub struct RewritingProxy {
    pub url: String,
    bodies: Arc<Mutex<Vec<String>>>,
    rewriting: Arc<AtomicBool>,
    away: Arc<AtomicBool>,
    etagless_writes: Arc<AtomicBool>,
    lost_answers: Arc<AtomicBool>,
    refused_writes: Arc<AtomicBool>,
    overloaded: Arc<Mutex<Option<String>>>,
    instead: Arc<Mutex<Option<(String, String)>>>,
    left_out: Arc<Mutex<Option<String>>>,
    to_hold: Arc<Mutex<Option<ToHold>>>,
    stored_form: Arc<Mutex<Option<(String, String)>>>,
}

/// The answer a [`RewritingProxy`] is to keep back: the next to a request
/// whose body holds `text`.
struct ToHold {
    text: String,
    reached: mpsc::Sender<()>,
    released: mpsc::Receiver<()>,
}

/// An answer a [`RewritingProxy`] keeps back until this is dropped, while it
/// answers other requests.
pub struct HeldAnswer {
    reached: mpsc::Receiver<()>,
    _release: mpsc::Sender<()>,
}

impl HeldAnswer {
    /// Waits until the proxy has the answer, so what the server holds since
    /// isn't in it.
    pub fn wait(&self) {
        (self.reached)
            .recv_timeout(Duration::from_secs(10))
            .expect("the request whose answer is held");
    }
}

impl RewritingProxy {
    /// A proxy that passes every request and answer on unchanged, and
    /// records them.
    pub fn passthrough(radicale: &Radicale) -> Self {
        Self::new(radicale, "X-UNUSED", "X-UNUSED")
    }

    /// (new term, code only) A server that gives ETags but no sync token.
    pub fn without_sync_tokens(radicale: &Radicale) -> Self {
        Self::new(radicale, "sync-token>", "x-none>")
    }

    pub fn new(radicale: &Radicale, marker: &str, replacement: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let target = radicale.url();
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let recorded = bodies.clone();
        let rewriting = Arc::new(AtomicBool::new(true));
        let rewrites = rewriting.clone();
        let away = Arc::new(AtomicBool::new(false));
        let gone = away.clone();
        let etagless_writes = Arc::new(AtomicBool::new(false));
        let without_etags = etagless_writes.clone();
        let lost_answers = Arc::new(AtomicBool::new(false));
        let loses = lost_answers.clone();
        let refused_writes = Arc::new(AtomicBool::new(false));
        let refuses = refused_writes.clone();
        let overloaded = Arc::new(Mutex::new(None::<String>));
        let overloads = overloaded.clone();
        let instead = Arc::new(Mutex::new(None::<(String, String)>));
        let answers_instead = instead.clone();
        let left_out = Arc::new(Mutex::new(None::<String>));
        let leaves_out = left_out.clone();
        let to_hold = Arc::new(Mutex::new(None::<ToHold>));
        let holds = to_hold.clone();
        let stored_form = Arc::new(Mutex::new(None::<(String, String)>));
        let form = stored_form.clone();
        let (marker, replacement, proxy) = (marker.to_owned(), replacement.to_owned(), url.clone());
        std::thread::spawn(move || {
            // A fresh connection for each request: Radicale may close an
            // idle one, which a pooled request would fail on.
            let agent = ureq::Agent::config_builder()
                .max_idle_connections(0)
                .http_status_as_error(false)
                .allow_non_standard_methods(true)
                .max_redirects(0)
                .build()
                .new_agent();
            let answer = |mut stream: TcpStream| {
                if gone.load(Ordering::SeqCst) {
                    return;
                }
                let (request_line, headers, body) = read_whole_request(&mut stream);
                let text = String::from_utf8_lossy(&body).into_owned();
                let held = (holds.lock().unwrap()).take_if(|held| text.contains(&held.text));
                let overload = (overloads.lock().unwrap().as_ref())
                    .is_some_and(|overloaded| text.contains(overloaded));
                let instead = (answers_instead.lock().unwrap().clone())
                    .filter(|(asked, _)| text.contains(asked));
                let left_out = (leaves_out.lock().unwrap().clone())
                    .filter(|_| text.contains("calendar-multiget"));
                recorded.lock().unwrap().push(text);
                if let Some((_, answer)) = instead {
                    let head = format!(
                        "HTTP/1.1 207 Multi-Status\r\nContent-Type: application/xml\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n",
                        answer.len()
                    );
                    reply(&mut stream, head.as_bytes());
                    reply(&mut stream, answer.as_bytes());
                    return;
                }
                if overload {
                    reply(
                        &mut stream,
                        b"HTTP/1.1 503 Service Unavailable\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let mut parts = request_line.split(' ');
                let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
                let writes = ["PUT", "DELETE"].contains(&method);
                if writes && refuses.load(Ordering::SeqCst) {
                    reply(
                        &mut stream,
                        b"HTTP/1.1 507 Insufficient Storage\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let drop_etag = method == "PUT" && without_etags.load(Ordering::SeqCst);
                let stored = form.lock().unwrap().clone();
                let body = match stored {
                    Some((sent, stored)) if method == "PUT" => (String::from_utf8(body).unwrap())
                        .replace(&sent, &stored)
                        .into_bytes(),
                    _ => body,
                };
                let mut request = ureq::http::Request::builder()
                    .method(ureq::http::Method::from_bytes(method.as_bytes()).unwrap())
                    .uri(format!("{}{}", target.trim_end_matches('/'), path));
                for (name, value) in &headers {
                    if !["host", "content-length", "connection"]
                        .contains(&name.to_ascii_lowercase().as_str())
                    {
                        request = request.header(name, value);
                    }
                }
                let mut response = agent.run(request.body(body).unwrap()).unwrap();
                if writes && loses.load(Ordering::SeqCst) {
                    return;
                }
                let mut answer = response.body_mut().read_to_string().unwrap_or_default();
                if rewrites.load(Ordering::SeqCst) {
                    answer = answer.replace(&marker, &replacement);
                }
                if let Some(name) = left_out {
                    answer = without_response(&answer, &name);
                }
                let mut head = format!("HTTP/1.1 {}\r\n", response.status());
                for (name, value) in response.headers() {
                    if ["content-length", "transfer-encoding", "connection"]
                        .contains(&name.as_str())
                        || (drop_etag && name.as_str() == "etag")
                    {
                        continue;
                    }
                    let value = value.to_str().unwrap_or_default().replace(&target, &proxy);
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str(&format!(
                    "Content-Length: {}\r\nConnection: close\r\n\r\n",
                    answer.len()
                ));
                if let Some(held) = held {
                    held.reached.send(()).expect("the test holds the answer");
                    // Released by the drop of the other end.
                    assert!(held.released.recv().is_err());
                }
                reply(&mut stream, head.as_bytes());
                reply(&mut stream, answer.as_bytes());
            };
            // Each connection has its own thread, so that a held answer holds
            // back no other.
            std::thread::scope(|scope| {
                for stream in listener.incoming().flatten() {
                    scope.spawn(|| answer(stream));
                }
            });
        });
        Self {
            url,
            bodies,
            rewriting,
            away,
            etagless_writes,
            lost_answers,
            refused_writes,
            overloaded,
            instead,
            left_out,
            to_hold,
            stored_form,
        }
    }

    /// (new term, code only) Answers each request whose body holds `text` with
    /// the `multistatus` text `answer` from now on, without passing it on.
    pub fn answer_instead(&self, text: &str, answer: &str) {
        *self.instead.lock().unwrap() = Some((text.to_owned(), answer.to_owned()));
    }

    /// Passes the requests of [`Self::answer_instead`] on again.
    pub fn answer_again(&self) {
        *self.instead.lock().unwrap() = None;
    }

    /// (new term, code only) Leaves the resource `name` out of each answer to
    /// a `calendar-multiget` from now on, without a word.
    pub fn leave_out(&self, name: &str) {
        *self.left_out.lock().unwrap() = Some(name.to_owned());
    }

    /// (new term, code only) Passes on all of each answer again after
    /// [`Self::leave_out`].
    pub fn leave_out_nothing(&self) {
        *self.left_out.lock().unwrap() = None;
    }

    /// Answers each request whose body holds `text` with 503 (Service
    /// Unavailable) from now on, without passing it on.
    pub fn overload(&self, text: &str) {
        *self.overloaded.lock().unwrap() = Some(text.to_owned());
    }

    /// Keeps back the answer to the next request whose body holds `text`.
    pub fn hold_answer(&self, text: &str) -> HeldAnswer {
        let (reached, when_reached) = mpsc::channel();
        let (release, released) = mpsc::channel();
        *self.to_hold.lock().unwrap() = Some(ToHold {
            text: text.to_owned(),
            reached,
            released,
        });
        HeldAnswer {
            reached: when_reached,
            _release: release,
        }
    }

    /// Answers each `PUT` without its ETag from now on.
    pub fn drop_etags_of_writes(&self) {
        self.etagless_writes.store(true, Ordering::SeqCst);
    }

    /// Has each `PUT` store its text with every `sent` replaced by `stored` from
    /// now on, and answers it without its ETag.
    pub fn store_another_form(&self, sent: &str, stored: &str) {
        *self.stored_form.lock().unwrap() = Some((sent.to_owned(), stored.to_owned()));
        self.drop_etags_of_writes();
    }

    /// Closes each connection unanswered from now on.
    pub fn go_away(&self) {
        self.away.store(true, Ordering::SeqCst);
    }

    /// Passes each `PUT` and `DELETE` on and its answer not back from now on.
    pub fn lose_answers_of_writes(&self) {
        self.lost_answers.store(true, Ordering::SeqCst);
    }

    /// Answers each `PUT` and `DELETE` with 507 (Insufficient Storage) from now
    /// on, without passing it on.
    pub fn refuse_writes(&self) {
        self.refused_writes.store(true, Ordering::SeqCst);
    }

    /// Passes requests and answers through again.
    pub fn come_back(&self) {
        self.away.store(false, Ordering::SeqCst);
        self.lost_answers.store(false, Ordering::SeqCst);
        *self.overloaded.lock().unwrap() = None;
    }

    /// Passes answers back unchanged from now on.
    pub fn stop_rewriting(&self) {
        self.rewriting.store(false, Ordering::SeqCst);
    }

    /// Rewrites answers again from now on.
    pub fn start_rewriting(&self) {
        self.rewriting.store(true, Ordering::SeqCst);
    }

    /// How many requests it got whose body holds `text`.
    pub fn requests_holding(&self, text: &str) -> usize {
        let bodies = self.bodies.lock().unwrap();
        bodies.iter().filter(|body| body.contains(text)).count()
    }
}

/// The `multistatus` text `answer` without the `response` about the resource
/// `name`, if it holds one.
fn without_response(answer: &str, name: &str) -> String {
    let end = "</response>";
    (answer.split_inclusive(end))
        .map(|part| match part.find("<response>") {
            Some(start) if part.contains(&format!("/{name}.ics</href>")) => &part[..start],
            _ => part,
        })
        .collect()
}

/// Writes `bytes` to the client.
fn reply(stream: &mut impl Write, bytes: &[u8]) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a client that hung up is the test's to notice, from what it read"
    )]
    let _ = stream.write_all(bytes);
}

/// Reads a whole request: its request line, its headers and its body.
fn read_whole_request(stream: &mut impl Read) -> (String, Vec<(String, String)>, Vec<u8>) {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a short request reads as empty, which the test's assertions catch"
    )]
    let _ = reader.read_line(&mut request_line);
    let mut headers = Vec::new();
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 0) && line != "\r\n" {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
        line.clear();
    }
    let length = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a short request reads as empty, which the test's assertions catch"
    )]
    let _ = reader.read_exact(&mut body);
    (request_line.trim_end().to_owned(), headers, body)
}
