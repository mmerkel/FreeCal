# 243: `account`, `calendar` and `app_state` are `STRICT`

**What to build:** Since ticket 178, `entry_version` and `snapshot` are `STRICT`, so a value of the wrong type is refused when it is written, by FreeCal or by hand. The older tables that stay in the target design are still loose: a hand-made change can leave text in `calendar.account_id` or a flag, found only when `stored` reads it. Make them `STRICT` too, as the rule "every table a redesign ticket creates is `STRICT`" (layout plan, "Tables (end state)") would have, had a ticket created them.

- **The tables:** `account`, `calendar` and `app_state` (`core/src/store/schema.rs`, the baseline migration, edited in place; no real Local Store exists). Not `unsent_change`, which 192 removes, nor `caldav_server_object` and `caldav_ignored_resource`, which 187 rebuilds `STRICT` by the rule.
- **`CHECK`s, each with a comment naming its rule:** the flags `calendar.shown`, `read_only`, `synced`, `server_read_only`, `app_state.sidebar_shown`, `run_in_background` and `start_at_login` carry `CHECK (… IN (0, 1))`, as `entry_version`'s flags do; `account.provider` carries `CHECK (provider IN ('local', 'caldav'))`.
- **What stays with the readers:** a value of the right type in the wrong form (a colour, an `own_addresses` list, a sync outcome, a width of 0) is still found by `stored` and stops FreeCal.
- **Tests:** a test writes a value of the wrong type into each table, a flag of 2 and an unknown provider, and sees each refused. The tests that damage a value's type to see FreeCal stop (`store/sql/mod.rs`'s damaged `calendar.url` and `synced`; `sidebar_state.rs`, `settings.rs`, `sync_status.rs`'s `last_sync_at = 1e30`, `local_store.rs`'s unknown provider) keep the damages SQLite still accepts, damage the form instead, or are deleted where no damage of that field can be written any more.
- **Docs:** `conformance.md` item 3 narrows: the loose tables left are those 187 and 192 replace.

Spec: "Untrusted content". ADR 0021 (case 1). `CODING_STANDARDS.md`, "Conformance". Layout: "Tables (end state)"; "By ticket", 243.

**Blocked by:** none

**Status:** done

**Effort:** S

**Version:** 0.1

- [x] `account`, `calendar` and `app_state` are `STRICT`; their flags and `account.provider` carry `CHECK`s
- [x] A test sees a wrong type, a flag of 2 and an unknown provider refused
- [x] Each test of a damaged value still damages something SQLite accepts, or is deleted where nothing can be
- [x] `conformance.md` item 3 is narrowed; the Store Check passes; every other test passes

## Comments

- 2026-12-02 (with the user, discussing 241): written `ready-for-agent`. Strongest con: some tests of FreeCal stopping on a damaged value lose their case, as SQLite now refuses the damage; the readers' handling of those types is then untested, though no write can reach it.
- 2026-12-31: built. Started from commit 8f6732c.
  - Builds on: none.
  - The refusals are tested in `core/src/store/schema.rs` (`accounts_calendars_and_settings_refuse_a_wrong_type_and_a_flag_of_two`), each by SQLite's reason, so that a foreign key's refusal doesn't pass for the type's.
  - Damages changed to a form SQLite still accepts: a Calendar's address (`calendar.url`) is text that isn't UTF-8, now for both readers of it; the sidebar's width is -3, 0 or infinite; an Account's last sync is a time past any date.
  - Deleted, as no such damage can be written any more: the stop on an unknown provider (`local_store.rs`), on `sidebar_shown` (`sidebar_state.rs`), on the two switches (`settings.rs`), and on `synced` (`store/sql/mod.rs`).
  - 1, decision, for review: the comments naming the `CHECK`s' rule are one paragraph in the comment before the baseline migration, for all flags and the provider, as `entry_version`'s flags had it. Alternative: a comment at each `CHECK`. Con: the rule isn't beside the line it explains.
  - 2, noted for a later Provider: the `CHECK` lists the Providers a second time beside `Provider`, so adding Google (0.2) changes it too; an account of a Provider missing there can't be added, which fails loudly.
  - Departures from the layout plan: none. New terms: none. Switched-off tests: none off or on.
  - Conformance Breaches: none added; item 3 is narrowed, the loose tables left are `caldav_server_object` and `caldav_ignored_resource` (187) and `unsent_change` (192).
- 2026-12-31: Review of 8f6732c..a23a205.
  - Fixed: the comment before the baseline migration named the flags of every table but `derived_utc_instants`.
  - Fixed: a test's name and comment claimed every reader of a server Calendar, where it calls some. Now `a_server_calendars_address_and_server_objects_that_dont_read_stop_freecal` (`core/src/store/sql/mod.rs`).
  - Fixed: `conformance.md` item 3 dated the `STRICT` of all the Calendar History's tables to 178, which did two of them, and gave no end for a value of the right type in the wrong form: that stays with the readers (ADR 0021, case 1).
  - Fixed: nothing held the `CHECK`'s list of Providers equal to FreeCal's. A test compares the two (`the_providers_an_account_may_have_are_those_of_freecal`, `core/src/store/schema.rs`), through a list of every Provider (`Provider::ALL`) that reading a stored one uses too. Con: a Provider left out of that list isn't noticed by the compiler. It answers note 2 above.
  - Fixed: the name of the new refusal test leaves out no case (the unknown Provider).
  - Fixed, correcting "Departures from the layout plan: none" above: three files of its regression net (`settings`, `sidebar_state`, `local_store`) each lost a test, as this ticket asks, and the `CHECK`s share one comment (decision 1). Both are noted in the layout plan.
  - Declined: one helper for the refusals of this ticket's test and of 178's beside it. The older test belongs to other tickets and tests other rules. Con: it still takes any refusal, a foreign key's too, for the one meant.
  - Declined: tests of text that isn't UTF-8 in a Calendar's name, its sync token and an Account's keyring key. They had none before, and all go through the one reader (`stored`), tested on the address. Con: a reader that bypassed it there would be caught by Clippy alone.
  - 1, decision, for review, stays open: one comment for all these `CHECK`s. No later ticket builds on it, so no `Stop:` and no near miss.
  - Terms: "Sync Outcome" (new term), how a finished sync ended: Synced, Offline or Sync Error; proposed place: glossary (Internals). It is older than this ticket (15) and in the new comment in `schema.rs`; no approval found in the tickets.
  - Follow-up tickets: none. Conformance Breaches: none added or ended; item 3 only reworded.
- 2027-01-01, the user, on decision 1: OK as built. **Sync Outcome** is approved and in `GLOSSARY.md` (Internals).
- 2027-01-01, the user, on `/simplify` of part A (`483e1f0`): its decision, the assertion in `edit_event`, is OK as built, and its code-only terms are approved.
