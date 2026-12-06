use std::collections::HashSet;

use chrono::{DateTime, Utc};
use chrono_tz::Tz;

use super::*;
use crate::event::{EventId, EventSchedule, EventTimes, RecurrenceId, Source};
use crate::history;
use crate::history::SnapshotOrigin;
use crate::ical::server_texts::*;
use crate::import::{self, ExistingEvents, ImportFile};
use crate::store::{Store, Uid, UidEvent};
use crate::{CalendarId, guests};

/// Event Rows given as they are, as the Sender loads them from the Local
/// Store.
struct Rows(Vec<UidEvent>);

impl Source for Rows {
    fn events_with_uid(&self, _: Uid) -> crate::Result<Vec<UidEvent>> {
        Ok(self.0.clone())
    }
}

/// The Event Rows that reading `text` gives, as an import or an Incoming
/// Sync stores them.
fn rows_of(text: &str) -> Vec<UidEvent> {
    let directory = tempfile::TempDir::new().unwrap();
    let store = Store::open(&directory.path().join("freecal.sqlite3")).unwrap();
    let calendar_id = store.list_calendars().unwrap()[0].id;
    let file = ImportFile::new("server.ics", text.as_bytes().to_vec());
    let preview = import::preview(
        &file,
        calendar_id,
        &HashSet::new(),
        &PinningZones::to(Tz::UTC),
    )
    .unwrap();
    history::write_snapshot(&store, SnapshotOrigin::Import, 0, |snapshot_writer| {
        import::run(snapshot_writer, &preview, ExistingEvents::Update)
    })
    .unwrap();
    let uid = preview.events[0].uid.clone();
    store.events_with_uid(Uid::In(calendar_id, &uid)).unwrap()
}

fn loaded(rows: Vec<UidEvent>) -> Loaded {
    let uid = rows[0].uid.clone();
    Loaded::of_uid(&Rows(rows), CalendarId(1), &uid).unwrap()
}

fn now() -> DateTime<Utc> {
    "2026-11-08T12:00:00Z".parse().unwrap()
}

fn send(rows: Vec<UidEvent>, server: Option<&str>) -> String {
    resource_to_send(&loaded(rows), server, now())
        .unwrap()
        .unwrap()
}

/// The Event Row that isn't an Exception.
fn event(rows: &mut [UidEvent]) -> &mut UidEvent {
    rows.iter_mut()
        .find(|row| row.fields.recurrence_id.is_none())
        .unwrap()
}

/// The content lines of `text`, unfolded.
fn content_lines(text: &str) -> Vec<String> {
    icalendar::parser::unfold(text)
        .split("\r\n")
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// That `text` reads back through the import's reader to `rows`: each
/// Event pairs with an Event Row by Occurrence, every Event Row with one,
/// and FreeCal reads the Event Row's fields from it.
fn assert_reads_back(text: &str, rows: Vec<UidEvent>) {
    let loaded = loaded(rows);
    let read = read_events("sent.ics", text.as_bytes(), &PinningZones::to(Tz::UTC)).unwrap();
    let events: Vec<ImportedEvent> = read.events.into_iter().chain(read.exceptions).collect();
    let pairing = loaded.pair_with_server(&events).unwrap();
    assert!(pairing.left.is_empty(), "every Event Row is sent");
    for (event, row) in events.iter().zip(&pairing.paired) {
        let row = row.expect("every Event sent is an Event Row's");
        assert_eq!(event.uid, loaded.uid());
        let read = EventFields::from(event);
        for group in Group::ALL {
            assert!(!group.differs(row, &read), "{group:?} of {text}");
        }
    }
}

/// That `text` is iCalendar FreeCal writes: CRLF line ends, lines of at
/// most 75 octets with no control characters, and components that nest.
fn assert_well_formed(text: &str) {
    assert!(text.ends_with("\r\n"));
    for line in text.strip_suffix("\r\n").unwrap().split("\r\n") {
        assert!(line.len() <= 75, "{line:?}");
        assert!(
            !line.chars().any(|c| c.is_ascii_control() && c != '\t'),
            "{line:?}"
        );
    }
    assert!(components(text).is_some());
}

/// `text` with each line `(old, new)` of `changes`, which it holds once,
/// changed.
fn changed(text: &str, changes: &[(&str, &str)]) -> String {
    let mut text = text.to_owned();
    for (old, new) in changes {
        assert_eq!(text.matches(old).count(), 1, "{old}");
        text = text.replace(old, new);
    }
    text
}

const STAMP: &str = "DTSTAMP:20261108T120000Z\r\n";
const MODIFIED: &str = "LAST-MODIFIED:20261108T120000Z\r\n";

/// The changes a revision made `now()` makes to the revision properties of
/// the `VEVENT` of `server` that isn't an Exception: `DTSTAMP` and
/// `LAST-MODIFIED` are `now()`, written where they were or added, and
/// `SEQUENCE` one higher.
fn revision_of(server: &str) -> Vec<(&'static str, &'static str)> {
    match server {
        NEXTCLOUD | RADICALE_NEXTCLOUD => vec![
            ("DTSTAMP:20261001T080512Z\r\n", STAMP),
            ("LAST-MODIFIED:20261001T080512Z\r\n", MODIFIED),
            ("SEQUENCE:2\r\n", "SEQUENCE:3\r\n"),
        ],
        GOOGLE | RADICALE_GOOGLE => vec![
            ("DTSTAMP:20261008T101010Z\r\n", STAMP),
            ("LAST-MODIFIED:20261008T101010Z\r\n", MODIFIED),
            ("SEQUENCE:0\r\n", "SEQUENCE:1\r\n"),
        ],
        ICLOUD => vec![
            ("DTSTAMP:20261009T120000Z\r\n", STAMP),
            ("LAST-MODIFIED:20261009T120000Z\r\n", MODIFIED),
            ("SEQUENCE:1\r\n", "SEQUENCE:2\r\n"),
        ],
        EXCHANGE => vec![
            ("DTSTAMP:20261009T090000Z\r\n", STAMP),
            ("\r\nSEQUENCE:0\r\n", "\r\nSEQUENCE:1\r\n"),
            (
                "COUNTER:FALSE\r\nEND:VEVENT",
                "COUNTER:FALSE\r\nLAST-MODIFIED:20261108T120000Z\r\nEND:VEVENT",
            ),
        ],
        EVOLUTION => vec![
            ("DTSTAMP:20261001T101010Z\r\n", STAMP),
            ("SEQUENCE:1\r\n", "SEQUENCE:2\r\n"),
            (
                "1234.ics\r\nEND:VEVENT",
                "1234.ics\r\nLAST-MODIFIED:20261108T120000Z\r\nEND:VEVENT",
            ),
        ],
        _ => unreachable!(),
    }
}

#[test]
fn no_event_rows_is_nothing_to_send() {
    let loaded = Loaded::of_uid(&Rows(Vec::new()), CalendarId(1), "gone").unwrap();
    assert_eq!(
        resource_to_send(&loaded, Some(GOOGLE), now()).unwrap(),
        None
    );
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn event_rows_as_the_server_object_holds_them_send_it_byte_for_byte() {
    for server in SERVER_TEXTS {
        assert_eq!(send(rows_of(server), Some(server)), server);
    }
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn an_edited_title_changes_only_its_line_and_the_revision() {
    let edits = [
        (NEXTCLOUD, "SUMMARY:Standup\r\n"),
        (GOOGLE, "SUMMARY:Planning\r\n"),
        (ICLOUD, "SUMMARY:Lunch\r\n"),
        (EXCHANGE, "SUMMARY;LANGUAGE=de-DE:Projekttreffen\r\n"),
        (EVOLUTION, "SUMMARY:Birthday\r\n"),
        (RADICALE_NEXTCLOUD, "SUMMARY:Standup\r\n"),
        (RADICALE_GOOGLE, "SUMMARY:Planning\r\n"),
    ];
    for (server, line) in edits {
        let mut rows = rows_of(server);
        event(&mut rows).fields.title = "Retro; with Bob, at 10".to_owned();

        let sent = send(rows, Some(server));

        let mut changes = revision_of(server);
        changes.push((line, "SUMMARY:Retro\\; with Bob\\, at 10\r\n"));
        assert_eq!(sent, changed(server, &changes));
    }
}

#[test]
fn edited_times_replace_dtstart_dtend_and_add_the_vtimezone_they_need() {
    let mut rows = rows_of(EXCHANGE);
    let fields = &mut event(&mut rows).fields;
    let times = fields
        .times()
        .moved_to("2026-10-15T16:00:00", "2026-10-15T17:00:00");
    fields.set_times(times).unwrap();

    let sent = send(rows.clone(), Some(EXCHANGE));

    let lines = content_lines(&sent);
    let vtimezones: Vec<usize> = (0..lines.len())
        .filter(|&at| lines[at] == "BEGIN:VTIMEZONE")
        .collect();
    assert_eq!(vtimezones.len(), 2, "Exchange's is kept, Berlin's added");
    assert_eq!(lines[vtimezones[1] + 1], "TZID:Europe/Berlin");
    let vevent = lines
        .iter()
        .position(|line| line == "BEGIN:VEVENT")
        .unwrap();
    assert!(vtimezones[1] < vevent);
    assert!(lines.contains(&"DTSTART;TZID=Europe/Berlin:20261015T160000".to_owned()));
    assert!(lines.contains(&"DTEND;TZID=Europe/Berlin:20261015T170000".to_owned()));
    assert!(!sent.contains("TZID=W. Europe Standard Time:"));
    assert!(sent.contains("X-MICROSOFT-CDO-BUSYSTATUS:BUSY\r\n"));
    assert!(sent.contains("SUMMARY;LANGUAGE=de-DE:Projekttreffen\r\n"));
    assert_reads_back(&sent, rows);
}

#[test]
fn a_utc_time_is_written_in_utc_without_a_vtimezone() {
    let mut rows = rows_of(GOOGLE);
    let fields = &mut event(&mut rows).fields;
    let times = fields
        .times()
        .moved_to("2026-10-13T15:00:00", "2026-10-13T16:00:00");
    fields.set_times(times).unwrap();

    let sent = send(rows.clone(), Some(GOOGLE));

    let mut changes = revision_of(GOOGLE);
    changes.push(("DTSTART:20261013T130000Z", "DTSTART:20261013T150000Z"));
    changes.push(("DTEND:20261013T140000Z", "DTEND:20261013T160000Z"));
    assert_eq!(sent, changed(GOOGLE, &changes));
    assert_reads_back(&sent, rows);
}

#[test]
fn a_duration_gives_way_to_an_end_and_new_groups_come_before_alarms() {
    let server = ICLOUD
        .replace(
            "DTEND;TZID=America/New_York:20261014T120000\r\n",
            "DURATION:PT1H\r\n",
        )
        .replace("SUMMARY:Lunch\r\n", "");
    let mut rows = rows_of(&server);
    let fields = &mut event(&mut rows).fields;
    let times = fields.times();
    let times = times.with_walls(times.first_start(), "2026-10-14T12:30:00".parse().unwrap());
    fields.set_times(times).unwrap();
    event(&mut rows).fields.title = "Lunch".to_owned();

    let sent = send(rows.clone(), Some(&server));

    let lines = content_lines(&sent);
    assert!(!sent.contains("DURATION"));
    let at = |text: &str| lines.iter().position(|line| line == text).unwrap();
    assert!(at("DTSTART;TZID=America/New_York:20261014T110000") < at("SUMMARY:Lunch"));
    assert!(at("SUMMARY:Lunch") < at("BEGIN:VALARM"));
    assert_eq!(
        lines
            .iter()
            .filter(|line| *line == "BEGIN:VTIMEZONE")
            .count(),
        1,
        "the server's America/New_York is used"
    );
    assert_reads_back(&sent, rows);
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn an_edited_exception_changes_only_its_vevent_matched_by_occurrence() {
    let mut rows = rows_of(NEXTCLOUD);
    let exception = rows
        .iter_mut()
        .find(|row| row.fields.recurrence_id.is_some())
        .unwrap();
    // The same Occurrence, in another form than the server's (ADR 0022).
    exception.fields.recurrence_id = Some(RecurrenceId::read("2026-10-19T09:00:00").unwrap());
    exception.fields.title = "Standup (later)".to_owned();

    let sent = send(rows.clone(), Some(NEXTCLOUD));

    let changes = [
        ("SUMMARY:Standup (moved)\r\n", "SUMMARY:Standup (later)\r\n"),
        ("DTSTAMP:20261002T090000Z\r\n", STAMP),
        (
            "link\r\nEND:VEVENT",
            "link\r\nSEQUENCE:1\r\nLAST-MODIFIED:20261108T120000Z\r\nEND:VEVENT",
        ),
    ];
    assert_eq!(sent, changed(NEXTCLOUD, &changes));
    assert_reads_back(&sent, rows);
}

/// Moving a Recurring Event's time moves its Exceptions' recurrence IDs
/// by as much, until ticket 259 (ADR 0022 keeps their original start): each still pairs with its `VEVENT`, which keeps
/// what FreeCal doesn't show and gets the new recurrence ID.
#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn an_exception_whose_recurring_event_moved_keeps_its_vevent() {
    let mut rows = rows_of(NEXTCLOUD);
    let recurring = event(&mut rows);
    let moved = (recurring.fields.times()).moved_to("2026-10-12T10:00:00", "2026-10-12T10:30:00");
    recurring.fields.set_times(moved).unwrap();
    recurring.fields = recurring
        .fields
        .clone()
        .with_excluded("2026-10-14T10:00:00");
    let exception = rows
        .iter_mut()
        .find(|row| row.fields.recurrence_id.is_some())
        .unwrap();
    exception.fields.recurrence_id = Some(RecurrenceId::read("2026-10-19T10:00:00").unwrap());

    let sent = send(rows.clone(), Some(NEXTCLOUD));

    assert_eq!(sent.matches("BEGIN:VEVENT").count(), 2);
    assert!(
        sent.contains("X-NEXTCLOUD-BC-FIELD-TYPE:link\r\n"),
        "{sent}"
    );
    assert!(
        sent.contains("RECURRENCE-ID;TZID=Europe/Berlin:20261019T100000\r\n"),
        "{sent}"
    );
    assert!(!sent.contains("America/New_York:20261019T030000"), "{sent}");
    assert_reads_back(&sent, rows);
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn an_exception_the_event_rows_add_gets_a_vevent_after_the_last() {
    let mut rows = rows_of(NEXTCLOUD);
    let recurring = event(&mut rows).clone();
    let mut fields = recurring.fields.clone();
    fields.recurrence_id = Some(RecurrenceId::read("2026-10-21T09:00:00").unwrap());
    let times = (fields.times()).moved_to("2026-10-21T11:00:00", "2026-10-21T11:30:00");
    fields.schedule = EventSchedule::once(times);
    fields.title = "Standup, Wednesday".to_owned();
    rows.push(UidEvent {
        id: EventId(99),
        fields,
        ..recurring
    });

    let sent = send(rows.clone(), Some(NEXTCLOUD));

    let added = "BEGIN:VEVENT\r\n\
        UID:5f1c2a9e-5d1b-4bd6-a1b2-nextcloud\r\n\
        DTSTAMP:20261108T120000Z\r\n\
        LAST-MODIFIED:20261108T120000Z\r\n\
        RECURRENCE-ID;TZID=Europe/Berlin:20261021T090000\r\n\
        DTSTART;TZID=Europe/Berlin:20261021T110000\r\n\
        DTEND;TZID=Europe/Berlin:20261021T113000\r\n\
        SUMMARY:Standup\\, Wednesday\r\n\
        LOCATION:Room 4\r\n\
        DESCRIPTION:Daily sync\\, short.\r\n\
        END:VEVENT\r\n";
    let expected = NEXTCLOUD.replace("END:VCALENDAR\r\n", &format!("{added}END:VCALENDAR\r\n"));
    assert_eq!(sent, expected);
    assert_reads_back(&sent, rows);
}

#[test]
fn an_exception_the_event_rows_no_longer_hold_loses_its_vevent() {
    let mut rows = rows_of(NEXTCLOUD);
    rows.retain(|row| row.fields.recurrence_id.is_none());

    let sent = send(rows.clone(), Some(NEXTCLOUD));

    let second = NEXTCLOUD.rfind("BEGIN:VEVENT").unwrap();
    let end = NEXTCLOUD.rfind("END:VCALENDAR").unwrap();
    let expected = format!("{}{}", &NEXTCLOUD[..second], &NEXTCLOUD[end..]);
    assert_eq!(sent, expected);
    assert_reads_back(&sent, rows);
}

#[test]
fn an_edited_description_goes_without_its_html() {
    let server = EVOLUTION.replace(
        "SUMMARY:Birthday\r\n",
        "SUMMARY:Birthday\r\nDESCRIPTION:Cake\r\nX-ALT-DESC;FMTTYPE=text/html:<b>Cake</b>\r\n",
    );
    let mut rows = rows_of(&server);
    event(&mut rows).fields.description = "Pie".to_owned();

    let sent = send(rows.clone(), Some(&server));

    let mut changes = revision_of(EVOLUTION);
    changes.push((
        "SUMMARY:Birthday\r\n",
        "SUMMARY:Birthday\r\nDESCRIPTION:Pie\r\n",
    ));
    assert_eq!(sent, changed(EVOLUTION, &changes));
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn a_cancelled_occurrence_rewrites_the_excluded_dates() {
    let mut rows = rows_of(NEXTCLOUD);
    let recurring = event(&mut rows);
    recurring.fields =
        (recurring.fields.clone()).with_excluded("2026-10-14T09:00:00,2026-10-26T09:00:00");

    let sent = send(rows.clone(), Some(NEXTCLOUD));

    let mut changes = revision_of(NEXTCLOUD);
    changes.push((
        "EXDATE;TZID=Europe/Berlin:20261014T090000\r\n",
        "EXDATE;TZID=Europe/Berlin:20261014T090000,20261026T090000\r\n",
    ));
    assert_eq!(sent, changed(NEXTCLOUD, &changes));
    assert_reads_back(&sent, rows);
}

#[test]
#[ignore = "until ticket 187: the patcher keeps recurrence IDs as obtained, which ADR 0022 ends; 187 deletes it"]
fn a_create_writes_a_vcalendar_with_the_vtimezones_it_needs() {
    for server in SERVER_TEXTS {
        let rows = rows_of(server);

        let sent = send(rows.clone(), None);

        assert_well_formed(&sent);
        let lines = content_lines(&sent);
        assert_eq!(
            lines[..3],
            [
                "BEGIN:VCALENDAR",
                "VERSION:2.0",
                "PRODID:-//FreeCal//FreeCal//EN"
            ]
        );
        let zones: Vec<&str> = (1..lines.len())
            .filter(|&at| lines[at - 1] == "BEGIN:VTIMEZONE")
            .map(|at| lines[at].as_str())
            .collect();
        let expected: &[&str] = match server {
            NEXTCLOUD | RADICALE_NEXTCLOUD => &["TZID:Europe/Berlin", "TZID:America/New_York"],
            ICLOUD => &["TZID:America/New_York"],
            EXCHANGE => &["TZID:Europe/Berlin"],
            _ => &[],
        };
        assert_eq!(zones, expected, "{server}");
        assert_reads_back(&sent, rows);
    }
}

#[test]
fn a_flight_gets_the_vtimezone_of_each_end() {
    let mut rows = rows_of(EXCHANGE);
    let flight = EventTimes::Timed {
        start: "2026-10-15T10:00:00".parse().unwrap(),
        start_zone: chrono_tz::Tz::Europe__Berlin,
        end: "2026-10-15T13:00:00".parse().unwrap(),
        end_zone: chrono_tz::Tz::America__New_York,
    };
    event(&mut rows).fields.set_times(flight).unwrap();

    let sent = send(rows.clone(), None);

    assert!(sent.contains("DTSTART;TZID=Europe/Berlin:20261015T100000\r\n"));
    assert!(sent.contains("DTEND;TZID=America/New_York:20261015T130000\r\n"));
    assert!(sent.contains("TZID:Europe/Berlin\r\n"));
    assert!(sent.contains("TZID:America/New_York\r\n"));
    assert_reads_back(&sent, rows);
}

#[test]
fn long_lines_are_folded_between_characters() {
    let mut rows = rows_of(EVOLUTION);
    event(&mut rows).fields.description = "Grüße aus Köln, ".repeat(20);
    event(&mut rows).fields.title = format!("{}🎂", "x".repeat(73));

    let sent = send(rows.clone(), Some(EVOLUTION));

    assert_well_formed(&sent);
    let folded = format!("SUMMARY:{}\r\n {}🎂\r\n", "x".repeat(67), "x".repeat(6));
    assert!(sent.contains(&folded), "{sent}");
    assert_reads_back(&sent, rows);
}

#[test]
fn line_ends_become_crlf_and_the_rest_is_kept() {
    let server = EVOLUTION.replace("\r\n", "\n");
    assert_eq!(send(rows_of(&server), Some(&server)), EVOLUTION);
}

#[test]
fn a_server_object_freecal_can_t_read_is_an_error() {
    let rows = || loaded(rows_of(EVOLUTION));
    for server in [
        "not iCalendar",
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VCALENDAR\r\n",
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        "BEGIN:VCALENDAR\r\nUID:a\r\n\r\n continued\r\nEND:VCALENDAR\r\n",
        "BEGIN:VTODO\r\nEND:VTODO\r\n",
        "BEGIN:VCALENDAR\r\nX-A:a\rATTENDEE:mailto:bob@example.com\r\nEND:VCALENDAR\r\n",
        "BEGIN:VCALENDAR\r\nX-A:a\u{7}\r\nEND:VCALENDAR\r\n",
    ] {
        let sent = resource_to_send(&rows(), Some(server), now());
        assert!(
            matches!(sent, Err(CoreError::UnreadableServerObject)),
            "{server}: {sent:?}"
        );
    }
}

/// A rule the server holds goes back as the text stored, not in FreeCal's
/// own form.
#[test]
fn a_rule_is_sent_as_the_text_stored() {
    let mut rows = rows_of(EVOLUTION);
    let recurring = event(&mut rows);
    recurring.fields = recurring
        .fields
        .clone()
        .with_rule("byday=MO,WE;FREQ=WEEKLY");
    recurring.fields.title = "Renamed".to_owned();
    let sent = resource_to_send(&loaded(rows), Some(EVOLUTION), now())
        .unwrap()
        .unwrap();
    assert!(
        sent.contains("\r\nRRULE:byday=MO,WE;FREQ=WEEKLY\r\n"),
        "{sent}"
    );
}

/// The hostile test Event (spec: "Untrusted content") in every field an
/// Event Row holds, its UID too: what is sent is valid iCalendar, holds no
/// attendee, and reads back to the text it can hold.
#[test]
fn hostile_event_rows_send_valid_icalendar() {
    let hostile: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../fixtures/hostile-event.json")).unwrap();
    let text = |key: &str| hostile[key].as_str().unwrap().to_owned();
    for server in [Some(EVOLUTION), Some(NEXTCLOUD), None] {
        let mut rows = rows_of(server.unwrap_or(EVOLUTION));
        let uid = format!("{}\r\nATTENDEE:mailto:uid@example.com", text("title"));
        for row in &mut rows {
            row.uid = uid.clone();
            row.fields.title = text("title");
            row.fields.location = text("location");
            row.fields.description = text("description");
        }
        // An excluded date of its start's kind (ticket 257).
        let recurring = event(&mut rows);
        let excluded = match recurring.fields.times().is_all_day() {
            true => "2026-10-14",
            false => "2026-10-14T10:00:00",
        };
        recurring.fields = recurring.fields.clone().with_excluded(excluded);

        let sent = send(rows.clone(), server);

        assert_well_formed(&sent);
        assert_eq!(guests::attendees(&sent), Some(Vec::new()), "{sent}");
        assert!(sent.contains("EXDATE"), "{sent}");
        let read = read_events("sent.ics", sent.as_bytes(), &PinningZones::to(Tz::UTC)).unwrap();
        for event in read.events.iter().chain(&read.exceptions) {
            // An update keeps the Server Object's UID line.
            if server.is_none() {
                assert_eq!(event.uid, uid.replace("\r\n", "\n"));
            }
            assert_eq!(event.title, text("title").replace("\r\n", "\n"));
            assert_eq!(event.location, text("location"));
            assert_eq!(event.description, text("description").replace("\r\n", "\n"));
        }
    }
}
