// The App's Event flows: creating, opening, editing and deleting Events, run
// against the fake core with a stand-in grid (see StubGrid.svelte).
// What a change does to the Events is the core's, tested at the core
// interface; these tests check the calls made, and that the window follows
// the "Occurrences changed" they emit as the core would.
import { screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, expect, test, vi } from 'vitest';
import hostile from '../fixtures/hostile-event.json';
import type {
  ExceptionCounts,
  OccurrenceDetails,
  Occurrence,
  Repeat,
  StructuredText,
  ShownTimes,
  Undone,
} from './core/types';
import {
  caldavAccount,
  calendar,
  event,
  firstLaunch,
  occurrence,
  occurrencesChanged,
  seriesDetails,
  seriesIdentity,
} from './test/answers';
import { samples } from './core/samples.generated';
import { failure, first, settled, type FakeCore } from './test/fakeCore';
import { eventEntryId, occurrenceReference, snapshotId } from './test/ids';
import { stubGrid } from './test/stubGrid';
import { showApp } from './test/showApp';

vi.mock('./lib/CalendarGrid.svelte', () => import('./test/StubGrid.svelte'));

afterEach(() => vi.useRealTimers());

const monday: ShownTimes = {
  kind: 'timed',
  start: '2026-10-05T09:00:00',
  end: '2026-10-05T10:30:00',
};
const later: ShownTimes = {
  kind: 'timed',
  start: '2026-10-06T14:00:00',
  end: '2026-10-06T15:30:00',
};
const home = calendar({ name: 'Home' });
/** The Snapshot of the counts the fake core answers. */
const counted = first<ExceptionCounts>(samples.ExceptionCounts).snapshot;
const locked = calendar({ name: 'Holidays', readOnly: true });

/** The user selects a slot in the grid, as FullCalendar reports it. */
async function selectSlot(shownTimes: ShownTimes) {
  stubGrid.props!.onselectslot!(shownTimes);
  await tick();
}

/** Opens the Occurrence titled `title`, whose Event the core reads as `opened`. */
async function openOccurrence(
  user: ReturnType<typeof userEvent.setup>,
  core: FakeCore,
  opened: OccurrenceDetails,
  title = opened.title,
) {
  core.answer('occurrenceDetails', opened);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await user.click(await within(grid).findByRole('button', { name: title }));
  return screen.findByRole('dialog', { name: title });
}

test('selecting a slot opens the editor with that time, and saving creates the Event', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });

  await selectSlot(monday);
  const editor = screen.getByRole('dialog', { name: 'New event' });
  expect(within(editor).getByLabelText('Start date')).toHaveValue('2026-10-05');
  expect(within(editor).getByLabelText('Start time')).toHaveValue('09:00');
  expect(within(editor).getByLabelText('End time')).toHaveValue('10:30');
  await user.type(within(editor).getByRole('textbox', { name: 'Title' }), 'Dentist{Enter}');

  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(core.callsOf('createEvent')).toEqual([
    [expect.objectContaining({ calendarId: home.id, title: 'Dentist', shownTimes: monday })],
  ]);
  occurrencesChanged(
    core,
    [home],
    [event({ calendarId: home.id, title: 'Dentist', shownTimes: monday })],
  );
  expect(await within(grid).findByRole('button', { name: 'Dentist' })).toBeInTheDocument();
});

test('a selection of whole days creates an all-day Event', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);

  await selectSlot({ kind: 'allDay', start: '2026-10-07', end: '2026-10-09' });
  expect(screen.getByRole('checkbox', { name: 'All day' })).toBeChecked();
  expect(screen.getByLabelText('End date')).toHaveValue('2026-10-08');
  await user.click(screen.getByRole('button', { name: 'Save' }));

  await waitFor(() =>
    expect(core.callsOf('createEvent')).toEqual([
      [
        expect.objectContaining({
          shownTimes: { kind: 'allDay', start: '2026-10-07', end: '2026-10-09' },
        }),
      ],
    ]),
  );
});

test('the editor offers only writable Calendars, the first shown one first', async () => {
  const core = firstLaunch({
    calendars: [calendar({ name: 'Hidden', shown: false }), locked, home],
  });
  await showApp(core);

  await selectSlot(monday);

  const choice = screen.getByRole('combobox', { name: 'Calendar' });
  expect(
    within(choice)
      .getAllByRole('option')
      .map((option) => option.textContent),
  ).toEqual(['Hidden', 'Home']);
  expect(choice).toHaveDisplayValue('Home');
});

test('without a writable Calendar, creating points to the + next to the Local Account', async () => {
  const user = userEvent.setup();
  await showApp(firstLaunch({ calendars: [locked] }));

  await selectSlot(monday);
  const hint = screen.getByRole('dialog', { name: 'No calendar for new events' });
  expect(hint).toHaveTextContent(
    'Create a calendar first with the + next to “Local” in the sidebar.',
  );
  await user.click(within(hint).getByRole('button', { name: 'OK' }));
  await user.keyboard('c');

  expect(screen.getByRole('dialog', { name: 'No calendar for new events' })).toBeInTheDocument();
  expect(screen.queryByRole('dialog', { name: 'New event' })).toBeNull();
});

test('c creates an Event at the next full hour', async () => {
  vi.useFakeTimers({ now: new Date(2026, 9, 3, 14, 20), shouldAdvanceTime: true });
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  await showApp(firstLaunch({ calendars: [home] }));

  await user.keyboard('c');

  const editor = screen.getByRole('dialog', { name: 'New event' });
  expect(within(editor).getByLabelText('Start date')).toHaveValue('2026-10-03');
  expect(within(editor).getByLabelText('Start time')).toHaveValue('15:00');
  expect(within(editor).getByLabelText('End time')).toHaveValue('16:00');
  expect(within(editor).getByRole('textbox', { name: 'Title' })).toHaveValue('');
});

test('c does nothing while typing or with a modifier', async () => {
  const user = userEvent.setup();
  await showApp(firstLaunch({ calendars: [home] }));

  await user.click(screen.getByRole('button', { name: 'New calendar' }));
  await user.type(screen.getByRole('textbox', { name: 'Name' }), 'calendar');
  await user.keyboard('{Escape}');
  await user.keyboard('{Control>}c{/Control}');

  expect(screen.queryByRole('dialog')).toBeNull();
});

test('an Event’s details show its title, time, location, description and Calendar', async () => {
  const user = userEvent.setup();
  const dentist = event({
    calendarId: home.id,
    title: 'Dentist',
    shownTimes: monday,
    location: 'Main Street 1',
    description: 'Bring the card',
  });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);

  const details = await openOccurrence(user, core, dentist);

  expect(core.callsOf('occurrenceDetails')).toEqual([[dentist.reference.identity]]);
  expect(details).toHaveTextContent('Monday, October 5, 2026');
  expect(details).toHaveTextContent('9:00');
  expect(details).toHaveTextContent('10:30');
  expect(details).toHaveTextContent('Main Street 1');
  expect(details).toHaveTextContent('Bring the card');
  expect(details).toHaveTextContent('Home');
  expect(
    within(screen.getByRole('list', { name: 'Grid' })).getByRole('button', { name: 'Dentist' }),
  ).toHaveAttribute('aria-current', 'true');
});

test('the details of an Event that had no time zone say which zone FreeCal gave it', async () => {
  const user = userEvent.setup();
  const floating = event({
    calendarId: home.id,
    title: 'Floating',
    shownTimes: monday,
    pinnedZone: 'Europe/Berlin',
  });
  const zoned = event({ calendarId: home.id, title: 'Zoned', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [floating, zoned] });
  await showApp(core);

  const floatingDetails = await openOccurrence(user, core, floating);
  expect(floatingDetails).toHaveTextContent(
    'The original has no time zone, so FreeCal uses Europe/Berlin.',
  );
  await user.click(within(floatingDetails).getByRole('button', { name: 'Close' }));

  const zonedDetails = await openOccurrence(user, core, zoned);
  expect(zonedDetails).not.toHaveTextContent('no time zone');
});

test('the details of an Event with an Unsent Change say it isn’t synced yet, and why', async () => {
  const user = userEvent.setup();
  const account = caldavAccount('ada');
  const team = calendar({ accountId: account.id, name: 'Team' });
  const waiting = event({
    calendarId: team.id,
    title: 'Waiting',
    shownTimes: monday,
    unsentChange: { since: '2026-10-03T10:00:00Z', sendFailure: { kind: 'serverChanged' } },
  });
  const sent = event({ calendarId: team.id, title: 'Sent', shownTimes: later });
  const core = firstLaunch({ accounts: [account], calendars: [team], events: [waiting, sent] });
  await showApp(core);

  const details = await openOccurrence(user, core, waiting);
  expect(details).toHaveTextContent('Not yet synced: the event was changed on the server');

  // The Account's reason comes first, and the details follow it.
  const offline = { status: { kind: 'offline' }, lastSync: null, unsentChanges: 1 } as const;
  core.answer('syncStatuses', {
    overall: { state: { kind: 'offline' }, lastSync: null },
    accounts: [{ accountId: account.id, report: offline }],
    calendars: [],
  });
  core.emit({ kind: 'accountSyncStatusChanged', accountId: account.id, report: offline });
  await waitFor(() => expect(details).toHaveTextContent('Not yet synced: offline'));
  await user.click(within(details).getByRole('button', { name: 'Close' }));

  expect(await openOccurrence(user, core, sent)).not.toHaveTextContent('Not yet synced');
});

test('an Event of a Read-only Calendar can’t be edited or deleted, and has its History', async () => {
  const user = userEvent.setup();
  const fixed = event({ calendarId: locked.id, title: 'Fixed', shownTimes: monday });
  const core = firstLaunch({ calendars: [locked], events: [fixed] });
  await showApp(core);

  const details = await openOccurrence(user, core, fixed);

  expect(
    within(details)
      .getAllByRole('button')
      .map((button) => button.getAttribute('aria-label')),
  ).toEqual(['History', 'Close']);
  expect(within(details).getByText('Can’t be changed: its calendar is read-only.')).toBeVisible();
});

test('an Event with guests can’t be edited or deleted, has its History, and says where to edit it', async () => {
  const user = userEvent.setup();
  const meeting = event({
    calendarId: home.id,
    title: 'Meeting',
    shownTimes: monday,
    hasGuests: true,
  });
  const core = firstLaunch({ calendars: [home], events: [meeting] });
  await showApp(core);

  const details = await openOccurrence(user, core, meeting);

  expect(
    within(details)
      .getAllByRole('button')
      .map((button) => button.getAttribute('aria-label')),
  ).toEqual(['History', 'Close']);
  expect(
    within(details).getByText(
      'Has guests, so it can’t be changed in FreeCal. Edit it in Google or on its server for now.',
    ),
  ).toBeVisible();
  expect(within(details).queryByText(/calendar is read-only/)).toBeNull();
});

test('an Event with a Round-Trip Loss says what a change may remove, and can be edited and deleted', async () => {
  const user = userEvent.setup();
  const lossy = event({
    calendarId: home.id,
    title: 'Lossy',
    shownTimes: monday,
    roundTripLoss: true,
  });
  const whole = event({ calendarId: home.id, title: 'Whole', shownTimes: later });
  const core = firstLaunch({ calendars: [home], events: [lossy, whole] });
  await showApp(core);

  const details = await openOccurrence(user, core, lossy);

  expect(
    within(details).getByText(
      'FreeCal couldn’t read everything in this event. Changing it here may remove data that other apps stored in it.',
    ),
  ).toBeVisible();
  expect(within(details).getByRole('button', { name: 'Edit' })).toBeEnabled();
  expect(within(details).getByRole('button', { name: 'Delete' })).toBeEnabled();
  await user.click(within(details).getByRole('button', { name: 'Close' }));

  expect(await openOccurrence(user, core, whole)).not.toHaveTextContent('couldn’t read everything');
});

test('the details offer History, Edit, Delete and Close as icons with tooltips, ✕ focused', async () => {
  const user = userEvent.setup();
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);

  const details = await openOccurrence(user, core, dentist);

  const buttons = within(details).getAllByRole('button');
  expect(buttons.map((button) => [button.getAttribute('aria-label'), button.title])).toEqual([
    ['History', 'History'],
    ['Edit', 'Edit'],
    ['Delete', 'Delete'],
    ['Close', 'Close'],
  ]);
  expect(buttons.every((button) => button.querySelector('svg'))).toBe(true);
  expect(within(details).getByRole('button', { name: 'Close' })).toHaveFocus();
  expect(within(details).queryByText(/read-only/)).toBeNull();
});

test('History lists the Event’s versions newest first, old values as text, with no undo', async () => {
  const user = userEvent.setup();
  const fixed = event({ calendarId: locked.id, title: 'Retro', shownTimes: monday });
  const core = firstLaunch({ calendars: [locked], events: [fixed] });
  core.answer('eventHistory', [
    {
      madeAt: '2026-10-02T09:30:00Z',
      origin: { kind: 'incomingSync' },
      ofRecurringEvent: false,
      change: {
        kind: 'changed',
        changes: [
          { group: 'title', before: '<b>standup</b>', after: 'Retro' },
          { group: 'location', before: '', after: 'Room 4' },
          { group: 'unshown', of: 'description' },
          { group: 'unimplemented' },
        ],
      },
    },
    {
      madeAt: '2026-10-01T12:00:00Z',
      origin: { kind: 'userAction', action: 'edited' },
      ofRecurringEvent: false,
      change: {
        kind: 'changed',
        changes: [
          {
            group: 'description',
            before: 'Agenda\nRoom 4, 2nd floor\nBring notes\nCoffee',
            after: 'Agenda\nRoom 12, 3rd floor\nBring notes\nCoffee',
          },
        ],
      },
    },
    {
      madeAt: '2026-10-01T10:00:00Z',
      origin: { kind: 'import' },
      ofRecurringEvent: false,
      change: { kind: 'changed', changes: [] },
    },
    {
      madeAt: '2026-10-01T09:00:00Z',
      origin: { kind: 'redo' },
      ofRecurringEvent: false,
      change: { kind: 'deleted' },
    },
    {
      madeAt: '2026-10-01T08:00:00Z',
      origin: { kind: 'undo' },
      ofRecurringEvent: false,
      change: { kind: 'appeared', title: '<b>standup</b>' },
    },
    {
      madeAt: '2026-09-30T08:00:00Z',
      origin: { kind: 'userAction', action: 'deleted' },
      ofRecurringEvent: true,
      change: { kind: 'deleted' },
    },
    {
      madeAt: '2026-09-29T08:00:00Z',
      origin: { kind: 'userAction', action: 'movedBetweenCalendars' },
      ofRecurringEvent: false,
      change: { kind: 'appeared', title: 'Standup' },
    },
    {
      madeAt: '2026-09-28T08:00:00Z',
      origin: { kind: 'userAction', action: 'movedBetweenCalendars' },
      ofRecurringEvent: false,
      change: { kind: 'deleted' },
    },
  ]);
  await showApp(core);

  const details = await openOccurrence(user, core, fixed);
  const button = within(details).getByRole('button', { name: 'History' });
  expect(button).toHaveAttribute('aria-expanded', 'false');
  await user.click(button);

  const history = await within(details).findByRole('region', {
    name: 'History of “\u2068Retro\u2069”',
  });
  expect(core.callsOf('eventHistory')).toEqual([[fixed.reference.identity.event]]);
  expect(button).toHaveAttribute('aria-expanded', 'true');
  const lines = within(history).getAllByRole('listitem');
  expect(
    within(lines[0])
      .getAllByRole('definition')
      .map((value) => [value.previousElementSibling?.textContent, value.textContent]),
  ).toEqual([
    ['Title', '<b>standup</b> → Retro'],
    ['Location', 'none → Room 4'],
    ['Description', 'changed in details FreeCal doesn’t show'],
    ['Other', 'changed in fields FreeCal doesn’t show'],
  ]);
  // Of a long description only the lines that changed, old above new.
  const description = within(lines[1]).getByRole('definition');
  expect([...description.children].map((part) => [part.tagName, part.textContent?.trim()])).toEqual(
    [
      ['SPAN', '…'],
      ['DEL', 'Room 4, 2nd floor'],
      ['INS', '→ Room 12, 3rd floor'],
      ['SPAN', '…'],
    ],
  );
  expect(lines.map((line) => line.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
    expect.stringMatching(/Changes from the server Title/),
    expect.stringMatching(/Changed Description/),
    expect.stringMatching(/Imported No change in what FreeCal shows$/),
    expect.stringMatching(/Redone Removed from the calendar$/),
    expect.stringMatching(/Undone “\u2068<b>standup<\/b>\u2069”$/),
    expect.stringMatching(/Deleted All occurrences Removed from the calendar$/),
    expect.stringMatching(/Moved from another calendar “\u2068Standup\u2069”$/),
    expect.stringMatching(/Moved to another calendar Removed from the calendar$/),
  ]);
  expect(history.querySelector('b')).toBeNull();
  expect(within(history).queryByRole('button')).toBeNull();
  expect(history).not.toHaveTextContent('single occurrences');

  await user.click(button);
  expect(within(details).queryByRole('region')).toBeNull();
});

test('a Recurring Event’s History says where single Occurrences’ changes are', async () => {
  const user = userEvent.setup();
  const { core, details } = await openYoga(user, 1);
  core.answer('eventHistory', [
    {
      madeAt: '2026-10-01T08:00:00Z',
      origin: { kind: 'userAction', action: 'created' },
      ofRecurringEvent: false,
      change: { kind: 'appeared', title: 'Yoga' },
    },
  ]);
  await user.click(within(details).getByRole('button', { name: 'History' }));
  const history = await within(details).findByRole('region', {
    name: 'History of “\u2068Yoga\u2069”',
  });
  await within(history).findByRole('listitem');
  expect(history).toHaveTextContent('Changes to single occurrences are in their own History.');
});

test('a shown History is read again when the Snapshot that made its Event changes, and stays hidden once hidden', async () => {
  const user = userEvent.setup();
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);
  const details = await openOccurrence(user, core, dentist);
  const button = within(details).getByRole('button', { name: 'History' });
  await user.click(button);
  await within(details).findByRole('region');

  core.answer('occurrenceDetails', { ...dentist });
  occurrencesChanged(core, [home], [dentist]);
  await waitFor(() => expect(core.callsOf('occurrenceDetails')).toHaveLength(2));
  await settled();
  expect(core.callsOf('eventHistory')).toHaveLength(1);

  core.answer('occurrenceDetails', { ...dentist, title: 'Dentist at 9', madeBy: snapshotId(2) });
  occurrencesChanged(core, [home], [{ ...dentist, title: 'Dentist at 9' }]);
  await waitFor(() => expect(core.callsOf('eventHistory')).toHaveLength(2));

  await user.click(button);
  const slow = core.pending('eventHistory');
  await user.click(button);
  await user.click(button);
  slow.resolve([]);
  await settled();
  expect(within(details).queryByRole('region')).toBeNull();
  expect(button).toHaveAttribute('aria-expanded', 'false');
});

test('History says when it couldn’t be read', async () => {
  const user = userEvent.setup();
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  core.answer('eventHistory', failure({ code: 'eventNotFound' }));
  await showApp(core);

  const details = await openOccurrence(user, core, dentist);
  await user.click(within(details).getByRole('button', { name: 'History' }));

  expect(await within(details).findByRole('alert')).toHaveTextContent(
    /^Couldn’t read the history: /,
  );
});

test('✕ and a click on the backdrop close the details', async () => {
  const user = userEvent.setup();
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);

  let details = await openOccurrence(user, core, dentist);
  await user.click(within(details).getByRole('button', { name: 'Close' }));
  expect(screen.queryByRole('dialog')).toBeNull();

  details = await openOccurrence(user, core, dentist);
  await user.click(within(details).getByText('Home'));
  expect(details).toBeInTheDocument();
  // The backdrop belongs to the dialog element itself; its content doesn't.
  await user.click(details);
  expect(screen.queryByRole('dialog')).toBeNull();
});

test('a click on the editor’s backdrop doesn’t close it', async () => {
  const user = userEvent.setup();
  await showApp(firstLaunch({ calendars: [home] }));

  await selectSlot(monday);
  const editor = screen.getByRole('dialog', { name: 'New event' });
  await user.click(editor);

  expect(editor).toBeInTheDocument();
});

test('editing an Event changes it, closes the editor and says so', async () => {
  const user = userEvent.setup();
  const lunch = event({ calendarId: home.id, title: 'Lunch', shownTimes: monday });
  const longLunch = { ...lunch, title: 'Long lunch' };
  const core = firstLaunch({ calendars: [home], events: [lunch] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  const details = await openOccurrence(user, core, lunch);

  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  const editor = screen.getByRole('dialog', { name: 'Edit event' });
  const title = within(editor).getByRole('textbox', { name: 'Title' });
  await user.clear(title);
  await user.type(title, 'Long lunch{Enter}');
  occurrencesChanged(core, [home], [longLunch]);

  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(screen.getByRole('status')).toHaveTextContent('Event changed');
  expect(core.callsOf('editEvent')).toEqual([
    [lunch.reference, expect.objectContaining({ title: 'Long lunch', shownTimes: monday })],
  ]);
  expect(await within(grid).findByRole('button', { name: 'Long lunch' })).toBeInTheDocument();
});

test('cancelling an edit returns to the unchanged details', async () => {
  const user = userEvent.setup();
  const lunch = event({ calendarId: home.id, title: 'Lunch', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [lunch] });
  await showApp(core);
  const details = await openOccurrence(user, core, lunch);

  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  await user.type(screen.getByRole('textbox', { name: 'Title' }), ' changed');
  await user.keyboard('{Escape}');
  await user.click(screen.getByRole('button', { name: 'Discard' }));

  expect(await screen.findByRole('dialog', { name: 'Lunch' })).toBeInTheDocument();
  expect(core.callsOf('editEvent')).toEqual([]);
});

test('deleting an Event deletes it at once and says so in the toast', async () => {
  const user = userEvent.setup();
  const doomed = event({ calendarId: home.id, title: 'Doomed', shownTimes: monday });
  const kept = event({ calendarId: home.id, title: 'Kept', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [doomed, kept] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  const details = await openOccurrence(user, core, doomed);

  await user.click(within(details).getByRole('button', { name: 'Delete' }));

  expect(screen.queryByRole('alertdialog')).toBeNull();
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(core.callsOf('deleteEvent')).toEqual([[doomed.reference]]);
  occurrencesChanged(core, [home], [kept]);
  await waitFor(() => expect(within(grid).queryByRole('button', { name: 'Doomed' })).toBeNull());
  expect(within(grid).getByRole('button', { name: 'Kept' })).toBeInTheDocument();
  const toast = screen.getByRole('status');
  expect(toast).toHaveTextContent('Event deleted');
  expect(within(toast).queryByRole('button', { name: /undo|redo/i })).toBeNull();
});

/** What the Undo of deleting an Event titled `title` from `home` reports. */
const undoneDelete = (title: string): Undone => ({
  takenBack: snapshotId(1),
  namedChange: {
    origin: { kind: 'userAction', action: 'deleted' },
    madeAt: '2026-10-03T08:00:00Z',
  },
  title,
  changed: [{ calendar: home.id, events: 1 }],
});

test('Ctrl+Z and Ctrl+Shift+Z undo and redo, but not while a dialog is open', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);
  core.answer('ctrlZ', { kind: 'undone', ...undoneDelete('Doomed') });
  core.answer('redo', {
    kind: 'undone',
    ...undoneDelete('Doomed'),
    takenBack: snapshotId(2),
    namedChange: {
      origin: { kind: 'userAction', action: 'deleted' },
      madeAt: '2026-10-03T08:00:00Z',
    },
  });

  await user.keyboard('{Control>}z{/Control}');
  expect(await screen.findByRole('status')).toHaveTextContent('Undone: deleting “⁨Doomed⁩”.');
  expect(within(screen.getByRole('status')).getByRole('button', { name: 'Redo' })).toBeVisible();
  await user.keyboard('{Control>}{Shift>}Z{/Shift}{/Control}');
  await waitFor(() =>
    expect(screen.getByRole('status')).toHaveTextContent('Redone: deleting “⁨Doomed⁩”.'),
  );
  expect(within(screen.getByRole('status')).queryByRole('button', { name: 'Redo' })).toBeNull();

  await user.keyboard('{Control>},{/Control}');
  expect(screen.getByRole('dialog', { name: 'Settings' })).toBeInTheDocument();
  await user.keyboard('{Control>}z{/Control}');

  expect(core.callsOf('ctrlZ')).toHaveLength(1);
  expect(core.callsOf('redo')).toHaveLength(1);
});

test('the toast’s Redo redoes the Undo it reports', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);
  core.answer('ctrlZ', { kind: 'undone', ...undoneDelete('Doomed') });
  core.answer('redo', {
    kind: 'undone',
    ...undoneDelete('Doomed'),
    takenBack: snapshotId(2),
    namedChange: {
      origin: { kind: 'userAction', action: 'deleted' },
      madeAt: '2026-10-03T08:00:00Z',
    },
  });
  await user.keyboard('{Control>}z{/Control}');

  await user.click(await screen.findByRole('button', { name: 'Redo' }));

  await waitFor(() =>
    expect(screen.getByRole('status')).toHaveTextContent('Redone: deleting “⁨Doomed⁩”.'),
  );
  expect(core.callsOf('redo')).toEqual([[]]);
});

test('a blocked Undo says why in a toast that stays, with a hostile title as text', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);
  core.answer('ctrlZ', {
    kind: 'blocked',
    reason: { kind: 'changedOnServer', title: hostile.title },
  });

  await user.keyboard('{Control>}z{/Control}');

  const toast = await screen.findByRole('status');
  expect(toast.textContent).toContain(
    `Can’t undo: “\u2068${hostile.title}\u2069” was changed on the server since.`,
  );
  expect(toast.querySelector('b, i, img, script, a')).toBeNull();
  expect(within(toast).queryByRole('button', { name: 'Redo' })).toBeNull();
});

test('“Occurrences changed” re-fetches the visible range and keeps the open Event', async () => {
  const user = userEvent.setup();
  const standup = event({ calendarId: home.id, title: 'Standup', shownTimes: monday });
  const moved = { ...standup, title: 'Standup (moved)' };
  const core = firstLaunch({ calendars: [home], events: [standup] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await openOccurrence(user, core, standup);

  // A change made elsewhere, such as a sync, that the core signals.
  core.answer('occurrenceDetails', moved);
  occurrencesChanged(
    core,
    [home],
    [moved, event({ calendarId: home.id, title: 'Retro', shownTimes: monday })],
  );

  expect(await within(grid).findByRole('button', { name: 'Retro' })).toBeInTheDocument();
  expect(await screen.findByRole('dialog', { name: 'Standup (moved)' })).toBeInTheDocument();
  expect(within(grid).getByRole('button', { name: 'Standup (moved)' })).toHaveAttribute(
    'aria-current',
    'true',
  );
});

test('the open details close when their Event is deleted elsewhere', async () => {
  const user = userEvent.setup();
  const gone = event({ calendarId: home.id, title: 'Gone', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [gone] });
  await showApp(core);
  await openOccurrence(user, core, gone);

  core.answer('occurrenceDetails', failure({ code: 'eventNotFound' }));
  occurrencesChanged(core, [home], []);

  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
});

test('a sync that changes the open editor’s Event says so at once, and leaves the draft to copy', async () => {
  const user = userEvent.setup();
  const plan = event({ calendarId: home.id, title: 'Plan', shownTimes: monday });
  const theirs = { ...plan, title: 'Their plan' };
  const core = firstLaunch({ calendars: [home], events: [plan] });
  await showApp(core);
  await user.click(
    within(await openOccurrence(user, core, plan)).getByRole('button', { name: 'Edit' }),
  );
  const title = screen.getByRole('textbox', { name: 'Title' });
  await user.clear(title);
  await user.type(title, 'My plan');

  core.answer('isReadCurrent', false);
  core.answer('occurrenceDetails', theirs);
  occurrencesChanged(core, [home], [theirs]);

  expect(await screen.findByRole('alert')).toHaveTextContent(
    '“⁨Plan⁩” was changed meanwhile, so it can’t be saved. Copy what you need, then cancel.',
  );
  expect(screen.getByRole('button', { name: 'Save' })).toBeDisabled();
  expect(title).toHaveValue('My plan');
  await user.type(title, ', edited');
  expect(title).toHaveValue('My plan, edited');
  expect(core.callsOf('editEvent')).toEqual([]);

  await user.click(screen.getByRole('button', { name: 'Cancel' }));
  // Straight back to the details, as they are now.
  expect(await screen.findByRole('dialog', { name: 'Their plan' })).toBeInTheDocument();
  expect(screen.queryByRole('alertdialog')).toBeNull();
});

test('a change to another Event leaves the open editor as it is', async () => {
  const user = userEvent.setup();
  const plan = event({ calendarId: home.id, title: 'Plan', shownTimes: monday });
  const other = event({ calendarId: home.id, title: 'Other', shownTimes: later });
  const core = firstLaunch({ calendars: [home], events: [plan, other] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await user.click(
    within(await openOccurrence(user, core, plan)).getByRole('button', { name: 'Edit' }),
  );
  await user.type(screen.getByRole('textbox', { name: 'Title' }), ' B');

  occurrencesChanged(core, [home], [plan, { ...other, title: 'Another' }]);
  await within(grid).findByRole('button', { name: 'Another' });

  expect(core.callsOf('isReadCurrent').at(-1)).toEqual([plan.reference]);
  expect(screen.queryByRole('alert')).toBeNull();
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await waitFor(() =>
    expect(core.callsOf('editEvent')).toEqual([
      [plan.reference, expect.objectContaining({ title: 'Plan B' })],
    ]),
  );
});

test('a change while the Scope Prompt is open over the editor closes it and says so', async () => {
  const user = userEvent.setup();
  const { core, details } = await openYoga(user, 1);
  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  await user.type(screen.getByRole('textbox', { name: 'Title' }), ' 2');
  await user.click(screen.getByRole('button', { name: 'Save' }));
  await screen.findByRole('dialog', { name: 'Change a recurring event' });

  core.answer('isReadCurrent', false);
  core.emit({ kind: 'calendarsChanged' });

  expect(await screen.findByRole('alert')).toHaveTextContent(
    '“⁨Yoga⁩” was changed meanwhile, so it can’t be saved.',
  );
  expect(screen.queryByRole('dialog', { name: 'Change a recurring event' })).toBeNull();
  expect(core.callsOf('editOccurrence')).toEqual([]);

  await user.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  expect(screen.queryByRole('alertdialog')).toBeNull();
});

test('a stale drag or resize asks to try again and leaves the grid as stored', async () => {
  const markup = event({ calendarId: home.id, title: '<b>Dentist</b>', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [markup] });
  await showApp(core);
  core.answer('rescheduleEvent', failure({ code: 'changedSinceRead', meanwhile: 'changed' }));

  await expect(
    stubGrid.props!.onreschedule!(markup.reference, markup.title, later),
  ).rejects.toBeDefined();

  expect(await screen.findByRole('status')).toHaveTextContent(
    '“⁨<b>Dentist</b>⁩” was changed meanwhile. Please try again.',
  );
  expect(screen.queryByRole('alert')).toBeNull();
  expect(stubGrid.props!.occurrences[0]?.shownTimes).toEqual(monday);
});

test('a stale delete closes the details and asks to try again', async () => {
  const user = userEvent.setup();
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);
  const details = await openOccurrence(user, core, dentist);
  core.answer('deleteEvent', failure({ code: 'changedSinceRead', meanwhile: 'changed' }));

  await user.click(within(details).getByRole('button', { name: 'Delete' }));

  expect(await screen.findByRole('status')).toHaveTextContent(
    '“⁨Dentist⁩” was changed meanwhile. Please try again.',
  );
  expect(screen.queryByRole('dialog')).toBeNull();
});

test('hiding a Calendar asks the core, and the grid follows “Calendars changed”', async () => {
  const user = userEvent.setup();
  const work = calendar({ name: 'Work' });
  const atHome = event({ calendarId: home.id, title: 'At home', shownTimes: monday });
  const atWork = event({ calendarId: work.id, title: 'At work', shownTimes: monday });
  const core = firstLaunch({ calendars: [home, work], events: [atHome, atWork] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await within(grid).findByRole('button', { name: 'At work' });

  await user.click(screen.getByRole('switch', { name: 'Work' }));
  expect(core.callsOf('setCalendarShown')).toEqual([[work.id, false]]);
  core.answer('listCalendars', [home, { ...work, shown: false }]);
  core.answer('listOccurrences', [occurrence(atHome)]);
  core.emit({ kind: 'calendarsChanged' });

  await waitFor(() => expect(within(grid).queryByRole('button', { name: 'At work' })).toBeNull());
  expect(within(grid).getByRole('button', { name: 'At home' })).toBeInTheDocument();
});

test('a link whose text is its URL opens straight away', async () => {
  const user = userEvent.setup();
  const url = 'https://example.org/plain';
  const linked = event({
    calendarId: home.id,
    title: 'Linked',
    shownTimes: monday,
    description: { paragraphs: [[{ kind: 'link', text: url, url }]], text: url },
  });
  const core = firstLaunch({ calendars: [home], events: [linked] });
  await showApp(core);
  const details = await openOccurrence(user, core, linked);

  await user.click(within(details).getByRole('button', { name: url }));

  expect(core.callsOf('openLink')).toEqual([[url]]);
});

test('a link in the location opens like one in the description', async () => {
  const user = userEvent.setup();
  const url = 'https://zoom.us/j/123';
  const call = event({
    calendarId: home.id,
    title: 'Call',
    shownTimes: monday,
    location: {
      paragraphs: [
        [
          { kind: 'text', text: 'Zoom: ' },
          { kind: 'link', text: url, url },
        ],
      ],
      text: `Zoom: ${url}`,
    },
  });
  const core = firstLaunch({ calendars: [home], events: [call] });
  await showApp(core);
  const details = await openOccurrence(user, core, call);

  expect(details).toHaveTextContent(`Zoom: ${url}`);
  await user.click(within(details).getByRole('button', { name: url }));

  expect(core.callsOf('openLink')).toEqual([[url]]);
});

test('a link whose text differs from its URL asks first', async () => {
  const user = userEvent.setup();
  const url = 'https://example.com/agenda';
  const linked = event({
    calendarId: home.id,
    title: 'Linked',
    shownTimes: monday,
    description: { paragraphs: [[{ kind: 'link', text: 'the agenda', url }]], text: '' },
  });
  const core = firstLaunch({ calendars: [home], events: [linked] });
  await showApp(core);
  const details = await openOccurrence(user, core, linked);

  await user.click(within(details).getByRole('button', { name: 'the agenda' }));
  const ask = screen.getByRole('alertdialog', { name: 'Open this link?' });
  expect(ask).toHaveTextContent(`Open ${url} in your browser?`);
  await user.click(within(ask).getByRole('button', { name: 'Cancel' }));
  expect(core.callsOf('openLink')).toEqual([]);
  expect(screen.getByRole('dialog', { name: 'Linked' })).toBeInTheDocument();

  await user.click(within(details).getByRole('button', { name: 'the agenda' }));
  await user.click(screen.getByRole('button', { name: 'Open' }));
  expect(core.callsOf('openLink')).toEqual([[url]]);
});

test('the hostile Event goes through the grid, its details and the editor as text', async () => {
  const user = userEvent.setup();
  const hostileHtml = event({
    calendarId: home.id,
    title: 'Hostile',
    shownTimes: monday,
    location: hostile.expected.location as StructuredText,
    description: hostile.expected.html as StructuredText,
    pinnedZone: hostile.pinnedZone,
  });
  const hostileTitle = event({
    calendarId: home.id,
    title: hostile.title,
    shownTimes: monday,
    description: hostile.expected.plainText as StructuredText,
  });
  const core = firstLaunch({ calendars: [home], events: [hostileHtml, hostileTitle] });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await within(grid).findByRole('button', { name: /onerror/ });
  const details = await openOccurrence(user, core, hostileHtml);

  expect(details).toHaveTextContent(hostile.location);
  expect(details).toHaveTextContent(hostile.expected.pinnedZoneNote);
  expect(details).toHaveTextContent('click me');
  // Disallowed links are plain text; only the core's link pieces are links.
  for (const text of ['click me', 'passwords', 'data:text/html', 'javascript:']) {
    expect(within(details).queryByRole('button', { name: new RegExp(text) })).toBeNull();
  }
  expect(
    within(details).getByRole('button', { name: 'https://meet.example.com/abc' }),
  ).toBeInTheDocument();
  expect(within(details).getByRole('button', { name: 'the agenda' })).toHaveAttribute(
    'title',
    'https://example.com/agenda',
  );
  expect(document.querySelector('img, script, b, i, p > p')).toBeNull();

  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  expect(screen.getByRole('textbox', { name: 'Description' })).toHaveValue(
    hostile.expected.html.text,
  );
  expect(screen.getByRole('textbox', { name: 'Location' })).toHaveValue(hostile.location);
  await user.click(screen.getByRole('button', { name: 'Save' }));
  // Untouched, the fields go back to the core as they came.
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(core.callsOf('editEvent')).toEqual([
    [
      hostileHtml.reference,
      expect.objectContaining({
        title: 'Hostile',
        location: hostile.location,
        description: hostile.expected.html.text,
      }),
    ],
  ]);

  await openOccurrence(user, core, hostileTitle, hostile.title.replace(/\r\n/g, ' '));
  expect(document.querySelector('img, script, b, i')).toBeNull();
});

test('dragging an Event to another time reschedules it through the core', async () => {
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);

  await stubGrid.props!.onreschedule!(dentist.reference, dentist.title, later);

  expect(core.callsOf('rescheduleEvent')).toEqual([[dentist.reference, later]]);
  occurrencesChanged(core, [home], [{ ...dentist, shownTimes: later }]);
  await waitFor(() => expect(stubGrid.props!.occurrences[0]?.shownTimes).toEqual(later));
});

test('a refused drag says why and tells the grid to put the Event back', async () => {
  const dentist = event({ calendarId: home.id, title: 'Dentist', shownTimes: monday });
  const core = firstLaunch({ calendars: [home], events: [dentist] });
  await showApp(core);
  core.answer('rescheduleEvent', failure({ code: 'localStoreFailed' }));

  await expect(
    stubGrid.props!.onreschedule!(dentist.reference, dentist.title, later),
  ).rejects.toBeDefined();

  expect(await screen.findByRole('alert')).toHaveTextContent(
    'The event couldn’t be moved: FreeCal’s database couldn’t be read or written',
  );
});

test('trying to drag an Event of a Read-only Calendar says why it can’t move', async () => {
  const fixed = event({ calendarId: locked.id, title: 'Fixed', shownTimes: monday });
  const core = firstLaunch({ calendars: [locked], events: [fixed] });
  await showApp(core);

  stubGrid.props!.onrefusedrag!(occurrence(fixed));

  expect(await screen.findByRole('status')).toHaveTextContent(
    '“⁨Fixed⁩” can’t be changed: its calendar “⁨Holidays⁩” is read-only.',
  );
  expect(core.callsOf('rescheduleEvent')).toEqual([]);
});

test('trying to drag an Event with guests says why it can’t move', async () => {
  const meeting = event({
    calendarId: home.id,
    title: 'Meeting',
    shownTimes: monday,
    hasGuests: true,
  });
  const core = firstLaunch({ calendars: [home], events: [meeting] });
  await showApp(core);

  stubGrid.props!.onrefusedrag!(occurrence(meeting));

  expect(await screen.findByRole('status')).toHaveTextContent(
    '“⁨Meeting⁩” has guests, so it can’t be changed in FreeCal. Edit it in Google or on its server for now.',
  );
  expect(core.callsOf('rescheduleEvent')).toEqual([]);
});

test('a refused drag of an Event with guests names a hostile Event as text', async () => {
  const fixed = event({
    calendarId: home.id,
    title: hostile.title,
    shownTimes: monday,
    hasGuests: true,
  });
  await showApp(firstLaunch({ calendars: [home], events: [fixed] }));

  stubGrid.props!.onrefusedrag!(occurrence(fixed));

  const toast = await screen.findByRole('status');
  expect(toast.querySelector('p')!.textContent).toBe(hostile.expected.hasGuestsDrag);
  expect(document.querySelector('img, script')).toBeNull();
});

test('a refused drag names a hostile Event and Calendar as text', async () => {
  const hostileCalendar = calendar({ name: hostile.calendarName, readOnly: true });
  const fixed = event({ calendarId: hostileCalendar.id, title: hostile.title, shownTimes: monday });
  await showApp(firstLaunch({ calendars: [hostileCalendar], events: [fixed] }));

  stubGrid.props!.onrefusedrag!(occurrence(fixed));

  const toast = await screen.findByRole('status');
  expect(toast.querySelector('p')!.textContent).toBe(hostile.expected.readOnlyDrag);
  expect(document.querySelector('img, script')).toBeNull();
});

test('the toast after undoing a delete names a hostile Event as text', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);
  core.answer('ctrlZ', { kind: 'undone', ...undoneDelete(hostile.title) });

  await user.keyboard('{Control>}z{/Control}');

  await waitFor(() =>
    expect(screen.getByRole('status').querySelector('p')!.textContent).toBe(
      hostile.expected.undoneDelete,
    ),
  );
  expect(document.querySelector('img, script')).toBeNull();
});

const weeklyThreeTimes: Repeat = {
  frequency: 'weekly',
  interval: 1,
  end: { kind: 'count', count: 3 },
};
/** Yoga, every Monday three times from October 5. */
const yoga = event({
  calendarId: home.id,
  title: 'Yoga',
  shownTimes: monday,
  repeat: weeklyThreeTimes,
});
/** The Occurrences of Yoga, as the core gives them. */
const yogaOccurrences = ['2026-10-05', '2026-10-12', '2026-10-19'].map((date) =>
  occurrence(yoga, {
    shownTimes: { kind: 'timed', start: `${date}T09:00:00`, end: `${date}T10:30:00` },
    identity: seriesIdentity(yoga, `${date}T09:00:00`),
  }),
);

/** The Occurrences the grid shows titled `title`, as its buttons. */
function occurrencesTitled(grid: HTMLElement, title: string) {
  return within(grid).queryAllByRole('button', { name: title });
}

/** Opens the details of Yoga's Occurrence `index`. */
async function openYoga(user: ReturnType<typeof userEvent.setup>, index: number) {
  const core = firstLaunch({ calendars: [home], events: yogaOccurrences });
  const opened = yogaOccurrences[index];
  core.answer('occurrenceDetails', {
    ...yoga,
    reference: opened.reference,
    shownTimes: opened.shownTimes,
  });
  await showApp(core);
  const grid = screen.getByRole('list', { name: 'Grid' });
  await waitFor(() => expect(occurrencesTitled(grid, 'Yoga')).toHaveLength(3));
  await user.click(occurrencesTitled(grid, 'Yoga')[index]);
  const details = await screen.findByRole('dialog', { name: 'Yoga' });
  return { core, grid, details };
}

test('an Occurrence of a Recurring Event opens with its own date and the repeat', async () => {
  const user = userEvent.setup();
  const { grid, details } = await openYoga(user, 1);

  expect(details).toHaveTextContent('Monday, October 12, 2026');
  expect(details).toHaveTextContent('Every week, 3 times');
  expect(occurrencesTitled(grid, 'Yoga').map((button) => button.ariaCurrent)).toEqual([
    'false',
    'true',
    'false',
  ]);
});

test('deleting an Occurrence asks, and “This event” deletes only that one', async () => {
  const user = userEvent.setup();
  const { core, grid, details } = await openYoga(user, 1);

  await user.click(within(details).getByRole('button', { name: 'Delete' }));
  const ask = screen.getByRole('alertdialog', { name: 'Delete a repeating event' });
  expect(ask).toHaveTextContent('Delete only this event, or all events it repeats with?');
  await user.click(within(ask).getByRole('button', { name: 'This event' }));

  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(core.callsOf('deleteOccurrence')).toEqual([[yogaOccurrences[1].reference]]);
  expect(core.callsOf('deleteEvent')).toEqual([]);
  occurrencesChanged(core, [home], [yogaOccurrences[0], yogaOccurrences[2]]);
  await waitFor(() => expect(occurrencesTitled(grid, 'Yoga')).toHaveLength(2));
});

test('“All events” deletes the whole Recurring Event, and Cancel keeps it', async () => {
  const user = userEvent.setup();
  const { core, details } = await openYoga(user, 2);

  await user.click(within(details).getByRole('button', { name: 'Delete' }));
  await user.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByRole('alertdialog')).toBeNull();
  await user.click(within(details).getByRole('button', { name: 'Delete' }));
  await user.click(
    within(screen.getByRole('alertdialog')).getByRole('button', { name: 'All events' }),
  );

  await waitFor(() =>
    expect(core.callsOf('deleteEvent')).toEqual([[yogaOccurrences[2].reference]]),
  );
  expect(core.callsOf('deleteOccurrence')).toEqual([]);
});

test('a new Event can repeat', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home] });
  await showApp(core);

  await selectSlot(monday);
  const editor = screen.getByRole('dialog', { name: 'New event' });
  await user.type(within(editor).getByRole('textbox', { name: 'Title' }), 'Yoga');
  await user.selectOptions(within(editor).getByRole('combobox', { name: 'Repeat' }), 'Daily');
  await user.click(within(editor).getByRole('button', { name: 'Save' }));

  await waitFor(() =>
    expect(core.callsOf('createEvent')).toEqual([
      [
        expect.objectContaining({
          repeat: { frequency: 'daily', interval: 1, end: { kind: 'never' } },
        }),
      ],
    ]),
  );
});

test('editing an Occurrence starts from its date, asks which events to change on Save, and closes the editor', async () => {
  const user = userEvent.setup();
  const { core, details } = await openYoga(user, 2);
  const pilates = { ...yogaOccurrences[2], title: 'Pilates' };

  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  const editor = screen.getByRole('dialog', { name: 'Edit event' });
  expect(within(editor).getByLabelText('Start date')).toHaveValue('2026-10-19');
  expect(within(editor).getByRole('combobox', { name: 'Repeat' })).toHaveDisplayValue('Weekly');
  const title = within(editor).getByRole('textbox', { name: 'Title' });
  await user.clear(title);
  await user.type(title, 'Pilates');
  await user.click(within(editor).getByRole('button', { name: 'Save' }));
  const prompt = await screen.findByRole('dialog', { name: 'Change a recurring event' });
  expect(prompt).toHaveTextContent(
    'Change only this event, this and following events, or all events?',
  );
  await user.click(within(prompt).getByRole('radio', { name: 'This and following events' }));
  // "Also change …" is ticked at first.
  await user.click(within(prompt).getByRole('button', { name: 'Change' }));

  expect(core.callsOf('editOccurrence')).toEqual([
    [
      occurrenceReference(seriesIdentity(yoga, '2026-10-19T09:00:00'), 'ofTheRule'),
      { scope: 'thisAndFollowing', snapshot: counted, exceptionsToo: true, removeDropped: true },
      expect.objectContaining({ title: 'Pilates', shownTimes: yogaOccurrences[2].shownTimes }),
    ],
  ]);
  occurrencesChanged(core, [home], [...yogaOccurrences.slice(0, 2), pilates]);
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  expect(screen.getByRole('status')).toHaveTextContent('Event changed');
  expect(
    await within(screen.getByRole('list', { name: 'Grid' })).findByRole('button', {
      name: 'Pilates',
    }),
  ).toBeInTheDocument();
});

test('dropping an Occurrence asks which events to move, and moves them through the core', async () => {
  const core = firstLaunch({ calendars: [home], events: yogaOccurrences });
  await showApp(core);
  const moved: ShownTimes = {
    kind: 'timed',
    start: '2026-10-13T14:00:00',
    end: '2026-10-13T15:30:00',
  };

  const dropped = stubGrid.props!.onreschedule!(
    occurrenceReference(seriesIdentity(yoga, '2026-10-12T09:00:00'), 'ofTheRule'),
    'Yoga',
    moved,
  );
  const prompt = await screen.findByRole('dialog', { name: 'Change a recurring event' });
  expect(prompt).toHaveTextContent(
    'Move only this event, this and following events, or all events?',
  );
  within(prompt).getByRole('button', { name: 'Move' }).click();
  await dropped;

  expect(core.callsOf('rescheduleOccurrence')).toEqual([
    [
      occurrenceReference(seriesIdentity(yoga, '2026-10-12T09:00:00'), 'ofTheRule'),
      { scope: 'this' },
      moved,
    ],
  ]);
  expect(core.callsOf('rescheduleEvent')).toEqual([]);
});

test('a Recurring Event whose rule the editor can’t show still asks which Occurrences Delete deletes', async () => {
  const user = userEvent.setup();
  const hourly = event({
    calendarId: home.id,
    title: 'Hourly',
    shownTimes: monday,
    kind: 'ofTheRule',
  });
  const shown = occurrence(hourly, { identity: seriesIdentity(hourly, '2026-10-05T09:00:00') });
  const core = firstLaunch({ calendars: [home], events: [shown] });
  await showApp(core);
  const details = await openOccurrence(
    user,
    core,
    seriesDetails(hourly, '2026-10-05T09:00:00', monday),
  );

  await user.click(within(details).getByRole('button', { name: 'Delete' }));
  const ask = screen.getByRole('alertdialog', { name: 'Delete a repeating event' });
  expect(within(ask).getByRole('button', { name: 'This event' })).toBeInTheDocument();
});

/**
 * Yoga's Occurrences with Tuesday's Exception, which names no Occurrence
 * of Yoga's rule: an Event of the kind single.
 */
const tuesday = event({
  calendarId: home.id,
  title: 'Yoga on Tuesday',
  shownTimes: { kind: 'timed', start: '2026-10-13T09:00:00', end: '2026-10-13T10:30:00' },
  kind: 'single',
  repeatEditable: false,
  apart: 'namesNoOccurrence',
});
const withTuesday = [...yogaOccurrences, occurrence(tuesday)];

test('an Exception naming no Occurrence edits alone, without a repeat and without asking', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home], events: withTuesday });
  await showApp(core);
  const details = await openOccurrence(user, core, tuesday);

  await user.click(within(details).getByRole('button', { name: 'Edit' }));
  const editor = screen.getByRole('dialog', { name: 'Edit event' });
  expect(within(editor).queryByRole('combobox', { name: 'Repeat' })).toBeNull();
  const title = within(editor).getByRole('textbox', { name: 'Title' });
  await user.clear(title);
  await user.type(title, 'Pilates');
  await user.click(within(editor).getByRole('button', { name: 'Save' }));

  await waitFor(() =>
    expect(core.callsOf('editEvent')).toEqual([
      [tuesday.reference, expect.objectContaining({ title: 'Pilates' })],
    ]),
  );
  expect(screen.queryByRole('dialog', { name: 'Change a recurring event' })).toBeNull();
  expect(core.callsOf('exceptionCounts')).toEqual([]);
  expect(core.callsOf('editOccurrence')).toEqual([]);
});

test('an Exception naming no Occurrence is deleted alone without asking', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home], events: withTuesday });
  await showApp(core);
  const details = await openOccurrence(user, core, tuesday);

  await user.click(within(details).getByRole('button', { name: 'Delete' }));

  expect(screen.queryByRole('alertdialog')).toBeNull();
  await waitFor(() => expect(core.callsOf('deleteEvent')).toEqual([[tuesday.reference]]));
  expect(core.callsOf('deleteOccurrence')).toEqual([]);
});

const namesNoOccurrenceNote =
  'Its repeating event no longer has this date, so it changes on its own. Deleting the repeating event deletes it too.';
const ofItsOwnNote =
  'Changed from a repeating event that FreeCal doesn’t have or can’t read, so it stands on its own.';

test('the details of a single-kind Exception say why it stands apart, and follow a sync', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home], events: withTuesday });
  await showApp(core);
  const details = await openOccurrence(user, core, tuesday);
  expect(details).toHaveTextContent(namesNoOccurrenceNote);
  expect(details).not.toHaveTextContent(ofItsOwnNote);

  // A sync deletes Yoga: Tuesday's Exception is now an Event of its own.
  const ofItsOwn = { ...tuesday, apart: 'ofItsOwn' } as const;
  core.answer('occurrenceDetails', ofItsOwn);
  occurrencesChanged(core, [home], [ofItsOwn]);

  await waitFor(() => expect(details).toHaveTextContent(ofItsOwnNote));
  expect(details).not.toHaveTextContent(namesNoOccurrenceNote);
});

/** Yoga's Occurrences with the 12th's moved to 11:00 by an Exception of the kind Exception. */
const yogaLater = event({
  calendarId: home.id,
  title: 'Yoga, later',
  shownTimes: { kind: 'timed', start: '2026-10-12T11:00:00', end: '2026-10-12T12:30:00' },
  repeat: weeklyThreeTimes,
  kind: 'exception',
});
const withLater = [yogaOccurrences[0], occurrence(yogaLater), yogaOccurrences[2]];

/** Whether the grid marks each Occurrence titled `title` as open. */
function marked(title: string) {
  const grid = screen.getByRole('list', { name: 'Grid' });
  return within(grid)
    .getAllByRole('button', { name: title })
    .map((shown) => shown.getAttribute('aria-current'));
}

test('an Exception stays open and marked while its Recurring Event’s start changes zone', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home], events: withLater });
  await showApp(core);
  const details = await openOccurrence(user, core, yogaLater);
  expect(marked('Yoga, later')).toEqual(['true']);

  // A sync moves Yoga's start to another zone: its Occurrences show at
  // other times, and the Exception keeps its ID.
  const shifted = (shown: Occurrence) => ({
    ...shown,
    shownTimes: {
      kind: 'timed' as const,
      start: shown.shownTimes.start.replace('T09', 'T08'),
      end: shown.shownTimes.end.replace('T10', 'T09'),
    },
  });
  occurrencesChanged(
    core,
    [home],
    [shifted(yogaOccurrences[0]), withLater[1], shifted(yogaOccurrences[2])],
  );

  await waitFor(() =>
    expect(core.callsOf('occurrenceDetails')).toEqual([
      [yogaLater.reference.identity],
      [yogaLater.reference.identity],
    ]),
  );
  expect(details).toBeInTheDocument();
  expect(screen.getByRole('dialog', { name: 'Yoga, later' })).toBe(details);
  expect(marked('Yoga, later')).toEqual(['true']);
  expect(marked('Yoga')).toEqual(['false', 'false']);
});

test('an Exception whose Occurrence Kind changes between two reads stays open and marked', async () => {
  const user = userEvent.setup();
  const core = firstLaunch({ calendars: [home], events: withLater });
  await showApp(core);
  const details = await openOccurrence(user, core, yogaLater);

  // A sync deletes Yoga: its Exception is now an Event of its own, of the
  // kind single, with the same ID.
  const ofItsOwn = { ...yogaLater, kind: 'single', repeat: null, apart: 'ofItsOwn' } as const;
  core.answer('occurrenceDetails', ofItsOwn);
  occurrencesChanged(core, [home], [occurrence(ofItsOwn)]);

  await waitFor(() => expect(details).toHaveTextContent(ofItsOwnNote));
  expect(screen.getByRole('dialog', { name: 'Yoga, later' })).toBe(details);
  expect(marked('Yoga, later')).toEqual(['true']);
});

test('an Exception that names an Occurrence again stays open and marked', async () => {
  const user = userEvent.setup();
  // Yoga's rule no longer has the date the Exception changed: it stands
  // apart, of the kind single.
  const apart = { ...yogaLater, kind: 'single', repeat: null, apart: 'namesNoOccurrence' } as const;
  const core = firstLaunch({ calendars: [home], events: [yogaOccurrences[0], occurrence(apart)] });
  await showApp(core);
  const details = await openOccurrence(user, core, apart);
  expect(details).toHaveTextContent(namesNoOccurrenceNote);

  // A sync changes Yoga's start so that its rule has the date again: the
  // Exception is of the kind Exception, with the same ID.
  core.answer('occurrenceDetails', yogaLater);
  occurrencesChanged(core, [home], withLater);

  await waitFor(() => expect(details).not.toHaveTextContent(namesNoOccurrenceNote));
  expect(screen.getByRole('dialog', { name: 'Yoga, later' })).toBe(details);
  expect(marked('Yoga, later')).toEqual(['true']);
});

test('no other Event’s details say it stands apart', async () => {
  const user = userEvent.setup();
  const lunch = event({ calendarId: home.id, title: 'Lunch', shownTimes: monday });
  // An Exception of the kind Exception: it repeats with Yoga.
  const later = event({
    calendarId: home.id,
    title: 'Yoga, later',
    shownTimes: { kind: 'timed', start: '2026-10-12T11:00:00', end: '2026-10-12T12:30:00' },
    repeat: weeklyThreeTimes,
    kind: 'exception',
  });
  const core = firstLaunch({
    calendars: [home],
    events: [...yogaOccurrences.slice(0, 1), occurrence(later), lunch],
  });
  await showApp(core);

  for (const opened of [yoga, later, lunch]) {
    const details = await openOccurrence(user, core, opened);
    expect(details).not.toHaveTextContent(namesNoOccurrenceNote);
    expect(details).not.toHaveTextContent(ofItsOwnNote);
  }
});

test('an Exception naming no Occurrence moves alone when dropped, without asking', async () => {
  const core = firstLaunch({ calendars: [home], events: withTuesday });
  await showApp(core);
  const moved: ShownTimes = {
    kind: 'timed',
    start: '2026-10-13T14:00:00',
    end: '2026-10-13T15:30:00',
  };

  await stubGrid.props!.onreschedule!(tuesday.reference, tuesday.title, moved);

  expect(screen.queryByRole('dialog', { name: 'Change a recurring event' })).toBeNull();
  expect(core.callsOf('rescheduleEvent')).toEqual([[tuesday.reference, moved]]);
  expect(core.callsOf('rescheduleExceptionCounts')).toEqual([]);
});
