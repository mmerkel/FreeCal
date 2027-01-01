use serde::{Deserialize, Serialize};

use crate::logged::logged;
use crate::{AccountId, CalendarId, KeyringError};

/// What changed since a read, for a change refused as a Stale Edit
/// ([`CoreError::ChangedSinceRead`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Meanwhile {
    /// The Event changed: the Occurrence read, or for a change in a wider
    /// scope any of the Event's Event Entries, an Exception made or deleted
    /// since included.
    Changed,
    /// The Event Entry changed was deleted: a single Event, an Exception,
    /// or a Recurring Event. An Occurrence its rule no longer gives is
    /// `Changed`.
    Deleted,
    /// The Snapshot the read was made at is one the Local Store can't tell
    /// the Event at: older than the History Horizon (ADR 0023, "Keeping and
    /// dropping"), or newer than the newest made, the Occurrence Reference
    /// being untrusted.
    Unknown,
}

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("the Local Store failed: {0}")]
    Store(#[source] rusqlite::Error),
    #[error("the data directory failed: {0}")]
    DataDirectory(#[from] std::io::Error),
    #[error("another running FreeCal has the Local Store open")]
    LocalStoreInUse,
    #[error("there is no Account {0:?}")]
    AccountNotFound(AccountId),
    #[error("there is no Calendar {0:?}")]
    CalendarNotFound(CalendarId),
    #[error("Calendar {0:?} is read-only")]
    CalendarReadOnly(CalendarId),
    #[error("the Event has guests, so FreeCal doesn't change it")]
    EventHasGuests,
    #[error("there is no such Event")]
    EventNotFound,
    /// A Stale Edit, always refused (ADR 0027): a change handed an
    /// Occurrence Reference whose Occurrence changed since the Snapshot it
    /// was read at, or was deleted since, or read at a Snapshot the Local
    /// Store can't tell it at; or, for a change in a wider scope, which
    /// writes Exceptions the reference doesn't cover, where any of the
    /// Event's Event Entries changed since the Scope Prompt's Snapshot, or
    /// where the Local Store can't tell them at that Snapshot.
    #[error("the Event changed or was deleted since it was read: {0:?}")]
    ChangedSinceRead(Meanwhile),
    #[error("an Event can't end before it starts")]
    EndBeforeStart,
    /// Also a rule an edit made that FreeCal can't expand, such as one
    /// whose end moved before its start.
    #[error(
        "a repeat rule needs an interval and a count of at least 1, and can't end before it starts"
    )]
    InvalidRepeat,
    #[error("the Event has no such Occurrence")]
    OccurrenceNotFound,
    /// A change of all events that moves them to another day, from an
    /// Occurrence other than the first (ticket 259).
    #[error("only the first Occurrence can move all events to another day")]
    DayOnlyFromFirst,
    #[error("a Calendar needs a name")]
    EmptyCalendarName,
    #[error("{0:?} is not a colour of the form #rrggbb")]
    InvalidColour(String),
    #[error("the Local Account cannot be removed")]
    LocalAccountCannotBeRemoved,
    #[error(
        "the Local Store was written by a newer FreeCal \
         (schema {found}, this build knows {known})"
    )]
    NewerLocalStore { found: i64, known: i64 },
    #[error("a sidebar width must be a positive number")]
    InvalidSidebarWidth,
    #[error("{file:?} couldn't be read")]
    ImportUnreadable { file: String },
    #[error("{file:?} is not an iCalendar file FreeCal can read")]
    ImportNotCalendar { file: String },
    #[error("{file:?} has no .ics files")]
    ImportZipWithoutCalendars { file: String },
    #[error("{file:?} is larger than an import may be")]
    ImportTooLarge { file: String },
    #[error("Account {0:?} gets its Calendars from its server")]
    NotLocalAccount(AccountId),
    #[error("Calendar {0:?} comes from a server and is removed, not deleted")]
    NotLocalCalendar(CalendarId),
    #[error("Calendar {0:?} is a Local Calendar and is deleted, not removed")]
    NotServerCalendar(CalendarId),
    /// The URL is the frontend's, untrusted.
    #[error("the Account's server doesn't offer the Calendar {0:?}, or it was added already")]
    CalendarNotAvailable(String),
    /// An address that isn't `https://`, nor `http://` to this computer
    /// itself. Both errors leave the address out, which may hold a password.
    #[error("a server's address must start with https://, so that the password is encrypted")]
    InvalidServerUrl,
    #[error("a server's address must not contain a username or password")]
    ServerUrlWithLogin,
    #[error("the server didn't accept the username and password")]
    WrongCredentials,
    /// `connected` if a connection to it was made, so that the request may
    /// have arrived and only its answer be lost.
    #[error("the server couldn't be reached: {why}")]
    ServerUnreachable { why: String, connected: bool },
    #[error("no secure connection to the server could be made: {0}")]
    SecureConnectionFailed(String),
    #[error("the server answered, but not as a CalDAV server")]
    NotCalDavServer,
    /// (new term, code only) The server's answer neither holds the resource at
    /// this address, untrusted, that FreeCal asked for, nor says it is gone.
    #[error("the server's answer leaves out the resource {} FreeCal asked for", logged(.0))]
    ResourceLeftOut(String),
    /// `message` is the server's own text, untrusted, made plain by
    /// [`crate::caldav`].
    #[error("the server refused with status {status}: {message:?}")]
    ServerRefused { status: u16, message: String },
    /// The server doesn't let the user change a Calendar's Events: it
    /// refused a write for want of privileges, or reports the Calendar
    /// read-only while it has something to send.
    #[error("the server doesn't allow changes to the Calendar")]
    WritesRefused,
    /// "Send" on a Calendar the Mass-Change Guard doesn't pause, or no longer.
    #[error("the Calendar isn't paused")]
    CalendarNotPaused,
    #[error("the system keyring couldn't be used: {0}")]
    KeyringUnavailable(KeyringError),
    #[error("the system keyring has no password for the Account")]
    PasswordNotInKeyring,
    /// A redirect is followed only within the server the user named, and
    /// never to an address the password may not be sent to. This one is told
    /// without the login inside it (`caldav::told_redirect`).
    #[error("the server redirected to an address FreeCal doesn't follow: {0}")]
    RedirectedElsewhere(url::Url),
}

/// SQLite reporting the Local Store's file damaged stops FreeCal, as a
/// Local Store Malfunction does (ADR 0021, case 1): nothing is sent or
/// written from a store that went wrong.
impl From<rusqlite::Error> for CoreError {
    fn from(error: rusqlite::Error) -> Self {
        if let Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase) =
            error.sqlite_error_code()
        {
            panic!("Local Store Malfunction: SQLite reports its file damaged: {error}");
        }
        CoreError::Store(error)
    }
}

impl CoreError {
    /// What the frontend is told: a code it translates, never this English
    /// text, which is for logs.
    pub fn code(&self) -> ErrorCode {
        match self {
            CoreError::Store(_) => ErrorCode::LocalStoreFailed,
            CoreError::DataDirectory(_) => ErrorCode::DataDirectoryFailed,
            CoreError::LocalStoreInUse => ErrorCode::LocalStoreInUse,
            CoreError::AccountNotFound(_) => ErrorCode::AccountNotFound,
            CoreError::CalendarNotFound(_) => ErrorCode::CalendarNotFound,
            CoreError::CalendarReadOnly(_) => ErrorCode::CalendarReadOnly,
            CoreError::EventHasGuests => ErrorCode::EventHasGuests,
            CoreError::EventNotFound => ErrorCode::EventNotFound,
            CoreError::ChangedSinceRead(meanwhile) => ErrorCode::ChangedSinceRead {
                meanwhile: *meanwhile,
            },
            CoreError::EndBeforeStart => ErrorCode::EndBeforeStart,
            CoreError::InvalidRepeat => ErrorCode::InvalidRepeat,
            CoreError::OccurrenceNotFound => ErrorCode::OccurrenceNotFound,
            CoreError::DayOnlyFromFirst => ErrorCode::DayOnlyFromFirst,
            CoreError::EmptyCalendarName => ErrorCode::EmptyCalendarName,
            CoreError::InvalidColour(_) => ErrorCode::InvalidColour,
            CoreError::LocalAccountCannotBeRemoved => ErrorCode::LocalAccountCannotBeRemoved,
            CoreError::NewerLocalStore { .. } => ErrorCode::NewerLocalStore,
            CoreError::InvalidSidebarWidth => ErrorCode::InvalidSidebarWidth,
            CoreError::ImportUnreadable { file } => {
                ErrorCode::ImportUnreadable { file: file.clone() }
            }
            CoreError::ImportNotCalendar { file } => {
                ErrorCode::ImportNotCalendar { file: file.clone() }
            }
            CoreError::ImportZipWithoutCalendars { file } => {
                ErrorCode::ImportZipWithoutCalendars { file: file.clone() }
            }
            CoreError::ImportTooLarge { file } => ErrorCode::ImportTooLarge { file: file.clone() },
            CoreError::NotLocalAccount(_) => ErrorCode::NotLocalAccount,
            CoreError::NotLocalCalendar(_) => ErrorCode::NotLocalCalendar,
            CoreError::NotServerCalendar(_) => ErrorCode::NotServerCalendar,
            CoreError::CalendarNotAvailable(_) => ErrorCode::CalendarNotAvailable,
            CoreError::InvalidServerUrl => ErrorCode::InvalidServerUrl,
            CoreError::ServerUrlWithLogin => ErrorCode::ServerUrlWithLogin,
            CoreError::WrongCredentials => ErrorCode::WrongCredentials,
            CoreError::ServerUnreachable { .. } => ErrorCode::ServerUnreachable,
            CoreError::SecureConnectionFailed(_) => ErrorCode::SecureConnectionFailed,
            CoreError::NotCalDavServer => ErrorCode::NotCalDavServer,
            CoreError::ResourceLeftOut(_) => ErrorCode::ResourceLeftOut,
            CoreError::ServerRefused { status, message } => ErrorCode::ServerRefused {
                status: *status,
                message: message.clone(),
            },
            CoreError::WritesRefused => ErrorCode::WritesRefused,
            CoreError::CalendarNotPaused => ErrorCode::CalendarNotPaused,
            CoreError::KeyringUnavailable(_) => ErrorCode::KeyringUnavailable,
            CoreError::PasswordNotInKeyring => ErrorCode::PasswordNotInKeyring,
            CoreError::RedirectedElsewhere(url) => ErrorCode::RedirectedElsewhere {
                url: url.to_string(),
            },
        }
    }
}

/// A failure as it crosses the application interface: a code the frontend
/// translates through its i18n layer, with the names of files it is about.
/// Most codes stand for a [`CoreError`]; the last ones are failures of the
/// shell's own commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "code", rename_all = "camelCase")]
pub enum ErrorCode {
    /// The Local Store couldn't be read or written, as when it is damaged.
    LocalStoreFailed,
    DataDirectoryFailed,
    LocalStoreInUse,
    AccountNotFound,
    CalendarNotFound,
    CalendarReadOnly,
    /// An Event with guests is read-only (spec: "Attendees").
    EventHasGuests,
    EventNotFound,
    /// A change refused as a Stale Edit, with what changed meanwhile.
    ChangedSinceRead {
        meanwhile: Meanwhile,
    },
    EndBeforeStart,
    InvalidRepeat,
    OccurrenceNotFound,
    DayOnlyFromFirst,
    EmptyCalendarName,
    InvalidColour,
    LocalAccountCannotBeRemoved,
    NewerLocalStore,
    InvalidSidebarWidth,
    /// A file to import couldn't be read, or a `.zip` is damaged. `file` is
    /// the file's name, untrusted like every name.
    ImportUnreadable {
        file: String,
    },
    /// A file to import, or an `.ics` file in a `.zip` to import, isn't an
    /// iCalendar file FreeCal can read. `file` names it, an `.ics` in a
    /// `.zip` as `takeout.zip/Calendar/Work.ics`.
    ImportNotCalendar {
        file: String,
    },
    /// A `.zip` to import has no `.ics` files.
    ImportZipWithoutCalendars {
        file: String,
    },
    /// A file to import is larger than `MAX_IMPORT_SIZE`, or a `.zip` to
    /// import has more entries than `MAX_IMPORT_ENTRIES` or unpacks larger.
    ImportTooLarge {
        file: String,
    },
    /// Calendars can be created only in the Local Account; a server
    /// Account's come from its server.
    NotLocalAccount,
    /// A server Account's Calendar is removed from FreeCal, which leaves it
    /// on the server, rather than deleted.
    NotLocalCalendar,
    /// A Local Calendar is deleted rather than removed: it has no server to
    /// stay on.
    NotServerCalendar,
    /// A Calendar to add isn't among the Account's Available Calendars: its
    /// server no longer offers it, or it was added already.
    CalendarNotAvailable,
    /// A server's address isn't an `https://` URL, nor an `http://` one of
    /// this computer itself.
    InvalidServerUrl,
    /// A server's address has a username or a password inside it.
    ServerUrlWithLogin,
    /// The server didn't accept the username and password.
    WrongCredentials,
    /// The server couldn't be reached at the network level: no such host,
    /// connection refused, or no answer in time.
    ServerUnreachable,
    /// No secure connection could be made, as when the server's certificate
    /// isn't trusted.
    SecureConnectionFailed,
    /// The server answered, but not as a CalDAV server.
    NotCalDavServer,
    /// The server's answer left out a resource FreeCal asked for, without
    /// saying that it is gone.
    ResourceLeftOut,
    /// The server answered with an error `status`. `message` is the
    /// server's own text, untrusted and only ever shown as text: plain, on
    /// one line, at most 200 characters, empty unless the server sent plain
    /// text.
    ServerRefused {
        status: u16,
        message: String,
    },
    /// The server doesn't let the user change a Calendar's Events, though
    /// it has something to send: it refused a write, or reports the
    /// Calendar read-only.
    WritesRefused,
    /// "Send" on a Calendar that isn't paused, or no longer.
    CalendarNotPaused,
    /// There is no working system keyring to keep a password in, or it
    /// stayed locked.
    KeyringUnavailable,
    /// The system keyring has no password for a server Account, as when
    /// the user deleted it there.
    PasswordNotInKeyring,
    /// The server sent FreeCal on to an address where it doesn't take the
    /// password, on another server, unencrypted or with a login inside.
    /// `url` is that address without the login. It comes from the server,
    /// untrusted, and is ASCII, as a parsed URL is written.
    RedirectedElsewhere {
        url: String,
    },
    /// The window asked to preview or run an import before a file was
    /// picked, or after it was run or discarded.
    NoFileToImport,
    /// The window asked to open a link that isn't `http(s)://` or `mailto:`.
    LinkNotAllowed,
    /// The system couldn't open a link in the browser.
    LinkNotOpened,
    /// The window couldn't be shown.
    WindowNotShown,
    /// The user or the desktop refused to start FreeCal at login.
    StartAtLoginRefused,
    /// Starting FreeCal at login couldn't be turned on or off.
    StartAtLoginFailed,
}

impl ErrorCode {
    /// A code read back from the Local Store, untrusted: the server's text
    /// made plain again as [`ErrorCode::ServerRefused`] promises, the
    /// `url` of a [`ErrorCode::RedirectedElsewhere`] without a login, and
    /// none where that isn't a server's address.
    pub(crate) fn checked(self) -> Option<Self> {
        Some(match self {
            ErrorCode::ServerRefused { status, message } => ErrorCode::ServerRefused {
                status,
                message: crate::caldav::plain_message(&message),
            },
            ErrorCode::RedirectedElsewhere { url } => ErrorCode::RedirectedElsewhere {
                url: crate::caldav::told_redirect(url::Url::parse(&url).ok()?)?.to_string(),
            },
            code => code,
        })
    }

    /// Every code, for the generated TypeScript samples.
    #[cfg(test)]
    pub(crate) fn all() -> Vec<ErrorCode> {
        let file = || "takeout.zip/Calendar/Work.ics".to_owned();
        vec![
            ErrorCode::LocalStoreFailed,
            ErrorCode::DataDirectoryFailed,
            ErrorCode::LocalStoreInUse,
            ErrorCode::AccountNotFound,
            ErrorCode::CalendarNotFound,
            ErrorCode::CalendarReadOnly,
            ErrorCode::EventHasGuests,
            ErrorCode::EventNotFound,
            ErrorCode::ChangedSinceRead {
                meanwhile: Meanwhile::Changed,
            },
            ErrorCode::ChangedSinceRead {
                meanwhile: Meanwhile::Deleted,
            },
            ErrorCode::ChangedSinceRead {
                meanwhile: Meanwhile::Unknown,
            },
            ErrorCode::EndBeforeStart,
            ErrorCode::InvalidRepeat,
            ErrorCode::OccurrenceNotFound,
            ErrorCode::DayOnlyFromFirst,
            ErrorCode::EmptyCalendarName,
            ErrorCode::InvalidColour,
            ErrorCode::LocalAccountCannotBeRemoved,
            ErrorCode::NewerLocalStore,
            ErrorCode::InvalidSidebarWidth,
            ErrorCode::ImportUnreadable { file: file() },
            ErrorCode::ImportNotCalendar { file: file() },
            ErrorCode::ImportZipWithoutCalendars { file: file() },
            ErrorCode::ImportTooLarge { file: file() },
            ErrorCode::NotLocalAccount,
            ErrorCode::NotLocalCalendar,
            ErrorCode::NotServerCalendar,
            ErrorCode::CalendarNotAvailable,
            ErrorCode::InvalidServerUrl,
            ErrorCode::ServerUrlWithLogin,
            ErrorCode::WrongCredentials,
            ErrorCode::ServerUnreachable,
            ErrorCode::SecureConnectionFailed,
            ErrorCode::NotCalDavServer,
            ErrorCode::ResourceLeftOut,
            ErrorCode::ServerRefused {
                status: 403,
                message: "Access to the requested resource forbidden.".to_owned(),
            },
            ErrorCode::WritesRefused,
            ErrorCode::CalendarNotPaused,
            ErrorCode::KeyringUnavailable,
            ErrorCode::PasswordNotInKeyring,
            ErrorCode::RedirectedElsewhere {
                url: "https://caldav.example.org/dav/".to_owned(),
            },
            ErrorCode::NoFileToImport,
            ErrorCode::LinkNotAllowed,
            ErrorCode::LinkNotOpened,
            ErrorCode::WindowNotShown,
            ErrorCode::StartAtLoginRefused,
            ErrorCode::StartAtLoginFailed,
        ]
    }
}

impl From<CoreError> for ErrorCode {
    fn from(error: CoreError) -> Self {
        error.code()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failed sync writes it to the Log.
    #[test]
    fn a_resource_left_out_names_its_address_in_one_short_line() {
        let href = format!("/work/a\nERROR forged{}", "x".repeat(500));

        let line = CoreError::ResourceLeftOut(href).to_string();

        assert!(line.contains(r#""/work/a\nERROR forgedxx"#), "{line}");
        assert!(!line.contains('\n'));
        assert!(line.len() < 300);
    }
}
