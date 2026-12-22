use std::collections::BTreeMap;

use chrono_tz::Tz;

use super::*;
use crate::event::EventTimes;
use crate::ical::read::Time;
use crate::unimplemented::tests::{parameter, property};
use crate::unimplemented::{Component, UnimplementedField, UnimplementedValue};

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

fn content(fields: EventFields) -> EntryVersionContent {
    EntryVersionContent {
        fields,
        unimplemented: UnimplementedFields::default(),
    }
}

fn with(mut content: EntryVersionContent, field: UnimplementedField) -> EntryVersionContent {
    content.unimplemented.push(field);
    content
}

fn event() -> EntryVersionContent {
    content(fields())
}

fn titled(title: &str) -> EntryVersionContent {
    content(EventFields {
        title: title.to_owned(),
        ..fields()
    })
}

fn located(location: &str) -> EntryVersionContent {
    content(EventFields {
        location: location.to_owned(),
        ..fields()
    })
}

fn starting(start: &str) -> EntryVersionContent {
    let mut fields = fields();
    let times = fields.times();
    let times = times.with_walls(start.parse().unwrap(), times.last_end());
    fields.set_times(times).unwrap();
    content(fields)
}

fn alarm(trigger: &str) -> UnimplementedField {
    UnimplementedField {
        name: "ical:VALARM".to_owned(),
        value: UnimplementedValue::Component(Component {
            name: "VALARM".to_owned(),
            properties: vec![
                property("ACTION", Vec::new(), "DISPLAY"),
                property("TRIGGER", Vec::new(), trigger),
            ],
            components: Vec::<Component>::new(),
        }),
    }
}

fn title_parameter(value: &str) -> UnimplementedField {
    UnimplementedField {
        name: "ical:SUMMARY".to_owned(),
        value: UnimplementedValue::Parameters(vec![parameter("X-VOICE", &[value])]),
    }
}

fn versions(contents: impl IntoIterator<Item = EntryVersionContent>) -> UidVersions {
    UidVersions::new(contents).expect("one version per Occurrence")
}

/// The comparison of one single Event; `None` is no version on that side.
fn single(
    base: Option<EntryVersionContent>,
    ours: Option<EntryVersionContent>,
    theirs: Option<EntryVersionContent>,
    on_conflict: OnConflict,
) -> UidOutcome {
    compare_event(
        &versions(base),
        &versions(ours),
        &versions(theirs),
        on_conflict,
    )
}

/// The outcome of the single Event; panics on a Conflict.
fn decided(outcome: UidOutcome) -> OccurrenceOutcome {
    let UidOutcome::Decided(mut decided) = outcome else {
        panic!("a Conflict");
    };
    assert_eq!(decided.len(), 1);
    decided.remove(&None).expect("the Event")
}

fn combination(outcome: UidOutcome) -> EntryVersionContent {
    match decided(outcome) {
        OccurrenceOutcome::Combined(combined) => *combined,
        other => panic!("not combined: {other:?}"),
    }
}

fn is_conflict(outcome: &UidOutcome) -> bool {
    matches!(outcome, UidOutcome::Conflict)
}

const REPORT: OnConflict = OnConflict::Report;

#[test]
fn an_event_neither_side_changed_is_unchanged() {
    let outcome = single(Some(event()), Some(event()), Some(event()), REPORT);
    assert!(matches!(decided(outcome), OccurrenceOutcome::Unchanged));
}

#[test]
fn an_edit_on_one_side_only_takes_that_side() {
    let ours = single(
        Some(event()),
        Some(titled("Pilates")),
        Some(event()),
        REPORT,
    );
    assert!(matches!(decided(ours), OccurrenceOutcome::Ours));
    let theirs = single(
        Some(event()),
        Some(event()),
        Some(titled("Pilates")),
        REPORT,
    );
    assert!(matches!(decided(theirs), OccurrenceOutcome::Theirs));
}

#[test]
fn a_creation_on_one_side_only_takes_that_side() {
    let ours = single(None, Some(event()), None, REPORT);
    assert!(matches!(decided(ours), OccurrenceOutcome::Ours));
    let theirs = single(None, None, Some(event()), REPORT);
    assert!(matches!(decided(theirs), OccurrenceOutcome::Theirs));
}

#[test]
fn a_deletion_on_one_side_only_takes_that_side() {
    let ours = single(Some(event()), None, Some(event()), REPORT);
    assert!(matches!(decided(ours), OccurrenceOutcome::Ours));
    let theirs = single(Some(event()), Some(event()), None, REPORT);
    assert!(matches!(decided(theirs), OccurrenceOutcome::Theirs));
}

#[test]
fn both_sides_to_the_same_result_agree() {
    let edited = single(
        Some(event()),
        Some(titled("Pilates")),
        Some(titled("Pilates")),
        REPORT,
    );
    assert!(matches!(decided(edited), OccurrenceOutcome::Agreed));
    let deleted = single(Some(event()), None, None, REPORT);
    assert!(matches!(decided(deleted), OccurrenceOutcome::Agreed));
    let created = single(None, Some(event()), Some(event()), REPORT);
    assert!(matches!(decided(created), OccurrenceOutcome::Agreed));
}

#[test]
fn a_deletion_against_any_change_is_a_conflict() {
    let alarm_added = with(event(), alarm("-PT5M"));
    assert!(is_conflict(&single(
        Some(event()),
        None,
        Some(alarm_added.clone()),
        REPORT
    )));
    assert!(is_conflict(&single(
        Some(event()),
        Some(alarm_added),
        None,
        REPORT
    )));
}

#[test]
fn two_different_creations_are_a_conflict() {
    let outcome = single(None, Some(titled("Pilates")), Some(located("Hall")), REPORT);
    assert!(is_conflict(&outcome));
}

#[test]
fn unimplemented_fields_changed_on_one_side_take_that_side() {
    let outcome = single(
        Some(event()),
        Some(event()),
        Some(with(event(), alarm("-PT5M"))),
        REPORT,
    );
    assert!(matches!(decided(outcome), OccurrenceOutcome::Theirs));
}

#[test]
fn unimplemented_fields_changed_differently_on_both_sides_are_a_conflict() {
    let outcome = single(
        Some(event()),
        Some(with(event(), alarm("-PT5M"))),
        Some(with(event(), alarm("-PT1H"))),
        REPORT,
    );
    assert!(is_conflict(&outcome));
}

#[test]
fn the_title_against_the_location_is_combined() {
    let combined = combination(single(
        Some(event()),
        Some(titled("Pilates")),
        Some(located("Hall")),
        REPORT,
    ));
    assert_eq!(combined.fields.title, "Pilates");
    assert_eq!(combined.fields.location, "Hall");
    assert_eq!(combined.fields.description, "Bring a mat");
}

#[test]
fn the_times_against_the_unimplemented_fields_are_combined() {
    let combined = combination(single(
        Some(event()),
        Some(starting("2026-10-12T08:00:00")),
        Some(with(event(), alarm("-PT5M"))),
        REPORT,
    ));
    let expected = with(starting("2026-10-12T08:00:00"), alarm("-PT5M"));
    assert_eq!(combined.canonical(), expected.canonical());
}

#[test]
fn the_times_against_the_title_are_a_conflict() {
    for (ours, theirs) in [
        (starting("2026-10-12T08:00:00"), titled("Pilates")),
        (titled("Pilates"), starting("2026-10-12T08:00:00")),
    ] {
        assert!(is_conflict(&single(
            Some(event()),
            Some(ours),
            Some(theirs),
            REPORT
        )));
    }
}

#[test]
fn the_same_group_changed_differently_on_both_sides_is_a_conflict() {
    let outcome = single(
        Some(event()),
        Some(titled("Pilates")),
        Some(titled("Tai chi")),
        REPORT,
    );
    assert!(is_conflict(&outcome));
}

#[test]
fn a_winning_side_takes_a_group_both_changed() {
    let title_on_both = |win| {
        single(
            Some(event()),
            Some(titled("Pilates")),
            Some(titled("Tai chi")),
            OnConflict::Win(win),
        )
    };
    assert!(matches!(
        decided(title_on_both(Side::Ours)),
        OccurrenceOutcome::Ours
    ));
    assert!(matches!(
        decided(title_on_both(Side::Theirs)),
        OccurrenceOutcome::Theirs
    ));
}

#[test]
fn a_winning_side_keeps_the_other_sides_change_to_another_group() {
    let retitled_and_moved = content(EventFields {
        location: "Hall".to_owned(),
        ..titled("Tai chi").fields
    });
    let combined = combination(single(
        Some(event()),
        Some(titled("Pilates")),
        Some(with(retitled_and_moved, alarm("-PT5M"))),
        OnConflict::Win(Side::Ours),
    ));
    let expected = with(
        content(EventFields {
            location: "Hall".to_owned(),
            ..titled("Pilates").fields
        }),
        alarm("-PT5M"),
    );
    assert_eq!(combined.canonical(), expected.canonical());
}

#[test]
fn a_winning_sides_times_stand_with_the_other_sides_location() {
    for (ours, theirs, win) in [
        (starting("2026-10-12T08:00:00"), located("Hall"), Side::Ours),
        (
            located("Hall"),
            starting("2026-10-12T08:00:00"),
            Side::Theirs,
        ),
        (located("Hall"), starting("2026-10-12T08:00:00"), Side::Ours),
    ] {
        let combined = combination(single(
            Some(event()),
            Some(ours),
            Some(theirs),
            OnConflict::Win(win),
        ));
        let expected = content(EventFields {
            location: "Hall".to_owned(),
            ..starting("2026-10-12T08:00:00").fields
        });
        assert_eq!(combined.canonical(), expected.canonical());
    }
}

#[test]
fn a_winning_side_stands_whole_where_a_side_deleted_the_occurrence() {
    let deleted_against =
        |ours, theirs, win| decided(single(Some(event()), ours, theirs, OnConflict::Win(win)));
    assert!(matches!(
        deleted_against(None, Some(titled("Tai chi")), Side::Theirs),
        OccurrenceOutcome::Theirs
    ));
    assert!(matches!(
        deleted_against(None, Some(titled("Tai chi")), Side::Ours),
        OccurrenceOutcome::Ours
    ));
    assert!(matches!(
        deleted_against(Some(titled("Tai chi")), None, Side::Ours),
        OccurrenceOutcome::Ours
    ));
    let created = single(
        None,
        Some(titled("Pilates")),
        Some(located("Hall")),
        OnConflict::Win(Side::Theirs),
    );
    assert!(matches!(decided(created), OccurrenceOutcome::Theirs));
}

#[test]
fn a_winning_side_leaves_a_combination_combined() {
    let combined = combination(single(
        Some(event()),
        Some(titled("Pilates")),
        Some(located("Hall")),
        OnConflict::Win(Side::Theirs),
    ));
    assert_eq!(combined.fields.title, "Pilates");
}

// Recurring Events.

fn recurring() -> EntryVersionContent {
    content(fields().with_rule("FREQ=DAILY"))
}

fn excluding(exdate: &str) -> EntryVersionContent {
    content(recurring().fields.with_excluded(exdate))
}

/// An Exception of [`recurring`] for the Occurrence at `wall`, in Berlin.
fn exception(wall: &str, title: &str) -> EntryVersionContent {
    let original = Time::Wall(wall.parse().unwrap(), Some(Tz::Europe__Berlin));
    let start = recurring().fields.schedule;
    content(EventFields {
        title: title.to_owned(),
        recurrence_id: Some(RecurrenceId::of_original(original, Some(&start))),
        ..fields()
    })
}

const TUESDAY: &str = "2026-10-13T09:00:00";
const WEDNESDAY: &str = "2026-10-14T09:00:00";

fn key(wall: &str) -> Option<RecurrenceId> {
    exception(wall, "").fields.recurrence_id
}

fn series(exceptions: &[(&str, &str)]) -> UidVersions {
    let exceptions = exceptions
        .iter()
        .map(|(wall, title)| exception(wall, title));
    versions([recurring()].into_iter().chain(exceptions))
}

fn decided_all(outcome: UidOutcome) -> BTreeMap<Option<RecurrenceId>, OccurrenceOutcome> {
    match outcome {
        UidOutcome::Decided(decided) => decided,
        UidOutcome::Conflict => panic!("a Conflict"),
    }
}

#[test]
fn changes_to_different_exceptions_are_both_kept() {
    let base = series(&[(TUESDAY, "Yoga"), (WEDNESDAY, "Yoga")]);
    let ours = series(&[(TUESDAY, "Pilates"), (WEDNESDAY, "Yoga")]);
    let theirs = series(&[(TUESDAY, "Yoga"), (WEDNESDAY, "Tai chi")]);
    let decided = decided_all(compare_event(&base, &ours, &theirs, REPORT));
    assert!(matches!(decided[&None], OccurrenceOutcome::Unchanged));
    assert!(matches!(decided[&key(TUESDAY)], OccurrenceOutcome::Ours));
    assert!(matches!(
        decided[&key(WEDNESDAY)],
        OccurrenceOutcome::Theirs
    ));
}

#[test]
fn a_recurring_event_changed_on_one_side_alone_is_followed_for_every_occurrence() {
    // A change to the whole series that also took its Exception back.
    let base = series(&[(TUESDAY, "Pilates")]);
    let ours = versions([content(EventFields {
        title: "Tai chi".to_owned(),
        ..recurring().fields
    })]);
    let decided = decided_all(compare_event(&base, &ours, &base, REPORT));
    assert!(matches!(decided[&None], OccurrenceOutcome::Ours));
    assert!(matches!(decided[&key(TUESDAY)], OccurrenceOutcome::Ours));
}

#[test]
fn the_recurring_event_against_one_occurrence_is_a_conflict_of_the_uid() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let whole = versions([
        content(EventFields {
            location: "Hall".to_owned(),
            ..recurring().fields
        }),
        exception(TUESDAY, "Yoga"),
    ]);
    let one = series(&[(TUESDAY, "Pilates")]);
    assert!(is_conflict(&compare_event(&base, &whole, &one, REPORT)));
    assert!(is_conflict(&compare_event(&base, &one, &whole, REPORT)));
}

#[test]
fn the_recurring_event_against_a_new_exception_is_a_conflict_of_the_uid() {
    let base = versions([recurring()]);
    let whole = versions([titled("Tai chi")]);
    let one = series(&[(TUESDAY, "Pilates")]);
    assert!(is_conflict(&compare_event(&base, &whole, &one, REPORT)));
}

#[test]
fn a_winner_decides_the_recurring_event_against_one_occurrence_per_occurrence() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let whole = versions([excluding(WEDNESDAY), exception(TUESDAY, "Yoga")]);
    let one = series(&[(TUESDAY, "Pilates")]);
    for win in [Side::Ours, Side::Theirs] {
        let decided = decided_all(compare_event(&base, &whole, &one, OnConflict::Win(win)));
        assert_eq!(decided.len(), 2);
        assert!(matches!(decided[&None], OccurrenceOutcome::Ours));
        assert!(matches!(decided[&key(TUESDAY)], OccurrenceOutcome::Theirs));
    }
}

#[test]
fn a_winning_recurring_event_combines_an_occurrence_both_changed_by_group() {
    // A change to the whole series that wrote over its Exception's title,
    // against a later change of that Exception's title and location.
    let base = series(&[(TUESDAY, "Yoga")]);
    let whole = versions([excluding(WEDNESDAY), exception(TUESDAY, "Tai chi")]);
    let one = versions([
        recurring(),
        content(EventFields {
            location: "Hall".to_owned(),
            ..exception(TUESDAY, "Pilates").fields
        }),
    ]);
    let mut decided = decided_all(compare_event(
        &base,
        &whole,
        &one,
        OnConflict::Win(Side::Ours),
    ));
    assert!(matches!(
        decided.remove(&None),
        Some(OccurrenceOutcome::Ours)
    ));
    let Some(OccurrenceOutcome::Combined(tuesday)) = decided.remove(&key(TUESDAY)) else {
        panic!("Tuesday not combined");
    };
    assert_eq!(
        (
            tuesday.fields.title.as_str(),
            tuesday.fields.location.as_str()
        ),
        ("Tai chi", "Hall")
    );
}

#[test]
fn a_winner_decides_one_exception_and_leaves_another_combined() {
    let base = series(&[(TUESDAY, "Yoga"), (WEDNESDAY, "Yoga")]);
    let ours = versions([
        recurring(),
        exception(TUESDAY, "Pilates"),
        content(EventFields {
            location: "Hall".to_owned(),
            ..exception(WEDNESDAY, "Yoga").fields
        }),
    ]);
    let theirs = series(&[(TUESDAY, "Tai chi"), (WEDNESDAY, "Run")]);
    let mut decided = decided_all(compare_event(
        &base,
        &ours,
        &theirs,
        OnConflict::Win(Side::Ours),
    ));
    assert!(matches!(
        decided.remove(&key(TUESDAY)),
        Some(OccurrenceOutcome::Ours)
    ));
    let Some(OccurrenceOutcome::Combined(wednesday)) = decided.remove(&key(WEDNESDAY)) else {
        panic!("Wednesday not combined");
    };
    assert_eq!(
        (
            wednesday.fields.title.as_str(),
            wednesday.fields.location.as_str()
        ),
        ("Run", "Hall")
    );
    assert!(matches!(
        decided.remove(&None),
        Some(OccurrenceOutcome::Unchanged)
    ));
}

#[test]
fn the_same_change_to_the_recurring_event_on_both_sides_leaves_exceptions_free() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let renamed = || {
        content(EventFields {
            location: "Hall".to_owned(),
            ..recurring().fields
        })
    };
    let ours = versions([renamed(), exception(TUESDAY, "Pilates")]);
    let theirs = versions([renamed(), exception(TUESDAY, "Yoga")]);
    let decided = decided_all(compare_event(&base, &ours, &theirs, REPORT));
    assert!(matches!(decided[&None], OccurrenceOutcome::Agreed));
    assert!(matches!(decided[&key(TUESDAY)], OccurrenceOutcome::Ours));
}

#[test]
fn an_exception_removed_on_one_side_and_edited_on_the_other_is_a_conflict() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let removed = series(&[]);
    let edited = series(&[(TUESDAY, "Pilates")]);
    assert!(is_conflict(&compare_event(
        &base, &removed, &edited, REPORT
    )));
}

#[test]
fn an_excluded_date_against_an_exception_is_a_conflict() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let excluded = versions([excluding(WEDNESDAY), exception(TUESDAY, "Yoga")]);
    let edited = series(&[(TUESDAY, "Pilates")]);
    assert!(is_conflict(&compare_event(
        &base, &excluded, &edited, REPORT
    )));
}

#[test]
fn an_exceptions_title_against_an_alarm_on_it_is_combined() {
    let base = series(&[(TUESDAY, "Yoga")]);
    let ours = series(&[(TUESDAY, "Pilates")]);
    let theirs = versions([
        recurring(),
        with(exception(TUESDAY, "Yoga"), alarm("-PT5M")),
    ]);
    let mut decided = decided_all(compare_event(&base, &ours, &theirs, REPORT));
    let OccurrenceOutcome::Combined(combined) = decided.remove(&key(TUESDAY)).unwrap() else {
        panic!("not combined");
    };
    let expected = with(exception(TUESDAY, "Pilates"), alarm("-PT5M"));
    assert_eq!(combined.canonical(), expected.canonical());
}

// Unimplemented Fields go with their Managed Field.

#[test]
fn a_parameter_of_the_title_stays_with_its_title() {
    let base = with(event(), title_parameter("calm"));
    let ours = with(titled("Pilates"), title_parameter("loud"));
    let combined = combination(single(
        Some(base.clone()),
        Some(ours),
        Some(with(located("Hall"), title_parameter("calm"))),
        REPORT,
    ));
    let expected = with(
        content(EventFields {
            title: "Pilates".to_owned(),
            location: "Hall".to_owned(),
            ..fields()
        }),
        title_parameter("loud"),
    );
    assert_eq!(combined.canonical(), expected.canonical());
    // A parameter changed alone is a change to the title.
    let parameter_alone = single(
        Some(base.clone()),
        Some(with(event(), title_parameter("loud"))),
        Some(titled("Tai chi")),
        REPORT,
    );
    assert!(is_conflict(&parameter_alone));
}

#[test]
fn a_rule_freecal_cant_expand_against_the_times_is_a_conflict() {
    let rule = |value: &str| UnimplementedField {
        name: "ical:RRULE".to_owned(),
        value: UnimplementedValue::Property {
            parameters: Vec::new(),
            value: value.to_owned(),
        },
    };
    let base = with(event(), rule("FREQ=DAILY;BYEASTER=1"));
    let outcome = single(
        Some(base),
        Some(with(event(), rule("FREQ=DAILY;BYEASTER=2"))),
        Some(with(
            starting("2026-10-12T08:00:00"),
            rule("FREQ=DAILY;BYEASTER=1"),
        )),
        REPORT,
    );
    assert!(is_conflict(&outcome));
}

#[test]
fn every_managed_property_has_its_group() {
    let groups = [
        ("ical:DTSTART", FieldGroup::Times),
        ("ical:DTEND", FieldGroup::Times),
        ("ical:DURATION", FieldGroup::Times),
        ("ical:RRULE", FieldGroup::Times),
        ("ical:EXDATE", FieldGroup::Times),
        ("ical:RECURRENCE-ID", FieldGroup::Times),
        ("ical:VTIMEZONE", FieldGroup::Times),
        ("ical:SUMMARY", FieldGroup::Title),
        ("ical:LOCATION", FieldGroup::Location),
        ("ical:DESCRIPTION", FieldGroup::Description),
        // The description as HTML, which Outlook and Thunderbird show in
        // its place.
        ("ical:X-ALT-DESC", FieldGroup::Description),
        // Identity and what the writer makes fresh have no field.
        ("ical:UID", FieldGroup::Unimplemented),
        ("ical:SEQUENCE", FieldGroup::Unimplemented),
        // What FreeCal doesn't manage.
        ("ical:VALARM", FieldGroup::Unimplemented),
        ("ical:X-MOZ-GENERATION", FieldGroup::Unimplemented),
        ("ical:VCALENDAR", FieldGroup::Unimplemented),
        ("caldav:SUMMARY", FieldGroup::Unimplemented),
    ];
    for (name, group) in groups {
        assert_eq!(unimplemented_field_group(name), group, "{name}");
    }
}

#[test]
fn an_unimplemented_fields_group_ignores_the_case_of_its_name() {
    // The canonical form compares names in upper case; a stored tree is
    // read back as it is.
    assert_eq!(unimplemented_field_group("ical:summary"), FieldGroup::Title);
    assert_eq!(
        unimplemented_field_group("ical:x-alt-desc"),
        FieldGroup::Description
    );
}

fn html_description(html: &str) -> UnimplementedField {
    UnimplementedField {
        name: "ical:X-ALT-DESC".to_owned(),
        value: UnimplementedValue::Property {
            parameters: vec![parameter("FMTTYPE", &["text/html"])],
            value: html.to_owned(),
        },
    }
}

#[test]
fn the_html_description_goes_with_the_description() {
    let base = with(event(), html_description("<p>Bring a mat</p>"));
    // One side edits the description, which drops its HTML; the other
    // adds an alarm.
    let ours = content(EventFields {
        description: "Bring a towel".to_owned(),
        ..fields()
    });
    let theirs = with(base.clone(), alarm("-PT5M"));
    let combined = combination(single(Some(base), Some(ours), Some(theirs), REPORT));
    assert_eq!(combined.fields.description, "Bring a towel");
    assert_eq!(combined.unimplemented.fields(), &[alarm("-PT5M")]);
}

#[test]
fn two_versions_for_one_occurrence_are_refused() {
    let twice = [
        recurring(),
        exception(TUESDAY, "a"),
        exception(TUESDAY, "b"),
    ];
    assert!(matches!(UidVersions::new(twice), Err(2)));
}

#[test]
fn the_canonical_form_ignores_the_order_of_unimplemented_fields() {
    let one = with(with(event(), alarm("-PT5M")), title_parameter("calm"));
    let other = with(with(event(), title_parameter("calm")), alarm("-PT5M"));
    assert_eq!(one.canonical(), other.canonical());
}

#[test]
fn excluded_dates_compare_as_a_set() {
    let one = excluding("2026-10-13T09:00:00,2026-10-14T09:00:00");
    let other = excluding(" 2026-10-14T09:00:00,2026-10-13T09:00:00,2026-10-14T09:00:00,");
    assert_eq!(one.canonical(), other.canonical());
    assert_ne!(
        one.canonical(),
        excluding("2026-10-13T09:00:00").canonical()
    );
}
