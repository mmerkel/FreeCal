mod support;

use support::{UndoApproved, assert_malfunction, panic_message};

use freecal_core::{
    CalendarId, CombinedEventKey, Core, CoreError, EventDraft, ExistingEvents, Frequency,
    ImportFile, Occurrence, Repeat, RepeatEnd, Scope, ShownTimes, Signal,
};
use support::{Harness, all_day, calendar, date, draft, event, ics, timed};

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

fn create(core: &Core, draft: EventDraft) -> CombinedEventKey {
    core.create_event(draft).unwrap().value.combined_event_key
}

fn occurrences(core: &Core, from: &str, to: &str) -> Vec<Occurrence> {
    core.occurrences(date(from), date(to)).unwrap()
}

/// When each Occurrence on the dates `from` up to `to` (exclusive) starts,
/// in the Display Time Zone.
fn starts(core: &Core, from: &str, to: &str) -> Vec<String> {
    occurrences(core, from, to)
        .into_iter()
        .map(|occurrence| match occurrence.shown_times {
            ShownTimes::AllDay { start, .. } => start.to_string(),
            ShownTimes::Timed { start, .. } => start.to_string(),
        })
        .collect()
}

fn import(core: &Core, calendar_id: CalendarId, body: &str, existing: ExistingEvents) {
    let file = ImportFile::new("events.ics", ics(body));
    let preview = core.preview_import(&file, calendar_id).unwrap();
    core.run_import(&preview, existing).unwrap();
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
                occurrence.combined_event_key.clone(),
                occurrence.shown_times,
                occurrence.title.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (
                id.clone(),
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
                "Yoga"
            ),
            (
                id.clone(),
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
        .map(|occurrence| occurrence.recurrence_id.clone().unwrap())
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
                occurrence.recurrence_id.is_some()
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
        .unwrap()
        .value;
    assert_eq!(created.repeat, Some(rule));
    assert!(!created.custom_repeat);
    assert_eq!(created.recurrence_id, None);

    let edited = core
        .edit_event(
            &created.combined_event_key,
            recurring(
                home.id,
                "Yin yoga",
                timed("2026-10-05T18:00:00", "2026-10-05T19:00:00"),
                rule,
            ),
        )
        .unwrap();

    assert_eq!(edited.value.repeat, Some(rule));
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
    core.edit_event(&id, recurring(home.id, "Yoga", shown_times, daily))
        .unwrap();
    assert_eq!(core.event(&id).unwrap().repeat, Some(daily));
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 2);

    core.edit_event(&id, draft(home.id, "Yoga", shown_times))
        .unwrap();
    assert_eq!(core.event(&id).unwrap().repeat, None);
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
        &id,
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

    let deleted = core
        .delete_occurrence(&id, second.recurrence_id.as_deref().unwrap())
        .unwrap();

    assert_eq!(
        starts(&core, "2026-10-01", "2026-11-01"),
        ["2026-10-05 18:00:00", "2026-10-19 18:00:00"]
    );
    assert!(core.event(&id).unwrap().repeat.is_some());
    assert_eq!(
        harness.signals.received(),
        [Signal::OccurrencesChanged {
            calendar_ids: vec![home.id]
        }]
    );

    core.undo_approved(deleted.journal_transaction.unwrap())
        .unwrap();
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
        "UPDATE event_version SET exdates = \
         '2026-10-26T18:00:00, 2026-10-12T18:00:00,2026-10-26T18:00:00' WHERE {}",
        harness.event_row(&id)
    ));
    let third = occurrences(&core, "2026-10-19", "2026-10-20").remove(0);

    core.delete_occurrence(&id, third.recurrence_id.as_deref().unwrap())
        .unwrap();

    assert_eq!(
        harness.read_local_store::<String>(&format!(
            "SELECT exdates FROM event WHERE {}",
            harness.event_row(&id)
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
    harness.arrange_local_store(&format!(
        "UPDATE event_version SET exdates = '2026-10-12T18:00:00,not a time' WHERE {}",
        harness.event_row(&id)
    ));

    drop(core);

    let core = harness.open();
    assert_malfunction(&panic_message(|| core.event(&id)), "exdates");
    drop(core);
    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.occurrences(date("2026-10-05"), date("2026-10-06"))),
        "exdates",
    );
}

#[test]
fn deleting_an_occurrence_with_a_recurrence_id_the_event_doesnt_have_is_refused() {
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

    assert!(matches!(
        core.delete_occurrence(&id, "<script>"),
        Err(CoreError::OccurrenceNotFound)
    ));
    assert_eq!(starts(&core, "2026-10-01", "2026-11-01").len(), 3);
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

    core.delete_event(&id).unwrap();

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
    let moved = core.event(&found[2].combined_event_key).unwrap();
    // An Exception shows the repeat rule of its Recurring Event.
    assert_eq!(
        moved.repeat,
        Some(repeat(Frequency::Weekly, 1, until("2026-11-02")))
    );
    assert_eq!(moved.recurrence_id, found[2].recurrence_id);
    assert!(moved.recurrence_id.is_some());
    assert_eq!(
        core.event(&found[0].combined_event_key).unwrap().repeat,
        Some(repeat(Frequency::Weekly, 1, until("2026-11-02")))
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

    core.delete_occurrence(
        &moved.combined_event_key,
        moved.recurrence_id.as_deref().unwrap(),
    )
    .unwrap();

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

    core.delete_event(&moved.combined_event_key).unwrap();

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

    let outcome = core.run_import(&preview, ExistingEvents::Update).unwrap();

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

    core.undo_approved(outcome.journal_transaction.unwrap())
        .unwrap();
    assert_eq!(
        occurrences(&core, "2026-10-26", "2026-10-27")[0].title,
        "Team (moved)"
    );
}

#[test]
fn an_import_update_replaces_a_changed_occurrence_whose_recurrence_id_is_written_differently() {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home");
    import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
    let moved = occurrences(&core, "2026-10-26", "2026-10-27").remove(0);
    // Another form of the same time, as a stored field may have it.
    harness.arrange_local_store(&format!(
        "UPDATE event_version SET recurrence_id = '2026-10-26T9:0:0' WHERE {}",
        harness.event_row(&moved.combined_event_key)
    ));
    let again = WEEKLY_FROM_A_FILE.replace("Team (moved)", "Team (moved again)");

    import(&core, home.id, &again, ExistingEvents::Update);

    let now = occurrences(&core, "2026-10-26", "2026-10-27");
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].title, "Team (moved again)");
    assert_eq!(
        core.event(&moved.combined_event_key).unwrap(),
        core.event(&now[0].combined_event_key).unwrap()
    );
    assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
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
    let id = &occurrences(&core, "2026-10-04", "2026-10-05")[0].combined_event_key;
    let event = core.event(id).unwrap();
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

    assert!(core.event(id).unwrap().custom_repeat);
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
    assert_eq!(found[0].recurrence_id, None);
    assert_eq!(
        core.event(&found[0].combined_event_key).unwrap().repeat,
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
/// Occurrence, are Events of their own until it arrives (ticket 88).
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
                let of_recurring = occurrence.recurrence_id.is_some();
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
        let id = &occurrences(&core, "2026-10-12", "2026-10-13")[0].combined_event_key;
        let invited = core.event(id).unwrap();
        // With no Recurring Event to take the zone from, it keeps its own.
        assert_eq!(
            invited.recurrence_id.as_deref(),
            Some("2026-10-12T03:00:00[America/New_York]")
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

    #[test]
    fn a_later_import_of_its_recurring_event_pairs_it_with_its_occurrence() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(&core, home.id, INVITATION, ExistingEvents::Update);
        let id = &occurrences(&core, "2026-10-12", "2026-10-13")[0].combined_event_key;

        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

        let titles: Vec<_> = shown(&core)
            .into_iter()
            .map(|(title, _, of_recurring)| (title, of_recurring))
            .collect();
        assert_eq!(
            titles,
            [
                ("Team".to_owned(), true),
                ("Team (invited)".to_owned(), true),
                ("Team (moved)".to_owned(), true),
                ("Team".to_owned(), true),
            ]
        );
        let invited = core.event(id).unwrap();
        assert_eq!(
            invited.recurrence_id.as_deref(),
            Some("2026-10-12T09:00:00")
        );
        assert_eq!(
            invited.repeat,
            Some(repeat(Frequency::Weekly, 1, until("2026-11-02")))
        );
    }

    /// ADR 0012: the Occurrence's ID is in the Normal Form, and the commands
    /// find the Exception by it, stored as obtained in New York's time.
    #[test]
    fn once_joined_it_moves_and_deletes_as_its_occurrence_by_the_id_it_shows() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        import(&core, home.id, INVITATION, ExistingEvents::Update);
        let id = &occurrences(&core, "2026-10-12", "2026-10-13")[0].combined_event_key;
        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
        let invited = occurrences(&core, "2026-10-12", "2026-10-13").remove(0);
        let rid = invited.recurrence_id.unwrap();
        assert_eq!(
            (invited.combined_event_key, rid.as_str()),
            (id.clone(), "2026-10-12T09:00:00")
        );

        let shown_times = timed("2026-10-12T15:00:00", "2026-10-12T16:00:00");
        core.reschedule_occurrence(id, &rid, Scope::This, false, shown_times)
            .unwrap();

        let moved = occurrences(&core, "2026-10-12", "2026-10-13");
        assert_eq!(
            moved
                .iter()
                .map(|occurrence| (
                    occurrence.combined_event_key.clone(),
                    occurrence.shown_times,
                    occurrence.recurrence_id.as_deref()
                ))
                .collect::<Vec<_>>(),
            [(id.clone(), shown_times, Some(rid.as_str()))]
        );
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
        core.delete_occurrence(id, &rid).unwrap();
        assert!(occurrences(&core, "2026-10-12", "2026-10-13").is_empty());
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 3);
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
        let id = occurrences(&core, "2026-10-26", "2026-10-27")
            .remove(0)
            .combined_event_key;

        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

        let moved = occurrences(&core, "2026-10-26", "2026-10-27");
        assert_eq!(
            moved
                .iter()
                .map(|occurrence| (
                    occurrence.title.as_str(),
                    occurrence.combined_event_key.clone()
                ))
                .collect::<Vec<_>>(),
            [("Team (moved)", id)]
        );
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
    }

    #[test]
    fn one_that_matches_no_occurrence_stays_an_event_of_its_own() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        // 19 October is cancelled.
        let cancelled = INVITATION
            .replace("20261012T030000", "20261019T030000")
            .replace("20261012T1", "20261019T1");
        import(&core, home.id, &cancelled, ExistingEvents::Update);

        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);

        let invited = (
            "Team (invited)".to_owned(),
            timed("2026-10-19T13:00:00", "2026-10-19T14:00:00"),
            false,
        );
        assert_eq!(shown(&core)[2], invited);
        let id = &occurrences(&core, "2026-10-19", "2026-10-20")[0].combined_event_key;
        assert_eq!(core.event(id).unwrap().repeat, None);
        // Another import of the Recurring Event leaves it.
        import(&core, home.id, WEEKLY_FROM_A_FILE, ExistingEvents::Update);
        assert_eq!(shown(&core)[2], invited);
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 5);
        // Deleting it deletes it alone.
        core.delete_event(id).unwrap();
        assert_eq!(starts(&core, "2026-10-01", "2026-11-30").len(), 4);
    }

    #[test]
    fn an_all_day_one_keeps_its_date_and_joins_by_it() {
        let harness = Harness::new();
        let core = harness.open();
        let home = calendar(&core, "Home");
        let daily = "BEGIN:VEVENT\nUID:trip\nSUMMARY:Trip\nDTSTART;VALUE=DATE:20261005\n\
             DTEND;VALUE=DATE:20261006\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n";
        let changed = "BEGIN:VEVENT\nUID:trip\nSUMMARY:Trip (changed)\n\
             RECURRENCE-ID;VALUE=DATE:20261006\nDTSTART;VALUE=DATE:20261006\n\
             DTEND;VALUE=DATE:20261007\nEND:VEVENT\n";
        import(&core, home.id, changed, ExistingEvents::Update);
        let id = &occurrences(&core, "2026-10-06", "2026-10-07")[0].combined_event_key;
        assert_eq!(
            core.event(id).unwrap().recurrence_id.as_deref(),
            Some("2026-10-06")
        );

        import(&core, home.id, daily, ExistingEvents::Update);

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
        let id = &occurrences(&core, "2026-10-12", "2026-10-13")[0].combined_event_key;
        let file = ImportFile::new(
            "invitation.ics",
            ics(&INVITATION.replace("Team (invited)", "Team (updated)")),
        );
        let preview = core.preview_import(&file, home.id).unwrap();
        assert_eq!((preview.new_events, preview.existing_events), (0, 1));

        core.run_import(&preview, ExistingEvents::Update).unwrap();

        let titles: Vec<_> = occurrences(&core, "2026-10-01", "2026-11-30")
            .into_iter()
            .map(|occurrence| (occurrence.title, occurrence.combined_event_key == *id))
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
        .unwrap()
        .value;
    harness.arrange_local_store(&format!(
        "UPDATE event_version SET rrule = 'FREQ=SOMETIMES' WHERE {}",
        harness.event_row(&created.combined_event_key)
    ));

    drop(core);

    let core = harness.open();
    assert_malfunction(
        &panic_message(|| core.event(&created.combined_event_key)),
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
/// new Event Version and into the Change Journal's copy of the previous one.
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
    // A text the reader builds but FreeCal doesn't write itself: a part
    // name in lower case, the parts in another order.
    const RULE: &str = "byday=MO,WE;FREQ=WEEKLY;COUNT=4";
    harness.arrange_local_store(&format!(
        "UPDATE event_version SET rrule = '{RULE}' WHERE {}",
        harness.event_row(&key)
    ));
    drop(core);
    let core = harness.open();
    let shown = core.event(&key).unwrap();
    assert!(shown.custom_repeat);

    core.edit_event(
        &key,
        recurring(
            home.id,
            "Renamed",
            shown.shown_times,
            shown.repeat.expect("a weekly rule"),
        ),
    )
    .unwrap();

    assert_eq!(
        harness.read_local_store::<String>("SELECT rrule FROM event_version ORDER BY id"),
        [RULE, RULE]
    );
    assert_eq!(
        harness.read_local_store::<String>(
            "SELECT rrule FROM journal_event_modification WHERE rrule IS NOT NULL"
        ),
        [RULE]
    );
}
