use std::sync::Once;

use chrono::{DateTime, FixedOffset, Local};
use chrono_tz::Tz;

use crate::logged::logged;

/// The core's source of the current time and the system time zone. Tests
/// replace it to control both.
pub trait Clock: Send + Sync {
    /// The current time, with the offset of the system time zone.
    fn now(&self) -> DateTime<FixedOffset>;

    /// The system time zone, which is the Display Time Zone until ticket 06
    /// adds the override.
    fn time_zone(&self) -> Tz;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<FixedOffset> {
        Local::now().fixed_offset()
    }

    /// Falls back to UTC when the system names no time zone FreeCal knows,
    /// which a Log line says once per run of FreeCal: the user sees the
    /// times in UTC, and nothing in the core can do more.
    fn time_zone(&self) -> Tz {
        system_zone().unwrap_or_else(|line| {
            UTC_TAKEN.call_once(|| log::warn!("{line}"));
            Tz::UTC
        })
    }
}

/// Whether the Log says already that FreeCal shows times in UTC.
static UTC_TAKEN: Once = Once::new();

/// The system's time zone, or the Log line saying why FreeCal can't tell it.
fn system_zone() -> Result<Tz, String> {
    let name = iana_time_zone::get_timezone().map_err(|error| {
        format!("Couldn't tell the system's time zone, so FreeCal shows times in UTC: {error}")
    })?;
    name.parse().map_err(|_| unknown_zone_line(&name))
}

/// The Log line of a system time zone `name` FreeCal doesn't know. The name
/// is the system's, untrusted, so it is [`logged`].
fn unknown_zone_line(name: &str) -> String {
    format!(
        "The system's time zone {} is none FreeCal knows, so FreeCal shows times in UTC",
        logged(name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_line_of_an_unknown_system_time_zone_escapes_its_name() {
        let line = unknown_zone_line("Mars/Olympus\r\nMons");

        assert_eq!(
            line,
            "The system's time zone \"Mars/Olympus\\r\\nMons\" is none FreeCal knows, so \
             FreeCal shows times in UTC"
        );
        assert!(!line.contains('\n') && !line.contains('\r'));
    }
}
