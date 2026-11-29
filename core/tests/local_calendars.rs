mod support;

use freecal_core::{AccountId, CalendarId, Colour, Core, CoreError, Signal};
use support::{Harness, all_day, assert_malfunction, draft, panic_message};

fn local_account(core: &Core) -> AccountId {
    core.list_accounts().unwrap()[0].id
}

fn colour(hex: &str) -> Colour {
    Colour::parse(hex).unwrap()
}

#[test]
fn a_new_local_store_has_work_shown_and_home_hidden() {
    let harness = Harness::new();
    let core = harness.open();
    let local = local_account(&core);

    let calendars: Vec<_> = core
        .list_calendars()
        .unwrap()
        .into_iter()
        .map(|calendar| {
            (
                calendar.account_id,
                calendar.name,
                calendar.colour,
                calendar.shown,
                calendar.read_only,
            )
        })
        .collect();

    assert_eq!(
        calendars,
        vec![
            (local, "Work".to_owned(), colour("#3f51b5"), true, false),
            (local, "Home".to_owned(), colour("#ad1457"), false, false),
        ]
    );
    assert!(harness.signals.received().is_empty());
}

#[test]
fn deleted_starting_calendars_never_come_back() {
    let harness = Harness::new();
    let first_launch = harness.open();
    for calendar in first_launch.list_calendars().unwrap() {
        first_launch.delete_calendar(calendar.id).unwrap();
    }
    drop(first_launch);

    let relaunch = harness.open();

    assert!(relaunch.list_calendars().unwrap().is_empty());
}

#[test]
fn a_created_calendar_is_listed_under_its_account_and_shown() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);

    let created = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();

    assert_eq!(created.account_id, local);
    assert_eq!(created.name, "Home");
    assert_eq!(created.colour, colour("#3366cc"));
    assert!(created.shown);
    assert_eq!(core.list_calendars().unwrap(), vec![created]);
    assert_eq!(harness.signals.received(), vec![Signal::CalendarsChanged]);
}

#[test]
fn calendars_are_listed_in_the_order_they_were_created() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);

    core.create_calendar(local, "Work", colour("#aa0000"))
        .unwrap();
    core.create_calendar(local, "Home", colour("#00aa00"))
        .unwrap();

    let names: Vec<_> = core
        .list_calendars()
        .unwrap()
        .into_iter()
        .map(|calendar| calendar.name)
        .collect();
    assert_eq!(names, ["Work", "Home"]);
}

#[test]
fn calendars_survive_a_relaunch() {
    let harness = Harness::new();
    let first_launch = harness.open_without_starting_calendars();
    let local = local_account(&first_launch);
    let created = first_launch
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();
    first_launch.set_calendar_shown(created.id, false).unwrap();
    drop(first_launch);

    let relaunch = harness.open();

    let listed = relaunch.list_calendars().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Home");
    assert!(!listed[0].shown);
}

#[test]
fn a_calendar_name_is_trimmed_and_must_not_be_empty() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);

    let created = core
        .create_calendar(local, "  Home \n", colour("#3366cc"))
        .unwrap();
    assert_eq!(created.name, "Home");

    for blank in ["", "   ", "\t\n"] {
        assert!(matches!(
            core.create_calendar(local, blank, colour("#3366cc")),
            Err(CoreError::EmptyCalendarName)
        ));
        assert!(matches!(
            core.rename_calendar(created.id, blank),
            Err(CoreError::EmptyCalendarName)
        ));
    }
    assert_eq!(core.list_calendars().unwrap(), vec![created]);
}

#[test]
fn creating_a_calendar_in_an_unknown_account_is_refused() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();

    let result = core.create_calendar(AccountId(999), "Home", colour("#3366cc"));

    assert!(matches!(
        result,
        Err(CoreError::AccountNotFound(AccountId(999)))
    ));
    assert!(harness.signals.received().is_empty());
}

#[test]
fn renaming_a_calendar_changes_only_its_name() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let created = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();

    core.rename_calendar(created.id, "Family").unwrap();

    let listed = core.list_calendars().unwrap();
    assert_eq!(listed[0].name, "Family");
    assert_eq!(listed[0].colour, created.colour);
    assert_eq!(
        harness.signals.received(),
        vec![Signal::CalendarsChanged, Signal::CalendarsChanged]
    );
}

#[test]
fn recolouring_a_calendar_changes_only_its_colour() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let created = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();

    core.recolour_calendar(created.id, colour("#ff8800"))
        .unwrap();

    let listed = core.list_calendars().unwrap();
    assert_eq!(listed[0].colour, colour("#ff8800"));
    assert_eq!(listed[0].name, "Home");
    assert_eq!(harness.signals.received().len(), 2);
}

#[test]
fn deleting_a_calendar_removes_it() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let doomed = core
        .create_calendar(local, "Old", colour("#3366cc"))
        .unwrap();
    let kept = core
        .create_calendar(local, "Kept", colour("#3366cc"))
        .unwrap();

    core.delete_calendar(doomed.id).unwrap();

    assert_eq!(core.list_calendars().unwrap(), vec![kept]);
    assert_eq!(harness.signals.received().len(), 3);
}

#[test]
fn hiding_and_showing_a_calendar_is_recorded_and_signalled() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let created = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();

    core.set_calendar_shown(created.id, false).unwrap();
    assert!(!core.list_calendars().unwrap()[0].shown);

    core.set_calendar_shown(created.id, true).unwrap();
    assert!(core.list_calendars().unwrap()[0].shown);

    assert_eq!(harness.signals.received().len(), 3);
}

#[test]
fn the_user_marks_a_calendar_read_only_and_writable_again() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let home = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();
    let day = all_day("2026-10-05", "2026-10-06");
    harness.signals.clear();

    core.set_calendar_read_only(home.id, true).unwrap();

    let marked = &core.list_calendars().unwrap()[0];
    assert!(marked.read_only);
    assert!(!marked.server_read_only);
    let refused = core.create_event(draft(home.id, "Dentist", day));
    assert!(matches!(refused, Err(CoreError::CalendarReadOnly(id)) if id == home.id));

    core.set_calendar_read_only(home.id, false).unwrap();

    assert!(!core.list_calendars().unwrap()[0].read_only);
    core.create_event(draft(home.id, "Dentist", day)).unwrap();
    assert_eq!(
        harness.signals.received()[..2],
        [Signal::CalendarsChanged, Signal::CalendarsChanged]
    );
}

#[test]
fn showing_only_one_calendar_hides_all_others_with_one_signal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let home = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();
    let work = core
        .create_calendar(local, "Work", colour("#dc3912"))
        .unwrap();
    let birthdays = core
        .create_calendar(local, "Birthdays", colour("#ff9900"))
        .unwrap();
    core.set_calendar_shown(work.id, false).unwrap();
    let before = harness.signals.received().len();

    core.show_only_calendar(work.id).unwrap();

    let shown: Vec<_> = core
        .list_calendars()
        .unwrap()
        .into_iter()
        .map(|calendar| (calendar.id, calendar.shown))
        .collect();
    assert_eq!(
        shown,
        vec![(home.id, false), (work.id, true), (birthdays.id, false)]
    );
    assert_eq!(
        harness.signals.received()[before..],
        [Signal::CalendarsChanged]
    );
}

#[test]
fn changing_an_unknown_calendar_is_refused_without_a_signal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let missing = CalendarId(999);

    let results = [
        core.rename_calendar(missing, "Home"),
        core.recolour_calendar(missing, colour("#3366cc")),
        core.delete_calendar(missing),
        core.set_calendar_shown(missing, false),
        core.show_only_calendar(missing),
        core.set_calendar_read_only(missing, true),
    ];

    for result in results {
        assert!(matches!(result, Err(CoreError::CalendarNotFound(id)) if id == missing));
    }
    assert!(harness.signals.received().is_empty());
}

#[test]
fn a_colour_is_six_digit_hex_and_kept_in_lower_case() {
    assert_eq!(Colour::parse("#3366CC").unwrap().as_str(), "#3366cc");

    for invalid in [
        "",
        "red",
        "#36c",
        "3366cc",
        "#3366cc00",
        "#3366cg",
        "#fff;background:url(x)",
        "#３３６６ｃｃ",
    ] {
        assert!(
            matches!(Colour::parse(invalid), Err(CoreError::InvalidColour(text)) if text == invalid),
            "{invalid:?} should be refused"
        );
    }
}

#[test]
fn a_hostile_calendar_name_is_stored_and_returned_as_plain_text() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let hostile = "<img src=x onerror=alert(1)>'); DROP TABLE calendar; --";

    core.create_calendar(local, hostile, colour("#3366cc"))
        .unwrap();

    assert_eq!(core.list_calendars().unwrap()[0].name, hostile);
}

#[test]
fn an_invalid_stored_colour_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let local = local_account(&core);
    let created = core
        .create_calendar(local, "Home", colour("#3366cc"))
        .unwrap();
    harness.arrange_local_store(&format!(
        "UPDATE calendar SET colour = 'red;background:url(x)' WHERE id = {}",
        created.id.0
    ));

    assert_malfunction(&panic_message(|| core.list_calendars()), "colour");
}
