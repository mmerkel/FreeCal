//! Who counts as a Guest (new term: an attendee of an Event who isn't the
//! user, spec: "Attendees"). An Event has guests when the Corresponding
//! Server Object of its UID names a Guest in an `ATTENDEE` of any of its
//! Events. It is then read-only, as an Event of a Read-only Calendar is
//! (US-46): the Snapshot Writer refuses every change to it but an Incoming
//! Sync's, an Undo's and a redo's. That holds for the whole Recurring Event,
//! as FreeCal writes a UID's Server Object as one piece: an Exception with a
//! Guest makes all of it read-only. An Event that no Server Object holds, such
//! as one of a Local Calendar, has none.
//!
//! How the core knows the user: by an Account's Own Addresses (new term:
//! the calendar user addresses that name the user on its server), read
//! when the Account is added and kept in the Local Store. For CalDAV, the
//! `calendar-user-address-set` of the user's principal (RFC 6638 §2.4.1),
//! read with its `calendar-home-set` in the same request, and the username
//! too when it is an email address, as some servers, such as Radicale,
//! give only the principal's path. For Google (ticket 211), the address of
//! the Google account, which names its primary calendar. An address the
//! server adds later isn't noticed until the Account is added again; the
//! Event then stays read-only, which errs on the safe side.
//!
//! Addresses compare in one form ([`compared`]): without `mailto:` and in
//! lower case, as servers and clients write the same address in either.

use crate::ical::read::read_vcalendars;

/// An address in the form addresses compare in: trimmed, without
/// surrounding quotes and a `mailto:`, in lower case.
fn compared(address: &str) -> String {
    let address = address.trim().trim_matches('"').trim();
    let address = match address.get(..7) {
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto:") => &address[7..],
        _ => address,
    };
    address.to_lowercase()
}

/// Adds `address` to `addresses` in the form addresses compare in, unless
/// it is empty then or already there.
fn add_compared(addresses: &mut Vec<String>, address: &str) {
    let address = compared(address);
    if !address.is_empty() && !addresses.contains(&address) {
        addresses.push(address);
    }
}

/// The `ATTENDEE`s of every Event of the iCalendar text `text`, each once,
/// in the form addresses compare in; `None` for text FreeCal can't read.
/// The attendees of an alarm get its emails and aren't the Event's.
pub(crate) fn attendees(text: &str) -> Option<Vec<String>> {
    read_vcalendars(text, |roots| {
        let mut attendees = Vec::new();
        for event in roots
            .iter()
            .flat_map(|root| &root.components)
            .filter(|component| component.name.as_str().eq_ignore_ascii_case("VEVENT"))
        {
            for property in &event.properties {
                if property.name.as_str().eq_ignore_ascii_case("ATTENDEE") {
                    add_compared(&mut attendees, property.val.as_str());
                }
            }
        }
        attendees
    })
}

/// A CalDAV Account's Own Addresses: the addresses its server gives for the
/// user, and `username` when it is an email address, each once, in the
/// form addresses compare in.
pub(crate) fn caldav_own_addresses(given: &[String], username: &str) -> Vec<String> {
    let mut own: Vec<String> = Vec::new();
    let username = username.contains('@').then_some(username);
    for address in given.iter().map(String::as_str).chain(username) {
        add_compared(&mut own, address);
    }
    own
}

/// Addresses as the Local Store keeps them: a JSON array.
pub(crate) fn stored(addresses: &[String]) -> String {
    serde_json::to_string(addresses).expect("a list of strings is JSON")
}

/// Addresses as [`stored`] keeps them, untrusted: none when they aren't a
/// JSON array of texts, which the Local Store's reader takes as a Local
/// Store Malfunction.
pub(crate) fn read_stored(text: &str) -> Option<Vec<String>> {
    serde_json::from_str(text).ok()
}

/// Whether an Event has guests, from the attendees of its Corresponding
/// Server Object and its Account's Own Addresses: an attendee that isn't
/// one of them is a Guest.
pub(crate) fn has_guests(attendees: &[String], own_addresses: &[String]) -> bool {
    attendees
        .iter()
        .any(|attendee| !own_addresses.contains(attendee))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(events: &str) -> String {
        format!("BEGIN:VCALENDAR\nVERSION:2.0\n{events}END:VCALENDAR\n").replace('\n', "\r\n")
    }

    #[test]
    fn the_attendees_of_every_event_count_in_one_form_and_not_those_of_alarms() {
        let text = object(
            "BEGIN:VEVENT\nUID:a\nATTENDEE;CN=Bob:MAILTO:Bob@Example.com\n\
             ATTENDEE:\"mailto:carol@example.com\"\n\
             BEGIN:VALARM\nACTION:EMAIL\nATTENDEE:mailto:alarm@example.com\nEND:VALARM\n\
             END:VEVENT\n\
             BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261012T090000Z\n\
             ATTENDEE:mailto:bob@example.com\nATTENDEE;CUTYPE=ROOM:urn:uuid:Room-1\n\
             END:VEVENT\n",
        );
        assert_eq!(
            attendees(&text).unwrap(),
            ["bob@example.com", "carol@example.com", "urn:uuid:room-1"]
        );
    }

    #[test]
    fn text_freecal_can_t_read_has_no_attendees() {
        assert_eq!(attendees("ATTENDEE:mailto:bob@example.com"), None);
    }

    #[test]
    fn a_caldav_account_s_own_addresses_take_the_username_only_when_it_is_an_address() {
        let given = ["mailto:Anna@Example.com".to_owned(), "/anna/".to_owned()];
        assert_eq!(
            caldav_own_addresses(&given, "anna@example.com"),
            ["anna@example.com", "/anna/"]
        );
        assert_eq!(
            caldav_own_addresses(&given, "anna"),
            ["anna@example.com", "/anna/"]
        );
    }

    #[test]
    fn a_guest_is_an_attendee_without_an_own_address() {
        let own = ["anna@example.com".to_owned()];
        let with_bob = ["anna@example.com".to_owned(), "bob@example.com".to_owned()];
        assert!(!has_guests(&[], &own));
        assert!(!has_guests(&own, &own));
        assert!(has_guests(&with_bob, &own));
        assert!(has_guests(&own, &[]));
    }

    #[test]
    fn stored_addresses_read_back_and_others_dont() {
        let with_bob = ["anna@example.com".to_owned(), "bob@example.com".to_owned()];
        assert_eq!(read_stored(&stored(&with_bob)), Some(with_bob.to_vec()));
        assert_eq!(read_stored("not JSON"), None);
        assert_eq!(read_stored("{\"not\": \"a list\"}"), None);
    }
}
