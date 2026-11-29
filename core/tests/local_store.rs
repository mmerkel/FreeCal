mod support;

use freecal_core::CoreError;
use support::{Harness, panic_message};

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
fn an_account_with_an_unknown_provider_is_an_error_not_a_crash() {
    let harness = Harness::new();
    let core = harness.open();
    harness.arrange_local_store("INSERT INTO account (provider) VALUES ('exchange');");

    // Asked twice: a failed read must leave the core usable.
    for _ in 0..2 {
        assert!(matches!(
            core.list_accounts(),
            Err(CoreError::UnknownProvider(provider)) if provider == "exchange"
        ));
    }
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
