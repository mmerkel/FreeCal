Human adds items here. Remove when a ticket was created or otherwise the work is finished.

# Global
- [ ] caldav sync:
    - [ ] I would like to understand the different authentication methods, and what was built in and why
- [ ] frontend:
  - [ ] font - which one is currently used; what are the rights; what about constant-width, so that times align more often?
  - [ ] test keyboard navigation - for human
  - [ ] test aria part - for human - how do I do this?
  - [ ] check again:
    - [ ] syncing text next to calendars and account:  all this text should become just a symbol (the spinning syncing mark); or one of the other marks depending on what is going on 
    - [ ] event not yet synced mark: instead of frame around event rectangle: little symbol, right aligned in event rectangle, something that would suggest it's not yet synced.  I don't like the cloud+arrow symbol for it, which suggests upload, rather than not yet synced.  Same symbol everywhere, of course.
    - [ ] repeat rules edit in the frontend (edit event): partially hide and only show all of it when the user actually wants to change it (somewhat like Google calendar)
    - [ ] frontend recurrence dates, also 2nd Wed of a month or so
    - [ ] paler tone for past events
    - [ ] change in today can change the view of the calendar grid, which interferes with any ongoing drag-and-drop operation; what was the solution we had for that?  Should there not be a more general solution, related to any calendar change?  Or not, it could be interesting to drag an event to the next month, by pressing n during a drag-and-drop operation.  This is possible already, actually.  But we should abort any drag-and-drop on any other change of the calendar grid!
    - [ ] frontend bug: there is a weird vertical line appearing on the "week" button when changing from the month to the week view using "w" on the keyboard.
    - [ ] restore window size (and status - minimized/maximized etc) on app restart - what is the best solution?  doing it from the app side or let the window manager do it?
    - [ ] greying out in the scope dialog does only affect the checkbox, but not the text next to it - but it should.  Same for the radio buttons.
- [ ] ideas:
  - [ ] in v 2.0
    - [ ] shared calendars - something can be done in the app? Or it has to be done per web?
    - [ ] attachments in caldav in extra table indexed by hash
    - [ ] WebDAV/Google drive etc accounts associated to calendars for attachments - attention to shared calendars
