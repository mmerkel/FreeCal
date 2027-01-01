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

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] Adding an Account with an `http://` address is refused with its text, and no request is sent
- [x] An Account already stored with an `http://` address isn't connected to: its sync ends in a Sync Error with the same text, and no request is sent
- [x] `http://` to `localhost`, `127.0.0.1` and `::1` works; `localhost.example.org`, `127.0.0.1.example.org` and another address of the local network are refused
- [x] An address with a username, a password or both is refused with its text; a test finds the password in neither the Local Store, the Log nor an error text
- [x] No redirect and no path in an answer leads from `https` to `http`, or to `http` on another computer
- [x] The texts are in `src/i18n/en.ts`, and the types are regenerated for a new error code

## Comments

- 2027-01-01: written after part A, as the user asked that 0.1 have "basic security with respect to caldav authentication, e.g. refusing http urls". The user agreed to the content, the two texts and the two cons: another program on this computer could pose as the server on `http://localhost`, and a home server without a certificate can't be used.
- 2027-01-01: built. Started from commit 5e8f358.
  - Builds on: none.
  - One rule, `check_address` (`core/src/caldav.rs`), is used when an Account connects (adding it, and each sync), for each redirect and each path in an answer. It is checked once more in `Client::run`, the one place that adds the username and password to a request. Why a check and not a type: a type for such an address would have to replace `Url` in nearly every function of the CalDAV client. Con: a later request made past `Client::run` wouldn't be checked.
  - Tested at the core interface (`core/tests/caldav_accounts.rs`), with a recording stand-in server at `127.0.0.2`, which FreeCal takes for another computer, and the rule itself in `caldav.rs`. A move from `https` to `http` is tested on the rule only, as no test server speaks TLS.
  - Found beyond the text, and fixed: a proxy named in the environment (`HTTP_PROXY`, `ALL_PROXY`) would have got the password of a request to `http://localhost`, unencrypted. Such a request now goes through no proxy. `https` still uses it, encrypted to the server.
  - 1, decision, for review: every address that isn't `https://` (`ftp://`, `example.org`) gets the one text "must start with https://", by the error there already, `InvalidServerUrl`; only a login inside the address has a new one. Alternative: a code of its own for `http://`. Con: `https://` followed by something unreadable gets this text too, as it got the former one.
  - 2, decision, for review: an address that breaks both rules is refused for the login inside it. Alternative: for the missing encryption. Con: the user may need two tries.
  - 3, decision, for review: `Debug` output of an Account's login leaves the address out entirely, for what the user types and for what is stored. Alternative: cut out only the login. Con: a debug text no longer tells which server; but an address that doesn't parse can't be cut safely.
  - 4, decision, for review: a redirect to an address with a login inside is refused as one to another server, and the text shows the address without the login. A redirect from `https` to `http` keeps that same text, "enter that address if you trust it". Con: whoever enters that `http://` address is then refused, though with the reason.
  - 5, decision, for review: an `https` server naming `http://localhost` is refused, by the box "no path leads from `https` to `http`", though the text above it allows this computer. Alternative: allow it. Con: none known in use.
  - New terms: `ServerUrlWithLogin` (new term), the error for a server address with a username or password inside it; code only.
  - Switched-off tests: none off or on. Layout plan: not cited.
  - Conformance Breaches: none.
