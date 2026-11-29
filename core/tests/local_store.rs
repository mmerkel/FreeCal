mod support;

use freecal_core::{CoreError, Provider};
use support::{Harness, assert_malfunction, panic_message};

#[test]
fn a_local_store_from_a_newer_freecal_is_refused() {
    let harness = Harness::new();
    harness.arrange_local_store("PRAGMA user_version = 99;");

    let result = harness.try_open();

    assert!(matches!(
        result,
        Err(CoreError::NewerLocalStore { found: 99, .. })
    ));
}

#[test]
fn an_account_with_an_unknown_provider_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    harness.arrange_local_store("INSERT INTO account (provider) VALUES ('exchange');");

    let stopped = panic_message(|| core.list_accounts());

    assert_malfunction(&stopped, "provider");
}

#[test]
fn a_caldav_account_without_its_keyring_key_stops_freecal() {
    // Taken for the Local Account, it would sync nothing, unseen.
    let harness = Harness::new();
    let core = harness.open();
    harness.arrange_local_store(
        "INSERT INTO account (provider, url, username) VALUES ('caldav', 'http://dav.example.org/', 'alice');",
    );
    let id = core
        .list_accounts()
        .unwrap()
        .into_iter()
        .find(|account| account.provider == Provider::CalDav)
        .unwrap()
        .id;

    let stopped = panic_message(|| core.remove_account(id));

    assert_malfunction(&stopped, "keyring_key");
}

#[test]
fn a_local_store_holds_only_one_local_account() {
    let harness = Harness::new();
    drop(harness.open());

    let result =
        harness.try_arrange_local_store("INSERT INTO account (provider) VALUES ('local');");

    assert!(result.is_err());
    assert_eq!(harness.open().list_accounts().unwrap().len(), 1);
}

#[test]
fn a_local_store_open_in_another_running_freecal_is_refused() {
    let harness = Harness::new();
    let running = harness.open();

    let result = harness.try_open();

    assert!(matches!(result, Err(CoreError::LocalStoreInUse)));
    drop(running);
    assert!(harness.try_open().is_ok());
}

/// SQLite reporting the Local Store's file damaged stops FreeCal, as a
/// Local Store Malfunction does (ADR 0021, case 1).
#[test]
fn a_damaged_local_store_file_stops_freecal() {
    let harness = Harness::new();
    drop(harness.open());
    harness.damage_local_store_file();

    let stopped = panic_message(|| harness.try_open().map(|_| ()));

    assert!(
        stopped.starts_with("Local Store Malfunction: SQLite reports its file damaged"),
        "{stopped}"
    );
}
