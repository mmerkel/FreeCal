# 337: Feeds that change their Event IDs at every download

**Idea:** Some iCal feeds give every Event a new UID at every download. A Subscribed Calendar (333) then deletes and creates all its Events at each refresh: open details close, the selection is lost, every refresh is a full Snapshot, and the Calendar History fills with changes that are none. FreeCal could recognise such a feed and pair the Events by their content.

**Where it came from:** the plan for 0.1 (with the user, 2026-12-31). Left out of 0.1, as it isn't known whether a feed the user needs does this.

**Questions for the triage:** Which feeds do it, and is only the UID new or also other fields (`DTSTAMP`, a link)? Paired by what: start, end and title, and what of two that are alike? Per feed automatically, or as a setting of the Calendar? Is it enough not to record the refreshes in the Calendar History? What of Recurring Events and their Exceptions?

**Strongest con:** pairing by content is a guess, and a wrong pair shows one Event's History at another.

**Blocked by:** 333

**Status:** needs-triage

**Effort:** M

**Version:** 0.4

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
