mod support;

use freecal_core::{CoreError, ErrorCode, Provider, ServerLogin, Signal, StartedBy, SyncStatus};
use support::radicale::{Radicale, RoutingStub, closed_port_url, http_stub, multistatus, redirect};
use support::{Harness, account_sync_status, add_account_with_calendar, login};

/// Every Log line this thread wrote, at any Log Level.
mod captured_log {
    use std::cell::RefCell;
    use std::sync::Once;

    thread_local! {
        static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    struct Capture;

    impl log::Log for Capture {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }

        fn log(&self, record: &log::Record) {
            let line = record.args().to_string();
            LINES.with(|lines| lines.borrow_mut().push(line));
        }

        fn flush(&self) {}
    }

    /// Starts capturing this thread's Log lines, forgetting earlier ones.
    pub(crate) fn start() {
        static INSTALL: Once = Once::new();
        INSTALL.call_once(|| {
            log::set_logger(&Capture).unwrap();
            log::set_max_level(log::LevelFilter::Trace);
        });
        LINES.with(|lines| lines.borrow_mut().clear());
    }

    /// The Log lines this thread wrote since [`start`].
    pub(crate) fn lines() -> Vec<String> {
        LINES.with(|lines| lines.borrow().clone())
    }
}

#[test]
fn adding_an_account_checks_its_credentials_and_keeps_its_password_in_the_keyring() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let core = harness.open();

    let account = core
        .add_caldav_account(&login(&radicale.url(), &user.name, &user.password))
        .unwrap()
        .account;

    assert_eq!(account.provider, Provider::CalDav);
    assert_eq!(
        account.server,
        Some(ServerLogin {
            url: radicale.url(),
            username: user.name.clone(),
        })
    );
    assert_eq!(core.list_accounts().unwrap()[1], account);
    assert_eq!(harness.keyring.secrets(), vec![user.password.clone()]);
    assert_eq!(harness.signals.received(), vec![Signal::CalendarsChanged]);
}

#[test]
fn an_added_account_is_still_there_after_a_relaunch() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let account = harness
        .open()
        .add_caldav_account(&login(&radicale.url(), &user.name, &user.password))
        .unwrap()
        .account;

    let accounts = harness.open().list_accounts().unwrap();

    assert_eq!(accounts[1], account);
}

#[test]
fn the_password_is_never_written_to_the_local_store() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    harness
        .open()
        .add_caldav_account(&login(&radicale.url(), &user.name, &user.password))
        .unwrap();

    assert!(!harness.data_dir_contains(user.password.as_bytes()));
}

#[test]
fn a_wrong_password_stores_nothing() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&radicale.url(), &user.name, "wrong"));

    assert!(matches!(result, Err(CoreError::WrongCredentials)));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn an_unknown_user_stores_nothing() {
    let radicale = Radicale::shared();
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&radicale.url(), "nobody", "secret"));

    assert!(matches!(result, Err(CoreError::WrongCredentials)));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn an_unreachable_server_stores_nothing() {
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&closed_port_url(), "alice", "secret"));

    assert!(matches!(result, Err(CoreError::ServerUnreachable(_))));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn a_failed_secure_connection_stores_nothing() {
    // The stub answers a TLS handshake with plain HTTP.
    let url = http_stub("HTTP/1.1 200 OK\r\n\r\n").replace("http://", "https://");
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&url, "alice", "secret"));

    assert!(
        matches!(result, Err(CoreError::SecureConnectionFailed(_))),
        "{result:?}"
    );
    assert_nothing_stored(&harness, &core);
}

#[test]
fn without_a_working_keyring_adding_an_account_fails_and_stores_nothing() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    harness.keyring.break_it();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&radicale.url(), &user.name, &user.password));

    assert!(matches!(result, Err(CoreError::KeyringUnavailable(_))));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn a_server_refusing_the_request_stores_nothing() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let other = radicale.user();
    let harness = Harness::new();
    let core = harness.open();

    // Radicale lets each user see only their own collections.
    let url = format!("{}{}/", radicale.url(), other.name);
    let result = core.add_caldav_account(&login(&url, &user.name, &user.password));

    assert!(matches!(
        result,
        Err(CoreError::ServerRefused { status: 403, .. })
    ));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn a_server_that_isnt_a_caldav_server_stores_nothing() {
    let url = http_stub("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n<html>Welcome</html>");
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&url, "alice", "secret"));

    assert!(matches!(result, Err(CoreError::NotCalDavServer)));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn only_https_urls_are_servers() {
    let harness = Harness::new();
    let core = harness.open();

    for url in [
        "ftp://example.org/dav/",
        "example.org",
        "",
        "file:///etc/passwd",
        "http://localhost.example.org/",
        "http://127.0.0.1.example.org/",
        "http://192.168.1.5:5232/",
    ] {
        let result = core.add_caldav_account(&login(url, "alice", "secret"));

        assert!(
            matches!(result, Err(CoreError::InvalidServerUrl)),
            "{url:?} gave {result:?}"
        );
    }
    assert_nothing_stored(&harness, &core);
}

#[test]
fn an_address_without_encryption_is_refused_before_any_request() {
    let server = RoutingStub::at("127.0.0.2", &[]);
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&server.url, "alice", "secret"))
        .unwrap_err();

    assert_eq!(error.code(), ErrorCode::InvalidServerUrl);
    assert!(server.requests().is_empty(), "no request is sent");
    assert_nothing_stored(&harness, &core);
}

#[test]
fn this_computer_itself_needs_no_encryption() {
    let four = RoutingStub::new(&[]);
    let six = RoutingStub::at("::1", &[]);
    for (server, url) in [
        (&four, four.url.clone()),
        (&four, four.url.replace("127.0.0.1", "localhost")),
        (&six, six.url.clone()),
    ] {
        let harness = Harness::new();
        let asked_before = server.requests().len();

        let result = harness
            .open()
            .add_caldav_account(&login(&url, "alice", "secret"));

        // The stub's answer: it was asked.
        assert!(
            matches!(result, Err(CoreError::ServerRefused { status: 404, .. })),
            "{url} gave {result:?}"
        );
        assert!(server.requests().len() > asked_before, "{url}");
    }
}

#[test]
fn a_stored_address_freecal_refuses_is_not_connected_to() {
    let server = RoutingStub::at("127.0.0.2", &[]);
    let with_login = server.url.replace("http://", "https://bob:hunter2@");
    for (url, code) in [
        (&server.url, ErrorCode::InvalidServerUrl),
        (&with_login, ErrorCode::ServerUrlWithLogin),
    ] {
        let harness = Harness::new();
        let core = harness.open();
        let (account, _) = add_account_with_calendar(&core, Radicale::shared());
        harness.arrange_local_store(&format!(
            "UPDATE account SET url = '{url}' WHERE id = {}",
            account.0
        ));
        captured_log::start();

        let error = core.sync_account(account, StartedBy::User).unwrap_err();

        assert_eq!(error.code(), code);
        assert_eq!(
            account_sync_status(&core, account).report.status,
            SyncStatus::SyncError { error: code }
        );
        assert!(server.requests().is_empty(), "no request is sent");
        let told = format!(
            "{error} {error:?} {:?} {:?}",
            core.list_accounts().unwrap(),
            captured_log::lines()
        );
        assert!(!told.contains("hunter2"), "{told}");
    }
}

#[test]
fn an_address_with_a_login_inside_is_refused_and_kept_nowhere() {
    let server = RoutingStub::new(&[]);
    for (inside, kept_out) in [
        ("bob:hunter2@", "hunter2"),
        (":hunter2@", "hunter2"),
        ("bobby-tables@", "bobby-tables"),
    ] {
        let harness = Harness::new();
        let core = harness.open();
        let login = login(
            &server.url.replace("http://", &format!("http://{inside}")),
            "alice",
            "secret",
        );
        captured_log::start();

        let error = core.add_caldav_account(&login).unwrap_err();

        assert_eq!(error.code(), ErrorCode::ServerUrlWithLogin);
        assert!(server.requests().is_empty(), "no request is sent");
        assert_nothing_stored(&harness, &core);
        assert!(!harness.data_dir_contains(kept_out.as_bytes()));
        let told = format!(
            "{error} {error:?} {:?} {login:?} {:?}",
            error.code(),
            captured_log::lines()
        );
        assert!(!told.contains(kept_out), "{told}");
    }
}

#[test]
fn a_redirect_to_an_address_without_encryption_is_not_followed() {
    let elsewhere = RoutingStub::at("127.0.0.2", &[]);
    let server = RoutingStub::new(&[("/", redirect(&elsewhere.url))]);
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&server.url, "alice", "secret"))
        .unwrap_err();

    assert!(matches!(error, CoreError::RedirectedElsewhere(_)));
    assert!(elsewhere.requests().is_empty(), "the password stays home");
    assert_nothing_stored(&harness, &core);
}

#[test]
fn a_redirect_to_an_address_with_a_login_is_not_followed_and_told_without_it() {
    let server = RoutingStub::new(&[("/", redirect("http://bob:hunter2@127.0.0.1/dav/"))]);
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&server.url, "alice", "secret"))
        .unwrap_err();

    assert_eq!(
        error.code(),
        ErrorCode::RedirectedElsewhere {
            url: "http://127.0.0.1/dav/".to_owned()
        }
    );
}

#[test]
fn a_path_to_an_address_without_encryption_is_not_followed() {
    let elsewhere = RoutingStub::at("127.0.0.2", &[]);
    let server = RoutingStub::new(&[(
        "/",
        multistatus(&format!(
            r#"<multistatus xmlns="DAV:"><response><href>/</href><propstat>
               <prop><current-user-principal><href>{}</href></current-user-principal></prop>
               <status>HTTP/1.1 200 OK</status></propstat></response></multistatus>"#,
            elsewhere.url
        )),
    )]);
    let harness = Harness::new();
    let core = harness.open();

    let result = core.add_caldav_account(&login(&server.url, "alice", "secret"));

    assert!(
        matches!(result, Err(CoreError::NotCalDavServer)),
        "{result:?}"
    );
    assert!(elsewhere.requests().is_empty(), "the password stays home");
    assert_nothing_stored(&harness, &core);
}

#[test]
fn a_servers_error_text_reaches_the_frontend_only_as_plain_text() {
    let hostile = "<img src=x onerror=alert(1)>\r\nSet-Cookie: x\u{1b}[31m\u{202e}";
    let url = http_stub(&format!(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Type: text/plain\r\n\r\n{hostile}{}",
        "x".repeat(10_000)
    ));
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&url, "alice", "secret"))
        .unwrap_err();

    let ErrorCode::ServerRefused { status, message } = error.code() else {
        panic!("expected a refusal, got {error:?}");
    };
    assert_eq!(status, 500);
    assert!(message.starts_with("<img src=x onerror=alert(1)> Set-Cookie: x [31m "));
    assert!(message.chars().count() <= 200);
    assert_nothing_stored(&harness, &core);
}

#[test]
fn the_hostile_server_text_reaches_the_frontend_unchanged_as_text() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/hostile-event.json")).unwrap();
    let hostile = fixture["serverMessage"].as_str().unwrap();
    let url = http_stub(&format!(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Type: text/plain\r\n\r\n{hostile}"
    ));
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&url, "alice", "secret"))
        .unwrap_err();

    assert_eq!(
        error.code(),
        ErrorCode::ServerRefused {
            status: 500,
            message: hostile.to_owned()
        }
    );
}

#[test]
fn a_username_with_a_colon_cant_log_in_and_stores_nothing() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let core = harness.open();

    // Basic authentication can't tell such a username from the password.
    let result = core.add_caldav_account(&login(
        &radicale.url(),
        &format!("{}:x", user.name),
        &user.password,
    ));

    assert!(matches!(result, Err(CoreError::WrongCredentials)));
    assert_nothing_stored(&harness, &core);
}

#[test]
fn an_html_error_page_is_not_passed_on() {
    let url = http_stub(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/html\r\n\r\n<h1>Down</h1>",
    );
    let harness = Harness::new();
    let core = harness.open();

    let error = core
        .add_caldav_account(&login(&url, "alice", "secret"))
        .unwrap_err();

    assert_eq!(
        error.code(),
        ErrorCode::ServerRefused {
            status: 503,
            message: String::new()
        }
    );
}

#[test]
fn removing_an_account_deletes_its_password_from_the_keyring() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let core = harness.open();
    let account = core
        .add_caldav_account(&login(&radicale.url(), &user.name, &user.password))
        .unwrap()
        .account;
    harness.signals.clear();

    core.remove_account(account.id).unwrap();

    assert_eq!(core.list_accounts().unwrap().len(), 1);
    assert!(harness.keyring.secrets().is_empty());
    assert_eq!(harness.signals.received(), vec![Signal::CalendarsChanged]);
}

#[test]
fn a_server_account_gets_no_calendars_created_in_freecal() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    let harness = Harness::new();
    let core = harness.open();
    let account = core
        .add_caldav_account(&login(&radicale.url(), &user.name, &user.password))
        .unwrap()
        .account;

    let result = core.create_calendar(
        account.id,
        "Work",
        freecal_core::Colour::parse("#3366cc").unwrap(),
    );

    assert!(matches!(result, Err(CoreError::NotLocalAccount(_))));
}

fn assert_nothing_stored(harness: &Harness, core: &freecal_core::Core) {
    assert_eq!(
        core.list_accounts().unwrap().len(),
        1,
        "only the Local Account"
    );
    assert!(
        harness.keyring.secrets().is_empty(),
        "nothing in the keyring"
    );
    assert!(harness.signals.received().is_empty(), "no Signals");
}
