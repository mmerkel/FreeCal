# 353: A resource the server leaves out of an answer isn't lost silently

**What to build:** An Incoming Sync lists a Calendar's changed resources, then asks for their text with `calendar-multiget` (`Client::multiget`, `core/src/caldav.rs`). A listed resource that the answer neither holds nor reports as gone, as when a server cuts a long answer short, is passed over: FreeCal keeps the new sync token, so the Event is missing, or stays at its old version, until it changes again or the next Full Fetch, and nothing says so. Every address asked for that the listing named is answered, or the Incoming Sync fails with an error and keeps the old sync token. The same holds for one asked for only because FreeCal holds it without an ETag, or for a takeover: being left out never means it is gone (decided 2027-01-01).

Spec: "Sync engine". ADRs 0019, 0021.

**Blocked by:** none

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] A listed resource left out of the answer makes the Incoming Sync fail: the Calendar shows a Sync Error and keeps its old sync token
- [x] The next Incoming Sync whose answer is complete brings the resource in
- [x] A resource FreeCal holds without an ETag, or asked for by a takeover, that the answer leaves out makes the Incoming Sync fail too; one the answer reports as gone (404) is gone

## Comments

- 2027-01-01: From the review of 194. The code was so before it. Strongest con: a server that always leaves out a resource it lists, such as one it can't read itself, would keep the whole Calendar in a Sync Error, where now all others sync.
- 2027-01-01, the user: into 0.1, as recommended. Still to decide before it is ready: what being left out means for a resource asked for only because FreeCal holds it without an ETag, or for a takeover.
- 2027-01-01, the user: agreed for now that being left out never means gone, so the ticket is ready. Alternative: take it for gone. Strongest con, accepted: a server that leaves out deleted resources without a word keeps the Calendar in a Sync Error.
- 2027-01-02: Started from commit 7badc85.
- 2027-01-02 (build): An answer to the fetch of Server Objects (`Client::multiget`, `core/src/caldav.rs`) has to hold each address asked for or report it as gone (404). Otherwise the fetch fails as a whole, so nothing of it is written: the Calendar shows a Sync Error and keeps its sync token, Events and Snapshots. The check is in the one function that asks, so every caller has it: an Incoming Sync, for what was listed, what is held without an ETag and what a takeover asks for; and the read-back of an Outgoing Sync.
  - **Decisions, for review**
    1. A read-back whose answer leaves out a resource counts as a failed one, as ADR 0019 has it for a failure about one request: a Log line, every resource of that read-back stays without an ETag, and the Incoming Sync right after asks for them again, with what was sent as the base. No Event goes; if that answer leaves it out too, the Calendar shows the Sync Error. Alternative: take in those the answer does hold and leave only the one left out to the Incoming Sync. Strongest con: one resource left out has the others of the read-back fetched twice.
    2. The Sync Error has an error and a text of its own: "the server left out an event FreeCal asked for"; the Log line of the failed sync names the address. Alternative: `NotCalDavServer`, as a listing without the Calendar gives (194), whose text is "there is no CalDAV server at that address". Strongest con: one more error code and text for a rare fault, and the text says "event" where the resource may hold only tasks.
    3. Addresses are compared as the read-back compared them before: as whole URLs, so one answered in another percent-encoding than asked for counts as left out. Alternative: compare them decoded. Strongest con: a server that spells its addresses differently from answer to answer keeps its Calendar in a Sync Error, where until now FreeCal stored the second spelling as another resource. FreeCal's own names for new resources use only characters nobody encodes.
    4. One `response` may report several addresses as gone (RFC 4918 §14.24): each now counts, where only the first did. Without it the others would count as left out, against the last box. Strongest con: none of weight; it goes beyond the ticket's words.
  - **Builds on:** 194, decision 2 of the last review (a listing that looks whole is believed); 193, decision 2 (a failed read-back is a Log line); both accepted by the user.
  - **Near misses:** none: no later ticket of the part builds on these, and each is confined to one place.
  - **Where the changed rule applies:** ADR 0019 ("Whether the server changed" and "An Outgoing Sync") and the comments of `Remote::changes`, `Remote::fetch`, `Client::changes`, `Client::fetch` and `Client::multiget`. The answer to `sync-collection` isn't part of this ticket.
  - **New terms (code only):** `ResourceLeftOut`, the error of an answer that neither holds a resource FreeCal asked for nor says it is gone; in the tests `RewritingProxy::leave_out`, a server that leaves one resource out of its answers, and `leave_out_nothing`, its end.
  - **Tests:** `left_out_of_an_answer` (`core/tests/caldav_sync.rs`), the first and third by sync token, ETags and Full Fetch; `a_read_back_that_leaves_out_what_was_sent_deletes_nothing` (`core/tests/server_mark.rs`). Each failed before the change. Switched-off tests: none turned off or on.
  - **Follow-up tickets:** none.
  - Conformance Breaches: none
- 2027-01-02: Review of 7badc85..a264416.
  - **Fixed**
    - Decision 3, changed: a resource answered in another form of its address is now the one asked for. Comparing whole URLs already evened out a full URL against a path, the case of the host, the default port, dot segments, and unencoded blanks and umlauts, but not `%40` and `@`, `%2f` and `%2F`, or `%7E` and `~`. The last two RFC 3986 calls equal (§6.2.2), the first not (§2.2), though servers mix them. So the same URL is matched first; then, among the addresses still unanswered, one whose path is the same decoded part by part (`name_as_asked`, `core/src/caldav.rs`), unless several would fit. `%2F` and `/`, `%2540` and `%40`, `+` and `%20` stay different, and so do two resources a server lists as `a%40b` and `a@b`.
    - With it, a fetched resource is kept at the address it was asked for by, the listing's, no longer the answer's: with the answer's, the next whole listing would have found it gone and new, at every sync. Requests go to the address the listing or the write gave, never a decoded one.
    - A resource the answer reports with an error status other than 404 (403, 507, 5xx) still fails the sync, as it must: now as "the server refused (status …)", no longer as "there is no CalDAV server at that address", as a cut listing does.
    - Tests added: a resource of a second page left out fails the whole First Sync; one a takeover asks for, reported as gone, takes nothing over.
    - The ADR sentence "being left out never means gone" says now that it is about the answer to the fetch, as in a whole listing it does mean gone. Comments of `ignored_to_fetch` and `RewritingProxy` completed; the thrice-written `sorted_titles` of the tests is one.
    - "Where the changed rule applies", how each place follows: `multiget` is the one place that asks and checks; `changes` and `fetch` pass its error on, page by page; the Incoming Sync writes only after every page; the read-back makes a Log line of it. A whole listing keeps its own rule (`check_whole`, 194). An answer to `sync-collection` isn't checked: it lists only changes, so what it leaves out can't be told.
  - **Checked, no finding**
    - Deleted on the server between the listing and the fetch: reported with 404, it is gone, or no news if FreeCal didn't hold it. Left out without a word, that one sync fails, and the next listing no longer names it.
    - Several requests: each page is checked by itself, and nothing is stored before the last one.
    - RFC 4791 §7.9: the answer MUST hold a `response` for each address asked for, and report an error with its status. So a server that leaves one out breaks the RFC.
  - **Declined**
    - A resource given without `calendar-data` and without an error status stays `NotCalDavServer`: RFC 4791 knows no such answer. Strongest con: the Sync Error's text doesn't fit.
    - The name `ResourceLeftOut` beside the writer's `LeftOut`: "Resource" tells them apart. Strongest con: the one is the server's doing, the other FreeCal's.
    - The same address in another form from one listing to the next, or a `sync-collection` answer against the stored one, still counts as another resource: outside this ticket, and a server builds both by the same rule. Strongest con: that is likely, not proven.
  - **Decisions, after the review**
    1. Kept, for review.
    2. Kept, for review.
    3. Replaced as above, for review. Alternative: only what RFC 3986 calls equal. Strongest con: a server that holds both `a@b` and `a%40b` and answers for the one not asked for would have it stored in the other's place.
    4. Kept: RFC 4918 §14.24 settles it.
    5. A resource reported with an error status other than 404 fails the whole Calendar's sync, as before the ticket. Alternative: sync the others and ask for that one again. Strongest con: one resource the server can't read (403, 500) keeps the whole Calendar in a Sync Error, as accepted for one left out.
  - Stop: none. Near misses: none; no later ticket of the part builds on them.
  - **New terms (code only):** `name_as_asked`, which gives each address of an answer the form it was asked for in; `decoded_path`, an address's path decoded part by part, to compare with.
  - **Follow-up tickets:** 358 (several resources reported as removed in one `response` of a `sync-collection` answer), unassigned.
  - Conformance Breaches: none
- 2027-01-02, the user, on the decisions after the review: 1, 2, 3 and 5 are kept as built, with the error text "the server left out an event FreeCal asked for"; so are the names used only in the code.
