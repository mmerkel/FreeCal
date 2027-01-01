use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::*;
use crate::event::RepeatRule;
use crate::ical::server_texts::SERVER_TEXTS;
use crate::unimplemented::tests::{parameter, property};

pub(crate) const STAMP: &str = "DTSTAMP:20261108T120000Z\r\n";

/// A text with one `VEVENT` of UID `a`, starting on 5 October 2026 at 7:00
/// UTC, with `lines` after its start.
pub(crate) fn vevent(lines: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nBEGIN:VEVENT\r\nUID:a\r\n{STAMP}\
         DTSTART:20261005T070000Z\r\n{lines}END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

pub(crate) fn read(text: &str) -> ReadFile {
    read_events("test.ics", text.as_bytes(), &PinningZones::to(Tz::UTC)).unwrap()
}

/// The one Event `text` holds.
fn one(text: &str) -> ImportedEvent {
    let read = read(text);
    let mut events = read.events.into_iter().chain(read.exceptions);
    let event = events.next().unwrap();
    assert!(events.next().is_none());
    event
}

/// The values of `event`'s Unimplemented Fields named `name`.
fn unimplemented_values<'e>(event: &'e ImportedEvent, name: &str) -> Vec<&'e UnimplementedValue> {
    let fields = event.unimplemented.fields().iter();
    fields
        .filter(|field| field.name == name)
        .map(|field| &field.value)
        .collect()
}

fn whole(parameters: Vec<Parameter>, value: &str) -> UnimplementedValue {
    UnimplementedValue::Property {
        parameters,
        value: value.to_owned(),
    }
}

fn names(event: &ImportedEvent) -> Vec<&str> {
    let fields = event.unimplemented.fields().iter();
    fields.map(|field| field.name.as_str()).collect()
}

#[test]
fn every_kind_of_property_value_goes_into_the_tree_as_read() {
    let values = [
        ("CLASS", "PRIVATE"),
        ("STATUS", "TENTATIVE"),
        ("GEO", "37.386013;-122.082932"),
        ("PRIORITY", "5"),
        ("URL", "https://example.org/a?b=c;d"),
        ("CREATED", "20260101T000000Z"),
        ("RDATE", "20261010T070000Z,20261011T070000Z"),
        ("EXRULE", "FREQ=WEEKLY;COUNT=2"),
        ("X-MICROSOFT-CDO-BUSYSTATUS", "BUSY"),
        ("COMMENT", "a\\, b\\; c\\nd"),
        ("CATEGORIES", "one,two"),
    ];
    let mut lines = String::new();
    for (name, value) in values {
        lines.push_str(&format!("{name}:{value}\r\n"));
    }
    lines.push_str("ATTACH;ENCODING=BASE64;VALUE=BINARY:SGVsbG8=\r\n");
    lines.push_str("X-FLAG;VALUE=BOOLEAN:TRUE\r\n");
    lines.push_str("RDATE;VALUE=PERIOD:20261012T070000Z/PT1H\r\n");

    let event = one(&vevent(&lines));

    for (name, value) in values {
        let name = format!("ical:{name}");
        let expected = whole(Vec::new(), value);
        assert_eq!(
            unimplemented_values(&event, &name)[..1],
            [&expected],
            "{name}"
        );
    }
    let binary = vec![
        parameter("ENCODING", &["BASE64"]),
        parameter("VALUE", &["BINARY"]),
    ];
    assert_eq!(
        unimplemented_values(&event, "ical:ATTACH"),
        [&whole(binary, "SGVsbG8=")]
    );
    let boolean = vec![parameter("VALUE", &["BOOLEAN"])];
    assert_eq!(
        unimplemented_values(&event, "ical:X-FLAG"),
        [&whole(boolean, "TRUE")]
    );
    let period = vec![parameter("VALUE", &["PERIOD"])];
    let rdates = unimplemented_values(&event, "ical:RDATE");
    assert_eq!(rdates[1], &whole(period, "20261012T070000Z/PT1H"));
}

#[test]
fn parameters_are_kept_quoted_listed_and_x() {
    let event = one(&vevent(
        "ATTENDEE;CN=\"Doe, Jane\";MEMBER=\"mailto:a@example.org\",\"mailto:b@example.org\";\
         X-NUM-GUESTS=0;RSVP=TRUE:mailto:jane@example.org\r\n\
         CONTACT;ALTREP=\"cid:part1@example.org\":Jim Dolittle\r\n",
    ));

    let attendee = vec![
        parameter("CN", &["Doe, Jane"]),
        parameter("MEMBER", &["mailto:a@example.org", "mailto:b@example.org"]),
        parameter("RSVP", &["TRUE"]),
        parameter("X-NUM-GUESTS", &["0"]),
    ];
    assert_eq!(
        unimplemented_values(&event, "ical:ATTENDEE"),
        [&whole(attendee, "mailto:jane@example.org")]
    );
    let altrep = vec![parameter("ALTREP", &["cid:part1@example.org"])];
    assert_eq!(
        unimplemented_values(&event, "ical:CONTACT"),
        [&whole(altrep, "Jim Dolittle")]
    );
}

#[test]
fn components_go_into_the_tree_whole_alarms_nested_and_unknown() {
    let event = one(&vevent(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Soon\r\nEND:VALARM\r\n\
         BEGIN:VALARM\r\nACTION:AUDIO\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n\
         BEGIN:X-OUTER\r\nX-A:1\r\nBEGIN:X-INNER\r\nX-B:2\r\nEND:X-INNER\r\nEND:X-OUTER\r\n\
         BEGIN:VLOCATION\r\nNAME:Room\r\nEND:VLOCATION\r\n",
    ));

    let alarm = |action: &str, trigger: &str, more: Vec<Property>| {
        let mut properties = vec![
            property("ACTION", Vec::new(), action),
            property("TRIGGER", Vec::new(), trigger),
        ];
        properties.extend(more);
        properties.sort_by(|a, b| a.name.cmp(&b.name));
        UnimplementedValue::Component(Component {
            name: "VALARM".to_owned(),
            properties,
            components: Vec::new(),
        })
    };
    let soon = vec![property("DESCRIPTION", Vec::new(), "Soon")];
    assert_eq!(
        unimplemented_values(&event, "ical:VALARM"),
        [
            &alarm("DISPLAY", "-PT15M", soon),
            &alarm("AUDIO", "-PT5M", Vec::new())
        ]
    );
    let outer = UnimplementedValue::Component(Component {
        name: "X-OUTER".to_owned(),
        properties: vec![property("X-A", Vec::new(), "1")],
        components: vec![Component {
            name: "X-INNER".to_owned(),
            properties: vec![property("X-B", Vec::new(), "2")],
            components: Vec::new(),
        }],
    });
    assert_eq!(unimplemented_values(&event, "ical:X-OUTER"), [&outer]);
    assert_eq!(unimplemented_values(&event, "ical:VLOCATION").len(), 1);
    // The alarm's description isn't the Event's.
    assert_eq!(event.description, "");
}

#[test]
fn unknown_parameters_of_each_managed_property_go_into_the_tree_without_its_value() {
    let unknown = ";LANGUAGE=de;X-P=\"1\"";
    for (name, line) in [
        ("UID", "UID{p}:b"),
        ("SUMMARY", "SUMMARY{p}:Title"),
        ("LOCATION", "LOCATION{p}:Room"),
        ("DESCRIPTION", "DESCRIPTION{p}:Notes"),
        ("DTEND", "DTEND{p}:20261005T080000Z"),
        ("RRULE", "RRULE{p}:FREQ=DAILY;COUNT=3"),
        (
            "EXDATE",
            "RRULE:FREQ=DAILY;COUNT=3\r\nEXDATE{p}:20261006T070000Z",
        ),
    ] {
        let lines = format!("{}\r\n", line.replace("{p}", unknown));
        let text = vevent(&lines).replace("UID:a\r\n", "");
        let text = if name == "UID" {
            text
        } else {
            text.replace(STAMP, &format!("{STAMP}UID:a\r\n"))
        };
        let event = one(&text);
        let expected = UnimplementedValue::Parameters(vec![
            parameter("LANGUAGE", &["de"]),
            parameter("X-P", &["1"]),
        ]);
        assert_eq!(names(&event), [format!("ical:{name}")], "{name}");
        assert_eq!(
            unimplemented_values(&event, &format!("ical:{name}")),
            [&expected],
            "{name}"
        );
    }

    let start = one(&vevent("").replace("DTSTART:", &format!("DTSTART{unknown}:")));
    assert_eq!(names(&start), ["ical:DTSTART"]);
    let duration = one(&vevent(&format!("DURATION{unknown}:PT1H\r\n")));
    assert!(
        names(&duration).is_empty(),
        "a DURATION's parameters are left out"
    );
    assert!(
        matches!(*duration.times(), EventTimes::Timed { end, .. } if end.format("%H").to_string() == "08")
    );

    let exception = one(&vevent(&format!(
        "RECURRENCE-ID;RANGE=THISANDFUTURE{unknown}:20261005T070000Z\r\n"
    )));
    assert!(exception.recurrence_id.is_some());
    let range = UnimplementedValue::Parameters(vec![
        parameter("LANGUAGE", &["de"]),
        parameter("RANGE", &["THISANDFUTURE"]),
        parameter("X-P", &["1"]),
    ]);
    assert_eq!(
        unimplemented_values(&exception, "ical:RECURRENCE-ID"),
        [&range]
    );
}

#[test]
fn managed_values_are_not_repeated_in_the_tree() {
    let event = one(&vevent(
        "DTEND;TZID=Europe/Berlin:20261005T100000\r\nSUMMARY:Title\r\nLOCATION:Room\r\n\
         DESCRIPTION:Notes\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20261006T070000Z\r\n\
         EXDATE:20261007T070000Z\r\nLAST-MODIFIED:20261108T120000Z\r\n",
    ));

    assert!(event.unimplemented.is_empty(), "{:?}", names(&event));
    assert_eq!(event.title, "Title");
    assert_eq!(event.schedule.excluded().count(), 2);
    assert!(read(&vevent("")).violations.is_empty());
}

#[test]
fn a_second_copy_of_a_once_only_property_is_left_out_and_a_violation() {
    let read = read(&vevent(
        "SUMMARY:First\r\nSUMMARY;LANGUAGE=de:Second\r\nDTSTART:20261006T070000Z\r\n\
         RRULE:FREQ=DAILY\r\nRRULE:FREQ=WEEKLY\r\nDESCRIPTION:One\r\nDESCRIPTION:Two\r\n\
         UID:b\r\nCLASS:PUBLIC\r\nCLASS:PRIVATE\r\n",
    ));
    let event = &read.events[0];

    assert_eq!(event.uid, "a");
    assert_eq!(event.title, "First");
    assert_eq!(event.description, "One");
    assert_eq!(event.rule().map(RepeatRule::text), Some("FREQ=DAILY"));
    assert_eq!(names(event), ["ical:CLASS"]);
    assert_eq!(
        unimplemented_values(event, "ical:CLASS"),
        [&whole(Vec::new(), "PUBLIC")]
    );
    assert_eq!(
        read.violations,
        [
            RfcViolation::Repeated("VEVENT.SUMMARY"),
            RfcViolation::Repeated("VEVENT.DTSTART"),
            RfcViolation::Repeated("VEVENT.RRULE"),
            RfcViolation::Repeated("VEVENT.DESCRIPTION"),
            RfcViolation::Repeated("VEVENT.UID"),
            RfcViolation::Repeated("VEVENT.CLASS"),
        ]
    );
    let dropped: BTreeSet<&str> = DROPPED.iter().map(|(path, _)| *path).collect();
    for path in [
        "VEVENT.SUMMARY",
        "VEVENT.DTSTART",
        "VEVENT.RRULE",
        "VEVENT.DESCRIPTION",
        "VEVENT.UID",
        "VEVENT.CLASS",
    ] {
        assert!(dropped.contains(path), "{path}");
    }
}

/// The first copy stays whole in the tree where FreeCal can't read it.
#[test]
fn a_second_copy_after_one_freecal_cant_read_is_left_out_too() {
    let read = read(&vevent("RRULE:FREQ=FORTNIGHTLY\r\nRRULE:FREQ=DAILY\r\n"));
    let event = &read.events[0];

    assert!(event.rule().is_none());
    assert_eq!(
        unimplemented_values(event, "ical:RRULE"),
        [&whole(Vec::new(), "FREQ=FORTNIGHTLY")]
    );
    assert_eq!(read.violations, [RfcViolation::Repeated("VEVENT.RRULE")]);
}

/// The names `text` reads as left out at the calendar level, and its RFC
/// violations; no Event of it keeps anything.
fn left_out_of_calendar_level(text: &str) -> (Vec<String>, Vec<RfcViolation>) {
    let read = read(text);
    for event in read.events.iter().chain(&read.exceptions) {
        assert!(event.unimplemented.is_empty(), "{:?}", names(event));
    }
    (
        read.left_out_of_calendar_level.into_iter().collect(),
        read.violations,
    )
}

/// RFC 5545 defines no `CALSCALE` but `GREGORIAN`. Another is reported
/// once, as the violation, not by name too.
#[test]
fn a_calscale_other_than_gregorian_is_a_violation_alone() {
    for (calscale, violations) in [
        ("GREGORIAN", vec![]),
        ("gregorian", vec![]),
        ("JULIAN", vec![RfcViolation::CalscaleNotGregorian]),
    ] {
        let text = vevent("").replace("PRODID", &format!("CALSCALE:{calscale}\r\nPRODID"));
        assert_eq!(
            left_out_of_calendar_level(&text),
            (vec![], violations),
            "{calscale}"
        );
    }
}

/// RFC 5545 allows `CALSCALE` once in a `VCALENDAR`.
#[test]
fn a_second_calscale_is_a_violation() {
    let repeated = RfcViolation::Repeated("VCALENDAR.CALSCALE");
    for (second, violations) in [
        ("GREGORIAN", vec![repeated]),
        ("JULIAN", vec![repeated, RfcViolation::CalscaleNotGregorian]),
    ] {
        let calscales = format!("CALSCALE:GREGORIAN\r\nCALSCALE:{second}\r\nPRODID");
        let text = vevent("").replace("PRODID", &calscales);
        assert_eq!(
            left_out_of_calendar_level(&text),
            (vec![], violations),
            "{second}"
        );
    }
    assert!(DROPPED.contains(&("VCALENDAR.CALSCALE", ONCE_RULE)));
}

#[test]
fn method_is_left_out_and_listed_in_dropped() {
    let text = vevent("").replace("PRODID", "METHOD:PUBLISH\r\nPRODID");

    assert_eq!(left_out_of_calendar_level(&text), (vec![], vec![]));
    assert!(DROPPED.iter().any(|(path, _)| *path == "VCALENDAR.METHOD"));
}

#[test]
fn a_value_form_freecal_doesn_t_model_goes_into_the_tree_whole() {
    let event = one(&vevent(
        "RRULE:FREQ=FORTNIGHTLY\r\nEXDATE:20261006T070000Z\r\n",
    ));
    assert!(event.rule().is_none());
    assert_eq!(event.schedule.excluded().count(), 0);
    assert_eq!(names(&event), ["ical:EXDATE", "ical:RRULE"]);

    let without_rule = one(&vevent("EXDATE:20261006T070000Z\r\n"));
    assert_eq!(names(&without_rule), ["ical:EXDATE"]);

    let unreadable_exdate = one(&vevent(
        "RRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20261006T070000Z\r\nEXDATE:tomorrow\r\n",
    ));
    assert_eq!(unreadable_exdate.schedule.excluded().count(), 1);
    assert_eq!(
        unimplemented_values(&unreadable_exdate, "ical:EXDATE"),
        [&whole(Vec::new(), "tomorrow")]
    );

    let rule_on_exception = one(&vevent(
        "RECURRENCE-ID:20261005T070000Z\r\nRRULE:FREQ=DAILY\r\n",
    ));
    assert_eq!(names(&rule_on_exception), ["ical:RRULE"]);
}

#[test]
fn sequence_is_an_unimplemented_field_and_tells_revisions_apart() {
    let event = one(&vevent("SEQUENCE:3\r\n"));
    assert_eq!(event.sequence, 3);
    assert_eq!(
        unimplemented_values(&event, "ical:SEQUENCE"),
        [&whole(Vec::new(), "3")]
    );
}

#[test]
fn the_rfc_violations_noticed_come_back_with_the_result() {
    let violations = |text: String| read(&text).violations;
    assert_eq!(
        violations(vevent("").replace(STAMP, "").replace("UID:a\r\n", "")),
        [
            RfcViolation::Missing("UID"),
            RfcViolation::Missing("DTSTAMP")
        ]
    );
    assert_eq!(
        violations(vevent("DTEND:20261005T060000Z\r\n")),
        [RfcViolation::EndBeforeStart]
    );
    assert_eq!(
        violations(vevent("").replace(
            "DTSTART:20261005T070000Z",
            "DTSTART;VALUE=DATE:20261005\r\nDTEND;VALUE=DATE:20261005"
        )),
        [RfcViolation::EndBeforeStart]
    );
    let both = read(&vevent("DTEND:20261005T080000Z\r\nDURATION:PT2H\r\n"));
    assert_eq!(both.violations, [RfcViolation::EndAndDuration]);
    assert!(names(&both.events[0]).is_empty(), "the DTEND is the end");
}

#[test]
fn a_value_read_past_is_a_violation() {
    let violations = |text: String| read(&text).violations;
    let empty_uid = read(&vevent("").replace("UID:a", "UID:"));
    assert_eq!(empty_uid.violations, [RfcViolation::Missing("UID")]);
    assert!(!empty_uid.events[0].uid.is_empty(), "a new UID");
    assert_eq!(
        violations(vevent("SEQUENCE:three\r\n")),
        [RfcViolation::Unreadable("SEQUENCE")]
    );
    assert_eq!(
        violations(vevent("DURATION:an hour\r\n")),
        [RfcViolation::Unreadable("DURATION")]
    );
    assert_eq!(
        violations(vevent("DTEND;VALUE=DATE:20261006\r\n")),
        [RfcViolation::EndOfAnotherKind]
    );
    assert_eq!(
        violations(vevent("").replace(
            "DTSTART:20261005T070000Z",
            "DTSTART;VALUE=DATE:20261005\r\nDTEND:20261006T090000Z"
        )),
        [RfcViolation::EndOfAnotherKind]
    );
    assert_eq!(
        violations(vevent("").replace(
            "BEGIN:VEVENT",
            "BEGIN:VTIMEZONE\r\nX-LIC-LOCATION:Europe/Berlin\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT"
        )),
        [RfcViolation::ZoneWithoutTzid]
    );
}

/// The Event keeps its stored end, the default for no `DTEND`; the tree
/// holds no `ical:DTEND` (ticket 238).
#[test]
fn a_dtend_that_doesnt_read_is_left_out_reported_and_listed_in_dropped() {
    let read = read(&vevent("DTEND;X-A=1:tomorrow\r\n"));
    let event = &read.events[0];

    assert_eq!(read.violations, [RfcViolation::Unreadable("DTEND")]);
    assert_eq!(event.times(), one(&vevent("")).times());
    assert!(names(event).is_empty(), "{:?}", names(event));
    assert!(DROPPED.contains(&("VEVENT.DTEND", UNREADABLE_RULE)));
}

#[test]
fn only_the_rule_and_its_excluded_dates_are_kept_whole() {
    let whole: Vec<&str> = PROPERTIES
        .iter()
        .filter(|rule| rule.kept_whole)
        .map(|rule| rule.path)
        .collect();
    assert_eq!(whole, ["VEVENT.RRULE", "VEVENT.EXDATE"]);
}

#[test]
fn names_that_arent_and_control_characters_are_left_out_and_reported() {
    let read = read(&vevent(
        "SUMMARY:Ti\u{7}tle\r\nX-A_B:v\r\nX-C;X_Q=1;X-R=2:w\r\nX-D:a\u{1}b\r\n\
         BEGIN:VALARM\r\nX_E:1\r\nACTION:DISPLAY\r\nEND:VALARM\r\n\
         BEGIN:X_F\r\nX-G:1\r\nEND:X_F\r\n",
    ));
    assert_eq!(
        read.violations,
        [RfcViolation::NotAName, RfcViolation::ControlCharacter]
    );
    let event = &read.events[0];
    assert_eq!(event.title, "Title");
    assert_eq!(
        event.unimplemented.fields(),
        [
            UnimplementedField {
                name: "ical:VALARM".to_owned(),
                value: UnimplementedValue::Component(Component {
                    name: "VALARM".to_owned(),
                    properties: vec![property("ACTION", Vec::new(), "DISPLAY")],
                    components: Vec::new(),
                }),
            },
            UnimplementedField {
                name: "ical:X-C".to_owned(),
                value: UnimplementedValue::Property {
                    parameters: vec![parameter("X-R", &["2"])],
                    value: "w".to_owned(),
                },
            },
            UnimplementedField {
                name: "ical:X-D".to_owned(),
                value: UnimplementedValue::Property {
                    parameters: Vec::new(),
                    value: "ab".to_owned(),
                },
            },
        ]
    );
    assert!(
        read_events(
            "t.ics",
            vevent("X-\u{1}A:v\r\n").as_bytes(),
            &PinningZones::to(Tz::UTC)
        )
        .is_ok()
    );
}

#[test]
fn a_text_freecal_can_t_read_is_refused_whole() {
    for text in [
        vevent("").replace("DTSTART:20261005T070000Z\r\n", ""),
        vevent("RECURRENCE-ID:soon\r\n"),
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VCALENDAR\r\n".to_owned(),
        "no calendar".to_owned(),
    ] {
        assert!(
            read_events("x.ics", text.as_bytes(), &PinningZones::to(Tz::UTC)).is_err(),
            "{text}"
        );
    }
}

/// `text` with its Events, `VEVENT`s each with the lines given after its
/// UID and start, and calendar-level content.
fn calendar(events: &[(&str, &str)]) -> String {
    let mut text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nCALSCALE:GREGORIAN\r\n\
                    X-WR-CALNAME:Work\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\nEND:VTIMEZONE\r\n"
        .to_owned();
    for (uid, lines) in events {
        text.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}\r\n{STAMP}DTSTART:20261005T070000Z\r\n{lines}END:VEVENT\r\n"
        ));
    }
    text.push_str("BEGIN:VTODO\r\nUID:t\r\nEND:VTODO\r\nEND:VCALENDAR\r\n");
    text
}

/// The Property Rule of a calendar-level property isn't that of a component
/// of its name.
#[test]
fn a_calendar_level_component_named_like_a_property_with_a_rule_is_reported() {
    let text = vevent("").replace(
        "PRODID",
        "BEGIN:VERSION\r\nX-A:1\r\nEND:VERSION\r\nBEGIN:CALSCALE\r\nX-B:2\r\n\
         END:CALSCALE\r\nPRODID",
    );

    assert_eq!(
        left_out_of_calendar_level(&text),
        (vec!["CALSCALE".to_owned(), "VERSION".to_owned()], vec![])
    );
}

#[test]
fn the_calendar_level_is_left_out_and_reported_by_name_whatever_the_events() {
    let moved = "RECURRENCE-ID:20261006T070000Z\r\n";
    for events in [
        &[("a", "")][..],
        &[("a", moved), ("a", "RRULE:FREQ=DAILY;COUNT=3\r\n")],
        &[("a", "RECURRENCE-ID:20261007T070000Z\r\n"), ("a", moved)],
        &[("a", ""), ("b", "")],
        &[],
    ] {
        assert_eq!(
            left_out_of_calendar_level(&calendar(events)),
            (vec!["VTODO".to_owned(), "X-WR-CALNAME".to_owned()], vec![]),
            "{events:?}"
        );
    }
}

#[test]
fn a_name_at_the_calendar_level_is_reported_once_whatever_its_case() {
    let text = calendar(&[("a", "")]).replace(
        "BEGIN:VEVENT",
        "x-wr-calname:Home\r\nCOLOR;X-P=1:red\r\nBEGIN:VTODO\r\nUID:u\r\nEND:VTODO\r\nBEGIN:VEVENT",
    );

    let (left_out, _) = left_out_of_calendar_level(&text);

    assert_eq!(left_out, ["COLOR", "VTODO", "X-WR-CALNAME"]);
}

/// One of a `TZID` FreeCal knows is written fresh; one of another is lost
/// unless a tree uses it.
#[test]
fn a_vtimezone_freecal_doesnt_know_is_kept_where_used_and_reported_otherwise() {
    let with_zone = |tzid: &str, lines: &str| {
        let zone = format!("BEGIN:VTIMEZONE\r\nTZID:{tzid}\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT");
        read(&vevent(lines).replace("BEGIN:VEVENT", &zone))
    };
    let used = "X-AT;TZID=Custom:20261006T090000\r\n";

    let kept = with_zone("Custom", used);
    assert_eq!(names(&kept.events[0]), ["ical:VTIMEZONE", "ical:X-AT"]);
    assert!(kept.left_out_of_calendar_level.is_empty());

    let unused = with_zone("Custom", "");
    assert!(names(&unused.events[0]).is_empty());
    assert_eq!(
        unused.left_out_of_calendar_level,
        BTreeSet::from(["VTIMEZONE".to_owned()])
    );

    for known in ["Europe/Berlin", "Custom\r\nX-LIC-LOCATION:Europe/Berlin"] {
        let known = with_zone(known, "");
        assert!(names(&known.events[0]).is_empty());
        assert!(known.left_out_of_calendar_level.is_empty());
    }
}

/// Only the first of a `TZID` can be kept; an equal one loses nothing.
#[test]
fn a_second_unlike_vtimezone_of_one_tzid_is_reported() {
    let with_second = |lines: &str| {
        let zone =
            |lines: &str| format!("BEGIN:VTIMEZONE\r\nTZID:Custom\r\n{lines}END:VTIMEZONE\r\n");
        let zones = format!("{}{}BEGIN:VEVENT", zone("X-A:1\r\n"), zone(lines));
        let text = vevent("X-AT;TZID=Custom:20261006T090000\r\n");
        read(&text.replace("BEGIN:VEVENT", &zones)).left_out_of_calendar_level
    };

    assert_eq!(
        with_second("X-A:2\r\n"),
        BTreeSet::from(["VTIMEZONE".to_owned()])
    );
    assert!(with_second("X-A:1\r\n").is_empty());
}

/// The times hold the zone of an `X-WR-TIMEZONE` that FreeCal knows, so
/// nothing of it is lost.
#[test]
fn an_x_wr_timezone_is_reported_only_if_it_gives_the_times_no_zone() {
    for (zones, left_out) in [
        (&["Europe/Berlin"][..], vec![]),
        (&["Nowhere"], vec!["X-WR-TIMEZONE".to_owned()]),
        (
            &["Europe/Berlin", "Asia/Tokyo"],
            vec!["X-WR-TIMEZONE".to_owned()],
        ),
    ] {
        let lines: String = (zones.iter())
            .map(|zone| format!("X-WR-TIMEZONE:{zone}\r\n"))
            .collect();
        let text = vevent("").replace("PRODID", &format!("{lines}PRODID"));
        assert_eq!(
            left_out_of_calendar_level(&text),
            (left_out, vec![]),
            "{zones:?}"
        );
    }
}

/// RFC 5545 allows one `CALSCALE` in each `VCALENDAR`.
#[test]
fn a_calscale_in_each_of_several_vcalendars_is_no_violation() {
    let text = vevent("").replace("PRODID", "CALSCALE:GREGORIAN\r\nPRODID");
    let root = || icalendar::parser::read_components(&text).unwrap().remove(0);

    let read = read_roots(&[root(), root()], &PinningZones::to(Tz::UTC)).unwrap();

    assert_eq!(read.events.len(), 2);
    assert_eq!(read.violations, []);
}

/// So that no tree holds an `ical:VCALENDAR`, or an `ical:VTIMEZONE` from
/// elsewhere than the calendar level.
#[test]
fn a_calendar_level_component_in_a_vevent_is_left_out_and_a_violation() {
    for name in ["VCALENDAR", "VTIMEZONE"] {
        for lines in [
            format!("BEGIN:{name}\r\nX-A:1\r\nEND:{name}\r\n"),
            format!("{}:1\r\n", name.to_lowercase()),
        ] {
            let read = read(&vevent(&lines));

            assert!(names(&read.events[0]).is_empty(), "{lines}");
            assert_eq!(read.violations, [RfcViolation::NotInEvent(name)], "{lines}");
        }
        let path = format!("VEVENT.{name}");
        assert!(DROPPED.iter().any(|(dropped, _)| *dropped == path));
    }
}

#[test]
fn the_log_line_of_a_calendar_level_escapes_and_cuts_what_it_names() {
    let long = "X".repeat(crate::logged::LOGGED_LENGTH + 1);
    let mut left_out = BTreeSet::from(["A\nforged line".to_owned(), long.clone()]);

    assert_eq!(
        left_out_of_calendar_level_line("work\r\n.ics", &left_out),
        format!(
            "\"work\\r\\n.ics\" holds outside its Events what FreeCal doesn't keep: \
             \"A\\nforged line\", \"{}\"",
            &long[1..]
        )
    );

    left_out.extend((0..LOGGED_NAMES).map(|n| format!("B{n}")));
    let line = left_out_of_calendar_level_line("work.ics", &left_out);
    assert!(line.ends_with(" and 2 more"), "{line}");
}

#[test]
fn order_folding_letter_case_and_line_endings_make_no_difference() {
    let one_way = vevent(
        "SUMMARY;LANGUAGE=de:Title\r\nX-A:1\r\nX-B;X-P=a:2\r\nX-A:3\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n",
    );
    let other_way = "BEGIN:VCALENDAR\nversion:2.0\nprodid:-//Other//EN\nBEGIN:VEVENT\n\
         begin:valarm\ntrigger:-PT5M\naction:DISPLAY\nend:valarm\n\
         x-b;x-p=\"a\":2\nx-a:1\nDTSTART:20261005T070000Z\nsummary;language=de:Ti\n tle\n\
         x-a:3\nuid:a\ndtstamp:20200101T000000Z\nEND:VEVENT\nEND:VCALENDAR\n";

    let one_way = one(&one_way);
    let other_way = one(other_way);

    assert_eq!(other_way.title, "Title");
    assert!(!one_way.unimplemented.is_empty());
    assert_eq!(
        one_way.unimplemented.canonical(),
        other_way.unimplemented.canonical()
    );
    let changed = one(&vevent(
        "SUMMARY;LANGUAGE=de:Title\r\nX-A:3\r\nX-B;X-P=a:2\r\nX-A:1\r\n",
    ));
    assert_ne!(changed.unimplemented, one_way.unimplemented);
}

#[test]
fn values_keep_their_escapes_in_the_tree_whatever_the_case_of_names() {
    let upper = one(&vevent(
        "SUMMARY:a\\, b\\nc\r\nCOMMENT:a\\, b\r\nCATEGORIES:a\\,b,c\r\n\
         X-A;VALUE=TEXT:a\\;b\r\n",
    ));
    let lower = one(&vevent(
        "summary:a\\, b\\nc\r\ncomment:a\\, b\r\ncategories:a\\,b,c\r\n\
         x-a;value=TEXT:a\\;b\r\n",
    ));

    assert_eq!(upper.title, "a, b\nc");
    assert_eq!(lower.title, "a, b\nc");
    assert_eq!(
        unimplemented_values(&upper, "ical:COMMENT"),
        [&whole(Vec::new(), "a\\, b")]
    );
    assert_eq!(
        unimplemented_values(&upper, "ical:CATEGORIES"),
        [&whole(Vec::new(), "a\\,b,c")]
    );
    assert_eq!(
        unimplemented_values(&upper, "ical:X-A"),
        [&whole(vec![parameter("VALUE", &["TEXT"])], "a\\;b")]
    );
    assert_eq!(
        upper.unimplemented.canonical(),
        lower.unimplemented.canonical()
    );
    let unescaped = one(&vevent("CATEGORIES:a,b,c\r\n"));
    assert_ne!(
        unimplemented_values(&unescaped, "ical:CATEGORIES"),
        unimplemented_values(&upper, "ical:CATEGORIES")
    );
}

/// What a test counts as one part of a text: its path, of [`DROPPED`]'s
/// form, and the part itself in canonical form.
type Part = (String, String);

/// A part `name` whole, `value`, in canonical form.
fn whole_form(name: &str, value: UnimplementedValue) -> String {
    let field = UnimplementedField {
        name: format!("{ICAL}{name}"),
        value,
    };
    UnimplementedFields::new(vec![field]).canonical()
}

fn property_form(property: &Property) -> String {
    let value = UnimplementedValue::Property {
        parameters: property.parameters.clone(),
        value: property.value.clone(),
    };
    whole_form(&property.name, value)
}

fn component_form(component: &Component) -> String {
    let value = UnimplementedValue::Component(component.clone());
    whole_form(&component.name, value)
}

/// Each part of `text`, with how often it occurs: its calendar-level
/// properties and components whole as `VCALENDAR.NAME`, its Events'
/// properties whole and components whole as `VEVENT.NAME`. A managed
/// property, the first of its name in its Event (each `EXDATE`), counts by
/// name, with each of its parameters as `VEVENT.NAME;PARAMETER`: the tests
/// of the Managed Fields check their values.
fn parts_in(text: &str) -> BTreeMap<Part, usize> {
    read_vcalendars(text, |roots| {
        let mut parts = BTreeMap::new();
        let mut count = |path: String, form: String| *parts.entry((path, form)).or_default() += 1;
        for root in &roots {
            for property in root.properties.iter().map(tree_property) {
                count(
                    format!("VCALENDAR.{}", property.name),
                    property_form(&property),
                );
            }
            for component in root.components.iter().map(tree_component) {
                if component.name != "VEVENT" {
                    count(
                        format!("VCALENDAR.{}", component.name),
                        component_form(&component),
                    );
                    continue;
                }
                let mut seen = HashSet::new();
                for property in &component.properties {
                    let name = property.name.as_str();
                    let path = format!("VEVENT.{name}");
                    let managed =
                        MANAGED.contains(&name) && (seen.insert(name) || name == "EXDATE");
                    if !managed {
                        count(path, property_form(property));
                        continue;
                    }
                    count(path.clone(), path);
                    for parameter in &property.parameters {
                        let path = format!("VEVENT.{name};{}", parameter.name);
                        count(path.clone(), path);
                    }
                }
                for inner in &component.components {
                    count(format!("VEVENT.{}", inner.name), component_form(inner));
                }
            }
        }
        parts
    })
    .unwrap()
}

/// The parts, as [`parts_in`] gives them, that `read`'s trees hold, with
/// how often; its Managed Fields count as holding each managed property's
/// part by name.
fn parts_kept(read: &ReadFile) -> BTreeMap<Part, usize> {
    let mut parts = BTreeMap::new();
    for name in MANAGED {
        let path = format!("VEVENT.{name}");
        parts.insert((path.clone(), path), usize::MAX);
    }
    let mut count = |path: String, form: String| *parts.entry((path, form)).or_default() += 1;
    for event in read.events.iter().chain(&read.exceptions) {
        for field in event.unimplemented.fields() {
            let name = field.name.strip_prefix(ICAL).unwrap();
            match &field.value {
                UnimplementedValue::Parameters(parameters) => {
                    for parameter in parameters {
                        let path = format!("VEVENT.{name};{}", parameter.name);
                        count(path.clone(), path);
                    }
                }
                value => count(format!("VEVENT.{name}"), whole_form(name, value.clone())),
            }
        }
    }
    parts
}

/// The paths of the parts of `text` that `read` holds fewer of than it.
fn left_out(text: &str, read: &ReadFile) -> Vec<String> {
    let kept = parts_kept(read);
    let left_out: BTreeSet<String> = parts_in(text)
        .into_iter()
        .filter(|(part, count)| kept.get(part).copied().unwrap_or(0) < *count)
        .map(|((path, _), _)| path)
        .collect();
    left_out.into_iter().collect()
}

/// The properties whose values are Managed Fields.
const MANAGED: &[&str] = &[
    "UID",
    "SUMMARY",
    "LOCATION",
    "DESCRIPTION",
    "DTSTART",
    "DTEND",
    "RECURRENCE-ID",
    "RRULE",
    "EXDATE",
];

/// Ticket 193: a server sets it on an Event it stored as sent (RFC 6638).
#[test]
fn schedule_status_is_left_out_of_attendees_and_the_organizer() {
    let read = |attendee: &str, organizer: &str| {
        let event = one(&vevent(&format!(
            "ATTENDEE;PARTSTAT=ACCEPTED{attendee}:mailto:a@example.org\r\n\
             ORGANIZER;CN=Anna{organizer}:mailto:b@example.org\r\n"
        )));
        ["ical:ATTENDEE", "ical:ORGANIZER"].map(|name| {
            (unimplemented_values(&event, name).into_iter())
                .cloned()
                .collect::<Vec<_>>()
        })
    };

    assert_eq!(
        read(";SCHEDULE-STATUS=1.1", ";schedule-status=\"1.2,2.0\""),
        read("", "")
    );
    assert_ne!(read(";SCHEDULE-AGENT=CLIENT", ""), read("", ""));
}

#[test]
fn the_server_texts_are_read_without_loss_but_what_dropped_lists() {
    let left_out: Vec<Vec<String>> = SERVER_TEXTS
        .iter()
        .map(|text| left_out(text, &read(text)))
        .collect();

    let dropped: BTreeSet<&str> = DROPPED.iter().map(|(path, _)| *path).collect();
    for (text, left_out) in SERVER_TEXTS.iter().zip(&left_out) {
        for path in left_out {
            assert!(dropped.contains(path.as_str()), "{path} lost from\n{text}");
        }
    }
    let stamp = ["VEVENT.DTSTAMP", "VEVENT.LAST-MODIFIED"];
    let tzid = ["VEVENT.DTEND;TZID", "VEVENT.DTSTART;TZID"];
    let exceptions = ["VEVENT.EXDATE;TZID", "VEVENT.RECURRENCE-ID;TZID"];
    let zones = ["VCALENDAR.VTIMEZONE"];
    let calscale = ["VCALENDAR.CALSCALE"];
    let expected: [Vec<&str>; 7] = [
        [&calscale[..], &zones, &stamp, &tzid, &exceptions].concat(),
        [&calscale[..], &stamp].concat(),
        [&calscale[..], &zones, &stamp, &tzid].concat(),
        [&["VCALENDAR.METHOD"][..], &zones, &stamp[..1], &tzid].concat(),
        vec![
            "VEVENT.DTEND;VALUE",
            "VEVENT.DTSTAMP",
            "VEVENT.DTSTART;VALUE",
        ],
        [&calscale[..], &zones, &stamp, &tzid, &exceptions].concat(),
        [&calscale[..], &stamp].concat(),
    ];
    for text in SERVER_TEXTS {
        let named = read(text).left_out_of_calendar_level;
        assert!(named.is_empty(), "{named:?} lost from\n{text}");
    }
    for ((text, left_out), expected) in SERVER_TEXTS.iter().zip(&left_out).zip(expected) {
        let mut expected: Vec<&str> = expected;
        expected.extend(["VCALENDAR.PRODID", "VCALENDAR.VERSION"]);
        expected.sort_unstable();
        assert_eq!(left_out, &expected, "{text}");
    }
}

#[test]
fn each_path_has_one_property_rule() {
    let paths: BTreeSet<&str> = PROPERTIES.iter().map(|rule| rule.path).collect();
    assert_eq!(paths.len(), PROPERTIES.len());
}

#[test]
fn every_windows_name_maps_to_a_zone_freecal_knows() {
    for (windows, iana) in WINDOWS_ZONES {
        assert!(iana.parse::<Tz>().is_ok(), "{windows} → {iana}");
    }
}

#[test]
fn html_is_told_apart_from_plain_text_with_angle_brackets() {
    for html in [
        "Agenda<br>Notes",
        "<p>Agenda</p>",
        "see <a href=\"https://example.org\">here</a>",
        "<B>bold</B>",
        "line<br/>",
    ] {
        assert!(looks_like_html(html), "{html:?}");
    }
    for plain in [
        "if a < b and c > d",
        "Mail <someone@example.org>",
        "<placeholder>",
        "x <3 y",
        "trailing <",
    ] {
        assert!(!looks_like_html(plain), "{plain:?}");
    }
}

/// An Exception's recurrence ID is read in the form RFC 5545 asks for
/// beside its Recurring Event's start, as the writer writes it (ticket
/// 238): a floating one beside a zoned start breaks RFC 5545 and is
/// reported; beside a floating start, which the reader gives a zone, it is
/// none.
#[test]
fn an_exceptions_recurrence_id_is_read_in_the_form_of_its_recurring_start() {
    let resource = |start: &str, recurrence_id: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n\
             BEGIN:VEVENT\r\nUID:a\r\n{STAMP}DTSTART{start}:20261005T090000\r\n\
             RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:a\r\n{STAMP}RECURRENCE-ID{recurrence_id}\r\n\
             DTSTART{start}:20261012T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let read_id = |text: String| {
        let read = read(&text);
        let id = read.exceptions[0].recurrence_id.clone().unwrap();
        (id.to_text(), read.violations)
    };

    let zoned = ";TZID=Europe/Berlin";
    assert_eq!(
        read_id(resource(zoned, ":20261012T090000")),
        (
            "2026-10-12T09:00:00[Europe/Berlin]".to_owned(),
            vec![RfcViolation::RecurrenceIdOfAnotherKind]
        )
    );
    assert_eq!(
        read_id(resource(zoned, ";VALUE=DATE:20261012")),
        (
            "2026-10-12T09:00:00[Europe/Berlin]".to_owned(),
            vec![RfcViolation::RecurrenceIdOfAnotherKind]
        )
    );
    assert_eq!(
        read_id(resource(zoned, ";TZID=America/New_York:20261012T030000")),
        ("2026-10-12T09:00:00[Europe/Berlin]".to_owned(), vec![])
    );
    let (floating, violations) = read_id(resource("", ":20261012T090000"));
    assert!(floating.starts_with("2026-10-12T09:00:00["), "{floating}");
    assert_eq!(violations, []);
}

/// Beside an Event that doesn't repeat, an Exception's recurrence ID keeps
/// the form it has without a Recurring Event (ticket 284), yet one of
/// another kind than the Event's start still breaks RFC 5545 and is
/// reported, as beside a Recurring Event.
#[test]
fn an_exceptions_recurrence_id_of_another_kind_beside_a_single_event_is_reported() {
    let resource = |recurrence_id: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n\
             BEGIN:VEVENT\r\nUID:a\r\n{STAMP}DTSTART;TZID=Europe/Berlin:20261005T090000\r\n\
             END:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:a\r\n{STAMP}RECURRENCE-ID{recurrence_id}\r\n\
             DTSTART;TZID=Europe/Berlin:20261012T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let read_id = |text: String| {
        let read = read(&text);
        let id = read.exceptions[0].recurrence_id.clone().unwrap();
        (id.to_text(), read.violations)
    };

    assert_eq!(
        read_id(resource(";VALUE=DATE:20261012")),
        (
            "2026-10-12".to_owned(),
            vec![RfcViolation::RecurrenceIdOfAnotherKind]
        )
    );
    assert_eq!(
        read_id(resource(";TZID=America/New_York:20261012T030000")).1,
        vec![]
    );
}
