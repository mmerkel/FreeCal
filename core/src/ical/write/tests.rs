use chrono::{DateTime, Utc};

use std::collections::HashSet;

use super::*;
use crate::event::{EventSchedule, EventTimes, RecurrenceId};
use crate::guests;
use crate::ical::read::tests::{read, vevent};
use crate::ical::server_texts::*;
use crate::import::ImportedEvent;
use crate::unimplemented::tests::{parameter, property, unimplemented_field};
use crate::unimplemented::{UnimplementedField, UnimplementedFields};

fn now() -> DateTime<Utc> {
    "2026-11-28T12:00:00Z".parse().unwrap()
}

/// Every Event `text` holds, Exceptions after the others.
fn events_of(text: &str) -> Vec<ImportedEvent> {
    let read = read(text);
    read.events.into_iter().chain(read.exceptions).collect()
}

/// The Events of `text`, all of one UID, as storing keeps them: the latest
/// revision of each Occurrence (`event::latest`), each as fields and tree.
fn stored(text: &str) -> (String, Vec<(EventFields, UnimplementedFields)>) {
    let events = events_of(text);
    let occurrences = events
        .iter()
        .map(|event| (event.recurrence_id.clone(), event));
    let kept = crate::event::latest(occurrences)
        .into_iter()
        .map(|(_, event)| (EventFields::from(event), event.unimplemented.clone()))
        .collect();
    (events[0].uid.clone(), kept)
}

/// What the writer makes of `events` of the UID `uid`, without its
/// read-back, which panics on anything left out.
fn unchecked_write(uid: &str, events: &[(&EventFields, &UnimplementedFields)]) -> Written {
    let events = contents(events.iter().copied());
    let events = in_writer_order(&events.iter().collect::<Vec<_>>());
    write_without_read_back(uid, &events, now(), Vtimezones::All).unwrap()
}

/// `events`, each as fields and tree, as the writer takes them.
fn contents<'a>(
    events: impl IntoIterator<Item = (&'a EventFields, &'a UnimplementedFields)>,
) -> Vec<EntryVersionContent> {
    (events.into_iter())
        .map(|(fields, tree)| EntryVersionContent {
            fields: fields.clone(),
            unimplemented: tree.clone(),
        })
        .collect()
}

/// The resource of `uid` with `events`, each as fields and tree, of which
/// nothing is left out.
fn write(uid: &str, events: &[(EventFields, UnimplementedFields)]) -> String {
    let events = contents(events.iter().map(|(fields, tree)| (fields, tree)));
    let written = write_resource(uid, &events.iter().collect::<Vec<_>>(), now()).unwrap();
    assert_eq!(written.left_out, [], "{}", written.text);
    written.text
}

/// The resource of the Events read from `text`, all of one UID, as
/// storing keeps them.
fn rewritten(text: &str) -> String {
    let (uid, events) = stored(text);
    write(&uid, &events)
}

/// That `events` of the UID `uid` are written as well-formed text, which
/// the writer's read-back finds to read back to the same Managed Fields
/// and equal trees; the text.
fn assert_round_trip(uid: &str, events: &[(EventFields, UnimplementedFields)]) -> String {
    let text = write(uid, events);
    assert_well_formed(&text);
    text
}

/// That the Events of `text`, of one UID, as storing keeps them, are
/// written as [`assert_round_trip`] checks.
fn assert_stored_round_trip(text: &str) -> String {
    let (uid, events) = stored(text);
    assert_round_trip(&uid, &events)
}

/// The content lines of `text`, unfolded.
fn content_lines(text: &str) -> Vec<String> {
    icalendar::parser::unfold(text)
        .split("\r\n")
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// That `text` is iCalendar as FreeCal writes it: CRLF line ends, lines of
/// at most 75 octets with no control characters, one `VCALENDAR` whose
/// components nest.
fn assert_well_formed(text: &str) {
    assert!(text.ends_with("\r\n"));
    let body = text.strip_suffix("\r\n").unwrap();
    for line in body.split("\r\n") {
        assert!(line.len() <= 75, "{line:?}");
        assert!(
            !line.chars().any(|c| c.is_control() && c != '\t'),
            "{line:?}"
        );
    }
    assert!(!body.replace("\r\n", "").contains(['\r', '\n']));
    let mut open: Vec<String> = Vec::new();
    let mut tops = 0;
    for line in content_lines(text) {
        if let Some(kind) = line.strip_prefix("BEGIN:") {
            if open.is_empty() {
                tops += 1;
            }
            open.push(kind.to_owned());
        } else if let Some(kind) = line.strip_prefix("END:") {
            assert_eq!(open.pop().as_deref(), Some(kind), "{text}");
        } else {
            assert!(!open.is_empty(), "{line:?} outside every component");
        }
    }
    assert!(open.is_empty() && tops == 1, "{text}");
}

fn whole(name: &str, parameters: Vec<Parameter>, value: &str) -> UnimplementedField {
    let value = value.to_owned();
    unimplemented_field(name, UnimplementedValue::Property { parameters, value })
}

fn component(name: &str, properties: Vec<Property>, components: Vec<Component>) -> Component {
    Component {
        name: name.to_owned(),
        properties,
        components,
    }
}

/// A timed Event in Berlin on 12 October 2026, 9:00 to 10:00.
fn fields() -> EventFields {
    EventFields {
        title: "Yoga".to_owned(),
        schedule: EventSchedule::once(EventTimes::timed_in(
            "2026-10-12T09:00:00",
            "2026-10-12T10:00:00",
            "Europe/Berlin",
        )),
        location: "Room 1".to_owned(),
        description: "Bring a mat".to_owned(),
        description_html: false,
        zone_pinned: false,
        recurrence_id: None,
    }
}

fn exception(recurrence_id: &str, title: &str) -> EventFields {
    let wall = recurrence_id.parse().unwrap();
    let start = fields().schedule;
    EventFields {
        title: title.to_owned(),
        recurrence_id: Some(RecurrenceId::of_original(
            Time::Wall(wall, Some(Tz::Europe__Berlin)),
            Some(&start),
        )),
        ..fields()
    }
}

#[test]
fn a_single_event_is_one_vevent_in_one_vcalendar() {
    let text = assert_round_trip("a", &[(fields(), UnimplementedFields::default())]);

    let lines = content_lines(&text);
    assert_eq!(
        lines[..3],
        [
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "PRODID:-//FreeCal//FreeCal//EN"
        ]
    );
    let vevent = lines
        .iter()
        .position(|line| line == "BEGIN:VEVENT")
        .unwrap();
    assert_eq!(
        lines[vevent..],
        [
            "BEGIN:VEVENT",
            "UID:a",
            "DTSTAMP:20261128T120000Z",
            "LAST-MODIFIED:20261128T120000Z",
            "DTSTART;TZID=Europe/Berlin:20261012T090000",
            "DTEND;TZID=Europe/Berlin:20261012T100000",
            "SUMMARY:Yoga",
            "LOCATION:Room 1",
            "DESCRIPTION:Bring a mat",
            "END:VEVENT",
            "END:VCALENDAR",
        ]
    );
}

#[test]
fn a_recurring_event_comes_first_then_its_exceptions_by_occurrence() {
    let recurring = (fields().with_rule("FREQ=DAILY;COUNT=5")).with_excluded("2026-10-13T09:00:00");
    let later = exception("2026-10-15T09:00:00", "Later");
    let earlier = exception("2026-10-14T09:00:00", "Earlier");
    let tree = UnimplementedFields::default;
    let events = [(later, tree()), (recurring, tree()), (earlier, tree())];

    let text = assert_round_trip("a", &events);

    let lines = content_lines(&text);
    let titles: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("SUMMARY:"))
        .collect();
    assert_eq!(titles, ["Yoga", "Earlier", "Later"]);
    assert!(text.contains("RRULE:FREQ=DAILY;COUNT=5\r\n"));
    assert!(text.contains("EXDATE;TZID=Europe/Berlin:20261013T090000\r\n"));
    assert!(text.contains("RECURRENCE-ID;TZID=Europe/Berlin:20261014T090000\r\n"));
}

/// Ticket 257: an `EXDATE` read in UTC, in a third zone, as a date or
/// without a zone is written back beside its start in the form RFC 5545
/// asks for: a wall time in the start's zone, in UTC beside a start in UTC,
/// or a date beside an all-day start (ADR 0022).
#[test]
fn excluded_dates_are_written_in_the_form_of_their_start() {
    let calendar = |lines: &str| {
        format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\nBEGIN:VEVENT\r\nUID:a\r\n\
             DTSTAMP:20261005T070000Z\r\n{lines}END:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    };
    let timed = calendar(
        "DTSTART;TZID=Europe/Berlin:20261005T090000\r\nRRULE:FREQ=DAILY;COUNT=6\r\n\
         EXDATE:20261006T070000Z\r\nEXDATE;TZID=America/New_York:20261007T030000\r\n\
         EXDATE;VALUE=DATE:20261008\r\nEXDATE:20261009T090000\r\n",
    );
    let all_day = calendar(
        "DTSTART;VALUE=DATE:20261005\r\nRRULE:FREQ=DAILY;COUNT=4\r\n\
         EXDATE:20261006T120000Z\r\nEXDATE;VALUE=DATE:20261007\r\n",
    );
    let utc = calendar(
        "DTSTART:20261005T070000Z\r\nRRULE:FREQ=DAILY;COUNT=4\r\n\
         EXDATE;TZID=Europe/Berlin:20261006T090000\r\nEXDATE;VALUE=DATE:20261007\r\n",
    );

    let exdates = |text: &str| -> Vec<String> {
        let written = assert_stored_round_trip(text);
        (content_lines(&written).into_iter())
            .filter(|line| line.starts_with("EXDATE"))
            .collect()
    };
    assert_eq!(
        exdates(&timed),
        [
            "EXDATE;TZID=Europe/Berlin:20261006T090000,20261007T090000,20261008T090000,\
             20261009T090000"
        ]
    );
    assert_eq!(exdates(&all_day), ["EXDATE;VALUE=DATE:20261006,20261007"]);
    assert_eq!(exdates(&utc), ["EXDATE:20261006T070000Z,20261007T070000Z"]);
}

#[test]
fn exceptions_without_their_recurring_event_are_written_alone() {
    // Alone, a zoned recurrence ID is held in UTC (ADR 0022).
    let alone = |id, title| {
        let mut fields = exception(id, title);
        fields.recurrence_id = fields.recurrence_id.map(|id| id.conforming_to(None));
        (fields, UnimplementedFields::default())
    };
    let events = [
        alone("2026-10-15T09:00:00", "Later"),
        alone("2026-10-14T09:00:00", "Earlier"),
    ];

    let text = assert_round_trip("a", &events);

    assert!(!text.contains("RRULE"));
    assert_eq!(text.matches("BEGIN:VEVENT").count(), 2);
}

/// Each kind of property value, parameter and component that the reader's
/// tests cover, in an Event of their own.
const KINDS: &[&str] = &[
    "CLASS:PRIVATE\r\nSTATUS:TENTATIVE\r\nGEO:37.386013;-122.082932\r\nPRIORITY:5\r\n\
     URL:https://example.org/a?b=c;d\r\nCREATED:20260101T000000Z\r\n\
     RDATE:20261010T070000Z,20261011T070000Z\r\nEXRULE:FREQ=WEEKLY;COUNT=2\r\n\
     X-MICROSOFT-CDO-BUSYSTATUS:BUSY\r\nCOMMENT:a\\, b\\; c\\nd\r\nCATEGORIES:one,two\r\n\
     ATTACH;ENCODING=BASE64;VALUE=BINARY:SGVsbG8=\r\nX-FLAG;VALUE=BOOLEAN:TRUE\r\n\
     RDATE;VALUE=PERIOD:20261012T070000Z/PT1H\r\n",
    "ATTENDEE;CN=\"Doe, Jane\";MEMBER=\"mailto:a@example.org\",\"mailto:b@example.org\";\
     RSVP=TRUE;X-NUM-GUESTS=0:mailto:jane@example.org\r\n\
     CONTACT;ALTREP=\"cid:part1@example.org\":Jim Dolittle\r\n",
    "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Soon\r\nEND:VALARM\r\n\
     BEGIN:VALARM\r\nACTION:AUDIO\r\nTRIGGER:-PT5M\r\nEND:VALARM\r\n\
     BEGIN:X-OUTER\r\nX-A:1\r\nBEGIN:X-INNER\r\nX-B:2\r\nEND:X-INNER\r\nEND:X-OUTER\r\n\
     BEGIN:VLOCATION\r\nNAME:Room\r\nEND:VLOCATION\r\n",
    "SUMMARY;LANGUAGE=de;X-P=\"1\":Title\r\nLOCATION;LANGUAGE=de:Room\r\n\
     DESCRIPTION;X-P=a:Notes\r\nDTEND;X-P=1:20261005T080000Z\r\n\
     RRULE;X-P=1:FREQ=DAILY;COUNT=3\r\nEXDATE;X-P=1:20261006T070000Z\r\n",
    "DURATION;X-P=1:PT1H30M\r\n",
    "RRULE:FREQ=FORTNIGHTLY\r\nEXDATE;TZID=Europe/Berlin:20261006T090000\r\n",
    "EXDATE:20261006T070000Z\r\n",
    "RRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20261006T070000Z\r\nEXDATE:tomorrow\r\n",
    "SEQUENCE:3\r\n",
    "SUMMARY;X-P=1:\r\nX-EMPTY;X-Q:value\r\n",
    "x-lower;x-p=Mixed:a\\,b,c\r\nX-ALT-DESC;FMTTYPE=text/html:<p>a\\, b</p>\r\n",
];

#[test]
fn every_kind_of_value_parameter_and_component_as_stored_reads_back_exactly() {
    for lines in KINDS {
        let text = vevent(lines);
        let events = events_of(&text);
        assert!(
            !events[0].unimplemented.is_empty() || events[0].title.is_empty(),
            "{lines}"
        );
        assert_stored_round_trip(&text);
    }
}

#[test]
fn a_tree_made_as_given_reads_back_equal() {
    let alarm = component(
        "VALARM",
        vec![
            property("ACTION", Vec::new(), "DISPLAY"),
            property(
                "DESCRIPTION",
                vec![parameter("LANGUAGE", &["de"])],
                "a\\,b,c",
            ),
        ],
        vec![component(
            "X-INNER",
            vec![property("X-B", Vec::new(), "2")],
            Vec::new(),
        )],
    );
    let tree = UnimplementedFields::new(vec![
        whole("ical:X-ESCAPED", Vec::new(), "a\\,b,c\\nd\\\\"),
        whole(
            "ical:ATTENDEE",
            vec![
                parameter("CN", &["Doe, Jane"]),
                parameter("MEMBER", &["mailto:a@example.org", "mailto:b@example.org"]),
                parameter("X-NONE", &[]),
                parameter("X-COLON", &["a:b"]),
            ],
            "mailto:jane@example.org",
        ),
        whole("ical:ATTENDEE", Vec::new(), "mailto:joe@example.org"),
        whole("ical:SEQUENCE", Vec::new(), "4"),
        unimplemented_field(
            "ical:SUMMARY",
            UnimplementedValue::Parameters(vec![parameter("LANGUAGE", &["de"])]),
        ),
        unimplemented_field(
            "ical:DTSTART",
            UnimplementedValue::Parameters(vec![parameter("X-P", &["1"])]),
        ),
        unimplemented_field(
            "ical:UID",
            UnimplementedValue::Parameters(vec![parameter("X-U", &["u"])]),
        ),
        unimplemented_field("ical:VALARM", UnimplementedValue::Component(alarm.clone())),
    ]);
    let text = assert_round_trip("a", &[(fields(), tree)]);

    assert!(text.contains("X-ESCAPED:a\\,b,c\\nd\\\\\r\n"), "{text}");
    assert!(text.contains("SEQUENCE:4\r\n"));
}

#[test]
fn the_server_texts_as_stored_read_back_exactly() {
    for server in SERVER_TEXTS {
        assert_stored_round_trip(server);
    }
}

#[test]
fn a_sequence_is_written_back_unchanged_and_a_new_event_has_none() {
    let text = rewritten(&vevent("SEQUENCE:7\r\n"));
    assert_eq!(text.matches("SEQUENCE").count(), 1);
    assert!(text.contains("SEQUENCE:7\r\n"));

    let new = write("a", &[(fields(), UnimplementedFields::default())]);
    assert!(!new.contains("SEQUENCE"));
}

#[test]
fn the_same_input_gives_the_same_text_in_any_order() {
    for server in SERVER_TEXTS {
        let (uid, pairs) = stored(server);
        let mut reversed = pairs.clone();
        reversed.reverse();
        assert_eq!(write(&uid, &pairs), write(&uid, &pairs));
        assert_eq!(write(&uid, &reversed), write(&uid, &pairs), "{server}");
    }
}

#[test]
fn an_end_read_from_duration_is_a_dtend() {
    for given in [
        "DURATION:PT1H30M\r\n",
        "DURATION;X-P=1:PT1H30M\r\n",
        "DURATION:PT1H30M\r\nDURATION:PT2H\r\n",
    ] {
        let text = rewritten(&vevent(given));
        assert!(text.contains("DTEND:20261005T083000Z\r\n"), "{text}");
        assert!(!text.contains("DURATION"), "{text}");
    }

    let both = rewritten(&vevent("DTEND:20261005T080000Z\r\nDURATION:PT2H\r\n"));
    assert!(both.contains("DTEND:20261005T080000Z\r\n"), "{both}");
    assert!(!both.contains("DURATION"), "{both}");
}

#[test]
fn the_vtimezones_are_those_the_times_need() {
    for server in SERVER_TEXTS {
        let sent = rewritten(server);
        let lines = content_lines(&sent);
        let zones: Vec<&str> = (1..lines.len())
            .filter(|&at| lines[at - 1] == "BEGIN:VTIMEZONE")
            .map(|at| lines[at].as_str())
            .collect();
        let expected: &[&str] = match server {
            // The recurrence ID in New York is read in Berlin (ADR 0022).
            NEXTCLOUD | RADICALE_NEXTCLOUD => &["TZID:Europe/Berlin"],
            ICLOUD => &["TZID:America/New_York"],
            EXCHANGE => &["TZID:Europe/Berlin"],
            _ => &[],
        };
        assert_eq!(zones, expected, "{server}");
    }
}

#[test]
fn a_flight_gets_the_vtimezone_of_each_end_and_a_utc_time_none() {
    let flight = EventFields {
        schedule: EventSchedule::once(EventTimes::Timed {
            start: "2026-10-15T10:00:00".parse().unwrap(),
            start_zone: Tz::Europe__Berlin,
            end: "2026-10-15T13:00:00".parse().unwrap(),
            end_zone: Tz::America__New_York,
        }),
        ..fields()
    };
    let text = assert_round_trip("a", &[(flight, UnimplementedFields::default())]);
    assert!(text.contains("DTSTART;TZID=Europe/Berlin:20261015T100000\r\n"));
    assert!(text.contains("DTEND;TZID=America/New_York:20261015T130000\r\n"));
    assert!(text.contains("BEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\n"));
    assert!(text.contains("BEGIN:VTIMEZONE\r\nTZID:America/New_York\r\n"));

    let utc = rewritten(&vevent("DTEND:20261005T080000Z\r\n"));
    assert!(utc.contains("DTSTART:20261005T070000Z\r\n"));
    assert!(!utc.contains("VTIMEZONE"));
}

#[test]
fn a_tzid_of_the_tree_gets_its_vtimezone() {
    let text = rewritten(&vevent(
        "RRULE:FREQ=FORTNIGHTLY\r\nEXDATE;TZID=W. Europe Standard Time:20261006T090000\r\n",
    ));
    assert!(
        text.contains("BEGIN:VTIMEZONE\r\nTZID:W. Europe Standard Time\r\n"),
        "{text}"
    );
}

#[test]
fn a_tzid_of_the_tree_gets_a_vtimezone_from_its_own_time() {
    let text = rewritten(&vevent(
        "RRULE:FREQ=FORTNIGHTLY\r\nEXDATE;TZID=Europe/Berlin:20100301T090000\r\n",
    ));
    assert!(text.contains("DTSTART:20091231T"), "{text}");
}

/// A text whose tree gives a time in `Custom`, a zone only its `VTIMEZONE`
/// defines.
const CUSTOM_ZONE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n\
     BEGIN:VTIMEZONE\r\nTZID:Unused\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\n\
     TZOFFSETFROM:+0300\r\nTZOFFSETTO:+0300\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
     BEGIN:VTIMEZONE\r\nTZID:Custom\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\n\
     TZOFFSETFROM:+0130\r\nTZOFFSETTO:+0130\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
     BEGIN:VTIMEZONE\r\nTZID:Europe/Berlin\r\nBEGIN:STANDARD\r\n\
     DTSTART:19700101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\n\
     END:VTIMEZONE\r\n\
     BEGIN:VEVENT\r\nUID:a\r\nDTSTAMP:20260101T000000Z\r\nDTSTART:20261005T070000Z\r\n\
     RRULE:FREQ=FORTNIGHTLY\r\nEXDATE;TZID=Custom:20261006T090000\r\n\
     X-AT;TZID=Europe/Berlin:20261007T090000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[test]
fn a_tzid_freecal_doesnt_know_keeps_its_vtimezone() {
    let events = events_of(CUSTOM_ZONE);
    let kept: Vec<_> = events[0]
        .unimplemented
        .fields()
        .iter()
        .filter(|field| field.name == "ical:VTIMEZONE")
        .collect();
    assert_eq!(
        kept.len(),
        1,
        "only Custom: Unused isn't used, Berlin is known"
    );

    let text = assert_stored_round_trip(CUSTOM_ZONE);
    assert_eq!(text.matches("TZID:Custom\r\n").count(), 1, "{text}");
    assert!(
        text.find("TZID:Custom\r\n") < text.find("BEGIN:VEVENT"),
        "at the calendar level: {text}"
    );
    assert!(!text.contains("Unused"), "{text}");
    assert_eq!(text.matches("TZID:Europe/Berlin\r\n").count(), 1, "{text}");
}

#[test]
fn a_vtimezone_gives_the_offset_changes_from_the_year_of_its_first_time() {
    let from = "2026-10-12T09:00:00".parse().unwrap();
    let text = vtimezone_text("Europe/Berlin", Tz::Europe__Berlin, from);
    let lines = content_lines(&text);
    let observance = |kind: &str, dtstart: &str| {
        let at = (1..lines.len())
            .find(|&at| lines[at - 1] == format!("BEGIN:{kind}") && lines[at] == dtstart)
            .unwrap_or_else(|| panic!("{kind} {dtstart} in {text}"));
        lines[at..]
            .iter()
            .take_while(|line| **line != format!("END:{kind}"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let initial = observance("STANDARD", "DTSTART:20251231T010000");
    assert!(initial.contains(&"TZOFFSETTO:+0100".to_owned()));
    let summer = observance("DAYLIGHT", "DTSTART:20260329T020000");
    assert!(summer[1].starts_with("RDATE:20270328T020000,20280326T020000,"));
    assert!(summer.contains(&"TZOFFSETFROM:+0100".to_owned()));
    assert!(summer.contains(&"TZOFFSETTO:+0200".to_owned()));
    assert!(summer.contains(&"TZNAME:CEST".to_owned()));
    let winter = observance("STANDARD", "DTSTART:20261025T030000");
    assert!(winter.contains(&"TZOFFSETFROM:+0200".to_owned()));
    assert!(winter.contains(&"TZOFFSETTO:+0100".to_owned()));

    let tokyo = content_lines(&vtimezone_text("Asia/Tokyo", Tz::Asia__Tokyo, from));
    let standard = tokyo.iter().filter(|line| *line == "BEGIN:STANDARD");
    assert_eq!(standard.count(), 1);
    assert!(tokyo.contains(&"TZOFFSETTO:+0900".to_owned()));
}

#[test]
fn long_lines_are_folded_between_characters_and_end_with_crlf() {
    let long = EventFields {
        title: format!("{}🎂", "x".repeat(73)),
        description: "Grüße aus Köln, ".repeat(20),
        ..fields()
    };
    let tree = UnimplementedFields::new(vec![whole("ical:X-LONG", Vec::new(), &"ä".repeat(60))]);

    let text = assert_round_trip("a", &[(long, tree)]);

    let folded = format!("SUMMARY:{}\r\n {}🎂\r\n", "x".repeat(67), "x".repeat(6));
    assert!(text.contains(&folded), "{text}");
    assert!(!text.replace("\r\n", "").contains('\n'));
}

/// The hostile test Event (spec: "Untrusted content") in every Managed
/// Field, its UID too, and hostile Unimplemented Fields: what is written is
/// well-formed, holds no attendee, and reads back to the text it can hold.
#[test]
fn hostile_managed_and_unimplemented_fields_cant_change_the_structure() {
    let hostile: serde_json::Value =
        serde_json::from_str(include_str!("../../../../fixtures/hostile-event.json")).unwrap();
    let text = |key: &str| hostile[key].as_str().unwrap().to_owned();
    let breakout = "x\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nATTENDEE:mailto:bad@example.com\u{7}";
    let uid = format!("{}\r\nATTENDEE:mailto:uid@example.com", text("title"));
    let fields = EventFields {
        title: text("title"),
        location: text("location"),
        description: text("description"),
        ..fields()
    };
    let tree = UnimplementedFields::new(vec![
        whole(
            "ical:X-A",
            vec![parameter("X-P", &[breakout, "a\"q"])],
            breakout,
        ),
        whole("ical:BEGIN", Vec::new(), "VEVENT"),
        whole("ical:END", Vec::new(), "VEVENT"),
        whole("ical:X-B:ATTENDEE", Vec::new(), "mailto:name@example.com"),
        whole("ical:X-\u{7}C", Vec::new(), "c"),
        whole("ical:DTSTAMP", Vec::new(), "20200101T000000Z"),
        unimplemented_field(
            "ical:SUMMARY",
            UnimplementedValue::Parameters(vec![parameter("X-Q\r\nATTENDEE", &["v"])]),
        ),
        unimplemented_field(
            "ical:VALARM",
            UnimplementedValue::Component(Component {
                name: "VALARM".to_owned(),
                properties: vec![property("ACTION", Vec::new(), breakout)],
                components: vec![component("END:VALARM", Vec::new(), Vec::new())],
            }),
        ),
        unimplemented_field(
            "ical:VCALENDAR",
            UnimplementedValue::Component(Component {
                name: "VCALENDAR".to_owned(),
                properties: vec![property("X-D", Vec::new(), breakout)],
                components: vec![component(
                    "VEVENT",
                    vec![property("UID", Vec::new(), "injected")],
                    Vec::new(),
                )],
            }),
        ),
    ]);

    let written = unchecked_write(&uid, &[(&fields, &tree)]);
    let sent = written.text;

    let left_out: HashSet<LeftOut> = written.left_out.into_iter().collect();
    assert_eq!(
        left_out,
        HashSet::from([
            LeftOut::ControlCharacter,
            LeftOut::Quote,
            LeftOut::NotAName,
            LeftOut::Structure,
            LeftOut::SetByWriter,
            LeftOut::Misplaced,
        ]),
        "every kind is reported"
    );
    assert_well_formed(&sent);
    assert!(!sent.contains("injected"));
    let read = events_of(&sent);
    assert_eq!(read.len(), 1, "{sent}");
    assert!(
        !guests::has_guests(&read[0].unimplemented, &[]),
        "no attendee: {sent}"
    );
    assert_eq!(read[0].uid, uid.replace("\r\n", "\n"));
    assert_eq!(read[0].title, text("title").replace("\r\n", "\n"));
    assert_eq!(read[0].location, text("location"));
    assert_eq!(
        read[0].description,
        text("description").replace("\r\n", "\n")
    );
}

/// A rule goes out as the text stored, the reader's form: here the form
/// it gives a text with a part name in lower case and parts in an order
/// FreeCal doesn't write.
#[test]
fn a_rule_is_written_as_the_text_stored() {
    let (_, events) = stored(&vevent("RRULE:byday=MO,WE;FREQ=WEEKLY;COUNT=4\r\n"));
    let rule = events[0].0.rule().unwrap().text().to_owned();

    let written = write("a", &events);

    assert!(
        written.contains(&format!("\r\nRRULE:{rule}\r\n")),
        "{written}"
    );
}

#[test]
fn an_unimplemented_field_without_the_ical_prefix_isnt_written() {
    let tree = UnimplementedFields::new(vec![
        whole("google:X-COLOR", Vec::new(), "tomato"),
        whole("X-BARE", Vec::new(), "bare"),
        whole("ical:X-KEPT", Vec::new(), "kept"),
    ]);

    let text = write("a", &[(fields(), tree)]);

    assert!(text.contains("X-KEPT:kept\r\n"), "{text}");
    assert!(!text.contains("tomato"), "{text}");
    assert!(!text.contains("bare"), "{text}");
}

#[test]
fn a_vevent_nested_in_a_component_stays_in_the_tree() {
    let text = assert_stored_round_trip(&vevent(
        "BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\n\
         BEGIN:VEVENT\r\nUID:inner\r\nDTSTART:20261005T070000Z\r\nEND:VEVENT\r\nEND:VALARM\r\n",
    ));

    assert_eq!(events_of(&text).len(), 1, "{text}");
    assert!(text.contains("UID:inner\r\n"), "{text}");
}

#[test]
fn what_the_reader_never_puts_where_it_is_is_reported() {
    let tree = UnimplementedFields::new(vec![
        unimplemented_field(
            "ical:RRULE",
            UnimplementedValue::Parameters(vec![parameter("X-P", &["1"])]),
        ),
        unimplemented_field(
            "ical:X-NOT-MANAGED",
            UnimplementedValue::Parameters(vec![parameter("X-P", &["1"])]),
        ),
    ]);
    let events = [(&fields(), &tree)];

    let written = unchecked_write("a", &events);

    assert_eq!(written.left_out, [LeftOut::Misplaced], "{}", written.text);
}

/// The writer asks the reader whether an `EXDATE` or `RRULE` of the tree
/// would read as the Managed Field, as written: the reader trims each
/// value and reads a time in a `TZID` it doesn't know as floating, and the
/// writer leaves out control characters.
#[test]
fn an_unimplemented_field_is_reported_where_the_reader_reads_it_as_managed() {
    let recurring = fields().with_rule("FREQ=DAILY;COUNT=5");
    let exdate = |parameters, value| (&recurring, whole("ical:EXDATE", parameters, value));
    let cases = [
        (
            exdate(Vec::new(), "20261013T090000 , 20261014T090000 "),
            true,
        ),
        (
            exdate(vec![parameter("TZID", &["Custom"])], "20261013T090000"),
            true,
        ),
        (exdate(Vec::new(), "20261013T090000\u{1}"), true),
        (exdate(Vec::new(), "tomorrow"), false),
        (
            (
                &fields(),
                whole("ical:RRULE", Vec::new(), "FREQ=DAILY;COUNT=5\u{1}"),
            ),
            true,
        ),
    ];
    for ((event, field), read_as_managed) in cases {
        let tree = UnimplementedFields::new(vec![field.clone()]);

        let written = unchecked_write("a", &[(event, &tree)]);

        if read_as_managed {
            assert_eq!(written.left_out, [LeftOut::Misplaced], "{field:?}");
        } else {
            assert_eq!(written.left_out, [], "{field:?}");
            let read = events_of(&written.text);
            assert_eq!(read[0].unimplemented.fields(), [field], "{}", written.text);
        }
    }
}

#[test]
fn a_kept_vtimezone_without_a_tzid_is_left_out_though_a_tzid_of_none_is_used() {
    let tree = UnimplementedFields::new(vec![
        whole(
            "ical:X-AT",
            vec![parameter("TZID", &[""])],
            "20261013T090000",
        ),
        unimplemented_field(
            "ical:VTIMEZONE",
            UnimplementedValue::Component(Component {
                name: "VTIMEZONE".to_owned(),
                properties: vec![property("X-LIC-LOCATION", Vec::new(), "Nowhere")],
                components: Vec::new(),
            }),
        ),
    ]);

    let written = unchecked_write("a", &[(&fields(), &tree)]);

    assert_eq!(written.left_out, [LeftOut::Misplaced]);
    assert!(!written.text.contains("Nowhere"), "{}", written.text);
}

/// The reader keeps no calendar level, so a tree that holds one, of any
/// form and on any Event, is none of its making.
#[test]
fn a_calendar_level_in_the_tree_is_left_out_and_reported() {
    let level = UnimplementedValue::Component(Component {
        name: "VCALENDAR".to_owned(),
        properties: vec![
            property("X-WR-CALNAME", Vec::new(), "Work"),
            property("METHOD", Vec::new(), "PUBLISH"),
            property("CALSCALE", Vec::new(), "JULIAN"),
        ],
        components: vec![component("VTODO", Vec::new(), Vec::new())],
    });
    let parameters = UnimplementedValue::Parameters(vec![parameter("X-P", &["1"])]);
    let exception = exception("2026-10-06T07:00:00", "Later");
    let none = UnimplementedFields::default();
    let without = unchecked_write("a", &[(&fields(), &none), (&exception, &none)]);
    for field in [
        unimplemented_field("ical:VCALENDAR", level.clone()),
        unimplemented_field("ical:vcalendar", level),
        unimplemented_field("ical:VCALENDAR", parameters),
        whole("ical:VCALENDAR", Vec::new(), "Work"),
    ] {
        let tree = UnimplementedFields::new(vec![field]);
        for (first, other) in [(&tree, &none), (&none, &tree)] {
            let written = unchecked_write("a", &[(&fields(), first), (&exception, other)]);

            assert_eq!(written.left_out, [LeftOut::Misplaced], "{tree:?}");
            assert_eq!(written.text, without.text);
        }
    }
}

#[test]
fn a_duration_or_the_parameters_of_a_time_in_the_tree_are_set_by_the_writer() {
    let tree = UnimplementedFields::new(vec![
        whole("ical:DURATION", Vec::new(), "PT5H"),
        unimplemented_field(
            "ical:DTSTART",
            UnimplementedValue::Parameters(vec![parameter("TZID", &["Asia/Tokyo"])]),
        ),
    ]);
    let events = [(&fields(), &tree)];

    let written = unchecked_write("a", &events);

    assert_eq!(written.left_out, [LeftOut::SetByWriter]);
    assert!(!written.text.contains("DURATION"), "{}", written.text);
    assert!(!written.text.contains("Tokyo"), "{}", written.text);
}

/// The Local Store is untrusted: a tree may hold what the reader never
/// makes.
#[test]
fn a_second_copy_of_a_once_only_property_in_the_tree_is_left_out() {
    let recurring = fields().with_rule("FREQ=DAILY;COUNT=3");
    let tree = UnimplementedFields::new(vec![whole("ical:RRULE", Vec::new(), "X")]);
    let written = unchecked_write("a", &[(&recurring, &tree)]);
    assert_eq!(written.left_out, [LeftOut::Repeated]);
    assert!(!written.text.contains("RRULE:X"), "{}", written.text);
    let tree = UnimplementedFields::new(vec![
        whole("ical:CLASS", Vec::new(), "PUBLIC"),
        whole("ical:CLASS", Vec::new(), "PRIVATE"),
    ]);
    let written = unchecked_write("a", &[(&fields(), &tree)]);
    assert_eq!(written.left_out, [LeftOut::Repeated]);
    assert!(written.text.contains("CLASS:PUBLIC"), "{}", written.text);
    assert!(!written.text.contains("PRIVATE"), "{}", written.text);
}

/// An Unimplemented Field that holds whole a managed property the reader
/// never keeps whole, whether or not its Managed Field is written: a
/// `SUMMARY` beside an empty title would read as the title.
#[test]
fn an_unimplemented_field_holding_a_managed_property_whole_is_left_out() {
    let untitled = EventFields {
        title: String::new(),
        ..fields()
    };
    let exception = exception("2026-10-13T09:00:00", "Later");
    for (event, name) in [
        (&untitled, "SUMMARY"),
        (&fields(), "LOCATION"),
        (&fields(), "DTEND"),
        (&fields(), "UID"),
        (&exception, "RECURRENCE-ID"),
    ] {
        let tree = UnimplementedFields::new(vec![whole(&format!("ical:{name}"), Vec::new(), "X")]);

        let written = unchecked_write("a", &[(event, &tree)]);

        assert_eq!(written.left_out, [LeftOut::Misplaced], "{name}");
        assert!(!written.text.contains(":X\r\n"), "{}", written.text);
    }
}

/// What a valid Local Store never holds is a bug, which tests and debug
/// builds find on every write; a release build returns it, for the sender
/// to write to the Log (ADR 0021).
#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "the writer left out what the Local Store holds: [Misplaced]")
)]
fn the_read_back_panics_on_anything_left_out() {
    let event = EntryVersionContent {
        fields: fields(),
        unimplemented: UnimplementedFields::new(vec![whole("ical:SUMMARY", Vec::new(), "Hidden")]),
    };

    let written = write_resource("a", &[&event], now()).unwrap();

    assert_eq!(written.left_out, [LeftOut::Misplaced]);
}

#[test]
#[should_panic(expected = "the writer was given two Entry Versions of one Occurrence")]
fn two_entry_versions_of_one_occurrence_are_refused() {
    let later = EntryVersionContent::of_fields(exception("2026-10-13T09:00:00", "Later"));
    let recurring = EntryVersionContent::of_fields(fields().with_rule("FREQ=DAILY;COUNT=5"));

    write_resource("a", &[&recurring, &later, &later], now()).unwrap();
}

/// A `VEVENT` of UID `a` with the content lines `lines`.
fn bare_vevent(lines: &str) -> String {
    format!("BEGIN:VEVENT\r\nUID:a\r\nDTSTAMP:20261001T000000Z\r\n{lines}END:VEVENT\r\n")
}

/// The text of one `VTIMEZONE` as the writer writes it.
fn vtimezone_text(tzid: &str, zone: Tz, from: NaiveDateTime) -> String {
    let mut out = Lines::default();
    vtimezone(tzid, zone, from, &mut out);
    out.text
}

/// The Events of `text`, of one UID, read in Berlin, so pinned to it where
/// they float, and written: the text, which the writer's read-back checks.
fn pinned_in_berlin(text: &str) -> String {
    let berlin = PinningZones::to("Europe/Berlin".parse().unwrap());
    let read = read_events("test.ics", text.as_bytes(), &berlin).unwrap();
    let events: Vec<_> = (read.events.iter().chain(&read.exceptions))
        .map(|event| (EventFields::from(event), event.unimplemented.clone()))
        .collect();
    write("a", &events)
}

/// The content lines of the times of `text`, without its `VTIMEZONE`s.
fn time_lines(text: &str) -> Vec<String> {
    let times = ["DTSTART", "DTEND", "RRULE", "EXDATE", "RDATE", "RECURRENCE"];
    (content_lines(text).into_iter())
        .skip_while(|line| line != "BEGIN:VEVENT")
        .filter(|line| times.iter().any(|name| line.starts_with(name)))
        .collect()
}

/// ADR 0007, rule 4: with nothing that needs a `VTIMEZONE`.
#[test]
fn a_pinned_event_is_written_floating_as_received() {
    let text = pinned_in_berlin(&format!(
        "BEGIN:VCALENDAR\r\n{}{}END:VCALENDAR\r\n",
        bare_vevent(
            "DTSTART:20261012T090000\r\nDTEND:20261012T100000\r\n\
             RRULE:FREQ=WEEKLY;UNTIL=20261221T090000\r\n\
             EXDATE:20261019T090000,20261102T090000\r\nRDATE:20261014T090000\r\n"
        ),
        bare_vevent(
            "RECURRENCE-ID:20261026T090000\r\nDTSTART:20261027T090000\r\n\
             DTEND:20261027T100000\r\n"
        ),
    ));
    assert_eq!(
        time_lines(&text),
        [
            "DTSTART:20261012T090000",
            "DTEND:20261012T100000",
            "RRULE:FREQ=WEEKLY;UNTIL=20261221T090000",
            "EXDATE:20261019T090000,20261102T090000",
            "RDATE:20261014T090000",
            "RECURRENCE-ID:20261026T090000",
            "DTSTART:20261027T090000",
            "DTEND:20261027T100000",
        ]
    );
    assert!(!text.contains("VTIMEZONE"), "{text}");
}

/// An Exception with a zone beside a pinned Recurring Event floats only in
/// its recurrence ID, and a pinned one beside a Recurring Event with a zone
/// in all but it.
#[test]
fn a_pinned_event_floats_beside_one_that_has_a_zone() {
    let uid = |recurring: &str, exception: &str| {
        let text = pinned_in_berlin(&format!(
            "BEGIN:VCALENDAR\r\n{}{}END:VCALENDAR\r\n",
            bare_vevent(&format!("{recurring}RRULE:FREQ=DAILY;COUNT=9\r\n")),
            bare_vevent(exception),
        ));
        let times = time_lines(&text).into_iter();
        times
            .filter(|line| !line.starts_with("RRULE"))
            .collect::<Vec<_>>()
    };
    let berlin = "DTSTART;TZID=Europe/Berlin:20261012T090000";
    assert_eq!(
        uid(
            "DTSTART:20261012T090000\r\n",
            "RECURRENCE-ID:20261013T090000\r\nDTSTART;TZID=Europe/Paris:20261013T110000\r\n",
        ),
        [
            "DTSTART:20261012T090000",
            "DTEND:20261012T090000",
            "RECURRENCE-ID:20261013T090000",
            "DTSTART;TZID=Europe/Paris:20261013T110000",
            "DTEND;TZID=Europe/Paris:20261013T110000",
        ]
    );
    assert_eq!(
        uid(
            &format!("{berlin}\r\n"),
            "RECURRENCE-ID;TZID=Europe/Berlin:20261013T090000\r\nDTSTART:20261013T110000\r\n",
        ),
        [
            berlin,
            "DTEND;TZID=Europe/Berlin:20261012T090000",
            "RECURRENCE-ID;TZID=Europe/Berlin:20261013T090000",
            "DTSTART:20261013T110000",
            "DTEND:20261013T110000",
        ]
    );
}

/// With one end floating, an Event is pinned to the zone of the other
/// (ADR 0007, rule 3), which a floating time of the UID wouldn't read in.
#[test]
fn an_event_pinned_to_another_zone_than_the_uids_is_written_in_its_zone() {
    let text = pinned_in_berlin(&format!(
        "BEGIN:VCALENDAR\r\n{}{}END:VCALENDAR\r\n",
        bare_vevent("DTSTART:20261012T090000\r\nRRULE:FREQ=DAILY;COUNT=9\r\n"),
        bare_vevent(
            "RECURRENCE-ID:20261013T090000\r\nDTSTART:20261013T110000\r\n\
             DTEND;TZID=Asia/Tokyo:20261013T120000\r\n"
        ),
    ));
    let lines = time_lines(&text);
    assert!(
        lines.contains(&"DTSTART;TZID=Asia/Tokyo:20261013T110000".to_owned()),
        "{lines:?}"
    );
}

/// The single Events of a UID that the enumeration places Unimplemented
/// Fields on, in the writer's order. In UTC, so that a case writes no
/// `VTIMEZONE` but the one its Unimplemented Field asks for.
fn shapes() -> Vec<(&'static str, Vec<EventFields>)> {
    let utc = |fields: EventFields| EventFields {
        schedule: EventSchedule::once(match *fields.times() {
            EventTimes::Timed { start, end, .. } => EventTimes::Timed {
                start,
                start_zone: Tz::UTC,
                end,
                end_zone: Tz::UTC,
            },
            all_day => all_day,
        }),
        recurrence_id: fields.recurrence_id.map(|id| {
            let Time::Wall(wall, _) = id.original().clone() else {
                unreachable!("the Exceptions are timed")
            };
            RecurrenceId::of_original(Time::Wall(wall, Some(Tz::UTC)), None)
        }),
        ..fields
    };
    let fields = || utc(fields());
    let exception = |id, title| utc(exception(id, title));
    let recurring = fields().with_rule("FREQ=DAILY;COUNT=5");
    vec![
        ("a single Event", vec![fields()]),
        (
            "a Recurring Event and an Exception",
            vec![recurring, exception("2026-10-13T09:00:00", "Later")],
        ),
        (
            "Exceptions only",
            vec![
                exception("2026-10-13T09:00:00", "Earlier"),
                exception("2026-10-14T09:00:00", "Later"),
            ],
        ),
    ]
}

/// Every Unimplemented Field of the enumeration: each kind of one under each
/// name, with each kind of content. Its `TZID` names a zone FreeCal doesn't
/// know, as a known one's `VTIMEZONE` (to 2099) would make the run slow; the
/// `VTIMEZONE` tests above cover known zones.
fn enumerated_unimplemented_fields() -> Vec<UnimplementedField> {
    let names = [
        "ical:UID",
        "ical:SUMMARY",
        "ical:DTSTART",
        "ical:DTEND",
        "ical:RRULE",
        "ical:RECURRENCE-ID",
        "ical:EXDATE",
        "ical:DURATION",
        "ical:DTSTAMP",
        "ical:VCALENDAR",
        "ical:VTIMEZONE",
        "ical:VEVENT",
        "ical:BEGIN",
        "ical:X-UNKNOWN",
        "ical:X-B:AD",
        "google:X-G",
    ];
    let contents: [(Vec<Parameter>, &str); 5] = [
        (vec![parameter("X-P", &["1"])], "v"),
        (vec![parameter("X-P", &["1"])], "v\u{7}"),
        (vec![parameter("X-P", &["a\"b"])], "v"),
        (vec![parameter("TZID", &["Custom/Zone"])], "20261012T090000"),
        (Vec::new(), "FREQ=DAILY;COUNT=2"),
    ];
    let mut enumerated = Vec::new();
    for name in names {
        for (parameters, value) in &contents {
            enumerated.push(whole(name, parameters.clone(), value));
            if !parameters.is_empty() {
                enumerated.push(unimplemented_field(
                    name,
                    UnimplementedValue::Parameters(parameters.clone()),
                ));
            }
            enumerated.push(unimplemented_field(
                name,
                UnimplementedValue::Component(Component {
                    name: name.split_once(':').unwrap().1.to_owned(),
                    properties: vec![
                        property("TZID", Vec::new(), "Custom/Zone"),
                        property("X-A", parameters.clone(), value),
                    ],
                    components: Vec::new(),
                }),
            ));
        }
    }
    enumerated
}

/// Each of [`enumerated_unimplemented_fields`] on each Event of each of
/// [`shapes`], and on all of them: what the writer doesn't report reads back
/// exactly, in the tree and the Managed Fields alike, as its read-back
/// checks ([`read_back`]). An Unimplemented Field without the `ical:` prefix
/// isn't written, and isn't a loss.
#[test]
fn whatever_doesnt_read_back_is_reported() {
    for (_, events) in shapes() {
        let placements = (0..events.len()).map(|i| vec![i]);
        let placements = placements.chain([(0..events.len()).collect()]);
        for on in placements {
            for placed in enumerated_unimplemented_fields() {
                let trees: Vec<UnimplementedFields> = (0..events.len())
                    .map(|i| match on.contains(&i) {
                        true => UnimplementedFields::new(vec![placed.clone()]),
                        false => UnimplementedFields::default(),
                    })
                    .collect();
                let contents = contents(events.iter().zip(&trees));
                let contents = in_writer_order(&contents.iter().collect::<Vec<_>>());
                let written =
                    write_without_read_back("a", &contents, now(), Vtimezones::All).unwrap();
                if written.left_out.is_empty() {
                    read_back("a", &contents, &written);
                }
            }
        }
    }
}
