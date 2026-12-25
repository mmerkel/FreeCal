mod support;

use support::{reference, unread};

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, EventEntryId, ExistingEvents, ImportFile,
    OccurrenceIdentity, Piece, Signal, link_allowed,
};
use freecal_core::{Meanwhile, StaleChoice};
use support::{
    Harness, all_day, assert_malfunction, calendar, date, details, draft, event, ics, on,
    panic_message, timed,
};

/// The titles of the Occurrences on the dates `from` up to `to` (exclusive).
fn titles(core: &Core, from: &str, to: &str) -> Vec<String> {
    core.occurrences(date(from), date(to))
        .unwrap()
        .into_iter()
        .map(|occurrence| occurrence.title)
        .collect()
}

fn occurrences_changed(ids: &[CalendarId]) -> Signal {
    Signal::OccurrencesChanged {
        calendar_ids: ids.to_vec(),
    }
}

#[test]
fn a_created_event_can_be_read_back_and_is_signalled() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let signals_before = harness.signals.received().len();

    let id = core
        .create_event(EventDraft {
            calendar_id: home.id,
            title: "Dentist".to_owned(),
            shown_times: timed("2026-10-05T09:00:00", "2026-10-05T10:30:00"),
            location: "Main Street 1".to_owned(),
            description: "Bring the card".to_owned(),
            repeat: None,
        })
        .unwrap();
    let created = details(&core, id);

    assert_eq!(created.reference.identity, OccurrenceIdentity::of_event(id));
    assert_eq!(created.calendar_id, home.id);
    assert_eq!(created.title, "Dentist");
    assert_eq!(
        created.shown_times,
        timed("2026-10-05T09:00:00", "2026-10-05T10:30:00")
    );
    assert_eq!(created.location.text, "Main Street 1");
    assert_eq!(created.description.text, "Bring the card");
    assert_eq!(
        harness.signals.received()[signals_before..],
        [occurrences_changed(&[home.id])]
    );
}

#[test]
fn occurrences_are_the_events_overlapping_the_range_in_start_order() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    for (title, shown_times) in [
        (
            "Before",
            timed("2026-10-04T22:00:00", "2026-10-05T00:00:00"),
        ),
        ("Late", timed("2026-10-05T18:00:00", "2026-10-05T19:00:00")),
        (
            "Overnight",
            timed("2026-10-04T23:00:00", "2026-10-05T01:00:00"),
        ),
        ("Holiday", all_day("2026-10-05", "2026-10-06")),
        ("Trip", all_day("2026-10-01", "2026-10-08")),
        (
            "Reminder",
            timed("2026-10-06T08:00:00", "2026-10-06T08:00:00"),
        ),
        ("After", all_day("2026-10-07", "2026-10-08")),
        ("Early", timed("2026-10-05T07:00:00", "2026-10-05T08:00:00")),
    ] {
        core.create_event(draft(home.id, title, shown_times))
            .unwrap();
    }

    assert_eq!(
        titles(&core, "2026-10-05", "2026-10-07"),
        ["Trip", "Overnight", "Holiday", "Early", "Late", "Reminder"]
    );
}

/// Occurrences at the same time come in the order their Entry Versions were
/// written, so an edited one comes after the others.
#[test]
fn occurrences_at_the_same_time_come_in_the_order_they_were_written() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let at_nine = || timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
    let created: Vec<_> = ["Standup", "Dentist", "Call"]
        .into_iter()
        .map(|title| core.create_event(draft(home.id, title, at_nine())).unwrap())
        .collect();
    assert_eq!(
        titles(&core, "2026-10-05", "2026-10-06"),
        ["Standup", "Dentist", "Call"]
    );

    core.edit_event(
        &reference(&core, created[0]),
        None,
        StaleChoice::Refuse,
        draft(home.id, "Standup, later", at_nine()),
    )
    .unwrap();

    assert_eq!(
        titles(&core, "2026-10-05", "2026-10-06"),
        ["Dentist", "Call", "Standup, later"]
    );
}

#[test]
fn hidden_calendars_have_no_occurrences() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let day = all_day("2026-10-05", "2026-10-06");
    core.create_event(draft(home.id, "Home event", day))
        .unwrap();
    core.create_event(draft(work.id, "Work event", day))
        .unwrap();

    core.set_calendar_shown(work.id, false).unwrap();

    assert_eq!(titles(&core, "2026-10-05", "2026-10-06"), ["Home event"]);
}

#[test]
fn occurrences_are_in_the_display_time_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // Made at 09:00 in Berlin (UTC+2 in October).
    core.create_event(draft(
        home.id,
        "Call",
        timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
    ))
    .unwrap();

    harness.clock.set_time_zone("America/New_York");

    let occurrences = core
        .occurrences(date("2026-10-05"), date("2026-10-06"))
        .unwrap();
    assert_eq!(
        occurrences[0].shown_times,
        timed("2026-10-05T03:00:00", "2026-10-05T04:00:00")
    );
}

#[test]
fn the_range_is_taken_in_the_display_time_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // 23:30 in Berlin is still 5 October there, though 21:30 UTC.
    core.create_event(draft(
        home.id,
        "Late",
        timed("2026-10-05T23:30:00", "2026-10-05T23:45:00"),
    ))
    .unwrap();

    assert_eq!(titles(&core, "2026-10-05", "2026-10-06"), ["Late"]);
    assert!(titles(&core, "2026-10-06", "2026-10-07").is_empty());
}

#[test]
fn a_time_the_clocks_skip_is_read_as_an_hour_later() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");

    // On 29 March 2026, Berlin's clocks jump from 02:00 to 03:00.
    let created = core
        .create_event(draft(
            home.id,
            "Gap",
            timed("2026-03-29T02:30:00", "2026-03-29T04:00:00"),
        ))
        .unwrap();
    let created = details(&core, created);

    assert_eq!(
        created.shown_times,
        timed("2026-03-29T03:30:00", "2026-03-29T04:00:00")
    );
}

/// Managed text holds no control character but a tab and the line ends,
/// whatever its origin: the reader leaves them out of a text, an edit out
/// of what it brings. The Store Check, run as the Harness drops, finds any
/// stored.
#[test]
fn an_edit_stores_its_text_without_control_characters() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let with_controls = |title: &str| EventDraft {
        calendar_id: home.id,
        title: format!("{title}\u{7}\u{1b}[31m"),
        shown_times: timed("2026-10-05T12:00:00", "2026-10-05T13:00:00"),
        location: "Caf\u{0}é".to_owned(),
        description: "Agenda:\r\n\tone\u{8}\ntwo".to_owned(),
        repeat: None,
    };

    let created = core.create_event(with_controls("Lunch")).unwrap();
    let created = details(&core, created);
    core.edit_event(
        &reference(&core, created.reference.identity.event),
        None,
        StaleChoice::Refuse,
        with_controls("Long lunch"),
    )
    .unwrap();
    let edited = details(&core, created.reference.identity.event);

    for event in [&created, &edited] {
        assert!(event.title.ends_with("[31m"), "{:?}", event.title);
        assert!(
            !event.title.chars().any(char::is_control),
            "{:?}",
            event.title
        );
        assert_eq!(event.location.text, "Café");
        assert_eq!(event.description.text, "Agenda:\n\tone\ntwo");
    }
    assert_eq!(edited.title, "Long lunch[31m");
}

#[test]
fn editing_changes_every_field_and_survives_a_relaunch() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Lunch",
            timed("2026-10-05T12:00:00", "2026-10-05T13:00:00"),
        ))
        .unwrap();
    let created = details(&core, created);
    let signals_before = harness.signals.received().len();

    core.edit_event(
        &reference(&core, created.reference.identity.event),
        None,
        StaleChoice::Refuse,
        EventDraft {
            calendar_id: home.id,
            title: "Long lunch".to_owned(),
            shown_times: all_day("2026-10-06", "2026-10-08"),
            location: "Café".to_owned(),
            description: "With Sam".to_owned(),
            repeat: None,
        },
    )
    .unwrap();
    drop(core);
    let relaunch = harness.open();

    let edited = relaunch
        .occurrence_details(&created.reference.identity)
        .unwrap();
    assert_eq!(edited.title, "Long lunch");
    assert_eq!(edited.shown_times, all_day("2026-10-06", "2026-10-08"));
    assert_eq!(edited.location.text, "Café");
    assert_eq!(edited.description.text, "With Sam");
    assert_eq!(
        harness.signals.received()[signals_before..],
        [occurrences_changed(&[home.id])]
    );
}

#[test]
fn moving_an_event_to_another_calendar_signals_both() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let day = all_day("2026-10-05", "2026-10-06");
    let created = core.create_event(draft(home.id, "Review", day)).unwrap();
    let signals_before = harness.signals.received().len();

    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        draft(work.id, "Review", day),
    )
    .unwrap();

    assert_eq!(on(&core, "2026-10-05").calendar_id, work.id);
    assert_eq!(
        harness.signals.received()[signals_before..],
        [occurrences_changed(&[home.id, work.id])]
    );
}

#[test]
fn rescheduling_changes_only_the_time_and_is_signalled() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(EventDraft {
            calendar_id: home.id,
            title: "Dentist".to_owned(),
            shown_times: timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
            location: "Main Street 1".to_owned(),
            description: "Bring the card".to_owned(),
            repeat: None,
        })
        .unwrap();
    let created = details(&core, created);
    let signals_before = harness.signals.received().len();

    core.reschedule_event(
        &reference(&core, created.reference.identity.event),
        None,
        StaleChoice::Refuse,
        timed("2026-10-06T14:00:00", "2026-10-06T15:30:00"),
    )
    .unwrap();
    drop(core);
    let relaunch = harness.open();

    let moved = relaunch
        .occurrence_details(&created.reference.identity)
        .unwrap();
    assert_eq!(
        moved.shown_times,
        timed("2026-10-06T14:00:00", "2026-10-06T15:30:00")
    );
    assert_eq!(
        (
            moved.calendar_id,
            moved.title,
            moved.location,
            moved.description
        ),
        (
            created.calendar_id,
            created.title,
            created.location,
            created.description
        )
    );
    assert_eq!(
        harness.signals.received()[signals_before..],
        [occurrences_changed(&[home.id])]
    );
}

#[test]
fn rescheduling_can_make_a_timed_event_all_day_and_back() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Lunch",
            timed("2026-10-05T12:00:00", "2026-10-05T13:00:00"),
        ))
        .unwrap();

    core.reschedule_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        all_day("2026-10-07", "2026-10-08"),
    )
    .unwrap();
    let all_day_now = details(&core, created);
    core.reschedule_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        timed("2026-10-08T08:00:00", "2026-10-08T09:00:00"),
    )
    .unwrap();
    let timed_again = details(&core, created);

    assert_eq!(all_day_now.shown_times, all_day("2026-10-07", "2026-10-08"));
    assert_eq!(
        timed_again.shown_times,
        timed("2026-10-08T08:00:00", "2026-10-08T09:00:00")
    );
}

#[test]
fn rescheduling_is_refused_for_read_only_events_and_backwards_times() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let day = all_day("2026-10-05", "2026-10-06");
    let in_home = core.create_event(draft(home.id, "Mine", day)).unwrap();
    let in_work = core.create_event(draft(work.id, "Theirs", day)).unwrap();
    harness.arrange_local_store(&format!(
        "UPDATE calendar SET read_only = 1 WHERE id = {}",
        work.id.0
    ));
    let missing = gone(&core, home.id);
    let signals_before = harness.signals.received().len();

    let read_only = core.reschedule_event(
        &reference(&core, in_work),
        None,
        StaleChoice::Refuse,
        all_day("2026-10-07", "2026-10-08"),
    );
    let backwards = core.reschedule_event(
        &reference(&core, in_home),
        None,
        StaleChoice::Refuse,
        timed("2026-10-05T10:00:00", "2026-10-05T09:00:00"),
    );
    let missing = core.reschedule_event(&unread(&harness, missing), None, StaleChoice::Refuse, day);

    assert!(matches!(read_only, Err(CoreError::CalendarReadOnly(id)) if id == work.id));
    assert!(matches!(backwards, Err(CoreError::EndBeforeStart)));
    // Deleted since it was read (ticket 302).
    assert!(matches!(
        missing,
        Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))
    ));
    assert_eq!(details(&core, in_work).shown_times, day);
    assert_eq!(details(&core, in_home).shown_times, day);
    assert_eq!(harness.signals.received().len(), signals_before);
}

/// ADR 0023: every edit makes a new Entry Version, and the Event's Combined
/// Event Key stays.
#[test]
fn an_event_is_edited_twice_through_the_key_it_got_at_creation() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let day = all_day("2026-10-05", "2026-10-06");
    let key = core.create_event(draft(home.id, "Draft", day)).unwrap();

    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        draft(home.id, "First", day),
    )
    .unwrap();
    core.edit_event(
        &reference(&core, key),
        None,
        StaleChoice::Refuse,
        draft(home.id, "Second", day),
    )
    .unwrap();

    assert_eq!(details(&core, key).title, "Second");
}

/// An Event deleted and made again with its UID, not an Exception, is the
/// same Event Entry (ADR 0023), so its ID names it again.
#[test]
fn an_id_whose_event_was_deleted_and_made_again_names_it_again() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let file = ImportFile::new(
        "events.ics",
        ics(&event(
            "standup",
            "DTSTART:20261005T070000Z",
            "DTEND:20261005T080000Z",
        )),
    );
    let preview = core.preview_import(&file, home.id).unwrap();
    core.run_import(&preview, ExistingEvents::Skip).unwrap();
    let id = support::on(&core, "2026-10-05").reference.identity.event;
    core.delete_event(&reference(&core, id)).unwrap();

    let preview = core.preview_import(&file, home.id).unwrap();
    core.run_import(&preview, ExistingEvents::Skip).unwrap();

    assert_eq!(
        details(&core, id),
        details(
            &core,
            support::on(&core, "2026-10-05").reference.identity.event
        )
    );
}

/// The ID of an Event that was deleted.
fn gone(core: &Core, calendar_id: CalendarId) -> EventEntryId {
    let gone = core
        .create_event(draft(
            calendar_id,
            "Gone",
            all_day("2026-10-05", "2026-10-06"),
        ))
        .unwrap();
    core.delete_event(&reference(core, gone)).unwrap();
    gone
}

#[test]
fn deleting_an_event_removes_it_and_is_signalled() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let day = all_day("2026-10-05", "2026-10-06");
    let doomed = core.create_event(draft(home.id, "Doomed", day)).unwrap();
    core.create_event(draft(home.id, "Kept", day)).unwrap();
    let signals_before = harness.signals.received().len();

    core.delete_event(&reference(&core, doomed)).unwrap();

    assert_eq!(titles(&core, "2026-10-05", "2026-10-06"), ["Kept"]);
    assert!(matches!(
        core.occurrence_details(&OccurrenceIdentity::of_event(doomed)),
        Err(CoreError::EventNotFound)
    ));
    assert_eq!(
        harness.signals.received()[signals_before..],
        [occurrences_changed(&[home.id])]
    );
}

#[test]
fn deleting_a_calendar_deletes_its_events() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(home.id, "Gone", all_day("2026-10-05", "2026-10-06")))
        .unwrap();

    core.delete_calendar(home.id).unwrap();

    assert!(matches!(
        core.occurrence_details(&OccurrenceIdentity::of_event(created)),
        Err(CoreError::EventNotFound)
    ));
}

#[test]
fn an_event_cannot_end_before_it_starts() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let signals_before = harness.signals.received().len();

    for shown_times in [
        timed("2026-10-05T10:00:00", "2026-10-05T09:59:00"),
        all_day("2026-10-05", "2026-10-05"),
    ] {
        assert!(matches!(
            core.create_event(draft(home.id, "Backwards", shown_times)),
            Err(CoreError::EndBeforeStart)
        ));
    }
    assert!(titles(&core, "2026-10-01", "2026-10-10").is_empty());
    assert_eq!(harness.signals.received().len(), signals_before);
}

#[test]
fn events_of_read_only_calendars_cannot_be_changed() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let work = calendar(&core, "Work");
    let day = all_day("2026-10-05", "2026-10-06");
    let in_home = core.create_event(draft(home.id, "Mine", day)).unwrap();
    let in_work = core.create_event(draft(work.id, "Theirs", day)).unwrap();
    harness.arrange_local_store(&format!(
        "UPDATE calendar SET read_only = 1 WHERE id = {}",
        work.id.0
    ));
    let signals_before = harness.signals.received().len();

    assert!(
        core.list_calendars()
            .unwrap()
            .iter()
            .any(|c| c.id == work.id && c.read_only)
    );
    let refused = [
        core.create_event(draft(work.id, "New", day)).map(|_| ()),
        core.edit_event(
            &reference(&core, in_work),
            None,
            StaleChoice::Refuse,
            draft(work.id, "Changed", day),
        )
        .map(|_| ()),
        core.edit_event(
            &reference(&core, in_home),
            None,
            StaleChoice::Refuse,
            draft(work.id, "Mine", day),
        )
        .map(|_| ()),
        core.edit_event(
            &reference(&core, in_work),
            None,
            StaleChoice::Refuse,
            draft(home.id, "Theirs", day),
        )
        .map(|_| ()),
        core.delete_event(&reference(&core, in_work)).map(|_| ()),
    ];

    for result in refused {
        assert!(matches!(result, Err(CoreError::CalendarReadOnly(id)) if id == work.id));
    }
    assert_eq!(
        titles(&core, "2026-10-05", "2026-10-06"),
        ["Mine", "Theirs"]
    );
    assert_eq!(harness.signals.received().len(), signals_before);
}

#[test]
fn changing_a_missing_event_or_calendar_is_refused_without_a_signal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let day = all_day("2026-10-05", "2026-10-06");
    let created = core.create_event(draft(home.id, "Here", day)).unwrap();
    let missing = gone(&core, home.id);
    let signals_before = harness.signals.received().len();

    assert!(matches!(
        core.create_event(draft(CalendarId(999), "Lost", day)),
        Err(CoreError::CalendarNotFound(_))
    ));
    assert!(matches!(
        core.edit_event(
            &reference(&core, created),
            None,
            StaleChoice::Refuse,
            draft(CalendarId(999), "Lost", day)
        ),
        Err(CoreError::CalendarNotFound(_))
    ));
    assert!(matches!(
        core.edit_event(
            &unread(&harness, missing),
            None,
            StaleChoice::Refuse,
            draft(home.id, "Lost", day)
        ),
        Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))
    ));
    assert!(matches!(
        core.delete_event(&unread(&harness, missing)),
        Err(CoreError::ChangedSinceRead(Meanwhile::Deleted))
    ));
    assert_eq!(harness.signals.received().len(), signals_before);
}

#[test]
fn an_untouched_time_keeps_the_time_zone_it_was_made_in() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Call",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        ))
        .unwrap();
    harness.clock.set_time_zone("America/New_York");
    let shown_in_new_york = details(&core, created).shown_times;

    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        draft(home.id, "Call Berlin", shown_in_new_york),
    )
    .unwrap();
    harness.clock.set_time_zone("Europe/Berlin");

    assert_eq!(
        details(&core, created).shown_times,
        timed("2026-10-05T09:00:00", "2026-10-05T10:00:00")
    );
}

/// Arranges an Event whose description came in as HTML, as from Google or an
/// import, which the interface can't create yet.
/// Stores `html` as the description of the Event `id`, HTML, as the reader
/// takes it: each line break a line feed.
fn arrange_html_description(harness: &Harness, id: EventEntryId, html: &str) {
    harness.arrange_local_store(&format!(
        "UPDATE entry_version SET description = '{}', description_html = 1 WHERE {}",
        html.replace("\r\n", "\n").replace('\'', "''"),
        harness.current_entry_version(id)
    ));
}

#[test]
fn an_untouched_description_keeps_its_original_bytes() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let day = all_day("2026-10-05", "2026-10-06");
    let created = core.create_event(draft(home.id, "Talk", day)).unwrap();
    arrange_html_description(
        &harness,
        created,
        "<b>Slides</b>: <a href=\"https://example.com/s\">here</a>",
    );
    let before = details(&core, created).description;

    let mut unchanged = draft(home.id, "Talk, renamed", day);
    unchanged.description = before.text.clone();
    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        unchanged,
    )
    .unwrap();

    let after = details(&core, created).description;
    assert_eq!(after, before);
    assert_eq!(
        after.paragraphs,
        vec![vec![
            Piece::Text {
                text: "Slides: ".to_owned()
            },
            Piece::Link {
                text: "here".to_owned(),
                url: "https://example.com/s".to_owned()
            },
        ]]
    );
}

/// An edited description is stored as the reader takes the text it is
/// written as: HTML when it looks like HTML, so that it reads back as it
/// is held (ticket 238).
#[test]
fn an_edited_description_is_html_when_it_looks_like_it() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let day = all_day("2026-10-05", "2026-10-06");
    let created = core.create_event(draft(home.id, "Talk", day)).unwrap();
    arrange_html_description(&harness, created, "<b>Slides</b>");

    let mut edited = draft(home.id, "Talk", day);
    edited.description = "Slides <b>soon</b>".to_owned();
    core.edit_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        edited,
    )
    .unwrap();

    assert_eq!(
        details(&core, created).description.paragraphs,
        vec![vec![Piece::Text {
            text: "Slides soon".to_owned()
        }]]
    );
}

#[test]
fn links_in_the_location_become_link_pieces() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let mut zoom = draft(home.id, "Call", all_day("2026-10-05", "2026-10-06"));
    zoom.location = "Zoom: https://zoom.us/j/123?pwd=x, or javascript:alert(1)".to_owned();

    let created = core.create_event(zoom.clone()).unwrap();
    let created = details(&core, created);

    assert_eq!(
        created.location.paragraphs,
        vec![vec![
            Piece::Text {
                text: "Zoom: ".to_owned()
            },
            Piece::Link {
                text: "https://zoom.us/j/123?pwd=x".to_owned(),
                url: "https://zoom.us/j/123?pwd=x".to_owned()
            },
            Piece::Text {
                text: ", or javascript:alert(1)".to_owned()
            },
        ]]
    );
    assert_eq!(created.location.text, zoom.location);
}

#[test]
fn an_unreadable_stored_time_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Broken",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        ))
        .unwrap();
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET end_at = '2026-10-05T99:00' WHERE {}",
            harness.current_entry_version(created)
        ),
    );

    drop(core);

    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrence_details(&OccurrenceIdentity::of_event(created))),
        "end_at",
    );
    drop(core);
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrences(date("2026-10-05"), date("2026-10-06"))),
        "end_at",
    );
}

/// A stored zone FreeCal doesn't know, or a time that doesn't parse as its
/// Event's form, a wall time or an all-day date, stops FreeCal naming the
/// field (ticket 231; ADR 0021, case 1).
#[test]
fn a_stored_time_or_zone_that_doesnt_parse_stops_freecal() {
    let timed = timed("2026-10-05T09:00:00", "2026-10-05T10:00:00");
    let all_day = all_day("2026-10-05", "2026-10-06");
    for (shown_times, column, value) in [
        (timed, "start_zone", "Mars/Olympus"),
        (timed, "end_zone", "europe/berlin"),
        (timed, "start_at", "2026-10-05"),
        (timed, "end_at", "2026-10-05T10:00"),
        (all_day, "start_at", "2026-10-05T00:00:00"),
        (all_day, "end_at", "2026-13-01"),
    ] {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let created = core
            .create_event(draft(home.id, "Broken", shown_times))
            .unwrap();
        harness.break_local_store(
            "entry_version_reads",
            &format!(
                "UPDATE entry_version SET {column} = '{value}' WHERE {}",
                harness.current_entry_version(created)
            ),
        );

        assert_malfunction(
            &panic_message(|| core.occurrence_details(&OccurrenceIdentity::of_event(created))),
            column,
        );
    }
}

/// Every time form FreeCal stores, an all-day Event's dates and a timed
/// Event's wall times each with its Event Time Zone, is written back as the
/// same text when an edit keeps it (ticket 231).
#[test]
fn a_stored_time_is_written_back_as_the_same_text() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let file = ImportFile::new(
        "events.ics",
        ics(&[
            event(
                "flight",
                "DTSTART;TZID=America/New_York:20261005T183000",
                "DTEND;TZID=Europe/Berlin:20261006T081500",
            ),
            event(
                "holiday",
                "DTSTART;VALUE=DATE:20261007",
                "DTEND;VALUE=DATE:20261009",
            ),
        ]
        .concat()),
    );
    let preview = core.preview_import(&file, home.id).unwrap();
    core.run_import(&preview, ExistingEvents::Skip).unwrap();
    const TIMES: &str = "SELECT start_at || '|' || end_at || '|' || coalesce(start_zone, '') \
        || '|' || coalesce(end_zone, '') FROM entry_version ORDER BY id";
    let imported: Vec<String> = harness.read_local_store(TIMES);

    for day in ["2026-10-06", "2026-10-07"] {
        let key = support::on(&core, day).reference.identity.event;
        let shown = details(&core, key);
        let mut renamed = draft(home.id, "Renamed", shown.shown_times);
        renamed.location = "Elsewhere".to_owned();
        core.edit_event(&reference(&core, key), None, StaleChoice::Refuse, renamed)
            .unwrap();
    }

    assert_eq!(
        imported,
        [
            "2026-10-05T18:30:00|2026-10-06T08:15:00|America/New_York|Europe/Berlin",
            "2026-10-07|2026-10-09||",
        ]
    );
    assert_eq!(
        harness.read_local_store::<String>(TIMES),
        [imported.clone(), imported.clone()].concat()
    );
}

/// Moving an Event whose stored time doesn't read stops FreeCal and changes
/// nothing, rather than giving it a new time in the Display Time Zone and
/// losing its Event Time Zones (ticket 225; ADR 0021, case 1).
#[test]
fn moving_an_event_whose_stored_time_doesnt_read_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Broken",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        ))
        .unwrap();
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET end_at = '2026-10-05T99:00' WHERE {}",
            harness.current_entry_version(created)
        ),
    );
    let before: Vec<String> = harness.read_local_store(ENTRY_VERSIONS);

    let stopped = panic_message(|| {
        core.reschedule_event(
            &reference(&core, created),
            None,
            StaleChoice::Refuse,
            timed("2026-10-06T09:00:00", "2026-10-06T10:00:00"),
        )
    });

    assert_malfunction(&stopped, "end_at");
    assert_eq!(harness.read_local_store::<String>(ENTRY_VERSIONS), before);
}

/// Each Entry Version's title, times and rule, to show that a failed write
/// changed nothing.
const ENTRY_VERSIONS: &str = "SELECT title || '|' || start_at || '|' || end_at || '|' || coalesce(rrule, '') FROM entry_version ORDER BY id";

mod hostile {
    use super::*;

    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../../fixtures/hostile-event.json")).unwrap()
    }

    fn field(name: &str) -> String {
        fixture()[name].as_str().unwrap().to_owned()
    }

    /// The field `name` as an edit stores it, and the reader: each line
    /// break a line feed.
    fn stored(name: &str) -> String {
        field(name).replace("\r\n", "\n")
    }

    fn create(core: &Core) -> EventEntryId {
        let home = calendar(core, "Home");
        core.create_event(EventDraft {
            calendar_id: home.id,
            title: field("title"),
            shown_times: timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
            location: field("location"),
            description: field("description"),
            repeat: None,
        })
        .unwrap()
    }

    fn links(paragraphs: &[Vec<Piece>]) -> Vec<String> {
        paragraphs
            .iter()
            .flatten()
            .filter_map(|piece| match piece {
                Piece::Link { url, .. } => Some(url.clone()),
                Piece::Text { .. } => None,
            })
            .collect()
    }

    fn assert_only_allowed_links(paragraphs: &[Vec<Piece>]) {
        for url in links(paragraphs) {
            assert!(link_allowed(&url), "{url:?} must not be a link");
        }
    }

    #[test]
    fn its_fields_are_stored_as_the_reader_takes_them() {
        let harness = Harness::new();
        let core = harness.open();

        let id = create(&core);

        let event = details(&core, id);
        assert_eq!(event.title, stored("title"));
        assert_eq!(
            serde_json::to_value(&event.location).unwrap(),
            fixture()["expected"]["location"]
        );
        assert_only_allowed_links(&event.location.paragraphs);
        assert_eq!(
            core.occurrences(date("2026-10-05"), date("2026-10-06"))
                .unwrap()[0]
                .title,
            stored("title")
        );
        // It looks like HTML, so it is stored as HTML, as the reader takes
        // it (ticket 238).
        assert_eq!(
            serde_json::to_value(&event.description).unwrap(),
            fixture()["expected"]["html"]
        );
        assert_only_allowed_links(&event.description.paragraphs);
    }

    #[test]
    fn its_description_read_as_html_has_only_allowed_links() {
        let harness = Harness::new();
        let core = harness.open();
        let id = create(&core);

        arrange_html_description(&harness, id, &field("description"));

        let description = details(&core, id).description;
        assert_eq!(
            serde_json::to_value(&description).unwrap(),
            fixture()["expected"]["html"]
        );
        assert_only_allowed_links(&description.paragraphs);
        assert!(links(&description.paragraphs).contains(&"https://example.com/agenda".to_owned()));
    }
}

#[test]
fn rescheduling_keeps_the_event_time_zone_and_an_html_description() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(draft(
            home.id,
            "Call",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
        ))
        .unwrap();
    arrange_html_description(&harness, created, "<b>Agenda</b>");
    let before = details(&core, created).description;
    harness.clock.set_time_zone("America/New_York");

    // A day later, as dragged in New York: 03:00 to 04:00 there.
    core.reschedule_event(
        &reference(&core, created),
        None,
        StaleChoice::Refuse,
        timed("2026-10-06T03:00:00", "2026-10-06T04:00:00"),
    )
    .unwrap();
    harness.clock.set_time_zone("Europe/Berlin");

    let after = details(&core, created);
    assert_eq!(
        after.shown_times,
        timed("2026-10-06T09:00:00", "2026-10-06T10:00:00")
    );
    assert_eq!(after.description, before);
}
