//! How a Log line shows an untrusted text, such as a UID or an href a server
//! gave.

/// The most characters of an untrusted text a Log line holds ([`logged`]).
pub(crate) const LOGGED_LENGTH: usize = 200;

/// The untrusted text `untrusted` as a Log line shows it: cut to
/// [`LOGGED_LENGTH`] characters and escaped in quotes, which keeps a newline
/// in it from starting another line.
pub(crate) fn logged(untrusted: &str) -> String {
    let cut: String = untrusted.chars().take(LOGGED_LENGTH).collect();
    format!("{cut:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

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
