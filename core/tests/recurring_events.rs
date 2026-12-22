mod support;

use support::{assert_malfunction, panic_message};

use freecal_core::{
    CalendarId, Core, CoreError, EventDraft, EventEntryId, EventKind, ExistingEvents, Frequency,
    ImportFile, ImportOutcome, Occurrence, OccurrenceIdentity, Repeat, RepeatEnd, Scope,
    ShownTimes, Signal,
};
use support::{
    Harness, all_day, calendar, date, draft, event, ics, recurrence_id, rid_text, timed,
};

fn repeat(frequency: Frequency, interval: u16, end: RepeatEnd) -> Repeat {
    Repeat {
        frequency,
        interval,
        end,
    }
}

fn count(count: u32) -> RepeatEnd {
    RepeatEnd::Count { count }
}

fn until(text: &str) -> RepeatEnd {
    RepeatEnd::Until { date: date(text) }
}

fn recurring(
    calendar_id: CalendarId,
    title: &str,
    shown_times: ShownTimes,
    repeat: Repeat,
) -> EventDraft {
    EventDraft {
        repeat: Some(repeat),
        ..draft(calendar_id, title, shown_times)
    }
}

fn create(core: &Core, draft: EventDraft) -> EventEntryId {
    core.create_event(draft).unwrap().identity.event
}

fn occurrences(core: &Core, from: &str, to: &str) -> Vec<Occurrence> {
    core.occurrences(date(from), date(to)).unwrap()
}

/// When each Occurrence on the dates `from` up to `to` (exclusive) starts,
/// in the Display Time Zone.
fn starts(core: &Core, from: &str, to: &str) -> Vec<String> {
    occurrences(core, from, to)
        .into_iter()
        .map(|occurrence| support::start_text(&occurrence.shown_times))
        .collect()
}

fn import(
    core: &Core,
    calendar_id: CalendarId,
    body: &str,
    existing: ExistingEvents,
) -> ImportOutcome {
    support::import(core, calendar_id, ics(body), existing)
}

#[test]
fn a_recurring_event_has_an_occurrence_on_every_date_it_falls_on() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            repeat(Frequency::Weekly, 1, count(3)),
        ),
    );

    let found = occurrences(&core, "2026-10-01", "2026-11-01");

    assert_eq!(
        found
            .iter()
            .map(|occurrence| (
                occurrence.identity.event,
                occurrence.shown_times,
                occurrence.title.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                id,
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
                "Yoga"
            ),
            (
                id,
                timed("2026-10-12T18:00:00", "2026-10-12T19:00:00"),
                "Yoga"
            ),
            (
                id,
                timed("2026-10-19T18:00:00", "2026-10-19T19:00:00"),
                "Yoga"
            ),
        ]
    );
    let ids: Vec<_> = found
        .iter()
        .map(|occurrence| support::rid(occurrence).clone())
        .collect();
    assert_eq!(ids.len(), 3);
    assert!(ids[0] != ids[1] && ids[1] != ids[2]);
}

#[test]
fn only_the_occurrences_in_the_range_are_given_and_a_single_event_has_no_recurrence_id() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    create(
        &core,
        recurring(
            home.id,
            "Standup",
            timed("2026-10-05T09:00:00", "2026-10-05T09:15:00"),
            repeat(Frequency::Daily, 1, RepeatEnd::Never),
        ),
    );
    create(
        &core,
        draft(
            home.id,
            "Lunch",
            timed("2026-10-08T12:00:00", "2026-10-08T13:00:00"),
        ),
    );

    let found = occurrences(&core, "2026-10-07", "2026-10-09");

    assert_eq!(
        found
            .iter()
            .map(|occurrence| (
                occurrence.title.as_str(),
                occurrence.kind != EventKind::Single
            ))
            .collect::<Vec<_>>(),
        [("Standup", true), ("Standup", true), ("Lunch", false)]
    );
}

#[test]
fn a_weekly_meeting_stays_at_its_wall_time_when_the_clocks_change() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // Berlin's clocks go back on 25 October 2026.
    create(
        &core,
        recurring(
            home.id,
            "Team",
            timed("2026-10-19T09:00:00", "2026-10-19T10:00:00"),
            repeat(Frequency::Weekly, 1, RepeatEnd::Never),
        ),
    );

    assert_eq!(
        starts(&core, "2026-10-19", "2026-11-03"),
        [
            "2026-10-19 09:00:00",
            "2026-10-26 09:00:00",
            "2026-11-02 09:00:00"
        ]
    );
}

#[test]
fn occurrences_are_expanded_in_the_event_time_zone_and_shown_in_the_display_time_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // 9:00 in Berlin; New York changes its clocks a week after Berlin.
    create(
        &core,
        recurring(
            home.id,
            "Team",
            timed("2026-10-19T09:00:00", "2026-10-19T10:00:00"),
            repeat(Frequency::Weekly, 1, count(3)),
        ),
    );

    harness.clock.set_time_zone("America/New_York");

    assert_eq!(
        starts(&core, "2026-10-01", "2026-11-10"),
        [
            "2026-10-19 03:00:00",
            "2026-10-26 04:00:00",
            "2026-11-02 03:00:00"
        ]
    );
}

#[test]
fn an_interval_skips_dates_and_until_ends_on_its_date() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    create(
        &core,
        recurring(
            home.id,
            "Run",
            timed("2026-10-05T07:00:00", "2026-10-05T08:00:00"),
            repeat(Frequency::Daily, 2, until("2026-10-11")),
        ),
    );

    assert_eq!(
        starts(&core, "2026-10-01", "2026-11-01"),
        [
            "2026-10-05 07:00:00",
            "2026-10-07 07:00:00",
            "2026-10-09 07:00:00",
            "2026-10-11 07:00:00"
        ]
    );
}

#[test]
fn all_day_events_repeat_monthly_and_yearly() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    create(
        &core,
        recurring(
            home.id,
            "Rent",
            all_day("2026-10-31", "2026-11-01"),
            repeat(Frequency::Monthly, 1, count(3)),
        ),
    );
    create(
        &core,
        recurring(
            home.id,
            "Birthday",
            all_day("2026-10-20", "2026-10-21"),
            repeat(Frequency::Yearly, 1, until("2028-12-31")),
        ),
    );

    // RFC 5545: a month without a 31st has no Occurrence.
    assert_eq!(
        starts(&core, "2026-10-01", "2029-12-31"),
        [
            "2026-10-20",
            "2026-10-31",
            "2026-12-31",
            "2027-01-31",
            "2027-10-20",
            "2028-10-20"
        ]
    );
    assert_eq!(
        occurrences(&core, "2026-12-31", "2027-01-01")[0].shown_times,
        all_day("2026-12-31", "2027-01-01")
    );
}

#[test]
fn a_recurring_event_without_an_end_still_has_occurrences_years_later() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    create(
        &core,
        recurring(
            home.id,
            "Standup",
            timed("2026-10-05T09:00:00", "2026-10-05T09:15:00"),
            repeat(Frequency::Weekly, 1, RepeatEnd::Never),
        ),
    );

    assert_eq!(
        starts(&core, "2036-10-06", "2036-10-07"),
        ["2036-10-06 09:00:00"]
    );
}

#[test]
fn the_repeat_rule_reads_back_and_an_edit_of_other_fields_keeps_it() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let rule = repeat(Frequency::Weekly, 2, until("2026-12-31"));
    let created = core
        .create_event(recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            rule,
        ))
        .unwrap();
    assert_eq!(created.repeat, Some(rule));
    assert!(!created.custom_repeat);
    assert_eq!(created.kind, EventKind::RecurringEvent);

    core.edit_event(
        created.identity.event,
        recurring(
            home.id,
            "Yin yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            rule,
        ),
    )
    .unwrap();

    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(created.identity.event))
            .unwrap()
            .repeat,
        Some(rule)
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-10-31").len(), 2);
}

#[test]
fn an_edit_can_change_or_remove_the_repeat_rule() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let shown_times = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            shown_times,
            repeat(Frequency::Weekly, 1, count(5)),
        ),
    );

    let daily = repeat(Frequency::Daily, 1, count(2));
    core.edit_event(id, recurring(home.id, "Yoga", shown_times, daily))
        .unwrap();
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap()
            .repeat,
        Some(daily)
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 2);

    core.edit_event(id, draft(home.id, "Yoga", shown_times))
        .unwrap();
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap()
            .repeat,
        None
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 1);
}

/// A rule the user's edit makes that FreeCal can't expand, here one whose
/// end date stays before the start moved past it, is an error returned, not
/// a Local Store Malfunction: only a stored value stops FreeCal (ADR 0021,
/// case 1).
#[test]
fn a_rule_an_edit_makes_that_doesnt_build_is_refused_not_a_stop() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let weekly = repeat(Frequency::Weekly, 1, until("2026-10-19"));
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            weekly,
        ),
    );

    let edited = core.edit_event(
        id,
        recurring(
            home.id,
            "Yoga",
            timed("2026-11-02T18:00:00", "2026-11-02T19:00:00"),
            weekly,
        ),
    );

    assert!(
        matches!(edited, Err(CoreError::InvalidRepeat)),
        "{edited:?}"
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 3);
}

#[test]
fn a_repeat_rule_without_any_occurrence_is_refused() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let shown_times = timed("2026-10-05T18:00:00", "2026-10-05T19:00:00");

    for rule in [
        repeat(Frequency::Daily, 0, RepeatEnd::Never),
        repeat(Frequency::Daily, 1, count(0)),
        repeat(Frequency::Daily, 1, until("2026-10-04")),
    ] {
        assert!(
            matches!(
                core.create_event(recurring(home.id, "Yoga", shown_times, rule)),
                Err(CoreError::InvalidRepeat)
            ),
            "{rule:?}"
        );
    }
    assert!(starts(&core, "2026-10-01", "2026-11-01").is_empty());
}

#[test]
fn deleting_one_occurrence_cancels_it_and_leaves_the_rest_and_can_be_undone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            repeat(Frequency::Weekly, 1, count(3)),
        ),
    );
    let second = occurrences(&core, "2026-10-12", "2026-10-13").remove(0);
    harness.signals.clear();

    core.delete_occurrence(&second.identity).unwrap();

    assert_eq!(
        starts(&core, "2026-10-01", "2026-11-01"),
        ["2026-10-05 18:00:00", "2026-10-19 18:00:00"]
    );
    assert!(
        core.occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap()
            .repeat
            .is_some()
    );
    assert_eq!(
        harness.signals.received(),
        [Signal::OccurrencesChanged {
            calendar_ids: vec![home.id]
        }]
    );

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 3);
}

/// A Recurring Event's excluded dates are a set: the Local Store writes
/// them sorted, each once, whatever order and repeats its column had
/// (ticket 219).
#[test]
fn the_excluded_dates_are_stored_sorted_and_each_once() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            repeat(Frequency::Weekly, 1, count(5)),
        ),
    );
    harness.arrange_local_store(&format!(
        "UPDATE entry_version SET exdates = \
         '2026-10-26T18:00:00, 2026-10-12T18:00:00,2026-10-26T18:00:00' WHERE {}",
        harness.current_entry_version(id)
    ));
    let third = occurrences(&core, "2026-10-19", "2026-10-20").remove(0);

    core.delete_occurrence(&third.identity).unwrap();

    assert_eq!(
        harness.read_local_store::<String>(&format!(
            "SELECT exdates FROM current_entry_version WHERE {}",
            harness.current_entry_version(id)
        )),
        ["2026-10-12T18:00:00,2026-10-19T18:00:00,2026-10-26T18:00:00"]
    );
    assert_eq!(
        starts(&core, "2026-10-01", "2026-11-30"),
        ["2026-10-05 18:00:00", "2026-11-02 18:00:00"]
    );
}

/// An excluded date that doesn't read stops FreeCal on reading the Event and
/// listing its range, as an unreadable stored time does (ticket 219; ADR
/// 0021, case 1).
#[test]
fn an_unreadable_excluded_date_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            repeat(Frequency::Weekly, 1, count(3)),
        ),
    );
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET exdates = '2026-10-12T18:00:00,not a time' WHERE {}",
            harness.current_entry_version(id)
        ),
    );

    drop(core);

    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrence_details(&OccurrenceIdentity::of_event(id))),
        "exdates",
    );
    drop(core);
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrences(date("2026-10-05"), date("2026-10-06"))),
        "exdates",
    );
}

#[test]
fn deleting_a_recurring_event_deletes_all_its_occurrences() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let id = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
            repeat(Frequency::Weekly, 1, RepeatEnd::Never),
        ),
    );

    core.delete_event(id).unwrap();

    assert!(starts(&core, "2026-10-01", "2027-11-01").is_empty());
}

/// A weekly meeting from a file: Mondays at 9:00 in Berlin until the last
/// one on 2 November, given in UTC as Google writes it, without 19 October,
/// and with 26 October moved to 11:00.
const WEEKLY_FROM_A_FILE: &str = "BEGIN:VEVENT\nUID:team\nSUMMARY:Team\n\
     DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000\n\
     RRULE:FREQ=WEEKLY;UNTIL=20261102T080000Z\n\
     EXDATE;TZID=Europe/Berlin:20261019T090000\nEND:VEVENT\n\
     BEGIN:VEVENT\nUID:team\nSUMMARY:Team (moved)\n\
     RECURRENCE-ID;TZID=Europe/Berlin:20261026T090000\n\
     DTSTART;TZID=Europe/Berlin:20261026T110000\nDTEND;TZID=Europe/Berlin:20261026T120000\n\
     END:VEVENT\n";

#[test]
fn an_import_carries_the_rule_the_cancelled_occurrences_and_the_changed_ones() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");

    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

    let found = occurrences(&core, "2026-10-01", "2026-11-30");
    assert_eq!(
        found
            .iter()
            .map(|occurrence| (occurrence.title.as_str(), occurrence.shown_times))
            .collect::<Vec<_>>(),
        [
            ("Team", timed("2026-10-05T09:00:00", "2026-10-05T10:00:00")),
            ("Team", timed("2026-10-12T09:00:00", "2026-10-12T10:00:00")),
            (
                "Team (moved)",
                timed("2026-10-26T11:00:00", "2026-10-26T12:00:00")
            ),
            ("Team", timed("2026-11-02T09:00:00", "2026-11-02T10:00:00")),
        ]
    );
    let moved = core
        .occurrence_details(&OccurrenceIdentity::of_event(found[2].identity.event))
        .unwrap();
    // An Exception shows the repeat rule of its Recurring Event.
    assert_eq!(
        moved.repeat,
        Some(repeat(Frequency::Weekly, 1, until("2026-11-02")))
    );
    assert_eq!(
        harness.stored_recurrence_id(moved.identity.event),
        Some(recurrence_id("2026-10-26T09:00:00[Europe/Berlin]"))
    );
    assert_eq!(moved.kind, EventKind::Exception);
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(found[0].identity.event))
            .unwrap()
            .repeat,
        Some(repeat(Frequency::Weekly, 1, until("2026-11-02")))
    );
}

/// A daily meeting at 9:00 in Berlin whose cancelled Occurrences a file
/// names in four forms: in UTC, in a third zone, as a date and without a
/// zone; and a daily all-day Event whose are a time in UTC and a date.
const EXCLUDED_IN_EVERY_FORM: &str = "BEGIN:VEVENT\nUID:daily\nSUMMARY:Daily\n\
     DTSTART;TZID=Europe/Berlin:20261005T090000\nDTEND;TZID=Europe/Berlin:20261005T100000\n\
     RRULE:FREQ=DAILY;COUNT=6\nEXDATE:20261006T070000Z\n\
     EXDATE;TZID=America/New_York:20261007T030000\nEXDATE;VALUE=DATE:20261008\n\
     EXDATE:20261009T090000\nEND:VEVENT\n\
     BEGIN:VEVENT\nUID:days\nSUMMARY:Days\n\
     DTSTART;VALUE=DATE:20261005\nDTEND;VALUE=DATE:20261006\nRRULE:FREQ=DAILY;COUNT=4\n\
     EXDATE:20261006T120000Z\nEXDATE;VALUE=DATE:20261007\nEND:VEVENT\n";

/// Ticket 257: each form of an `EXDATE` cancels the Occurrence it names,
/// whatever its zone or kind, as an Event Schedule holds it in its start's
/// (ADR 0022).
#[test]
fn an_excluded_date_in_any_zone_or_kind_cancels_its_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");

    import(
        &core,
        home.id,
        EXCLUDED_IN_EVERY_FORM,
        ExistingEvents::Update,
    );

    let found = occurrences(&core, "2026-10-01", "2026-10-31");
    let shown: Vec<(&str, ShownTimes)> = found
        .iter()
        .map(|occurrence| (occurrence.title.as_str(), occurrence.shown_times))
        .collect();
    assert_eq!(
        shown,
        [
            ("Days", all_day("2026-10-05", "2026-10-06")),
            ("Daily", timed("2026-10-05T09:00:00", "2026-10-05T10:00:00")),
            ("Days", all_day("2026-10-08", "2026-10-09")),
            ("Daily", timed("2026-10-10T09:00:00", "2026-10-10T10:00:00")),
        ]
    );
}

/// iCalendar allows several revisions of one Exception, told apart by
/// `SEQUENCE`.
#[test]
fn of_two_exceptions_for_one_occurrence_an_import_keeps_the_highest_sequence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let revised = format!(
        "{WEEKLY_FROM_A_FILE}BEGIN:VEVENT\nUID:team\nSUMMARY:Team (moved later)\nSEQUENCE:1\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261026T090000\n\
         DTSTART;TZID=Europe/Berlin:20261026T140000\nDTEND;TZID=Europe/Berlin:20261026T150000\n\
         END:VEVENT\n"
    );

    import(&core, home.id, &revised, ExistingEvents::Update);

    let moved = occurrences(&core, "2026-10-26", "2026-10-27");
    assert_eq!(
        moved
            .iter()
            .map(|occurrence| occurrence.title.as_str())
            .collect::<Vec<_>>(),
        ["Team (moved later)"]
    );
}

#[test]
fn deleting_a_changed_occurrence_doesnt_bring_back_the_original() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
    let moved = occurrences(&core, "2026-10-26", "2026-10-27").remove(0);

    core.delete_occurrence(&moved.identity).unwrap();

    assert!(starts(&core, "2026-10-26", "2026-10-27").is_empty());
    assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 3);
}

#[test]
fn deleting_the_whole_recurring_event_from_a_changed_occurrence_deletes_it_all() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
    let moved = occurrences(&core, "2026-10-26", "2026-10-27").remove(0);

    core.delete_event(moved.identity.event).unwrap();

    assert!(starts(&core, "2026-10-01", "2026-11-30").is_empty());
}

#[test]
fn an_import_update_replaces_the_changed_occurrences_and_the_undo_restores_them() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
    let again = WEEKLY_FROM_A_FILE
        .replace("Team (moved)", "Team (moved again)")
        .replace("20261026T110000", "20261026T140000")
        .replace("20261026T120000", "20261026T150000");
    let file = ImportFile::new("events.ics", ics(&again));
    let preview = core.preview_import(&file, home.id).unwrap();
    assert_eq!((preview.new_events, preview.existing_events), (0, 1));

    core.run_import(&preview, ExistingEvents::Update).unwrap();

    let moved = occurrences(&core, "2026-10-26", "2026-10-27");
    assert_eq!(
        moved
            .iter()
            .map(|occurrence| (occurrence.title.as_str(), occurrence.shown_times))
            .collect::<Vec<_>>(),
        [(
            "Team (moved again)",
            timed("2026-10-26T14:00:00", "2026-10-26T15:00:00")
        )]
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);

    core.ctrl_z().unwrap().unwrap();
    assert_eq!(
        occurrences(&core, "2026-10-26", "2026-10-27")[0].title,
        "Team (moved)"
    );
}

/// `WEEKLY_FROM_A_FILE`'s Recurring Event with an Exception of each of its
/// four Occurrences, their recurrence IDs in UTC, in New York's time, a time
/// without a zone and a date: 09:00 in Berlin each.
fn weekly_with_four_recurrence_id_forms() -> String {
    let exception = |title: &str, recurrence_id: &str, day: &str| {
        format!(
            "BEGIN:VEVENT\nUID:team\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
             DTSTART;TZID=Europe/Berlin:{day}T150000\nDTEND;TZID=Europe/Berlin:{day}T160000\n\
             END:VEVENT\n"
        )
    };
    let recurring = WEEKLY_FROM_A_FILE
        .split_inclusive("END:VEVENT\n")
        .next()
        .unwrap();
    [
        recurring.to_owned(),
        exception("UTC", ":20261005T070000Z", "20261005"),
        exception(
            "New York",
            ";TZID=America/New_York:20261012T030000",
            "20261012",
        ),
        exception("Floating", ":20261026T090000", "20261026"),
        exception("Date", ";VALUE=DATE:20261102", "20261102"),
    ]
    .concat()
}

/// ADR 0022: beside its Recurring Event, an Exception's recurrence ID is
/// stored in the Recurring Event's zone, whatever form it came in.
#[test]
fn an_imported_exception_is_stored_in_its_recurring_events_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");

    import(
        &core,
        home.id,
        &weekly_with_four_recurrence_id_forms(),
        ExistingEvents::Update,
    );

    let stored: Vec<_> = occurrences(&core, "2026-10-01", "2026-11-30")
        .into_iter()
        .map(|occurrence| {
            let event = core
                .occurrence_details(&OccurrenceIdentity::of_event(occurrence.identity.event))
                .unwrap();
            let stored = harness.stored_recurrence_id(event.identity.event);
            (event.title, rid_text(stored.as_ref()).unwrap())
        })
        .collect();
    assert_eq!(
        stored,
        [
            ("UTC", "2026-10-05"),
            ("New York", "2026-10-12"),
            ("Floating", "2026-10-26"),
            ("Date", "2026-11-02"),
        ]
        .map(|(title, day)| (title.to_owned(), format!("{day}T09:00:00[Europe/Berlin]")))
    );
}

/// ADR 0022: an Exception naming no Occurrence of its Recurring Event's
/// rule, a cancelled one or a Tuesday, takes the Recurring Event's form all
/// the same.
#[test]
fn an_exception_naming_no_occurrence_is_stored_in_its_recurring_events_zone() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let exception = |recurrence_id: &str| {
        format!(
            "BEGIN:VEVENT\nUID:team\nSUMMARY:Nowhere\n\
             RECURRENCE-ID;TZID=America/New_York:{recurrence_id}\n\
             DTSTART;TZID=Europe/Berlin:20261020T150000\n\
             DTEND;TZID=Europe/Berlin:20261020T160000\nEND:VEVENT\n"
        )
    };
    // 19 October is cancelled, 20 October a Tuesday.
    let file = [
        WEEKLY_FROM_A_FILE.to_owned(),
        exception("20261019T030000"),
        exception("20261020T030000"),
    ]
    .concat();

    import(&core, home.id, &file, ExistingEvents::Update);

    assert_eq!(
        harness.read_local_store::<String>(
            "SELECT recurrence_id FROM current_entry_version \
             WHERE recurrence_id IS NOT NULL ORDER BY recurrence_id"
        ),
        [
            "2026-10-19T09:00:00[Europe/Berlin]",
            "2026-10-20T09:00:00[Europe/Berlin]",
            "2026-10-26T09:00:00[Europe/Berlin]",
        ]
    );
}

#[test]
fn an_import_update_replaces_a_changed_occurrence_whose_recurrence_id_is_written_differently() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
    let moved = occurrences(&core, "2026-10-26", "2026-10-27").remove(0);
    // The same time in another zone, as a server may write it.
    harness.arrange_local_store(&format!(
        "UPDATE entry_version SET recurrence_id = '2026-10-26T04:00:00[America/New_York]' \
         WHERE {}",
        harness.current_entry_version(moved.identity.event)
    ));
    let again = WEEKLY_FROM_A_FILE.replace("Team (moved)", "Team (moved again)");

    import(&core, home.id, &again, ExistingEvents::Update);

    let now = occurrences(&core, "2026-10-26", "2026-10-27");
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].title, "Team (moved again)");
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(moved.identity.event))
            .unwrap(),
        core.occurrence_details(&OccurrenceIdentity::of_event(now[0].identity.event))
            .unwrap()
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
}

/// A Recurring Event in Berlin with the rule `rule` from `start`, a wall
/// time on 28 or 29 March 2026, when 02:00 to 03:00 doesn't exist there,
/// titled `uid`, with the `EXDATE` lines `exdates`.
fn in_the_skipped_hour(uid: &str, start: &str, rule: &str, exdates: &str) -> String {
    format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{uid}\nDTSTART;TZID=Europe/Berlin:{start}\n\
         DTEND;TZID=Europe/Berlin:{start}\nRRULE:{rule}\n{exdates}END:VEVENT\n"
    )
}

/// An Exception of the UID `uid` titled `title`, naming its Occurrence by
/// `recurrence_id`, the property's parameters and value.
fn changed(uid: &str, title: &str, recurrence_id: &str) -> String {
    format!(
        "BEGIN:VEVENT\nUID:{uid}\nSUMMARY:{title}\nRECURRENCE-ID{recurrence_id}\n\
         DTSTART:20260329T100000Z\nDTEND:20260329T110000Z\nEND:VEVENT\n"
    )
}

/// The titles of the Occurrences on 28 to 30 March 2026, in their order.
fn titles_around_the_skipped_hour(core: &Core) -> Vec<String> {
    occurrences(core, "2026-03-28", "2026-03-31")
        .into_iter()
        .map(|occurrence| occurrence.title)
        .collect()
}

/// Ticket 252: the Occurrence of a rule at 02:30 in Berlin on 29 March 2026,
/// shown at 03:30, is cancelled by an `EXDATE` naming its instant in UTC or
/// in a third zone, as by one naming its wall time in Berlin.
#[test]
fn an_excluded_date_in_another_zone_cancels_the_occurrence_in_the_skipped_hour() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let daily = |uid, exdate| {
        in_the_skipped_hour(
            uid,
            "20260328T023000",
            "FREQ=DAILY;COUNT=3",
            &format!("EXDATE{exdate}\n"),
        )
    };
    let file = [
        daily("utc", ":20260329T013000Z"),
        daily("new-york", ";TZID=America/New_York:20260328T213000"),
        daily("berlin", ";TZID=Europe/Berlin:20260329T023000"),
    ]
    .concat();

    import(&core, home.id, &file, ExistingEvents::Update);

    assert_eq!(
        titles_around_the_skipped_hour(&core).len(),
        6,
        "two Occurrences of each"
    );
    assert_eq!(
        harness.read_local_store::<String>("SELECT DISTINCT exdates FROM current_entry_version"),
        ["2026-03-29T02:30:00"]
    );
}

/// Ticket 252: an Exception whose recurrence ID names the instant of the
/// Occurrence in the skipped hour in UTC replaces that Occurrence, from a
/// file with its Recurring Event and from one without.
#[test]
fn an_exception_in_utc_replaces_the_occurrence_in_the_skipped_hour() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let daily = |uid| in_the_skipped_hour(uid, "20260328T023000", "FREQ=DAILY;COUNT=3", "");
    let file = [
        daily("with"),
        changed("with", "Changed", ":20260329T013000Z"),
        daily("without"),
    ]
    .concat();

    import(&core, home.id, &file, ExistingEvents::Update);
    let alone = changed("without", "Changed alone", ":20260329T013000Z");
    import(&core, home.id, &alone, ExistingEvents::Update);

    let mut titles = titles_around_the_skipped_hour(&core);
    titles.sort();
    assert_eq!(
        titles,
        [
            "Changed",
            "Changed alone",
            "with",
            "with",
            "without",
            "without"
        ]
    );
    assert_eq!(
        harness.read_local_store::<String>(
            "SELECT recurrence_id FROM current_entry_version \
             WHERE recurrence_id IS NOT NULL"
        ),
        [
            "2026-03-29T02:30:00[Europe/Berlin]",
            "2026-03-29T02:30:00[Europe/Berlin]"
        ]
    );
}

/// Ticket 252: of two Occurrences that start at one instant, an hourly
/// rule's at 02:30 and 03:30 on 29 March 2026 in Berlin, a recurrence ID
/// naming that instant in UTC names the one whose own wall time it is.
#[test]
fn of_two_occurrences_at_one_instant_a_recurrence_id_names_the_one_at_its_wall_time() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let file = [
        in_the_skipped_hour("hourly", "20260329T013000", "FREQ=HOURLY;COUNT=4", ""),
        changed("hourly", "Changed", ":20260329T013000Z"),
    ]
    .concat();

    import(&core, home.id, &file, ExistingEvents::Update);

    assert_eq!(
        harness.read_local_store::<String>(
            "SELECT recurrence_id FROM current_entry_version \
             WHERE recurrence_id IS NOT NULL"
        ),
        ["2026-03-29T03:30:00[Europe/Berlin]"]
    );
    assert_eq!(
        titles_around_the_skipped_hour(&core),
        ["hourly", "hourly", "hourly", "Changed"]
    );
}

/// Ticket 252: a recurrence ID at the instant of 03:30 in Berlin on 29
/// March 2026 names a rule's Occurrence at 03:30, and is converted as ADR
/// 0022 says where the rule gives none at that instant.
#[test]
fn a_recurrence_id_after_the_skipped_hour_names_its_own_wall_time() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let daily = |uid, start| {
        [
            in_the_skipped_hour(uid, start, "FREQ=DAILY;COUNT=3", ""),
            changed(uid, "Changed", ":20260329T013000Z"),
        ]
        .concat()
    };
    let file = [
        daily("at-three", "20260328T033000"),
        daily("at-nine", "20260328T090000"),
    ]
    .concat();

    import(&core, home.id, &file, ExistingEvents::Update);

    assert_eq!(
        harness.read_local_store::<String>(
            "SELECT recurrence_id FROM current_entry_version \
             WHERE recurrence_id IS NOT NULL"
        ),
        [
            "2026-03-29T03:30:00[Europe/Berlin]",
            "2026-03-29T03:30:00[Europe/Berlin]"
        ]
    );
}

#[test]
fn a_custom_rule_from_a_file_keeps_its_weekdays_while_its_frequency_stays() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    // Every 2 weeks on Sunday and Tuesday.
    import(
        &core,
        home.id,
        "BEGIN:VEVENT\nUID:swim\nSUMMARY:Swim\nDTSTART;VALUE=DATE:20261004\n\
         RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,TU;WKST=SU\nEND:VEVENT\n",
        ExistingEvents::Update,
    );
    let id = occurrences(&core, "2026-10-04", "2026-10-05")[0]
        .identity
        .event;
    let event = core
        .occurrence_details(&OccurrenceIdentity::of_event(id))
        .unwrap();
    assert_eq!(
        event.repeat,
        Some(repeat(Frequency::Weekly, 2, RepeatEnd::Never))
    );
    assert!(event.custom_repeat);
    assert_eq!(
        starts(&core, "2026-10-01", "2026-10-31"),
        ["2026-10-04", "2026-10-06", "2026-10-18", "2026-10-20"]
    );

    core.edit_event(
        id,
        recurring(
            home.id,
            "Swim",
            all_day("2026-10-04", "2026-10-05"),
            repeat(Frequency::Weekly, 1, count(4)),
        ),
    )
    .unwrap();

    assert!(
        core.occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap()
            .custom_repeat
    );
    assert_eq!(
        starts(&core, "2026-10-01", "2026-10-31"),
        ["2026-10-04", "2026-10-06", "2026-10-11", "2026-10-13"]
    );
}

#[test]
fn a_rule_freecal_cant_read_leaves_the_event_as_its_first_occurrence() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        &event(
            "odd",
            "DTSTART:20261005T070000Z\nRRULE:FREQ=FORTNIGHTLY",
            "DTEND:20261005T080000Z",
        ),
        ExistingEvents::Update,
    );

    let found = occurrences(&core, "2026-10-01", "2026-12-01");

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, EventKind::Single);
    assert_eq!(
        core.occurrence_details(&OccurrenceIdentity::of_event(found[0].identity.event))
            .unwrap()
            .repeat,
        None
    );
}

#[test]
fn a_rule_that_repeats_every_second_from_long_ago_doesnt_stall_the_grid() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(
        &core,
        home.id,
        &event(
            "busy",
            "DTSTART:20000101T000000Z\nRRULE:FREQ=SECONDLY",
            "DTEND:20000101T000001Z",
        ),
        ExistingEvents::Update,
    );

    occurrences(&core, "2026-10-01", "2026-11-01");
}

/// Exceptions without their Recurring Event, such as an invitation to one
/// Occurrence, are Events of their own (ticket 88) until it arrives, which
/// replaces them but for those it has too (ticket 255).
mod exceptions_alone {
    use super::*;

    /// An invitation to the Occurrence on 12 October of `WEEKLY_FROM_A_FILE`,
    /// moved to 13:00, its recurrence ID given in New York's time: 03:00
    /// there is 09:00 in Berlin.
    const INVITATION: &str = "BEGIN:VEVENT\nUID:team\nSUMMARY:Team (invited)\n\
         RECURRENCE-ID;TZID=America/New_York:20261012T030000\n\
         DTSTART;TZID=Europe/Berlin:20261012T130000\nDTEND;TZID=Europe/Berlin:20261012T140000\n\
         END:VEVENT\n";

    /// The Exception `WEEKLY_FROM_A_FILE` has, of 26 October.
    const MOVED: &str = "BEGIN:VEVENT\nUID:team\nSUMMARY:Team (moved)\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20261026T090000\n\
         DTSTART;TZID=Europe/Berlin:20261026T110000\nDTEND;TZID=Europe/Berlin:20261026T120000\n\
         END:VEVENT\n";

    /// Each Occurrence in October and November with its title and whether
    /// it is one of a Recurring Event.
    fn shown(core: &Core) -> Vec<(String, ShownTimes, bool)> {
        occurrences(core, "2026-10-01", "2026-11-30")
            .into_iter()
            .map(|occurrence| {
                let of_recurring = occurrence.kind != EventKind::Single;
                (occurrence.title, occurrence.shown_times, of_recurring)
            })
            .collect()
    }

    #[test]
    fn shows_at_its_own_time_and_edits_as_a_single_event() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let file = ImportFile::new("invitation.ics", ics(INVITATION));
        let preview = core.preview_import(&file, home.id).unwrap();
        assert_eq!((preview.new_events, preview.existing_events), (1, 0));

        core.run_import(&preview, ExistingEvents::Update).unwrap();

        let shown_times = timed("2026-10-12T13:00:00", "2026-10-12T14:00:00");
        assert_eq!(
            shown(&core),
            [("Team (invited)".to_owned(), shown_times, false)]
        );
        let id = occurrences(&core, "2026-10-12", "2026-10-13")[0]
            .identity
            .event;
        let invited = core
            .occurrence_details(&OccurrenceIdentity::of_event(id))
            .unwrap();
        // With no Recurring Event to take the zone from, it is in UTC
        // (ADR 0022).
        assert_eq!(
            harness.stored_recurrence_id(invited.identity.event),
            Some(recurrence_id("2026-10-12T07:00:00[UTC]"))
        );
        assert_eq!(invited.repeat, None);
        core.edit_event(id, draft(home.id, "Team (renamed)", shown_times))
            .unwrap();
        assert_eq!(
            shown(&core),
            [("Team (renamed)".to_owned(), shown_times, false)]
        );
        core.delete_event(id).unwrap();
        assert!(shown(&core).is_empty());
    }

    /// ADR 0022: the Exception's recurrence ID, given in New York's time,
    /// is stored in its Recurring Event's zone, and the commands find it by
    /// the ID its Occurrence shows.
    #[test]
    fn one_imported_after_it_moves_and_deletes_as_its_occurrence_by_the_id_it_shows() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
        import(&core, home.id, INVITATION, ExistingEvents::Update);
        let invited = occurrences(&core, "2026-10-12", "2026-10-13").remove(0);
        let name = invited.identity.clone();
        let rid = harness
            .stored_recurrence_id(invited.identity.event)
            .unwrap();
        assert_eq!(
            (invited.title.as_str(), &rid),
            (
                "Team (invited)",
                &recurrence_id("2026-10-12T09:00:00[Europe/Berlin]")
            )
        );

        let shown_times = timed("2026-10-12T15:00:00", "2026-10-12T16:00:00");
        core.reschedule_occurrence(
            &name,
            crate::support::choice(Scope::This, false),
            shown_times,
        )
        .unwrap();

        let moved = occurrences(&core, "2026-10-12", "2026-10-13");
        assert_eq!(
            moved
                .iter()
                .map(|occurrence| (
                    occurrence.identity.event,
                    occurrence.shown_times,
                    &occurrence.identity
                ))
                .collect::<Vec<_>>(),
            [(invited.identity.event, shown_times, &name)]
        );
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
        core.delete_occurrence(&name).unwrap();
        assert!(occurrences(&core, "2026-10-12", "2026-10-13").is_empty());
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 3);
    }

    /// ADR 0022: without their Recurring Event, a date and a time without a
    /// zone stay as they came, and a time with a zone is in UTC, so the
    /// three name three Occurrences.
    #[test]
    fn a_date_a_floating_time_and_a_zoned_time_are_three_occurrences() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let three = [
            ("Date", ";VALUE=DATE:20261012"),
            ("Floating", ":20261012T090000"),
            ("Zoned", ";TZID=Europe/Berlin:20261012T090000"),
        ]
        .map(|(title, recurrence_id)| {
            INVITATION
                .replace("Team (invited)", title)
                .replace(";TZID=America/New_York:20261012T030000", recurrence_id)
        })
        .concat();

        import(&core, home.id, &three, ExistingEvents::Update);

        let mut stored: Vec<_> = occurrences(&core, "2026-10-12", "2026-10-13")
            .into_iter()
            .map(|occurrence| {
                let event = core
                    .occurrence_details(&OccurrenceIdentity::of_event(occurrence.identity.event))
                    .unwrap();
                let stored = harness.stored_recurrence_id(event.identity.event);
                (event.title, rid_text(stored.as_ref()))
            })
            .collect();
        stored.sort();
        assert_eq!(
            stored,
            [
                ("Date".to_owned(), Some("2026-10-12".to_owned())),
                (
                    "Floating".to_owned(),
                    Some("2026-10-12T09:00:00".to_owned())
                ),
                (
                    "Zoned".to_owned(),
                    Some("2026-10-12T07:00:00[UTC]".to_owned())
                ),
            ]
        );
    }

    /// Ticket 87's rule: an Occurrence has one Exception.
    #[test]
    fn the_recurring_events_own_exception_for_the_occurrence_replaces_it() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(
            &core,
            home.id,
            &MOVED.replace("Team (moved)", "Team (invited)"),
            ExistingEvents::Update,
        );
        let alone = occurrences(&core, "2026-10-26", "2026-10-27").remove(0);
        assert_eq!(
            harness.stored_recurrence_id(alone.identity.event),
            Some(recurrence_id("2026-10-26T08:00:00[UTC]"))
        );

        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

        let moved = occurrences(&core, "2026-10-26", "2026-10-27");
        assert_eq!(
            moved
                .iter()
                .map(|occurrence| {
                    let stored = harness.stored_recurrence_id(occurrence.identity.event);
                    (occurrence.title.as_str(), stored)
                })
                .collect::<Vec<_>>(),
            [(
                "Team (moved)",
                Some(recurrence_id("2026-10-26T09:00:00[Europe/Berlin]"))
            )]
        );
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
    }

    /// One for a cancelled Occurrence changes none of its Occurrences, and
    /// goes all the same.
    #[test]
    fn one_that_matches_no_occurrence_is_removed_too() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        // 19 October is cancelled.
        let cancelled = INVITATION
            .replace("20261012T030000", "20261019T030000")
            .replace("20261012T1", "20261019T1");
        import(&core, home.id, &cancelled, ExistingEvents::Update);

        let outcome = import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

        assert_eq!(outcome.removed, 1);
        assert!(occurrences(&core, "2026-10-19", "2026-10-20").is_empty());
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
    }

    #[test]
    fn an_all_day_one_imported_after_it_keeps_its_date_and_joins_by_it() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let daily = "BEGIN:VEVENT\nUID:trip\nSUMMARY:Trip\nDTSTART;VALUE=DATE:20261005\n\
             DTEND;VALUE=DATE:20261006\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n";
        let changed = "BEGIN:VEVENT\nUID:trip\nSUMMARY:Trip (changed)\n\
             RECURRENCE-ID;VALUE=DATE:20261006\nDTSTART;VALUE=DATE:20261006\n\
             DTEND;VALUE=DATE:20261007\nEND:VEVENT\n";
        import(&core, home.id, daily, ExistingEvents::Update);

        import(&core, home.id, changed, ExistingEvents::Update);

        let changed = occurrences(&core, "2026-10-06", "2026-10-07").remove(0);
        assert_eq!(
            harness.stored_recurrence_id(changed.identity.event),
            Some(recurrence_id("2026-10-06"))
        );

        assert_eq!(
            shown(&core),
            [
                ("Trip".to_owned(), all_day("2026-10-05", "2026-10-06"), true),
                (
                    "Trip (changed)".to_owned(),
                    all_day("2026-10-06", "2026-10-07"),
                    true
                ),
                ("Trip".to_owned(), all_day("2026-10-07", "2026-10-08"), true),
            ]
        );
    }

    /// Another import of only Exceptions, or the same file again.
    #[test]
    fn another_import_of_it_updates_it_and_leaves_the_others() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(
            &core,
            home.id,
            &format!("{INVITATION}{MOVED}"),
            ExistingEvents::Update,
        );
        let id = occurrences(&core, "2026-10-12", "2026-10-13")[0]
            .identity
            .event;
        let file = ImportFile::new(
            "invitation.ics",
            ics(&INVITATION.replace("Team (invited)", "Team (updated)")),
        );
        let preview = core.preview_import(&file, home.id).unwrap();
        assert_eq!((preview.new_events, preview.existing_events), (0, 1));

        core.run_import(&preview, ExistingEvents::Update).unwrap();

        let titles: Vec<_> = occurrences(&core, "2026-10-01", "2026-11-30")
            .into_iter()
            .map(|occurrence| (occurrence.title, occurrence.identity.event == id))
            .collect();
        assert_eq!(
            titles,
            [
                ("Team (updated)".to_owned(), true),
                ("Team (moved)".to_owned(), false)
            ]
        );
    }

    /// iCalendar allows several revisions of one Exception, told apart by
    /// `SEQUENCE`.
    #[test]
    fn of_two_for_one_occurrence_in_a_file_the_highest_sequence_is_kept() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let later = INVITATION
            .replace("Team (invited)", "Team (invited later)")
            .replace("END:VEVENT", "SEQUENCE:1\nEND:VEVENT");

        import(
            &core,
            home.id,
            &format!("{later}{INVITATION}"),
            ExistingEvents::Update,
        );

        let titles: Vec<_> = shown(&core).into_iter().map(|(title, ..)| title).collect();
        assert_eq!(titles, ["Team (invited later)"]);
    }

    #[test]
    fn skip_leaves_it_and_copy_adds_it_again_under_a_new_uid() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let both = format!("{INVITATION}{MOVED}");
        import(&core, home.id, &both, ExistingEvents::Update);
        let changed = both.replace("Team (", "Team again (");

        import(&core, home.id, &changed, ExistingEvents::Skip);
        assert_eq!(shown(&core).len(), 2);
        import(&core, home.id, &changed, ExistingEvents::Copy);

        let mut titles: Vec<_> = shown(&core).into_iter().map(|(title, ..)| title).collect();
        titles.sort();
        assert_eq!(
            titles,
            [
                "Team (invited)",
                "Team (moved)",
                "Team again (invited)",
                "Team again (moved)"
            ]
        );
    }
}

#[test]
fn an_unreadable_stored_rule_stops_freecal() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let created = core
        .create_event(recurring(
            home.id,
            "Broken",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
            repeat(Frequency::Daily, 1, RepeatEnd::Never),
        ))
        .unwrap();
    harness.break_local_store(
        "entry_version_reads",
        &format!(
            "UPDATE entry_version SET rrule = 'FREQ=SOMETIMES' WHERE {}",
            harness.current_entry_version(created.identity.event)
        ),
    );

    drop(core);

    let core = harness.open();
    assert_malfunction(
        &panic_message(|| {
            core.occurrence_details(&OccurrenceIdentity::of_event(created.identity.event))
        }),
        "rrule",
    );
    drop(core);
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrences(date("2026-10-05"), date("2026-10-06"))),
        "rrule",
    );
}

/// A stored rule goes back into the Local Store as the text stored, not in
/// FreeCal's own form: an edit that keeps it writes the same text into the
/// new Entry Version.
#[test]
fn a_stored_rule_is_written_back_as_the_same_text() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    let key = create(
        &core,
        recurring(
            home.id,
            "Yoga",
            timed("2026-10-05T09:00:00", "2026-10-05T10:00:00"),
            repeat(Frequency::Weekly, 1, count(4)),
        ),
    );
    // A text the reader makes but FreeCal doesn't write itself: the parts
    // in another order.
    const RULE: &str = "BYDAY=MO,WE;FREQ=WEEKLY;COUNT=4";
    harness.arrange_local_store(&format!(
        "UPDATE entry_version SET rrule = '{RULE}' WHERE {}",
        harness.current_entry_version(key)
    ));
    drop(core);
    let core = harness.open();
    let shown = core
        .occurrence_details(&OccurrenceIdentity::of_event(key))
        .unwrap();
    assert!(shown.custom_repeat);

    core.edit_event(
        key,
        recurring(
            home.id,
            "Renamed",
            shown.shown_times,
            shown.repeat.expect("a weekly rule"),
        ),
    )
    .unwrap();

    assert_eq!(
        harness.read_local_store::<String>("SELECT rrule FROM entry_version ORDER BY id"),
        [RULE, RULE]
    );
}
