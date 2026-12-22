// Generated from the Rust core by core/src/typescript.rs. Don't edit;
// run `FREECAL_WRITE_TYPES=1 cargo test -p freecal-core` instead.

import type * as T from './types.generated';
import type { Unbranded } from './types';

/** One serialized sample of each interface type and variant. */
export const samples = {
  AccountId: [
    1
  ],
  Provider: [
    "local",
    "caldav"
  ],
  Account: [
    {
      "id": 1,
      "provider": "local",
      "server": null
    },
    {
      "id": 2,
      "provider": "caldav",
      "server": {
        "url": "https://dav.example.org/",
        "username": "alice"
      }
    }
  ],
  AddedAccount: [
    {
      "account": {
        "id": 2,
        "provider": "caldav",
        "server": {
          "url": "https://dav.example.org/",
          "username": "alice"
        }
      },
      "available": [
        {
          "url": "https://dav.example.org/alice/work/",
          "name": "Work",
          "colour": "#3a86ff",
          "readOnly": false
        }
      ]
    }
  ],
  AvailableCalendar: [
    {
      "url": "https://dav.example.org/alice/work/",
      "name": "Work",
      "colour": "#3a86ff",
      "readOnly": false
    },
    {
      "url": "https://dav.example.org/alice/1b2c/",
      "name": "1b2c",
      "colour": null,
      "readOnly": true
    }
  ],
  ServerLogin: [
    {
      "url": "https://dav.example.org/",
      "username": "alice"
    }
  ],
  CalendarId: [
    2
  ],
  Colour: [
    "#3a86ff"
  ],
  Calendar: [
    {
      "id": 2,
      "accountId": 1,
      "name": "Home",
      "colour": "#3a86ff",
      "shown": true,
      "readOnly": false,
      "serverReadOnly": false
    }
  ],
  EventEntryId: [
    7,
    8
  ],
  OccurrenceIdentity: [
    {
      "event": 7
    },
    {
      "event": 7,
      "recurrenceId": "2026-10-05T09:30:00[Europe/Berlin]"
    }
  ],
  RecurrenceId: [
    "2026-10-19T09:30:00[Europe/Berlin]",
    "2026-10-19T09:30:00",
    "2026-10-19"
  ],
  ShownTimes: [
    {
      "kind": "allDay",
      "start": "2026-10-05",
      "end": "2026-10-06"
    },
    {
      "kind": "timed",
      "start": "2026-10-05T09:30:00",
      "end": "2026-10-05T10:00:00"
    }
  ],
  EventDraft: [
    {
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "location": "Main Street 1",
      "description": "Agenda: notes (https://example.org/notes)",
      "repeat": {
        "frequency": "weekly",
        "interval": 2,
        "end": {
          "kind": "until",
          "date": "2026-10-31"
        }
      }
    }
  ],
  OccurrenceVersion: [
    {
      "event": 11,
      "exception": null
    },
    {
      "event": 11,
      "exception": 12
    },
    {
      "event": null,
      "exception": 12
    }
  ],
  OccurrenceReference: [
    {
      "identity": {
        "event": 7
      },
      "version": {
        "event": 11,
        "exception": null
      },
      "kind": "recurringEvent"
    },
    {
      "identity": {
        "event": 8
      },
      "version": {
        "event": 11,
        "exception": 12
      },
      "kind": "exception"
    }
  ],
  OccurrenceDetails: [
    {
      "reference": {
        "identity": {
          "event": 7
        },
        "version": {
          "event": 11,
          "exception": null
        },
        "kind": "recurringEvent"
      },
      "fingerprint": "e5cf300fe4f63eae",
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "location": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Main Street 1"
            }
          ]
        ],
        "text": "Main Street 1"
      },
      "description": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Agenda: "
            },
            {
              "kind": "link",
              "text": "notes",
              "url": "https://example.org/notes"
            }
          ]
        ],
        "text": "Agenda: notes (https://example.org/notes)"
      },
      "pinnedZone": "Europe/Berlin",
      "repeat": {
        "frequency": "weekly",
        "interval": 2,
        "end": {
          "kind": "until",
          "date": "2026-10-31"
        }
      },
      "customRepeat": true,
      "repeatEditable": true,
      "apart": null,
      "hasGuests": false,
      "unsentChange": null,
      "madeBy": 6
    },
    {
      "reference": {
        "identity": {
          "event": 8
        },
        "version": {
          "event": 11,
          "exception": 12
        },
        "kind": "exception"
      },
      "fingerprint": "e5cf300fe4f63eae",
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "location": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Main Street 1"
            }
          ]
        ],
        "text": "Main Street 1"
      },
      "description": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Agenda: "
            },
            {
              "kind": "link",
              "text": "notes",
              "url": "https://example.org/notes"
            }
          ]
        ],
        "text": "Agenda: notes (https://example.org/notes)"
      },
      "pinnedZone": "Europe/Berlin",
      "repeat": {
        "frequency": "weekly",
        "interval": 2,
        "end": {
          "kind": "until",
          "date": "2026-10-31"
        }
      },
      "customRepeat": true,
      "repeatEditable": true,
      "apart": null,
      "hasGuests": true,
      "unsentChange": {
        "since": "2026-10-05T07:45:00Z",
        "sendFailure": {
          "kind": "serverChanged"
        }
      },
      "madeBy": 6
    },
    {
      "reference": {
        "identity": {
          "event": 8
        },
        "version": {
          "event": 11,
          "exception": 12
        },
        "kind": "single"
      },
      "fingerprint": "e5cf300fe4f63eae",
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "location": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Main Street 1"
            }
          ]
        ],
        "text": "Main Street 1"
      },
      "description": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Agenda: "
            },
            {
              "kind": "link",
              "text": "notes",
              "url": "https://example.org/notes"
            }
          ]
        ],
        "text": "Agenda: notes (https://example.org/notes)"
      },
      "pinnedZone": "Europe/Berlin",
      "repeat": null,
      "customRepeat": false,
      "repeatEditable": false,
      "apart": "namesNoOccurrence",
      "hasGuests": false,
      "unsentChange": null,
      "madeBy": 6
    },
    {
      "reference": {
        "identity": {
          "event": 7,
          "recurrenceId": "2026-10-05T09:30:00[Europe/Berlin]"
        },
        "version": {
          "event": 11,
          "exception": null
        },
        "kind": "recurringEvent"
      },
      "fingerprint": null,
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "location": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Main Street 1"
            }
          ]
        ],
        "text": "Main Street 1"
      },
      "description": {
        "paragraphs": [
          [
            {
              "kind": "text",
              "text": "Agenda: "
            },
            {
              "kind": "link",
              "text": "notes",
              "url": "https://example.org/notes"
            }
          ]
        ],
        "text": "Agenda: notes (https://example.org/notes)"
      },
      "pinnedZone": "Europe/Berlin",
      "repeat": {
        "frequency": "weekly",
        "interval": 2,
        "end": {
          "kind": "until",
          "date": "2026-10-31"
        }
      },
      "customRepeat": true,
      "repeatEditable": true,
      "apart": null,
      "hasGuests": false,
      "unsentChange": null,
      "madeBy": 6
    }
  ],
  Occurrence: [
    {
      "reference": {
        "identity": {
          "event": 9
        },
        "version": {
          "event": 13,
          "exception": null
        },
        "kind": "single"
      },
      "calendarId": 2,
      "title": "Holiday",
      "shownTimes": {
        "kind": "allDay",
        "start": "2026-10-05",
        "end": "2026-10-06"
      },
      "hasGuests": false,
      "unsentSince": null
    },
    {
      "reference": {
        "identity": {
          "event": 8
        },
        "version": {
          "event": 11,
          "exception": 12
        },
        "kind": "exception"
      },
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "hasGuests": true,
      "unsentSince": "2026-10-05T07:45:00Z"
    },
    {
      "reference": {
        "identity": {
          "event": 7,
          "recurrenceId": "2026-10-05T09:30:00[Europe/Berlin]"
        },
        "version": {
          "event": 11,
          "exception": null
        },
        "kind": "recurringEvent"
      },
      "calendarId": 2,
      "title": "Dentist",
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "hasGuests": false,
      "unsentSince": null
    }
  ],
  UnsentChange: [
    {
      "since": "2026-10-05T07:45:00Z",
      "sendFailure": {
        "kind": "serverChanged"
      }
    }
  ],
  SendFailure: [
    {
      "kind": "serverChanged"
    },
    {
      "kind": "addressTaken"
    },
    {
      "kind": "waitingForServerVersion"
    },
    {
      "kind": "unbuildable"
    },
    {
      "kind": "failed",
      "error": {
        "code": "serverUnreachable"
      }
    }
  ],
  Repeat: [
    {
      "frequency": "weekly",
      "interval": 2,
      "end": {
        "kind": "until",
        "date": "2026-10-31"
      }
    }
  ],
  Frequency: [
    "daily",
    "weekly",
    "monthly",
    "yearly"
  ],
  RepeatEnd: [
    {
      "kind": "never"
    },
    {
      "kind": "until",
      "date": "2026-10-31"
    },
    {
      "kind": "count",
      "count": 10
    }
  ],
  Scope: [
    "this",
    "thisAndFollowing",
    "all"
  ],
  EventKind: [
    "single",
    "recurringEvent",
    "exception"
  ],
  Apart: [
    "ofItsOwn",
    "namesNoOccurrence"
  ],
  ExceptionCounts: [
    {
      "thisAndFollowing": {
        "stay": 1,
        "dropped": 0,
        "cancelledBack": 0
      },
      "all": {
        "stay": 2,
        "dropped": 1,
        "cancelledBack": 1
      },
      "taken": {
        "title": true,
        "location": false,
        "description": true
      },
      "ownValues": {
        "title": false,
        "location": false,
        "description": true
      },
      "fingerprint": "e5cf300fe4f63eae"
    },
    {
      "thisAndFollowing": {
        "stay": 0,
        "dropped": 1,
        "cancelledBack": 2
      },
      "all": null,
      "taken": {
        "title": false,
        "location": true,
        "description": false
      },
      "ownValues": {
        "title": false,
        "location": true,
        "description": false
      },
      "fingerprint": "729a941091e5aa85"
    }
  ],
  ScopeExceptions: [
    {
      "stay": 3,
      "dropped": 2,
      "cancelledBack": 1
    }
  ],
  TakenFields: [
    {
      "title": true,
      "location": true,
      "description": false
    }
  ],
  ScopeChoice: [
    {
      "scope": "this"
    },
    {
      "scope": "thisAndFollowing",
      "fingerprint": "e5cf300fe4f63eae",
      "exceptionsToo": false,
      "removeDropped": true
    },
    {
      "scope": "all",
      "fingerprint": "e5cf300fe4f63eae",
      "exceptionsToo": true,
      "removeDropped": false
    }
  ],
  WiderChoice: [
    {
      "fingerprint": "e5cf300fe4f63eae",
      "exceptionsToo": true,
      "removeDropped": false
    }
  ],
  EventFingerprint: [
    "e5cf300fe4f63eae"
  ],
  StaleChoice: [
    "refuse",
    "saveMine"
  ],
  SavedEdit: [
    {
      "event": 7,
      "combinedWith": [
        "location"
      ]
    },
    {
      "event": 7,
      "combinedWith": []
    }
  ],
  Meanwhile: [
    {
      "kind": "changed",
      "groups": [
        "times",
        "title"
      ]
    },
    {
      "kind": "changed",
      "groups": []
    },
    {
      "kind": "deleted"
    }
  ],
  FieldGroup: [
    "times",
    "title",
    "location",
    "description",
    "unimplemented"
  ],
  StructuredText: [
    {
      "paragraphs": [
        [
          {
            "kind": "text",
            "text": "Agenda: "
          },
          {
            "kind": "link",
            "text": "notes",
            "url": "https://example.org/notes"
          }
        ]
      ],
      "text": "Agenda: notes (https://example.org/notes)"
    }
  ],
  Piece: [
    {
      "kind": "text",
      "text": "Agenda: "
    },
    {
      "kind": "link",
      "text": "notes",
      "url": "https://example.org/notes"
    }
  ],
  Signal: [
    {
      "kind": "calendarsChanged"
    },
    {
      "kind": "occurrencesChanged",
      "calendarIds": [
        2
      ]
    },
    {
      "kind": "dateChanged",
      "date": "2026-10-04"
    },
    {
      "kind": "accountSyncStatusChanged",
      "accountId": 3,
      "report": {
        "status": {
          "kind": "syncing",
          "byUser": true
        },
        "lastSync": {
          "at": "2026-10-05T07:30:00Z",
          "outcome": {
            "kind": "synced"
          }
        },
        "unsentChanges": 2
      }
    },
    {
      "kind": "calendarSyncStatusChanged",
      "calendarId": 2,
      "report": {
        "status": {
          "kind": "synced"
        },
        "lastSync": null,
        "unsentChanges": 0
      },
      "firstSyncUnfinished": true
    }
  ],
  SyncStatus: [
    {
      "kind": "syncing",
      "byUser": false
    },
    {
      "kind": "synced"
    },
    {
      "kind": "offline"
    },
    {
      "kind": "syncError",
      "error": {
        "code": "serverRefused",
        "status": 403,
        "message": "Forbidden"
      }
    }
  ],
  SyncOutcome: [
    {
      "kind": "synced"
    },
    {
      "kind": "offline"
    },
    {
      "kind": "syncError",
      "error": {
        "code": "serverRefused",
        "status": 403,
        "message": "Forbidden"
      }
    }
  ],
  FinishedSync: [
    {
      "at": "2026-10-05T07:30:00Z",
      "outcome": {
        "kind": "synced"
      }
    }
  ],
  SyncStatusReport: [
    {
      "status": {
        "kind": "syncing",
        "byUser": true
      },
      "lastSync": {
        "at": "2026-10-05T07:30:00Z",
        "outcome": {
          "kind": "synced"
        }
      },
      "unsentChanges": 2
    }
  ],
  AccountSyncStatus: [
    {
      "accountId": 3,
      "report": {
        "status": {
          "kind": "syncing",
          "byUser": true
        },
        "lastSync": {
          "at": "2026-10-05T07:30:00Z",
          "outcome": {
            "kind": "synced"
          }
        },
        "unsentChanges": 2
      }
    }
  ],
  CalendarSyncStatus: [
    {
      "calendarId": 2,
      "report": {
        "status": {
          "kind": "synced"
        },
        "lastSync": null,
        "unsentChanges": 0
      },
      "firstSyncUnfinished": true
    }
  ],
  OverallState: [
    {
      "kind": "conflict"
    },
    {
      "kind": "syncError"
    },
    {
      "kind": "offline"
    },
    {
      "kind": "syncing",
      "byUser": true
    },
    {
      "kind": "synced"
    }
  ],
  OverallStatus: [
    {
      "state": {
        "kind": "synced"
      },
      "lastSync": "2026-10-05T07:30:00Z"
    },
    {
      "state": {
        "kind": "offline"
      },
      "lastSync": null
    }
  ],
  SyncStatuses: [
    {
      "overall": {
        "state": {
          "kind": "synced"
        },
        "lastSync": "2026-10-05T07:30:00Z"
      },
      "accounts": [
        {
          "accountId": 3,
          "report": {
            "status": {
              "kind": "syncing",
              "byUser": true
            },
            "lastSync": {
              "at": "2026-10-05T07:30:00Z",
              "outcome": {
                "kind": "synced"
              }
            },
            "unsentChanges": 2
          }
        }
      ],
      "calendars": [
        {
          "calendarId": 2,
          "report": {
            "status": {
              "kind": "synced"
            },
            "lastSync": null,
            "unsentChanges": 0
          },
          "firstSyncUnfinished": true
        }
      ]
    }
  ],
  View: [
    "day",
    "week",
    "month"
  ],
  SidebarState: [
    {
      "shown": true,
      "width": null
    },
    {
      "shown": false,
      "width": 18.5
    }
  ],
  Appearance: [
    "system",
    "light",
    "dark"
  ],
  Settings: [
    {
      "appearance": "dark",
      "runInBackground": false,
      "startAtLogin": true
    }
  ],
  SettingsUpdate: [
    {},
    {
      "appearance": "light",
      "runInBackground": false,
      "startAtLogin": true
    }
  ],
  ImportSummary: [
    {
      "calendarId": 2,
      "newEvents": 40,
      "existingEvents": 2,
      "pinned": [
        {
          "zone": "Europe/Berlin",
          "events": 3
        }
      ]
    }
  ],
  PinnedZone: [
    {
      "zone": "Europe/Berlin",
      "events": 3
    }
  ],
  ExistingEvents: [
    "update",
    "skip",
    "copy"
  ],
  ImportOutcome: [
    {
      "imported": 40,
      "updated": 2,
      "skipped": 0,
      "removed": 1,
      "leftOut": 1
    }
  ],
  SnapshotId: [
    7
  ],
  UndoReply: [
    {
      "kind": "undone",
      "undo": 8,
      "takenBack": 7,
      "namedChange": {
        "origin": {
          "kind": "import"
        },
        "madeAt": "2026-10-05T14:02:00Z"
      },
      "title": "Dentist",
      "changed": [
        {
          "calendar": 3,
          "events": 2
        }
      ]
    },
    {
      "kind": "asksFirst",
      "takenBack": 7,
      "namedChange": {
        "origin": {
          "kind": "userAction",
          "action": "deleted"
        },
        "madeAt": "2026-10-05T14:02:00Z"
      },
      "title": null,
      "uid": "dentist@example.org",
      "leftOut": [
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "conflict",
            "later_changes": [
              {
                "event": 8,
                "snapshot": 9,
                "origin": {
                  "kind": "userAction",
                  "action": "rescheduled"
                },
                "replaced": false
              }
            ]
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "readOnly"
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "moveSide",
            "other_side": {
              "kind": "readOnly",
              "calendar": 3
            },
            "then": "restoredInOrigin"
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "moveSide",
            "other_side": {
              "kind": "removed"
            },
            "then": "deletedFromTarget"
          }
        }
      ],
      "others": 2
    }
  ],
  ChangedIn: [
    {
      "calendar": 3,
      "events": 2
    }
  ],
  NamedChange: [
    {
      "origin": {
        "kind": "import"
      },
      "madeAt": "2026-10-05T14:02:00Z"
    },
    {
      "origin": {
        "kind": "userAction",
        "action": "deleted"
      },
      "madeAt": "2026-10-05T14:02:00Z"
    }
  ],
  Undone: [
    {
      "undo": 8,
      "takenBack": 7,
      "namedChange": {
        "origin": {
          "kind": "import"
        },
        "madeAt": "2026-10-05T14:02:00Z"
      },
      "title": "Dentist",
      "changed": [
        {
          "calendar": 3,
          "events": 2
        }
      ]
    }
  ],
  AsksFirst: [
    {
      "takenBack": 7,
      "namedChange": {
        "origin": {
          "kind": "userAction",
          "action": "deleted"
        },
        "madeAt": "2026-10-05T14:02:00Z"
      },
      "title": null,
      "uid": "dentist@example.org",
      "leftOut": [
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "conflict",
            "later_changes": [
              {
                "event": 8,
                "snapshot": 9,
                "origin": {
                  "kind": "userAction",
                  "action": "rescheduled"
                },
                "replaced": false
              }
            ]
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "readOnly"
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "moveSide",
            "other_side": {
              "kind": "readOnly",
              "calendar": 3
            },
            "then": "restoredInOrigin"
          }
        },
        {
          "event": 7,
          "calendar": 3,
          "uid": "dentist@example.org",
          "title": "Dentist",
          "reason": {
            "kind": "moveSide",
            "other_side": {
              "kind": "removed"
            },
            "then": "deletedFromTarget"
          }
        }
      ],
      "others": 2
    }
  ],
  LeftOut: [
    {
      "event": 7,
      "calendar": 3,
      "uid": "dentist@example.org",
      "title": "Dentist",
      "reason": {
        "kind": "conflict",
        "later_changes": [
          {
            "event": 8,
            "snapshot": 9,
            "origin": {
              "kind": "userAction",
              "action": "rescheduled"
            },
            "replaced": false
          }
        ]
      }
    },
    {
      "event": 7,
      "calendar": 3,
      "uid": "dentist@example.org",
      "title": "Dentist",
      "reason": {
        "kind": "readOnly"
      }
    },
    {
      "event": 7,
      "calendar": 3,
      "uid": "dentist@example.org",
      "title": "Dentist",
      "reason": {
        "kind": "moveSide",
        "other_side": {
          "kind": "readOnly",
          "calendar": 3
        },
        "then": "restoredInOrigin"
      }
    },
    {
      "event": 7,
      "calendar": 3,
      "uid": "dentist@example.org",
      "title": "Dentist",
      "reason": {
        "kind": "moveSide",
        "other_side": {
          "kind": "removed"
        },
        "then": "deletedFromTarget"
      }
    }
  ],
  LeftOutReason: [
    {
      "kind": "conflict",
      "later_changes": [
        {
          "event": 8,
          "snapshot": 9,
          "origin": {
            "kind": "userAction",
            "action": "rescheduled"
          },
          "replaced": false
        }
      ]
    },
    {
      "kind": "readOnly"
    },
    {
      "kind": "moveSide",
      "other_side": {
        "kind": "readOnly",
        "calendar": 3
      },
      "then": "restoredInOrigin"
    },
    {
      "kind": "moveSide",
      "other_side": {
        "kind": "removed"
      },
      "then": "deletedFromTarget"
    }
  ],
  LaterChange: [
    {
      "event": 8,
      "snapshot": 9,
      "origin": {
        "kind": "userAction",
        "action": "rescheduled"
      },
      "replaced": false
    }
  ],
  Unwritable: [
    {
      "kind": "readOnly",
      "calendar": 3
    },
    {
      "kind": "removed"
    }
  ],
  MoveSideTakenBack: [
    "restoredInOrigin",
    "deletedFromTarget"
  ],
  UndoAnswer: [
    "theOthers",
    "allOverTheLaterChanges"
  ],
  EventHistoryLine: [
    {
      "madeAt": "2026-10-05T14:02:00Z",
      "origin": {
        "kind": "incomingSync"
      },
      "ofRecurringEvent": true,
      "change": {
        "kind": "changed",
        "changes": [
          {
            "group": "times",
            "before": {
              "shownTimes": {
                "kind": "timed",
                "start": "2026-10-05T09:30:00",
                "end": "2026-10-05T10:00:00"
              },
              "repeat": {
                "frequency": "weekly",
                "interval": 2,
                "end": {
                  "kind": "until",
                  "date": "2026-10-31"
                }
              },
              "customRepeat": false,
              "excludedDates": [
                "2026-10-19"
              ]
            },
            "after": {
              "shownTimes": {
                "kind": "allDay",
                "start": "2026-10-05",
                "end": "2026-10-06"
              },
              "repeat": null,
              "customRepeat": false,
              "excludedDates": []
            }
          },
          {
            "group": "title",
            "before": "Dentist",
            "after": "Doctor"
          },
          {
            "group": "location",
            "before": "",
            "after": "Main Street 1"
          },
          {
            "group": "description",
            "before": "Agenda",
            "after": ""
          }
        ]
      }
    }
  ],
  EventHistoryChange: [
    {
      "kind": "appeared",
      "title": "Dentist"
    },
    {
      "kind": "changed",
      "changes": [
        {
          "group": "times",
          "before": {
            "shownTimes": {
              "kind": "timed",
              "start": "2026-10-05T09:30:00",
              "end": "2026-10-05T10:00:00"
            },
            "repeat": {
              "frequency": "weekly",
              "interval": 2,
              "end": {
                "kind": "until",
                "date": "2026-10-31"
              }
            },
            "customRepeat": false,
            "excludedDates": [
              "2026-10-19"
            ]
          },
          "after": {
            "shownTimes": {
              "kind": "allDay",
              "start": "2026-10-05",
              "end": "2026-10-06"
            },
            "repeat": null,
            "customRepeat": false,
            "excludedDates": []
          }
        },
        {
          "group": "title",
          "before": "Dentist",
          "after": "Doctor"
        },
        {
          "group": "location",
          "before": "",
          "after": "Main Street 1"
        },
        {
          "group": "description",
          "before": "Agenda",
          "after": ""
        }
      ]
    },
    {
      "kind": "deleted"
    }
  ],
  FieldGroupChange: [
    {
      "group": "times",
      "before": {
        "shownTimes": {
          "kind": "timed",
          "start": "2026-10-05T09:30:00",
          "end": "2026-10-05T10:00:00"
        },
        "repeat": {
          "frequency": "weekly",
          "interval": 2,
          "end": {
            "kind": "until",
            "date": "2026-10-31"
          }
        },
        "customRepeat": false,
        "excludedDates": [
          "2026-10-19"
        ]
      },
      "after": {
        "shownTimes": {
          "kind": "allDay",
          "start": "2026-10-05",
          "end": "2026-10-06"
        },
        "repeat": null,
        "customRepeat": false,
        "excludedDates": []
      }
    },
    {
      "group": "title",
      "before": "Dentist",
      "after": "Doctor"
    },
    {
      "group": "location",
      "before": "",
      "after": "Main Street 1"
    },
    {
      "group": "description",
      "before": "Agenda",
      "after": ""
    },
    {
      "group": "unshown",
      "of": "times"
    }
  ],
  ScheduleShown: [
    {
      "shownTimes": {
        "kind": "timed",
        "start": "2026-10-05T09:30:00",
        "end": "2026-10-05T10:00:00"
      },
      "repeat": {
        "frequency": "weekly",
        "interval": 2,
        "end": {
          "kind": "until",
          "date": "2026-10-31"
        }
      },
      "customRepeat": false,
      "excludedDates": [
        "2026-10-19"
      ]
    }
  ],
  ShownGroup: [
    "times",
    "title",
    "location",
    "description"
  ],
  SnapshotOrigin: [
    {
      "kind": "userAction",
      "action": "rescheduled"
    },
    {
      "kind": "import"
    },
    {
      "kind": "undo"
    },
    {
      "kind": "firstSync"
    },
    {
      "kind": "incomingSync"
    }
  ],
  UserAction: [
    "created",
    "edited",
    "rescheduled",
    "movedBetweenCalendars",
    "deleted"
  ],
  ErrorCode: [
    {
      "code": "localStoreFailed"
    },
    {
      "code": "dataDirectoryFailed"
    },
    {
      "code": "localStoreInUse"
    },
    {
      "code": "accountNotFound"
    },
    {
      "code": "calendarNotFound"
    },
    {
      "code": "calendarReadOnly"
    },
    {
      "code": "eventHasGuests"
    },
    {
      "code": "eventNotFound"
    },
    {
      "code": "changedSinceRead",
      "meanwhile": {
        "kind": "changed",
        "groups": [
          "times",
          "title"
        ]
      }
    },
    {
      "code": "changedSinceRead",
      "meanwhile": {
        "kind": "deleted"
      }
    },
    {
      "code": "endBeforeStart"
    },
    {
      "code": "invalidRepeat"
    },
    {
      "code": "occurrenceNotFound"
    },
    {
      "code": "dayOnlyFromFirst"
    },
    {
      "code": "unreadableServerObject"
    },
    {
      "code": "emptyCalendarName"
    },
    {
      "code": "invalidColour"
    },
    {
      "code": "localAccountCannotBeRemoved"
    },
    {
      "code": "newerLocalStore"
    },
    {
      "code": "invalidSidebarWidth"
    },
    {
      "code": "importUnreadable",
      "file": "takeout.zip/Calendar/Work.ics"
    },
    {
      "code": "importNotCalendar",
      "file": "takeout.zip/Calendar/Work.ics"
    },
    {
      "code": "importZipWithoutCalendars",
      "file": "takeout.zip/Calendar/Work.ics"
    },
    {
      "code": "importTooLarge",
      "file": "takeout.zip/Calendar/Work.ics"
    },
    {
      "code": "notLocalAccount"
    },
    {
      "code": "notLocalCalendar"
    },
    {
      "code": "notServerCalendar"
    },
    {
      "code": "calendarNotAvailable"
    },
    {
      "code": "invalidServerUrl"
    },
    {
      "code": "wrongCredentials"
    },
    {
      "code": "serverUnreachable"
    },
    {
      "code": "secureConnectionFailed"
    },
    {
      "code": "notCalDavServer"
    },
    {
      "code": "serverRefused",
      "status": 403,
      "message": "Access to the requested resource forbidden."
    },
    {
      "code": "writesRefused"
    },
    {
      "code": "keyringUnavailable"
    },
    {
      "code": "passwordNotInKeyring"
    },
    {
      "code": "redirectedElsewhere",
      "url": "https://caldav.example.org/dav/"
    },
    {
      "code": "noFileToImport"
    },
    {
      "code": "linkNotAllowed"
    },
    {
      "code": "linkNotOpened"
    },
    {
      "code": "windowNotShown"
    },
    {
      "code": "startAtLoginRefused"
    },
    {
      "code": "startAtLoginFailed"
    }
  ],
} satisfies Samples;

type Samples = {
  AccountId: Unbranded<T.AccountId>[];
  Provider: Unbranded<T.Provider>[];
  Account: Unbranded<T.Account>[];
  AddedAccount: Unbranded<T.AddedAccount>[];
  AvailableCalendar: Unbranded<T.AvailableCalendar>[];
  ServerLogin: Unbranded<T.ServerLogin>[];
  CalendarId: Unbranded<T.CalendarId>[];
  Colour: Unbranded<T.Colour>[];
  Calendar: Unbranded<T.Calendar>[];
  EventEntryId: Unbranded<T.EventEntryId>[];
  OccurrenceIdentity: Unbranded<T.OccurrenceIdentity>[];
  RecurrenceId: Unbranded<T.RecurrenceId>[];
  ShownTimes: Unbranded<T.ShownTimes>[];
  EventDraft: Unbranded<T.EventDraft>[];
  OccurrenceVersion: Unbranded<T.OccurrenceVersion>[];
  OccurrenceReference: Unbranded<T.OccurrenceReference>[];
  OccurrenceDetails: Unbranded<T.OccurrenceDetails>[];
  Occurrence: Unbranded<T.Occurrence>[];
  UnsentChange: Unbranded<T.UnsentChange>[];
  SendFailure: Unbranded<T.SendFailure>[];
  Repeat: Unbranded<T.Repeat>[];
  Frequency: Unbranded<T.Frequency>[];
  RepeatEnd: Unbranded<T.RepeatEnd>[];
  Scope: Unbranded<T.Scope>[];
  EventKind: Unbranded<T.EventKind>[];
  Apart: Unbranded<T.Apart>[];
  ExceptionCounts: Unbranded<T.ExceptionCounts>[];
  ScopeExceptions: Unbranded<T.ScopeExceptions>[];
  TakenFields: Unbranded<T.TakenFields>[];
  ScopeChoice: Unbranded<T.ScopeChoice>[];
  WiderChoice: Unbranded<T.WiderChoice>[];
  EventFingerprint: Unbranded<T.EventFingerprint>[];
  StaleChoice: Unbranded<T.StaleChoice>[];
  SavedEdit: Unbranded<T.SavedEdit>[];
  Meanwhile: Unbranded<T.Meanwhile>[];
  FieldGroup: Unbranded<T.FieldGroup>[];
  StructuredText: Unbranded<T.StructuredText>[];
  Piece: Unbranded<T.Piece>[];
  Signal: Unbranded<T.Signal>[];
  SyncStatus: Unbranded<T.SyncStatus>[];
  SyncOutcome: Unbranded<T.SyncOutcome>[];
  FinishedSync: Unbranded<T.FinishedSync>[];
  SyncStatusReport: Unbranded<T.SyncStatusReport>[];
  AccountSyncStatus: Unbranded<T.AccountSyncStatus>[];
  CalendarSyncStatus: Unbranded<T.CalendarSyncStatus>[];
  OverallState: Unbranded<T.OverallState>[];
  OverallStatus: Unbranded<T.OverallStatus>[];
  SyncStatuses: Unbranded<T.SyncStatuses>[];
  View: Unbranded<T.View>[];
  SidebarState: Unbranded<T.SidebarState>[];
  Appearance: Unbranded<T.Appearance>[];
  Settings: Unbranded<T.Settings>[];
  SettingsUpdate: Unbranded<T.SettingsUpdate>[];
  ImportSummary: Unbranded<T.ImportSummary>[];
  PinnedZone: Unbranded<T.PinnedZone>[];
  ExistingEvents: Unbranded<T.ExistingEvents>[];
  ImportOutcome: Unbranded<T.ImportOutcome>[];
  SnapshotId: Unbranded<T.SnapshotId>[];
  UndoReply: Unbranded<T.UndoReply>[];
  ChangedIn: Unbranded<T.ChangedIn>[];
  NamedChange: Unbranded<T.NamedChange>[];
  Undone: Unbranded<T.Undone>[];
  AsksFirst: Unbranded<T.AsksFirst>[];
  LeftOut: Unbranded<T.LeftOut>[];
  LeftOutReason: Unbranded<T.LeftOutReason>[];
  LaterChange: Unbranded<T.LaterChange>[];
  Unwritable: Unbranded<T.Unwritable>[];
  MoveSideTakenBack: Unbranded<T.MoveSideTakenBack>[];
  UndoAnswer: Unbranded<T.UndoAnswer>[];
  EventHistoryLine: Unbranded<T.EventHistoryLine>[];
  EventHistoryChange: Unbranded<T.EventHistoryChange>[];
  FieldGroupChange: Unbranded<T.FieldGroupChange>[];
  ScheduleShown: Unbranded<T.ScheduleShown>[];
  ShownGroup: Unbranded<T.ShownGroup>[];
  SnapshotOrigin: Unbranded<T.SnapshotOrigin>[];
  UserAction: Unbranded<T.UserAction>[];
  ErrorCode: Unbranded<T.ErrorCode>[];
};
