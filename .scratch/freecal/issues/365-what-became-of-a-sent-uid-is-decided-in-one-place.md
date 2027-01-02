# 365: What became of a sent UID is recorded in one place for every Provider

**What to build:** When a UID is sent, its Unconfirmed Sent Change, the server's Current-Version Marks and its Send Failure change together, and for CalDAV its Server Object too. Only the last is CalDAV's, but the rules for all four are in its Sender (`ToSend::record`, `core/src/sync/caldav/sender.rs`). Before Google writes (213), the shared part moves to `core/src/sync/outgoing.rs`. No behaviour changes.

- **Before sending** it asks the Mass-Change Guard and records the Unconfirmed Sent Change of every UID to send, so that no Provider can forget either.
- **Afterwards** it gets what became of each UID, a **`SendOutcome`** (in place of `Tried`): taken, not taken, or unknown; and writes the three shared records. The Provider writes its own in the same Database Transaction, and can answer that a UID isn't to be recorded, as CalDAV does where another UID's Server Object is still kept at the address.
- **Which failures mean "not taken" and which "unknown"** (`surely_not_taken`) is decided here too.
- **With the Provider stay** building the resource, the conditional request, the read-back, and the loop over the UIDs, whose shape 213 decides, as Google may take several in one request.
- **The SQL** of the three records moves to `store/sql/outgoing.rs`. No schema change.

Spec: "Sync engine". ADRs 0019 ("An Outgoing Sync"), 0021.

**Blocked by:** 364

**Status:** ready-for-agent

**Effort:** M

**Version:** 0.2

- [ ] CalDAV's code writes none of the three shared records itself, neither in the Sender nor in the Incoming Sync
- [ ] The Sender's tests and those against Radicale pass unchanged: taken, refused, the answer lost, the Account failing in the middle, the address taken by another UID
- [ ] The comments on `SendOutcome` and `WriteOutcome` say how they differ

## Comments

- 2027-01-02, with the user: from the architecture review before part C (`/improve-codebase-architecture`, grilled candidate by candidate).
- 2027-01-02: the user approved `SendOutcome` and the two files named `outgoing.rs` (code only). Its reason is Google: if that is dropped, this is too.
