# 341: Backups of several Calendars restored at once

**What to build:** Taken out of 11 on 2026-12-31: 0.1 restores one Calendar at a time.

- **Choosing what to restore:** the user picks a date, and the dialog lists, for each Calendar with a Backup, its newest Backup from that date or before, Calendars that are gone included. Each has a Target Calendar select over the writable Calendars, in ticket 71's list: by default its own Calendar while it exists, otherwise the writable Calendar with the same name, otherwise none. Opened from a Calendar's menu, only that Calendar's Backup has a Target Calendar at first; from the app menu, every Calendar that still exists has its own.
- **A Calendar can be the Target Calendar of one Backup only:** the select disables Calendars another line uses.
- **One Snapshot** spans all Target Calendars, and Ctrl+Z takes the restore back whole. The warning names its numbers for each Target Calendar (11).

Spec: US-90; "Backups". ADR 0023 ("Restoring a Backup replaces the Calendar's content").

**Blocked by:** 11, 71

**Status:** ready-for-agent

**Effort:** S

**Version:** unassigned

- [ ] The dialog lists, for a chosen date, each Calendar's newest Backup from then or before, gone Calendars included, with Target Calendars proposed by Calendar, then by name, and only the menu's Calendar preselected when opened from a Calendar's menu
- [ ] A Calendar can't be the Target Calendar of two Backups; Read-only Calendars aren't offered
- [ ] The restore is one Snapshot spanning its Target Calendars, after a warning with the numbers for each; Ctrl+Z takes it back whole

## Comments

- 2026-12-31: written in session 3 of `.scratch/release-0.1-work-plan.md`.
