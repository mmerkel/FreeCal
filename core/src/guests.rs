//! Who counts as a Guest (new term: an attendee of an Event who isn't the
//! user, spec: "Attendees"). An Event has guests when its UID has a
//! Corresponding Server Object and the Unimplemented Fields of any of the
//! UID's Events name a Guest in an `ATTENDEE`. It is then read-only, as an
//! Event of a Read-only Calendar is (US-46): the Snapshot Writer refuses
//! every change to it but an Incoming Sync's, an Undo's and a redo's. That
//! holds for the whole Recurring Event, as FreeCal writes a UID's Server
//! Object as one piece: an Exception with a Guest makes all of it
//! read-only. An Event that no Server Object holds, such as one of a Local
//! Calendar or one imported and not sent yet, has none.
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

use crate::unimplemented::{UnimplementedFields, UnimplementedValue};

/// The Unimplemented Field an attendee of an Event is kept in. Those of an
/// alarm, which get its emails, are inside the alarm's.
const ATTENDEE: &str = "ical:ATTENDEE";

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

/// Whether an Event with the Unimplemented Fields `unimplemented` names a
/// Guest: an attendee that isn't one of its Account's Own Addresses
/// `own_addresses`. One without an address names nobody.
pub(crate) fn has_guests(unimplemented: &UnimplementedFields, own_addresses: &[String]) -> bool {
    unimplemented.fields().iter().any(|field| {
        let UnimplementedValue::Property { value, .. } = &field.value else {
            return false;
        };
        let address = compared(value);
        field.name == ATTENDEE && !address.is_empty() && !own_addresses.contains(&address)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ical::read::tests::{read, vevent};

    /// The Unimplemented Fields of an Event with the property lines
    /// `lines`, as the reader keeps them.
    fn unimplemented(lines: &str) -> UnimplementedFields {
        read(&vevent(lines)).events.remove(0).unimplemented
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
    fn a_guest_is_an_attendee_of_the_event_without_an_own_address() {
        let own = ["anna@example.com".to_owned()];
        let anna = "ATTENDEE;CN=Anna:MAILTO:Anna@Example.com\r\n";
        let bob = "ATTENDEE:mailto:bob@example.com\r\n";
        let none = |lines: &str| !has_guests(&unimplemented(lines), &own);
        assert!(none(""));
        assert!(none(anna));
        assert!(none("ATTENDEE:mailto:\r\n"));
        assert!(none(&format!(
            "BEGIN:VALARM\r\nACTION:EMAIL\r\n{bob}END:VALARM\r\n"
        )));
        assert!(none("ORGANIZER:mailto:bob@example.com\r\n"));
        assert!(!none(bob));
        assert!(!none(&format!("{anna}{bob}")));
        assert!(!none("attendee;CUTYPE=ROOM:urn:uuid:Room-1\r\n"));
        assert!(has_guests(&unimplemented(anna), &[]));
    }

    #[test]
    fn stored_addresses_read_back_and_others_dont() {
        let with_bob = ["anna@example.com".to_owned(), "bob@example.com".to_owned()];
        assert_eq!(read_stored(&stored(&with_bob)), Some(with_bob.to_vec()));
        assert_eq!(read_stored("not JSON"), None);
        assert_eq!(read_stored("{\"not\": \"a list\"}"), None);
    }
}
