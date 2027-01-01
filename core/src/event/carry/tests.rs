use chrono::DateTime;

use super::*;
use crate::PinningZones;
use crate::ical::read::read_events;
use crate::ical::write::read_back_differences;
use crate::unimplemented::ICAL;

/// The content of the one Event whose `VEVENT` holds `lines`, its floating
/// times pinned to Europe/Berlin, with `calendar` beside it.
fn content_beside(calendar: &str, lines: &str) -> EntryVersionContent {
    let text = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n{calendar}BEGIN:VEVENT\r\n\
         UID:u\r\nDTSTAMP:20260101T000000Z\r\n{lines}END:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    let pinning = PinningZones::to(chrono_tz::Europe::Berlin);
    let read = read_events("test.ics", text.as_bytes(), &pinning).unwrap();
    let event = (read.events.iter().chain(&read.exceptions)).next().unwrap();
    EntryVersionContent {
        fields: EventFields::from(event),
        unimplemented: event.unimplemented.clone(),
    }
}

fn content(lines: &str) -> EntryVersionContent {
    content_beside("", lines)
}

/// `of` edited to what `change` makes of its Managed Fields. What comes of
/// it conforms, as the Store Check asks.
fn edited(of: &EntryVersionContent, change: impl FnOnce(&mut EventFields)) -> EntryVersionContent {
    let mut fields = of.fields.clone();
    change(&mut fields);
    let edited = of.edited("u", fields);
    assert_conforms(&edited);
    edited
}

fn assert_conforms(content: &EntryVersionContent) {
    assert_eq!(
        read_back_differences("u", &[content], DateTime::UNIX_EPOCH),
        None
    );
}

/// The Unimplemented Fields of `content` as text, one each: a property's
/// name, parameters and value, and a component's or the parameters' name.
fn tree(content: &EntryVersionContent) -> Vec<String> {
    let described = |field: &UnimplementedField| {
        let name = field.ical_name().unwrap_or(&field.name);
        match &field.value {
            UnimplementedValue::Property { parameters, value } => {
                let parameters: String = (parameters.iter())
                    .map(|parameter| format!(";{}={}", parameter.name, parameter.values.join(",")))
                    .collect();
                format!("{name}{parameters}:{value}")
            }
            UnimplementedValue::Parameters(_) => format!("{name} parameters"),
            UnimplementedValue::Component(_) => name.to_owned(),
        }
    };
    (content.unimplemented.fields().iter())
        .map(described)
        .collect()
}

/// A later time of the same day and zone.
fn later(fields: &mut EventFields) {
    let times = (fields.times()).moved_to("2026-10-05T12:00:00", "2026-10-05T13:00:00");
    fields.schedule = EventSchedule::once(times);
    fields.zone_pinned = false;
}

const FLOATING: &str = "DTSTART:20261005T090000\r\nDTEND:20261005T100000\r\n";

#[test]
fn an_edit_drops_only_what_belongs_to_the_fields_it_changed() {
    let was = content(
        "DTSTART;X-P=1:20261005T070000Z\r\nDTEND;X-P=1:20261005T080000Z\r\n\
         SUMMARY;X-P=1:Dentist\r\nLOCATION;X-P=1:Room 4\r\nDESCRIPTION;X-P=1:Bring it\r\n\
         RRULE;X-P=1:FREQ=DAILY;COUNT=3\r\nEXDATE;X-P=1:20261006T070000Z\r\n\
         X-ALT-DESC;FMTTYPE=text/html:<p>Bring it</p>\r\n\
         ATTENDEE:mailto:bob@example.com\r\nX-A:1\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Dentist\r\nTRIGGER:-PT5M\r\n\
         END:VALARM\r\n",
    );
    let all = tree(&was);
    assert_eq!(all.len(), 11, "{all:?}");
    type Change = fn(&mut EventFields);
    let edits: [(Change, &[&str]); 7] = [
        (|_| (), &[]),
        (|fields| fields.title = "Doctor".into(), &["SUMMARY"]),
        (|fields| fields.location = "Room 5".into(), &["LOCATION"]),
        (
            |fields| fields.description = "".into(),
            &["DESCRIPTION", "X-ALT-DESC"],
        ),
        (
            |fields| {
                fields.description = "<b>Bring it</b>".into();
                fields.description_html = true;
            },
            &["DESCRIPTION", "X-ALT-DESC"],
        ),
        (
            |fields| {
                let rule = "FREQ=DAILY;COUNT=5".to_owned();
                let excluded: Vec<_> = fields.schedule.excluded().collect();
                fields.schedule = EventSchedule::repeating(*fields.times(), rule)
                    .unwrap()
                    .excluding(excluded);
            },
            &["RRULE"],
        ),
        (
            |fields| fields.schedule = EventSchedule::once(*fields.times()),
            &["RRULE", "EXDATE"],
        ),
    ];

    for (change, dropped) in edits {
        let left: Vec<&String> = (all.iter())
            .filter(|field| {
                let name = field.split([' ', ';', ':']).next().unwrap();
                !dropped.contains(&name)
            })
            .collect();
        assert_eq!(left.len() + dropped.len(), all.len());
        assert_eq!(tree(&edited(&was, change)).iter().collect::<Vec<_>>(), left);
    }
    let moved = tree(&edited(&was, later));
    assert!(
        !moved.iter().any(|field| field.starts_with("DT")),
        "{moved:?}"
    );
}

/// ADR 0007, rule 4.
#[test]
fn an_edit_of_a_pinned_events_time_gives_its_floating_times_the_pinned_zone() {
    let was = content(&format!(
        "{FLOATING}RRULE:FREQ=FORTNIGHTLY;UNTIL=20261201T090000\r\n\
         EXDATE:20261019T090000,20261102T090000\r\nRDATE:20261007T090000\r\n"
    ));
    assert!(was.fields.zone_pinned);

    assert_eq!(
        tree(&edited(&was, later)),
        [
            "EXDATE;TZID=Europe/Berlin:20261019T090000,20261102T090000",
            "RDATE;TZID=Europe/Berlin:20261007T090000",
            "RRULE:FREQ=FORTNIGHTLY;UNTIL=20261201T080000Z",
        ]
    );
    let renamed = edited(&was, |fields| fields.title = "Doctor".into());
    assert_eq!(renamed.unimplemented, was.unimplemented);
}

/// The Pinned Zone, as the floating times were wall times in it, also where
/// the edit gives the Event another zone.
#[test]
fn another_zone_chosen_in_the_edit_isnt_given_to_the_floating_times() {
    let was = content(&format!("{FLOATING}RDATE:20261007T090000\r\n"));

    let moved = edited(&was, |fields| {
        fields.schedule = EventSchedule::once(EventTimes::timed_in(
            "2026-10-05T09:00:00",
            "2026-10-05T10:00:00",
            "America/New_York",
        ));
        fields.zone_pinned = false;
    });

    assert_eq!(tree(&moved), ["RDATE;TZID=Europe/Berlin:20261007T090000"]);
}

#[test]
fn each_form_of_a_floating_list_gets_the_zone() {
    let given = |property: &str, zone| {
        let (name, value) = property.split_once(':').unwrap();
        let mut parts = name.split(';');
        let name = parts.next().unwrap();
        let parameters = parts.map(|parameter| {
            let (name, value) = parameter.split_once('=').unwrap();
            Parameter {
                name: name.to_owned(),
                values: vec![value.to_owned()],
            }
        });
        let tree_of = UnimplementedFields::new(vec![UnimplementedField {
            name: format!("{ICAL}{name}"),
            value: UnimplementedValue::Property {
                parameters: parameters.collect(),
                value: value.to_owned(),
            },
        }]);
        let (given, unread) = tree_of.given_zone(zone);
        let content = EntryVersionContent {
            unimplemented: given,
            ..content(FLOATING)
        };
        (tree(&content), unread.len())
    };
    let berlin = chrono_tz::Europe::Berlin;
    for (property, zone, expected) in [
        (
            "RDATE;VALUE=DATE:20261007",
            berlin,
            &["RDATE;VALUE=DATE:20261007"][..],
        ),
        (
            "RDATE:20261007T070000Z",
            berlin,
            &["RDATE:20261007T070000Z"],
        ),
        (
            "RDATE;TZID=Europe/Paris:20261007T090000",
            berlin,
            &["RDATE;TZID=Europe/Paris:20261007T090000"],
        ),
        // A `TZID` counts for the whole list, so the time in UTC gets a
        // property of its own.
        (
            "RDATE:20261007T090000,20261008T070000Z",
            berlin,
            &[
                "RDATE;TZID=Europe/Berlin:20261007T090000",
                "RDATE:20261008T070000Z",
            ],
        ),
        (
            "RDATE;VALUE=PERIOD:20261007T090000/PT1H,20261008T090000/20261008T100000",
            berlin,
            &[
                "RDATE;TZID=Europe/Berlin;VALUE=PERIOD:20261007T090000/PT1H,\
               20261008T090000/20261008T100000",
            ],
        ),
        (
            "RDATE;VALUE=PERIOD:20261007T090000/PT1H,20261008T090000/20261008T100000",
            Tz::UTC,
            &["RDATE;VALUE=PERIOD:20261007T090000Z/PT1H,20261008T090000Z/20261008T100000Z"],
        ),
        (
            "EXDATE:20261007T090000",
            Tz::UTC,
            &["EXDATE:20261007T090000Z"],
        ),
        (
            "RRULE:FREQ=X;UNTIL=20261201",
            berlin,
            &["RRULE:FREQ=X;UNTIL=20261201"],
        ),
        (
            "RRULE:FREQ=X;UNTIL=20261201T080000Z",
            berlin,
            &["RRULE:FREQ=X;UNTIL=20261201T080000Z"],
        ),
        ("X-A:20261007T090000", berlin, &["X-A:20261007T090000"]),
    ] {
        let (tree, unread) = given(property, zone);
        assert_eq!(
            (&tree[..], unread),
            (
                &expected.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()[..],
                0
            ),
            "{property}"
        );
    }
    for property in [
        "EXDATE:tomorrow",
        "RDATE:20261007T090000,soon",
        "RRULE:FREQ=X;UNTIL=soon",
    ] {
        assert_eq!(given(property, berlin), (vec![property.to_owned()], 1));
    }
}

/// The Log line names the Event and the property, but no value.
#[test]
fn the_line_for_times_that_dont_read_names_no_value() {
    assert_eq!(
        unread_times_line("u\n1", chrono_tz::Europe::Berlin, &["RDATE", "RRULE"]),
        format!(
            "An edit gave the Event {} the time zone Europe/Berlin, but not its times that \
             don't read: RDATE, RRULE",
            logged("u\n1")
        )
    );
}

#[test]
fn the_line_for_a_dropped_rule_names_no_value() {
    assert_eq!(
        dropped_rule_line("u\n1"),
        format!(
            "Left out the repeat rule kept for the Event {}, with its excluded dates: FreeCal \
             couldn't expand it and can now, and the Event would start to repeat",
            logged("u\n1")
        )
    );
}

#[test]
fn an_exception_starts_with_the_unimplemented_fields_but_those_of_the_rule() {
    let recurring = content(
        "DTSTART:20261005T070000Z\r\nDTEND:20261005T080000Z\r\nSUMMARY;X-P=1:Dentist\r\n\
         RRULE;X-P=1:FREQ=DAILY;COUNT=3\r\nEXDATE;X-P=1:20261006T070000Z\r\nX-A:1\r\n",
    );
    let times = recurring
        .fields
        .times()
        .moved_to("2026-10-07T07:00:00", "2026-10-07T08:00:00");
    let recurrence_id = RecurrenceId::of_start(
        "2026-10-07T07:00:00".parse().unwrap(),
        recurring.fields.times(),
    );

    let exception = recurring.occurrence(recurrence_id.clone(), times);

    assert_eq!(tree(&exception), ["SUMMARY parameters", "X-A:1"]);
    assert_eq!(exception.fields.recurrence_id, Some(recurrence_id));
}

/// A component named as a managed property is, which no Managed Field holds
/// anything of.
#[test]
fn a_component_with_the_name_of_a_managed_property_stays() {
    let was = content(
        "DTSTART:20261005T070000Z\r\nDTEND:20261005T080000Z\r\nSUMMARY;X-P=1:Dentist\r\n\
         BEGIN:SUMMARY\r\nX-A:1\r\nEND:SUMMARY\r\n\
         BEGIN:RRULE\r\nX-A:1\r\nEND:RRULE\r\n",
    );
    assert_eq!(tree(&was), ["RRULE", "SUMMARY parameters", "SUMMARY"]);

    let renamed = edited(&was, |fields| fields.title = "Doctor".into());

    assert_eq!(tree(&renamed), ["RRULE", "SUMMARY"]);
}

/// A rule FreeCal couldn't read at the Event's times, as it ended before
/// them, reads at earlier ones: kept, the Event would repeat from then on.
#[test]
fn a_rule_that_would_read_at_the_edited_times_goes_with_its_excluded_dates() {
    let was = content(
        "DTSTART:20261005T070000Z\r\nDTEND:20261005T080000Z\r\n\
         RRULE:FREQ=DAILY;UNTIL=20261003T070000Z\r\nEXDATE:20261002T070000Z\r\nX-A:1\r\n",
    );
    assert!(was.fields.rule().is_none());
    assert_eq!(tree(&was).len(), 3);

    let earlier = edited(&was, |fields| {
        let times = (fields.times()).moved_to("2026-10-01T07:00:00", "2026-10-01T08:00:00");
        fields.schedule = EventSchedule::once(times);
    });

    assert_eq!(tree(&earlier), ["X-A:1"]);
}

#[test]
fn a_kept_time_zone_goes_with_the_last_time_that_names_it() {
    let was = content_beside(
        "BEGIN:VTIMEZONE\r\nTZID:Custom\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\n\
         TZOFFSETFROM:+0130\r\nTZOFFSETTO:+0130\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n",
        "DTSTART:20261005T070000Z\r\nDTEND:20261005T080000Z\r\nRRULE:FREQ=FORTNIGHTLY\r\n\
         EXDATE;TZID=Custom:20261019T090000\r\n",
    );
    assert_eq!(tree(&was).len(), 3, "{:?}", tree(&was));

    let renamed = edited(&was, |fields| fields.title = "Doctor".into());
    assert_eq!(renamed.unimplemented, was.unimplemented);
    let repeating = edited(&was, |fields| {
        let rule = "FREQ=DAILY;COUNT=3".to_owned();
        fields.schedule = EventSchedule::repeating(*fields.times(), rule).unwrap();
    });
    assert_eq!(tree(&repeating), Vec::<String>::new());
}
