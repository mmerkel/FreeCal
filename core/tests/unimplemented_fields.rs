//! The Unimplemented Fields of Entry Versions (ticket 186, ADR 0017, "Part
//! of the version"): what fills them, and how every change carries them.
//! The core interface doesn't show them, so the tests read them from the
//! Local Store.

mod support;

use freecal_core::{
    CalendarId, Colour, Core, EventDraft, EventEntryId, EventHistoryChange, ExistingEvents,
    FieldGroupChange, Scope, SnapshotOrigin,
};
use support::radicale::{NewCalendar, Radicale};
use support::{
    Harness, OnServer, add_loaded_calendars, calendar, choice, ctrl_z, details, draft, edit_all,
    ics, import, number, on, put_events, redo, reference, reschedule_all, timed, user_login,
};

const MORE: &str = "SUMMARY;LANGUAGE=de:Standup\nLOCATION;X-ID=4:Room 4\nX-A:1\n\
     BEGIN:VALARM\nACTION:DISPLAY\nDESCRIPTION:Standup\nTRIGGER:-PT5M\nEND:VALARM\n";

/// "Standup" on 2026-10-05, 9:00 in Berlin, with `lines` more.
fn standup(lines: &str) -> Vec<u8> {
    ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nDTSTART:20261005T070000Z\n\
         DTEND:20261005T073000Z\n{lines}END:VEVENT\n"
    ))
}

/// The Unimplemented Fields of the current Entry Version of `id`: each
/// name, with the value of a property.
fn tree(harness: &Harness, id: EventEntryId) -> Vec<String> {
    let stored: Vec<String> = harness.read_local_store(&format!(
        "SELECT unimplemented FROM current_entry_version WHERE event_entry = {}",
        number(id)
    ));
    let fields: Vec<serde_json::Value> = serde_json::from_str(&stored[0]).unwrap();
    (fields.iter())
        .map(|field| {
            let name = field["name"].as_str().unwrap();
            let property = &field["value"]["property"];
            let Some(value) = property["value"].as_str() else {
                return name.to_owned();
            };
            let zone = (property["parameters"].as_array().unwrap().iter())
                .find(|parameter| parameter["name"] == "TZID")
                .map_or(String::new(), |zone| {
                    format!(";TZID={}", zone["values"][0].as_str().unwrap())
                });
            format!("{name}{zone}={value}")
        })
        .collect()
}

const ALL: [&str; 4] = ["ical:LOCATION", "ical:SUMMARY", "ical:VALARM", "ical:X-A=1"];

/// The Event shown on `date`.
fn id_on(core: &Core, date: &str) -> EventEntryId {
    on(core, date).reference.identity.event
}

/// A Local Store whose Calendar "Home" has the Event `text` holds.
fn imported(text: Vec<u8>) -> (Harness, Core, CalendarId) {
    let harness = Harness::new();
    let core = harness.open();
    let home = calendar(&core, "Home").id;
    import(&core, home, text, ExistingEvents::Update);
    (harness, core, home)
}

#[test]
fn a_first_sync_and_an_incoming_sync_of_an_alarm_alone_fill_them() {
    let synced = OnServer::with(&[("standup", standup(MORE))]).writable();
    let id = synced.event("Standup").reference.identity.event;
    assert_eq!(tree(&synced.harness, id), ALL);

    // An alarm alone.
    let alarm_first = MORE.replace("-PT5M", "-PT1H");
    (synced.radicale).put_event(&synced.user, &synced.url, "standup", standup(&alarm_first));
    let alarm = || {
        synced.harness.read_local_store::<String>(&format!(
            "SELECT unimplemented FROM current_entry_version WHERE event_entry = {}",
            number(id)
        ))[0]
            .contains("-PT1H")
    };
    let made = || {
        synced
            .harness
            .read_local_store::<i64>("SELECT COUNT(*) FROM snapshot")[0]
    };
    let before = made();
    synced.core.sync_now(Some(synced.account));
    synced.core.run_scheduled_syncs();
    assert_eq!(made(), before + 1);
    assert!(alarm());
    assert_eq!(tree(&synced.harness, id), ALL);

    let history = synced.core.event_history(id).unwrap();
    assert_eq!(history[0].origin, SnapshotOrigin::IncomingSync);
    assert_eq!(
        history[0].change,
        EventHistoryChange::Changed {
            changes: vec![FieldGroupChange::Unimplemented]
        }
    );
}

#[test]
fn an_import_fills_them_and_an_undo_takes_back_an_update_of_them_alone() {
    let (harness, core, home) = imported(standup(MORE));
    let id = id_on(&core, "2026-10-05");
    assert_eq!(tree(&harness, id), ALL);

    let other = standup("SUMMARY:Standup\nLOCATION:Room 4\nX-B:2\n");
    import(&core, home, other, ExistingEvents::Update);
    assert_eq!(tree(&harness, id), ["ical:X-B=2"]);

    ctrl_z(&core);
    assert_eq!(tree(&harness, id), ALL);
    redo(&core);
    assert_eq!(tree(&harness, id), ["ical:X-B=2"]);
}

#[test]
fn an_edit_carries_them_but_those_of_the_fields_it_changed() {
    let (harness, core, home) = imported(standup(MORE));
    let id = id_on(&core, "2026-10-05");
    let read = details(&core, id);

    core.edit_event(
        &read.reference,
        EventDraft {
            location: "Room 4".into(),
            ..draft(home, "Retro", read.shown_times)
        },
    )
    .unwrap();

    assert_eq!(tree(&harness, id), [ALL[0], ALL[2], ALL[3]]);
}

/// ADR 0007, rule 4: 9:00 in Berlin, the Pinned Zone.
#[test]
fn an_edit_of_a_pinned_events_time_gives_their_floating_times_its_zone() {
    let (harness, core, home) = imported(ics(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Standup\n\
         DTSTART:20261005T090000\nDTEND:20261005T093000\n\
         RRULE:FREQ=FORTNIGHTLY;UNTIL=20261201T090000\nEXDATE:20261019T090000\n\
         RDATE:20261007T090000\nEND:VEVENT\n",
    ));
    let id = id_on(&core, "2026-10-05");
    let floating = [
        "ical:EXDATE=20261019T090000",
        "ical:RDATE=20261007T090000",
        "ical:RRULE=FREQ=FORTNIGHTLY;UNTIL=20261201T090000",
    ];
    assert_eq!(tree(&harness, id), floating);

    let read = details(&core, id);
    core.edit_event(&read.reference, draft(home, "Retro", read.shown_times))
        .unwrap();
    assert_eq!(tree(&harness, id), floating);

    core.reschedule_event(
        &reference(&core, id),
        timed("2026-10-05T11:00:00", "2026-10-05T11:30:00"),
    )
    .unwrap();
    assert_eq!(
        tree(&harness, id),
        [
            "ical:EXDATE;TZID=Europe/Berlin=20261019T090000",
            "ical:RDATE;TZID=Europe/Berlin=20261007T090000",
            "ical:RRULE=FREQ=FORTNIGHTLY;UNTIL=20261201T080000Z",
        ]
    );
}

/// ADR 0007, rule 4: a move writes them in the Pinned Zone, 9:00 in Berlin,
/// of the Exceptions too.
#[test]
fn a_move_of_a_pinned_event_gives_it_and_its_floating_times_its_zone() {
    let (harness, core, home) = imported(ics(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Standup\n\
         DTSTART:20261005T090000\nDTEND:20261005T093000\n\
         RRULE:FREQ=WEEKLY;COUNT=6\nRDATE:20261007T090000\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Retro\n\
         RECURRENCE-ID:20261012T090000\nDTSTART:20261012T140000\nDTEND:20261012T150000\n\
         RDATE:20261014T090000\nEND:VEVENT\n",
    ));
    let other = core
        .create_calendar(
            core.list_accounts().unwrap()[0].id,
            "Work",
            Colour::parse("#112233").unwrap(),
        )
        .unwrap();
    let occurrence = on(&core, "2026-10-05");
    let pinned = |day: &str| details(&core, id_on(&core, day)).pinned_zone;
    assert_eq!(pinned("2026-10-05").as_deref(), Some("Europe/Berlin"));
    assert_eq!(pinned("2026-10-12").as_deref(), Some("Europe/Berlin"));

    let read = details(&core, occurrence.reference.identity.event);
    let scope = choice(&core, &occurrence.reference.identity, Scope::All, false);
    core.edit_occurrence(
        &occurrence.reference,
        scope,
        EventDraft {
            calendar_id: other.id,
            repeat: read.repeat,
            ..draft(home, "Standup", read.shown_times)
        },
    )
    .unwrap();

    for (day, rdate) in [("2026-10-05", "20261007"), ("2026-10-12", "20261014")] {
        assert_eq!(pinned(day), None, "{day}");
        assert_eq!(
            tree(&harness, id_on(&core, day)),
            [format!("ical:RDATE;TZID=Europe/Berlin={rdate}T090000")],
            "{day}"
        );
    }
}

#[test]
fn a_new_exception_and_this_and_following_events_have_the_recurring_events() {
    let (harness, core, _) = imported(standup(&format!("RRULE:FREQ=WEEKLY;COUNT=6\n{MORE}")));
    let recurring = id_on(&core, "2026-10-05");
    let reschedule = |from: &str, scope, to: (&str, &str)| {
        let occurrence = on(&core, from);
        let scope = choice(&core, &occurrence.reference.identity, scope, false);
        core.reschedule_occurrence(&occurrence.reference, scope, timed(to.0, to.1))
            .unwrap()
    };

    let exception = reschedule(
        "2026-10-12",
        Scope::This,
        ("2026-10-12T14:00:00", "2026-10-12T14:30:00"),
    );
    assert_ne!(exception, recurring);
    assert_eq!(tree(&harness, exception), ALL);

    let following = reschedule(
        "2026-10-19",
        Scope::ThisAndFollowing,
        ("2026-10-19T15:00:00", "2026-10-19T15:30:00"),
    );
    assert_ne!(following, recurring);
    assert_eq!(tree(&harness, following), ALL);
    assert_eq!(tree(&harness, recurring), ALL);

    // Nor does an Exception's first line name them as changed.
    let history = core.event_history(exception).unwrap();
    let EventHistoryChange::Changed { changes } = &history[0].change else {
        panic!("{history:?}");
    };
    assert!(
        matches!(changes[..], [FieldGroupChange::Times { .. }]),
        "{changes:?}"
    );
}

#[test]
fn an_edit_of_all_events_carries_each_ones_own() {
    let (harness, core, home) = imported(ics(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY;X-P=1:Standup\n\
         DTSTART:20261005T070000Z\nDTEND:20261005T073000Z\nRRULE;X-P=1:FREQ=WEEKLY;COUNT=6\n\
         X-A:1\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY;X-P=2:Long\n\
         RECURRENCE-ID;X-P=2:20261012T070000Z\nDTSTART:20261012T070000Z\n\
         DTEND:20261012T083000Z\nX-A:2\nEND:VEVENT\n",
    ));
    let recurring = id_on(&core, "2026-10-05");
    let exception = id_on(&core, "2026-10-12");
    let own = ["ical:RECURRENCE-ID", "ical:SUMMARY", "ical:X-A=2"];
    assert_eq!(tree(&harness, exception), own);

    let read = on(&core, "2026-10-05");
    let repeat = details(&core, recurring).repeat;
    edit_all(
        &core,
        recurring,
        EventDraft {
            repeat,
            ..draft(home, "Retro", read.shown_times)
        },
    )
    .unwrap();

    assert_eq!(tree(&harness, recurring), ["ical:RRULE", "ical:X-A=1"]);
    assert_eq!(tree(&harness, exception), own);

    // Their times change, the repeat rule doesn't.
    reschedule_all(
        &core,
        recurring,
        timed("2026-10-05T11:00:00", "2026-10-05T11:30:00"),
    )
    .unwrap();
    assert_eq!(tree(&harness, recurring), ["ical:RRULE", "ical:X-A=1"]);
}

/// The split alone changes the rule's end and shares out the cancelled
/// Occurrences, so both halves keep what stands beside them; the half
/// without a cancelled Occurrence has no `EXDATE` for it to stand beside.
#[test]
fn this_and_following_events_keeps_those_of_the_rule_on_both_halves() {
    let (harness, core, _) = imported(standup(
        "RRULE;X-P=1:FREQ=WEEKLY;COUNT=6\nEXDATE;X-P=1:20261012T070000Z\nX-A:1\n",
    ));
    let recurring = id_on(&core, "2026-10-05");
    let occurrence = on(&core, "2026-10-19");
    let scope = choice(
        &core,
        &occurrence.reference.identity,
        Scope::ThisAndFollowing,
        false,
    );

    let following = core
        .reschedule_occurrence(
            &occurrence.reference,
            scope,
            timed("2026-10-19T15:00:00", "2026-10-19T15:30:00"),
        )
        .unwrap();

    assert_eq!(
        tree(&harness, recurring),
        ["ical:EXDATE", "ical:RRULE", "ical:X-A=1"]
    );
    assert_eq!(tree(&harness, following), ["ical:RRULE", "ical:X-A=1"]);
}

/// As deep as the reader takes components, a calendar and its Event
/// counted, the tree still reads back from the Local Store.
#[test]
fn the_deepest_nesting_read_is_stored_and_reads_back() {
    let nested = |depth: usize| {
        standup(&format!(
            "{}X-A;X-P=1:1\n{}",
            "BEGIN:X-N\n".repeat(depth),
            "END:X-N\n".repeat(depth)
        ))
    };

    let (harness, core, home) = imported(nested(30));

    let id = id_on(&core, "2026-10-05");
    assert_eq!(tree(&harness, id), ["ical:X-N"]);
    let read = details(&core, id);
    let renamed = draft(home, "Retro", read.shown_times);
    core.edit_event(&read.reference, renamed).unwrap();
    assert_eq!(tree(&harness, id), ["ical:X-N"]);
}

/// A Recurring Event moves with its Exceptions, each with its own.
#[test]
fn a_move_of_all_events_carries_each_ones_own() {
    let (harness, core, _) = imported(ics(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Standup\n\
         DTSTART:20261005T070000Z\nDTEND:20261005T073000Z\nRRULE:FREQ=WEEKLY;COUNT=6\n\
         X-A:1\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Long\n\
         RECURRENCE-ID:20261012T070000Z\nDTSTART:20261012T070000Z\n\
         DTEND:20261012T083000Z\nX-A:2\nEND:VEVENT\n",
    ));
    let work = calendar(&core, "Work").id;
    let recurring = id_on(&core, "2026-10-05");
    let read = on(&core, "2026-10-05");
    let repeat = details(&core, recurring).repeat;

    edit_all(
        &core,
        recurring,
        EventDraft {
            repeat,
            ..draft(work, "Standup", read.shown_times)
        },
    )
    .unwrap();

    for (date, own) in [("2026-10-05", "ical:X-A=1"), ("2026-10-12", "ical:X-A=2")] {
        let id = id_on(&core, date);
        assert_eq!(details(&core, id).calendar_id, work);
        assert_eq!(tree(&harness, id), [own]);
    }
}

/// The Calendar the user sees as `name`.
fn named(core: &Core, name: &str) -> CalendarId {
    let calendars = core.list_calendars().unwrap();
    let found = calendars.iter().find(|calendar| calendar.name == name);
    found
        .unwrap_or_else(|| panic!("a Calendar named {name}"))
        .id
}

/// A weekly "Standup" of six Occurrences and an Exception on 2026-10-12 at
/// 15:00, each with a description and its HTML: the Exception's `own`, or
/// the Recurring Event's.
fn described(own: &str) -> (Harness, Core, CalendarId) {
    let description =
        |text: &str| format!("DESCRIPTION:{text}\nX-ALT-DESC;FMTTYPE=text/html:<p>{text}</p>\n");
    imported(ics(&format!(
        "BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Standup\n\
         DTSTART:20261005T070000Z\nDTEND:20261005T073000Z\nRRULE:FREQ=WEEKLY;COUNT=6\n\
         {}X-A:1\nEND:VEVENT\n\
         BEGIN:VEVENT\nUID:standup\nDTSTAMP:20260101T000000Z\nSUMMARY:Standup\n\
         RECURRENCE-ID:20261012T070000Z\nDTSTART:20261012T130000Z\n\
         DTEND:20261012T133000Z\n{}X-A:2\nEND:VEVENT\n",
        description("Agenda"),
        description(own),
    )))
}

/// Gives the Occurrence on `date` the title and description in `scope`.
fn describe(core: &Core, home: CalendarId, date: &str, scope: Scope, text: (&str, &str)) {
    let occurrence = on(core, date);
    let identity = &occurrence.reference.identity;
    let scope = choice(core, identity, scope, false);
    let changed = EventDraft {
        description: text.1.into(),
        repeat: details(core, id_on(core, "2026-10-05")).repeat,
        ..draft(home, text.0, occurrence.shown_times)
    };
    core.edit_occurrence(&occurrence.reference, scope, changed)
        .unwrap();
}

/// Ticket 218: an edited description drops its HTML, which Outlook and
/// Thunderbird would go on showing in its place.
#[test]
fn a_description_edited_in_any_scope_drops_its_html() {
    const AGENDA: &str = "ical:X-ALT-DESC=<p>Agenda</p>";
    const OWN: &str = "ical:X-ALT-DESC=<p>Own</p>";
    let edited = ("Standup", "New agenda");
    // The Occurrence changed, the scope, the Exception's description, and
    // the HTML afterwards of the Recurring Event, the Exception and the
    // Occurrence on 2026-10-19.
    type Html = Option<&'static str>;
    let cases: [(&str, Scope, &str, [Html; 3]); 5] = [
        (
            "2026-10-19",
            Scope::This,
            "Agenda",
            [Some(AGENDA), Some(AGENDA), None],
        ),
        (
            "2026-10-12",
            Scope::This,
            "Own",
            [Some(AGENDA), None, Some(AGENDA)],
        ),
        (
            "2026-10-19",
            Scope::ThisAndFollowing,
            "Agenda",
            [Some(AGENDA), Some(AGENDA), None],
        ),
        ("2026-10-05", Scope::All, "Agenda", [None, None, None]),
        ("2026-10-05", Scope::All, "Own", [None, Some(OWN), None]),
    ];
    let html = |harness: &Harness, core: &Core| {
        ["2026-10-05", "2026-10-12", "2026-10-19"].map(|date| {
            let mut tree = tree(harness, id_on(core, date));
            tree.retain(|field| field.starts_with("ical:X-ALT-DESC"));
            tree.pop()
        })
    };
    for (date, scope, own, expected) in cases {
        let (harness, core, home) = described(own);
        let before = html(&harness, &core);
        assert!(before.iter().all(Option::is_some), "{before:?}");

        describe(&core, home, date, scope, edited);

        let after = html(&harness, &core);
        assert_eq!(
            after.each_ref().map(Option::as_deref),
            expected,
            "{date}, {scope:?}, {own}"
        );
        ctrl_z(&core);
        assert_eq!(html(&harness, &core), before, "{date}, {scope:?}, {own}");
    }
}

#[test]
fn another_title_in_any_scope_keeps_the_descriptions_html() {
    for scope in [Scope::This, Scope::ThisAndFollowing, Scope::All] {
        let (harness, core, home) = described("Agenda");

        describe(&core, home, "2026-10-19", scope, ("Retro", "Agenda"));

        for date in ["2026-10-05", "2026-10-12", "2026-10-19"] {
            let tree = tree(&harness, id_on(&core, date));
            let html = "ical:X-ALT-DESC=<p>Agenda</p>".to_owned();
            assert!(tree.contains(&html), "{date}, {scope:?}: {tree:?}");
        }
    }
}

/// Saving the description as the editor shows it changes nothing of it,
/// in lines or stored as HTML, also where the series takes it from an
/// Exception.
#[test]
fn a_description_saved_as_it_was_keeps_its_html() {
    for own in ["Own\\nlines", "<b>Own</b>"] {
        for scope in [Scope::This, Scope::All] {
            let (harness, core, home) = described(own);
            let id = id_on(&core, "2026-10-12");
            let before = tree(&harness, id);
            let shown = details(&core, id).description;

            describe(
                &core,
                home,
                "2026-10-12",
                scope,
                ("Retro", shown.text.as_str()),
            );

            let id = id_on(&core, "2026-10-12");
            assert_eq!(details(&core, id).title.as_str(), "Retro");
            assert_eq!(details(&core, id).description, shown, "{own}, {scope:?}");
            assert_eq!(tree(&harness, id), before, "{own}, {scope:?}");
        }
    }
}

/// Between two CalDAV Calendars, into a Local Calendar and out of it again.
#[test]
fn a_move_to_another_calendar_carries_them() {
    let radicale = Radicale::shared();
    let user = radicale.user();
    for name in ["Office", "Team"] {
        let calendar = NewCalendar {
            name: Some(name),
            ..NewCalendar::default()
        };
        let url = radicale.create_calendar(&user, calendar);
        if name == "Office" {
            put_events(&[("standup", standup(MORE))])(radicale, &user, &url);
        }
    }
    let harness = Harness::new();
    let core = harness.open();
    calendar(&core, "Local");
    let account = core
        .add_caldav_account(&user_login(radicale, &user))
        .unwrap()
        .account
        .id;
    let offered = core.available_calendars(account).unwrap();
    let urls: Vec<String> = offered
        .iter()
        .map(|calendar| calendar.url.clone())
        .collect();
    for added in add_loaded_calendars(&core, account, &urls) {
        core.set_calendar_read_only(added.id, false).unwrap();
    }

    for target in ["Team", "Local", "Office"] {
        let read = details(&core, id_on(&core, "2026-10-05"));
        let moved = EventDraft {
            location: "Room 4".into(),
            ..draft(named(&core, target), "Standup", read.shown_times)
        };
        core.edit_event(&read.reference, moved).unwrap();

        let id = id_on(&core, "2026-10-05");
        assert_eq!(details(&core, id).calendar_id, named(&core, target));
        assert_eq!(tree(&harness, id), ALL, "{target}");
    }
}
