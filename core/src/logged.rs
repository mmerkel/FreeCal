//! How a Log line shows an untrusted text, such as a UID or an href a server
//! gave.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The most characters of an untrusted text a Log line holds ([`logged`]).
pub(crate) const LOGGED_LENGTH: usize = 200;

/// The untrusted text `untrusted` as a Log line shows it: cut to
/// [`LOGGED_LENGTH`] characters and escaped in quotes, which keeps a newline
/// in it from starting another line.
pub(crate) fn logged(untrusted: &str) -> String {
    let cut: String = untrusted.chars().take(LOGGED_LENGTH).collect();
    format!("{cut:?}")
}

/// The untrusted texts `untrusted` as a Log line lists them: the first
/// `most` of them, each [`logged`], and a count of the others.
pub(crate) fn logged_list<'a>(
    untrusted: impl IntoIterator<Item = &'a String>,
    most: usize,
) -> String {
    let mut untrusted = untrusted.into_iter();
    let listed: Vec<String> = (untrusted.by_ref().take(most))
        .map(|text| logged(text))
        .collect();
    let others = match untrusted.count() {
        0 => String::new(),
        others => format!(" and {others} more"),
    };
    format!("{}{others}", listed.join(", "))
}

/// The most Log lines the window writes in one run of FreeCal (ADR 0021,
/// "The window's Log lines"), so that a window taken over by hostile content
/// can't fill the Log.
pub(crate) const WINDOW_LOG_LINES: usize = 100;

/// The Log lines the window writes through the core in one run of FreeCal,
/// at most [`WINDOW_LOG_LINES`] (Window Log Lines, new term).
#[derive(Default)]
pub(crate) struct WindowLogLines {
    /// How many the window asked to write, its line past the cap included,
    /// up to `WINDOW_LOG_LINES + 1`.
    asked: AtomicUsize,
}

impl WindowLogLines {
    /// The Log line to write for the window's `text`: the text passed
    /// through [`logged`], then past the cap once a line saying the rest are
    /// left out, then none.
    pub(crate) fn next(&self, text: &str) -> Option<String> {
        // Counts no further than one past the cap, so that it never wraps.
        let asked = self
            .asked
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |asked| {
                (asked <= WINDOW_LOG_LINES).then_some(asked + 1)
            });
        match asked {
            Ok(asked) if asked < WINDOW_LOG_LINES => Some(format!("The window: {}", logged(text))),
            Ok(_) => Some(format!(
                "The window wrote {WINDOW_LOG_LINES} Log lines in this run of FreeCal; \
                 its further lines are left out"
            )),
            // Past the cap the line is left out, as the line before said.
            Err(_) => None,
        }
    }
}

/// The text of a panic's `payload`: `panic!` makes a `&str` of a fixed text
/// and a `String` of a formatted one; any other payload, from `panic_any`,
/// has no text.
pub fn panic_text(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
}

/// The Log line of a panic (ADR 0021): where it happened and its message.
/// The message is passed through [`logged`], since code may build it from
/// what it read.
pub fn panic_line(
    payload: &(dyn std::any::Any + Send),
    location: Option<&std::panic::Location<'_>>,
) -> String {
    let place = location.map_or_else(
        || "an unknown place".to_owned(),
        |location| {
            format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            )
        },
    );
    match panic_text(payload) {
        Some(message) => format!("Panicked at {place}: {}", logged(message)),
        None => format!("Panicked at {place}, without a message"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_writes_its_lines_logged_up_to_the_cap_then_one_saying_the_rest_are_left_out() {
        let lines = WindowLogLines::default();
        for _ in 0..WINDOW_LOG_LINES {
            assert_eq!(
                lines.next("Showing the window failed:\nno"),
                Some(r#"The window: "Showing the window failed:\nno""#.to_owned())
            );
        }
        assert_eq!(
            lines.next("one more"),
            Some(
                "The window wrote 100 Log lines in this run of FreeCal; its further lines are left out"
                    .to_owned()
            )
        );
        assert_eq!(lines.next("and another"), None);
        assert_eq!(lines.next("and another"), None);
    }

    #[test]
    fn a_panic_line_holds_the_message_logged_and_the_location() {
        let location = std::panic::Location::caller();
        let place = format!(
            "{}:{}:{}",
            location.file(),
            location.line(),
            location.column()
        );
        assert_eq!(
            panic_line(&"boom\nnext", Some(location)),
            format!(r#"Panicked at {place}: "boom\nnext""#)
        );
        assert_eq!(
            panic_line(&String::from("formatted"), Some(location)),
            format!(r#"Panicked at {place}: "formatted""#)
        );
    }

    #[test]
    fn a_panic_line_without_a_text_or_a_location_says_so() {
        assert_eq!(
            panic_line(&7_u8, None),
            "Panicked at an unknown place, without a message"
        );
    }

    #[test]
    fn a_logged_text_is_escaped_in_quotes_and_cut() {
        assert_eq!(logged("a\r\nb\"c"), r#""a\r\nb\"c""#);
        let long = format!("ü{}", "x".repeat(LOGGED_LENGTH));
        assert_eq!(
            logged(&long),
            format!("\"ü{}\"", "x".repeat(LOGGED_LENGTH - 1))
        );
    }
}
