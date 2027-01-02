# 363: HTTP is a module of its own

**What to build:** The rules for talking to a server (time limits, TLS, proxy, size limit, redirects, whether a request surely never left this computer) are inside the CalDAV client (`core/src/caldav.rs`). Subscribed Calendars (333) need them too. They become a module, `core/src/http.rs`: a request in, an answer or an error out.

- **An error never holds the address,** the HTTP library's errors included, as a feed's address is a secret (333). CalDAV adds the address to the one error that shows it (`RedirectedElsewhere`).
- **Two fixed sets of rules,** not options:
  - *with a password* (CalDAV): `http://` only to this computer; a redirect to another host is refused and told (343);
  - *secret address* (a feed): `http://` is allowed; a redirect to another host is followed and never told.
- **The compiler still ensures** that no password is sent past the check of the address (`AuthorizedAgent`, `core/src/caldav.rs`).
- **An answer that broke off** is "server unreachable", and one past the size limit an error of its own. Today reading it fails silently into an empty answer (`read_to_string().unwrap_or_default()`), which then says that there is no CalDAV server.
- **The Sender's tests** use the real CalDAV client against a small HTTP server of the test's own, in place of the fake `Answering` (`core/src/sync/caldav/sender.rs`), as tests never replace a Provider (spec). What a failed TLS connection means for a send is tested as a function of its own. 333 uses the same small server.
- **Certificate checks are tested.** Today no test would notice if they were switched off. The small server also speaks TLS, with certificates the test makes, and the tests go through the module's real TLS settings, under both sets of rules. A connection that succeeds with a trusted certificate shows that the refusals are for the certificate's fault alone. The test certificates are trusted in the tests only: no setting or parameter of the shipped module changes what is trusted.

Spec: "Sync engine"; "Testing Decisions"; "Untrusted content". ADR 0021.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] The CalDAV client sends every request through `core/src/http.rs` and knows nothing of the HTTP library
- [ ] An answer cut off in the middle, and one past the size limit, each give their own error, not "no CalDAV server" (tests written first and failing)
- [ ] Both sets of rules are tested against the small server: redirects to the same and another host, `http://` to this computer and elsewhere; no error text or debug output holds the address under *secret address*
- [ ] A server with a certificate the system doesn't trust, one for another host, an expired one, or only TLS 1.1 is refused as "no secure connection", and gets no request, so no password; one with a valid, trusted certificate is connected to
- [ ] `Answering` is gone; the Sender's tests pass against the small server
- [ ] If the types of the core interface change with the new error, they are regenerated

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02, the user: the certificate tests added, after a check of how safe the connection to CalDAV servers is. The same TLS settings, tried in a throwaway program against `openssl s_server`, refused all four bad servers and connected to the good one, so the tests are expected to pass at once. There the test certificates were trusted through `SSL_CERT_FILE`, which holds for the whole process: a test that uses it needs a process of its own. Con: more test code, and probably a dev-dependency for the server's TLS.
