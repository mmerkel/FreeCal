mod support;

use freecal_core::{CoreError, SidebarState};
use support::{Harness, assert_malfunction, panic_message};

#[test]
fn the_sidebar_first_shows_at_its_default_width() {
    let harness = Harness::new();
    let core = harness.open();

    assert_eq!(
        core.sidebar().unwrap(),
        SidebarState {
            shown: true,
            width: None
        }
    );
}

#[test]
fn the_sidebar_state_is_kept_across_launches() {
    let harness = Harness::new();
    let hidden = SidebarState {
        shown: false,
        width: Some(18.5),
    };
    {
        let core = harness.open();
        core.set_sidebar(hidden).unwrap();
    }

    let core = harness.open();

    assert_eq!(core.sidebar().unwrap(), hidden);
}

#[test]
fn an_unreadable_stored_width_stops_freecal() {
    // A stop leaves the core it happened in unusable, as FreeCal ends.
    for stored in ["'wide'", "-3", "0", "X'00'"] {
        let harness = Harness::new();
        let core = harness.open();
        harness.arrange_local_store(&format!("UPDATE app_state SET sidebar_width = {stored};"));
        assert_malfunction(&panic_message(|| core.sidebar()), "sidebar_width");
    }
}

/// The Local Store keeps only widths it reads back (ADR 0021, case 2).
#[test]
fn a_width_that_isnt_a_positive_number_is_refused() {
    let harness = Harness::new();
    let core = harness.open();

    for width in [0.0, -3.0, f64::INFINITY, f64::NAN] {
        let refused = core.set_sidebar(SidebarState {
            shown: true,
            width: Some(width),
        });
        assert!(
            matches!(refused, Err(CoreError::InvalidSidebarWidth)),
            "{width}"
        );
    }
    assert_eq!(core.sidebar().unwrap().width, None);
}

#[test]
fn an_unreadable_stored_shown_flag_stops_freecal() {
    // A stop leaves the core it happened in unusable, as FreeCal ends.
    for stored in ["'no'", "2.5", "X'01'"] {
        let harness = Harness::new();
        let core = harness.open();
        harness.arrange_local_store(&format!("UPDATE app_state SET sidebar_shown = {stored};"));
        assert_malfunction(&panic_message(|| core.sidebar()), "sidebar_shown");
    }
}
