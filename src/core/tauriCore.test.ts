import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test } from 'vitest';
import {
  accountId,
  calendarId,
  eventEntryId,
  eventFingerprint,
  occurrenceReference,
  snapshotId,
} from '../test/ids';
import { seriesIdentity } from '../test/answers';
import { tauriCore } from './tauriCore';

afterEach(() => clearMocks());

test('today turns the shell’s ISO date into a PlainDate', async () => {
  mockIPC((command) => (command === 'today' ? '2026-10-04' : undefined));

  const today = await tauriCore.today();

  expect(today).toBeInstanceOf(Temporal.PlainDate);
  expect(today.equals(Temporal.PlainDate.from('2026-10-04'))).toBe(true);
});

test('startupFailure passes on the shell’s error code, or null when FreeCal started', async () => {
  let failure: unknown = { code: 'localStoreInUse' };
  mockIPC((command) => (command === 'startup_failure' ? failure : undefined));

  expect(await tauriCore.startupFailure()).toEqual({ code: 'localStoreInUse' });
  failure = null;
  expect(await tauriCore.startupFailure()).toBeNull();
});

test('listAccounts returns the shell’s Accounts', async () => {
  mockIPC((command) => (command === 'list_accounts' ? [{ id: 1, provider: 'local' }] : undefined));

  expect(await tauriCore.listAccounts()).toEqual([{ id: 1, provider: 'local' }]);
});

test('subscribe receives the Signals the shell forwards until unsubscribed', async () => {
  mockIPC(() => undefined, { shouldMockEvents: true });
  const received: unknown[] = [];

  const unsubscribe = await tauriCore.subscribe((signal) => received.push(signal));
  await emit('freecal://signal', { kind: 'first' });
  unsubscribe();
  await emit('freecal://signal', { kind: 'second' });
  await emit('some-other-event', { kind: 'other' });

  expect(received).toEqual([{ kind: 'first' }]);
});

test('the Calendar commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return command === 'list_calendars' ? [] : undefined;
  });

  await tauriCore.listCalendars();
  await tauriCore.createCalendar(accountId(1), 'Home', '#3366cc');
  await tauriCore.renameCalendar(calendarId(2), 'Family');
  await tauriCore.recolourCalendar(calendarId(2), '#ff8800');
  await tauriCore.setCalendarShown(calendarId(2), false);
  await tauriCore.setCalendarReadOnly(calendarId(2), true);
  await tauriCore.showOnlyCalendar(calendarId(2));
  await tauriCore.deleteCalendar(calendarId(2));

  expect(invoked).toEqual([
    ['list_calendars', {}],
    ['create_calendar', { accountId: 1, name: 'Home', colour: '#3366cc' }],
    ['rename_calendar', { id: 2, name: 'Family' }],
    ['recolour_calendar', { id: 2, colour: '#ff8800' }],
    ['set_calendar_shown', { id: 2, shown: false }],
    ['set_calendar_read_only', { id: 2, readOnly: true }],
    ['show_only_calendar', { id: 2 }],
    ['delete_calendar', { id: 2 }],
  ]);
});

test('the Account commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return undefined;
  });

  await tauriCore.addCalDavAccount('https://dav.example.org/', 'alice', 'secret');
  await tauriCore.availableCalendars(accountId(2));
  await tauriCore.addCalendars(accountId(2), ['https://dav.example.org/alice/work/']);
  await tauriCore.removeCalendar(calendarId(3));
  await tauriCore.removeAccount(accountId(2));

  expect(invoked).toEqual([
    [
      'add_caldav_account',
      { login: { url: 'https://dav.example.org/', username: 'alice', password: 'secret' } },
    ],
    ['available_calendars', { accountId: 2 }],
    ['add_calendars', { accountId: 2, urls: ['https://dav.example.org/alice/work/'] }],
    ['remove_calendar', { id: 3 }],
    ['remove_account', { id: 2 }],
  ]);
});

test('the Event commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return command === 'list_occurrences' ? [] : undefined;
  });
  const draft = {
    calendarId: calendarId(2),
    title: 'Dentist',
    shownTimes: { kind: 'timed', start: '2026-10-05T09:00:00', end: '2026-10-05T10:00:00' },
    location: '',
    description: '',
    repeat: null,
  } as const;
  const id = eventEntryId(7);
  const identity = seriesIdentity(id, '2026-10-12T09:00:00');
  const whole = occurrenceReference({ event: id }, 'single');
  const reference = occurrenceReference(identity, 'recurringEvent');
  const fingerprint = eventFingerprint('5e1f');

  await tauriCore.listOccurrences(
    Temporal.PlainDate.from('2026-09-28'),
    Temporal.PlainDate.from('2026-11-09'),
  );
  await tauriCore.occurrenceDetails(identity);
  await tauriCore.eventHistory(id);
  await tauriCore.createEvent(draft);
  await tauriCore.editEvent(whole, fingerprint, 'refuse', draft);
  await tauriCore.rescheduleEvent(whole, null, 'saveMine', draft.shownTimes);
  await tauriCore.editOccurrence(
    reference,
    { scope: 'all', fingerprint, exceptionsToo: true, removeDropped: false },
    draft,
  );
  await tauriCore.rescheduleOccurrence(reference, { scope: 'this' }, draft.shownTimes);
  await tauriCore.exceptionCounts(reference, draft);
  await tauriCore.rescheduleExceptionCounts(reference, draft.shownTimes);
  await tauriCore.deleteEvent(whole);
  await tauriCore.deleteOccurrence(reference);
  await tauriCore.openLink('https://example.com');

  expect(invoked).toEqual([
    ['list_occurrences', { from: '2026-09-28', to: '2026-11-09' }],
    ['occurrence_details', { identity }],
    ['event_history', { id }],
    ['create_event', { draft }],
    ['edit_event', { reference: whole, fingerprint, choice: 'refuse', draft }],
    [
      'reschedule_event',
      { reference: whole, fingerprint: null, choice: 'saveMine', shownTimes: draft.shownTimes },
    ],
    [
      'edit_occurrence',
      {
        reference,
        choice: { scope: 'all', fingerprint, exceptionsToo: true, removeDropped: false },
        draft,
      },
    ],
    [
      'reschedule_occurrence',
      {
        reference,
        choice: { scope: 'this' },
        shownTimes: draft.shownTimes,
      },
    ],
    [
      'exception_counts',
      {
        reference,
        draft,
      },
    ],
    [
      'reschedule_exception_counts',
      {
        reference,
        shownTimes: draft.shownTimes,
      },
    ],
    ['delete_event', { reference: whole }],
    ['delete_occurrence', { reference }],
    ['open_link', { url: 'https://example.com' }],
  ]);
});

test('the edits hand back what the shell answers', async () => {
  // As after a move to another Calendar, or "this event only": another Event.
  const answered = eventEntryId(9);
  // A Stale Edit combined with a later change to the title.
  const saved = { event: answered, combinedWith: ['title'] } as const;
  mockIPC((command) => (command.endsWith('_event') ? saved : answered));
  const id = eventEntryId(7);
  const identity = seriesIdentity(id, '2026-10-12T09:00:00');
  const whole = occurrenceReference({ event: id }, 'single');
  const reference = occurrenceReference(identity, 'recurringEvent');
  const choice = { scope: 'this' } as const;
  const shownTimes = {
    kind: 'timed',
    start: '2026-10-05T09:00:00',
    end: '2026-10-05T10:00:00',
  } as const;
  const draft = {
    calendarId: calendarId(2),
    title: 'Dentist',
    shownTimes,
    location: '',
    description: '',
    repeat: null,
  } as const;

  expect(await tauriCore.editEvent(whole, null, 'refuse', draft)).toEqual(saved);
  expect(await tauriCore.rescheduleEvent(whole, null, 'refuse', shownTimes)).toEqual(saved);
  expect(await tauriCore.editOccurrence(reference, choice, draft)).toBe(answered);
  expect(await tauriCore.rescheduleOccurrence(reference, choice, shownTimes)).toBe(answered);
});

test('the import commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return command === 'pick_import_file' ? 'work.ics' : undefined;
  });

  expect(await tauriCore.pickImportFile('Import', 'Calendar files')).toBe('work.ics');
  await tauriCore.previewImport(calendarId(2));
  await tauriCore.runImport(calendarId(2), 'skip');
  await tauriCore.discardImport();

  expect(invoked).toEqual([
    ['pick_import_file', { title: 'Import', filter: 'Calendar files' }],
    ['preview_import', { calendarId: 2 }],
    ['run_import', { calendarId: 2, existing: 'skip' }],
    ['discard_import', {}],
  ]);
});

test('the undo commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return null;
  });

  await tauriCore.ctrlZ();
  await tauriCore.redo();
  await tauriCore.undoSnapshot(snapshotId(7), 'standup', 'theOthers');

  expect(invoked).toEqual([
    ['ctrl_z', {}],
    ['redo', {}],
    ['undo_snapshot', { snapshot: 7, uid: 'standup', answer: 'theOthers' }],
  ]);
});

test('the app commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return command === 'version' ? '0.1.0' : { appearance: 'dark' };
  });

  await tauriCore.settings();
  await tauriCore.updateSettings({ appearance: 'dark' });
  expect(await tauriCore.version()).toBe('0.1.0');
  await tauriCore.showWindow();
  await tauriCore.windowFailedToStart();
  await tauriCore.logWindowFailure('Showing the window failed');
  await tauriCore.quit();

  expect(invoked).toEqual([
    ['settings', {}],
    ['update_settings', { update: { appearance: 'dark' } }],
    ['version', {}],
    ['show_window', {}],
    ['window_failed_to_start', {}],
    ['log_window_failure', { text: 'Showing the window failed' }],
    ['quit', {}],
  ]);
});

test('the sidebar commands pass their arguments under the names the shell expects', async () => {
  const invoked: [string, unknown][] = [];
  mockIPC((command, args) => {
    invoked.push([command, args]);
    return command === 'sidebar' ? { shown: true, width: null } : undefined;
  });

  await tauriCore.sidebar();
  await tauriCore.setSidebar({ shown: false, width: 18.5 });

  expect(invoked).toEqual([
    ['sidebar', {}],
    ['set_sidebar', { sidebar: { shown: false, width: 18.5 } }],
  ]);
});
