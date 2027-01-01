# 343: CalDAV Accounts only over https

**What to build:** FreeCal sends a CalDAV Account's username and password with every request (`Client::new`, `core/src/caldav.rs`). Today it also takes an `http://` address, where anyone on the way can read them. From here on it never sends them unencrypted.

- **Only `https://` server addresses.** The address is checked before every connection, not only when an Account is added, so an `http://` address already in the Local Store is refused too, as a Sync Error. The text: "the server address must start with https://, so that your password is encrypted".
- **One exception:** `http://` to this computer itself (`localhost`, `127.0.0.1`, `::1`), which Radicale needs in development and in the tests. The host is compared as parsed, never as the start of a text (`localhost.example.org` is refused).
- **No login inside the address:** `https://me:secret@example.org` is refused, before anything is stored; today the Local Store keeps it as typed. The text: "the server address must not contain a username or password". The refused address is in no error text, Log line or `Debug` output.
- **The same rule for every address the server names:** a redirect (`same_server`) and a path in an answer (`follow_href`, `stored_url`) never lead to an unencrypted address, but on this computer itself. Another host stays allowed for a path, as settled in ticket 77.
- There is no "allow anyway".

As it is already, and stays: certificates are checked against the system's; the password is in the keyring only; a redirect to another server is refused.

Not for Subscribed Calendars, which have no password and may use `http://` (333, 334).

Release: `release-0.1.md`, "B. Sync". ADR 0021; "Untrusted content" in the spec.

**Blocked by:** none

**Status:** ready-for-agent

**Effort:** S

**Version:** 0.1

- [ ] Adding an Account with an `http://` address is refused with its text, and no request is sent
- [ ] An Account already stored with an `http://` address isn't connected to: its sync ends in a Sync Error with the same text, and no request is sent
- [ ] `http://` to `localhost`, `127.0.0.1` and `::1` works; `localhost.example.org`, `127.0.0.1.example.org` and another address of the local network are refused
- [ ] An address with a username, a password or both is refused with its text; a test finds the password in neither the Local Store, the Log nor an error text
- [ ] No redirect and no path in an answer leads from `https` to `http`, or to `http` on another computer
- [ ] The texts are in `src/i18n/en.ts`, and the types are regenerated for a new error code

## Comments

- 2027-01-01: written after part A, as the user asked that 0.1 have "basic security with respect to caldav authentication, e.g. refusing http urls". The user agreed to the content, the two texts and the two cons: another program on this computer could pose as the server on `http://localhost`, and a home server without a certificate can't be used.
