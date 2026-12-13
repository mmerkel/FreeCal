//! A benchmark of the grid's read (ticket 274): how long the window's read
//! of a week of Occurrences (`Core::occurrences`) takes on a large Calendar
//! whose Events have a history, as a Local Store in use for months has.
//! Run only when asked, in a release build:
//!
//! `cargo test -p freecal-core --release -- --ignored grid_read`
//!
//! It imports a generated file through the core, as a user would, so the
//! same program runs on every schema; its numbers go into ticket 223.

mod support;

use std::io::Write;
use std::time::{Duration, Instant};

use chrono::{Days, NaiveDate};
use freecal_core::{CalendarId, Core, ExistingEvents, Occurrence};
use support::{Harness, calendar, date, draft, ics, import, redo};

/// Single Events, Recurring Events, and how many of those get Exceptions.
const SINGLE_EVENTS: usize = 18_000;
const RECURRING_EVENTS: usize = 2_000;
/// Every third Recurring Event that repeats daily or weekly gets this many
/// Exceptions.
const EXCEPTIONS_EACH: usize = 3;
/// The first day of the data's 5 years; the Harness's today, 3 October
/// 2026, is 3 years in.
const FIRST_DAY: &str = "2023-09-04";
const DAYS: u64 = 1_827;
/// The file is imported again this many times, each time with other
/// titles, so that every Event gets as many Event Versions more.
const IMPORTS_AGAIN: usize = 7;
/// The Events edited one by one, and how often each: those of the history
/// with many more Event Versions than the rest.
const MUCH_EDITED_EVENTS: usize = 200;
const EDITS_EACH: usize = 20;
/// How often each read is timed; its median is printed.
const RUNS: usize = 21;

#[test]
#[ignore = "benchmark: run when asked, in a release build, for ticket 223"]
fn grid_read() {
    let harness = Harness::new();
    let core = harness.open_without_starting_calendars();
    let home = calendar(&core, "Home").id;

    let started = Instant::now();
    let imported = import(&core, home, calendar_file(0), ExistingEvents::Update);
    let import_time = started.elapsed();
    assert_eq!(
        imported.imported,
        SINGLE_EVENTS + RECURRING_EVENTS,
        "every UID imported"
    );

    let started = Instant::now();
    make_history(&core, home);
    let history_time = started.elapsed();
    let versions: Vec<i64> = harness.read_local_store("SELECT COUNT(*) FROM event_version");
    let events = SINGLE_EVENTS + RECURRING_EVENTS + exceptions();

    let this_week = (date("2026-09-28"), date("2026-10-05"));
    let three_years_back = (date("2023-09-25"), date("2023-10-02"));
    let today = median(RUNS, || time(|| read(&core, this_week)));
    let back = median(RUNS, || time(|| read(&core, three_years_back)));
    let in_this_week = read(&core, this_week);
    let after_edit = median(RUNS, || {
        edit_one_of(&core, &in_this_week, home);
        time(|| read(&core, this_week))
    });

    // Straight to stdout, which the test harness doesn't capture, so that
    // the numbers show without `--nocapture`.
    writeln!(
        std::io::stdout(),
        "grid_read: {events} Events, {} Event Versions ({:.1} each)\n\
         import: {import_time:.2?}\n\
         history: {history_time:.2?}\n\
         read of the week around today ({} Occurrences): {today:.2?}\n\
         read of a week 3 years back ({} Occurrences): {back:.2?}\n\
         read of the week around today after an edit in it: {after_edit:.2?}\n\
         (each read the median of {RUNS} runs)",
        versions[0],
        versions[0] as f64 / events as f64,
        in_this_week.len(),
        read(&core, three_years_back).len(),
    )
    .expect("print the numbers");
}

/// Gives the Events about ten Event Versions each: the file imported again
/// with other titles, the last import taken back with Ctrl+Z and redone,
/// then some Events edited many times more.
fn make_history(core: &Core, calendar_id: CalendarId) {
    for round in 1..=IMPORTS_AGAIN {
        import(
            core,
            calendar_id,
            calendar_file(round),
            ExistingEvents::Update,
        );
    }
    support::ctrl_z(core);
    redo(core);

    let first = date(FIRST_DAY);
    let mut much_edited = Vec::new();
    let mut day = 0;
    while much_edited.len() < MUCH_EDITED_EVENTS {
        let from = first + Days::new(day);
        much_edited.extend(
            read(core, (from, from + Days::new(1)))
                .into_iter()
                .filter(|occurrence| occurrence.recurrence_id.is_none()),
        );
        day += DAYS / MUCH_EDITED_EVENTS as u64;
    }
    for occurrence in much_edited.iter().take(MUCH_EDITED_EVENTS) {
        for n in 0..EDITS_EACH {
            edit(core, occurrence, calendar_id, n);
        }
    }
}

/// Edits the title of an Event of `occurrences` that isn't a Recurring
/// Event's, the next one each call.
fn edit_one_of(core: &Core, occurrences: &[Occurrence], calendar_id: CalendarId) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let singles: Vec<&Occurrence> = occurrences
        .iter()
        .filter(|occurrence| occurrence.recurrence_id.is_none())
        .collect();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    edit(
        core,
        singles[next % singles.len()],
        calendar_id,
        1_000 + next,
    );
}

/// Gives the Event of `occurrence`, one that isn't a Recurring Event's, the
/// title "Edited `n`", its times as they are.
fn edit(core: &Core, occurrence: &Occurrence, calendar_id: CalendarId, n: usize) {
    core.edit_event(
        &occurrence.combined_event_key,
        draft(calendar_id, &format!("Edited {n}"), occurrence.shown_times),
    )
    .expect("edit an Event");
}

fn read(core: &Core, (from, to): (NaiveDate, NaiveDate)) -> Vec<Occurrence> {
    core.occurrences(from, to).expect("read Occurrences")
}

/// How long `run` takes, without dropping what it returns.
fn time<T>(run: impl FnOnce() -> T) -> Duration {
    let started = Instant::now();
    let _returned = run();
    started.elapsed()
}

fn median(runs: usize, mut run: impl FnMut() -> Duration) -> Duration {
    let mut times: Vec<Duration> = (0..runs).map(|_| run()).collect();
    times.sort();
    times[runs / 2]
}

fn exceptions() -> usize {
    (0..RECURRING_EVENTS)
        .filter(|&i| has_exceptions(&recurring(i)))
        .count()
        * EXCEPTIONS_EACH
}

// The generated file.

/// The file of every Event, its titles those of import `round`.
fn calendar_file(round: usize) -> Vec<u8> {
    let mut body = String::new();
    for i in 0..SINGLE_EVENTS {
        body.push_str(&single(i, round));
    }
    for i in 0..RECURRING_EVENTS {
        body.push_str(&recurring_with_exceptions(&recurring(i), round));
    }
    ics(&body)
}

/// A random number generator that gives the same numbers on every run.
struct Numbers(u64);

impl Numbers {
    fn of(seed: usize) -> Self {
        Self((seed as u64).wrapping_mul(6_364_136_223_846_793_005) ^ 0x9e37_79b9_7f4a_7c15)
    }

    /// A number below `bound`.
    fn below(&mut self, bound: u64) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) % bound
    }
}

fn day(numbers: &mut Numbers) -> NaiveDate {
    date(FIRST_DAY) + Days::new(numbers.below(DAYS))
}

fn compact(day: NaiveDate) -> String {
    day.format("%Y%m%d").to_string()
}

/// A single Event: four in five timed, half in UTC and half in Berlin's
/// time, the rest all-day over one to three days.
fn single(i: usize, round: usize) -> String {
    let mut numbers = Numbers::of(i);
    let start = day(&mut numbers);
    let (dtstart, dtend) = match numbers.below(10) {
        0..=3 => {
            let hour = 7 + numbers.below(12);
            let minutes = 30 * (1 + numbers.below(6));
            (
                format!("DTSTART:{}T{hour:02}0000Z", compact(start)),
                format!(
                    "DTEND:{}T{:02}{:02}00Z",
                    compact(start),
                    hour + minutes / 60,
                    minutes % 60
                ),
            )
        }
        4..=7 => {
            let hour = 7 + numbers.below(12);
            (
                format!(
                    "DTSTART;TZID=Europe/Berlin:{}T{hour:02}0000",
                    compact(start)
                ),
                format!(
                    "DTEND;TZID=Europe/Berlin:{}T{:02}3000",
                    compact(start),
                    hour + 1
                ),
            )
        }
        _ => (
            format!("DTSTART;VALUE=DATE:{}", compact(start)),
            format!(
                "DTEND;VALUE=DATE:{}",
                compact(start + Days::new(1 + numbers.below(3)))
            ),
        ),
    };
    format!(
        "BEGIN:VEVENT\nUID:single-{i}\nSUMMARY:Event {i} round {round}\n{dtstart}\n{dtend}\nEND:VEVENT\n"
    )
}

/// A Recurring Event, in Berlin's time: one in five daily, three weekly,
/// one monthly; one in ten without an end, but no daily one, half the
/// others ending after a count and half on a date.
struct Recurring {
    i: usize,
    start: NaiveDate,
    hour: u64,
    /// The days between Occurrences, for a daily or weekly one; none for a
    /// monthly one.
    step: Option<u64>,
    rule: String,
}

fn recurring(i: usize) -> Recurring {
    let mut numbers = Numbers::of(1_000_000 + i);
    let start = day(&mut numbers);
    let hour = 7 + numbers.below(12);
    let (frequency, step) = match numbers.below(5) {
        0 => ("DAILY", Some(1)),
        1..=3 => ("WEEKLY", Some(7)),
        _ => ("MONTHLY", None),
    };
    let end = match numbers.below(10) {
        0 if frequency != "DAILY" => String::new(),
        0..=4 => format!(";COUNT={}", 10 + numbers.below(40)),
        _ => format!(
            ";UNTIL={}T235959Z",
            compact(start + Days::new(30 + numbers.below(700)))
        ),
    };
    Recurring {
        i,
        start,
        hour,
        step,
        rule: format!("FREQ={frequency}{end}"),
    }
}

/// Every third daily or weekly Recurring Event has Exceptions, for its
/// second to fourth Occurrences.
fn has_exceptions(recurring: &Recurring) -> bool {
    recurring.step.is_some() && recurring.i.is_multiple_of(3)
}

fn recurring_with_exceptions(recurring: &Recurring, round: usize) -> String {
    let Recurring { i, start, hour, .. } = *recurring;
    let mut text = format!(
        "BEGIN:VEVENT\nUID:recurring-{i}\nSUMMARY:Recurring {i} round {round}\n\
         DTSTART;TZID=Europe/Berlin:{}T{hour:02}0000\n\
         DTEND;TZID=Europe/Berlin:{}T{:02}0000\nRRULE:{}\nEND:VEVENT\n",
        compact(start),
        compact(start),
        hour + 1,
        recurring.rule,
    );
    if let (true, Some(step)) = (has_exceptions(recurring), recurring.step) {
        for n in 1..=EXCEPTIONS_EACH as u64 {
            let day = compact(start + Days::new(step * n));
            text.push_str(&format!(
                "BEGIN:VEVENT\nUID:recurring-{i}\nRECURRENCE-ID;TZID=Europe/Berlin:{day}T{hour:02}0000\n\
                 SUMMARY:Moved {i}.{n} round {round}\n\
                 DTSTART;TZID=Europe/Berlin:{day}T{:02}0000\n\
                 DTEND;TZID=Europe/Berlin:{day}T{:02}0000\nEND:VEVENT\n",
                hour + 1,
                hour + 2,
            ));
        }
    }
    text
}
