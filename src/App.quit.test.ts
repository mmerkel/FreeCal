// Quitting with Unsent Changes (spec: "Quitting"), against the fake core
// with a stand-in grid: Quit first tries to send them under "Working…",
// then quits, or asks with the Calendars still waiting and why.
import { screen, within } from '@testing-library/svelte';
import type userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import hostile from '../fixtures/hostile-event.json';
import type { CalendarSyncStatus, SyncStatus, SyncStatuses } from './core/types';
import { caldavAccount, calendar, firstLaunch, localAccount } from './test/answers';
import { failure, settled } from './test/fakeCore';
import { showApp } from './test/showApp';

vi.mock('./lib/CalendarGrid.svelte', () => import('./test/StubGrid.svelte'));

const account = caldavAccount('ada');
const team = calendar({ accountId: account.id, name: 'Team' });
const family = calendar({ accountId: account.id, name: 'Family' });

/**
 * The Sync Statuses with the Account in `accountStatus`, Team with `teamUnsent`
 * Unsent Changes and in `teamStatus`, and Family with `familyUnsent`.
 */
function statuses(
  teamUnsent: number,
  familyUnsent = 0,
  accountStatus: SyncStatus = { kind: 'synced' },
  teamStatus: SyncStatus = { kind: 'synced' },
): SyncStatuses {
  const calendarStatus = (
    calendarId: CalendarSyncStatus['calendarId'],
    unsentChanges: number,
    status: SyncStatus,
  ): CalendarSyncStatus => ({
    calendarId,
    report: { status, lastSync: null, unsentChanges },
    hasSynced: true,
  });
  return {
    overall: { state: { kind: 'synced' }, lastSync: null },
    accounts: [
      {
        accountId: account.id,
        report: { status: accountStatus, lastSync: null, unsentChanges: teamUnsent + familyUnsent },
      },
    ],
    calendars: [
      calendarStatus(team.id, teamUnsent, teamStatus),
      calendarStatus(family.id, familyUnsent, { kind: 'synced' }),
    ],
  };
}

/** The window with the CalDAV Account's Calendars, whose Sync Statuses are `before`. */
async function showWith(before: SyncStatuses) {
  const core = firstLaunch();
  core.answer('listAccounts', [localAccount, account]);
  core.answer('listCalendars', [team, family]);
  core.answer('syncStatuses', before);
  return showApp(core);
}

async function chooseQuit(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole('button', { name: 'Main menu' }));
  await user.click(
    within(screen.getByRole('menu', { name: 'Main menu' })).getByRole('menuitem', {
      name: 'Quit',
    }),
  );
}

test('Quit with nothing unsent quits at once', async () => {
  const { core, user } = await showWith(statuses(0));

  await chooseQuit(user);

  expect(core.callsOf('sendBeforeQuit')).toEqual([]);
  expect(core.callsOf('quit')).toEqual([[]]);
});

test('Quit with unsent changes first sends them under "Working…", then quits', async () => {
  const { core, user } = await showWith(statuses(1, 1));
  const sending = core.pending('sendBeforeQuit');

  await chooseQuit(user);

  const working = screen.getByRole('dialog', { name: 'Working…' });
  expect(working).toHaveTextContent('Sending 2 changes…');
  expect(core.callsOf('quit')).toEqual([]);
  sending.resolve(statuses(0));
  await settled();
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(core.callsOf('quit')).toEqual([[]]);
});

test('changes still unsent are listed with why, with Cancel focused', async () => {
  const { core, user } = await showWith(statuses(2, 1));
  core.answer(
    'sendBeforeQuit',
    statuses(2, 1, { kind: 'synced' }, { kind: 'syncError', error: { code: 'writesRefused' } }),
  );

  await chooseQuit(user);

  const asking = await screen.findByRole('alertdialog', {
    name: 'Quit with changes not yet sent?',
  });
  expect(asking).toHaveTextContent('3 changes haven’t reached the server yet:');
  const listed = within(asking)
    .getAllByRole('listitem')
    .map((item) => item.textContent);
  expect(listed).toEqual([
    '“⁨Team⁩”: the server doesn’t allow changes to this calendar',
    '“⁨Family⁩”: not sent yet',
  ]);
  expect(asking).toHaveTextContent('FreeCal will try to send them the next time it starts.');
  expect(within(asking).getByRole('button', { name: 'Cancel' })).toHaveFocus();
  expect(core.callsOf('quit')).toEqual([]);
});

test('an Offline Account’s changes say so', async () => {
  const offline = statuses(1, 0, { kind: 'offline' });
  const { core, user } = await showWith(offline);
  core.answer('sendBeforeQuit', offline);

  await chooseQuit(user);

  const asking = await screen.findByRole('alertdialog');
  expect(asking).toHaveTextContent('1 change hasn’t reached the server yet:');
  expect(within(asking).getByRole('listitem')).toHaveTextContent('“⁨Team⁩”: offline');
});

const paused: SyncStatus = { kind: 'paused', changes: { toChange: 0, toDelete: 11 } };

const pausedOnly =
  'They’ll be sent only after you click the pause mark beside the calendar and choose “Send”.';

/** The quit dialog's lines and its last sentence, with `left` still unsent. */
async function askedWith(left: SyncStatuses) {
  const { core, user } = await showWith(left);
  core.answer('sendBeforeQuit', left);
  await chooseQuit(user);
  const asking = await screen.findByRole('alertdialog');
  return {
    lines: within(asking)
      .getAllByRole('listitem')
      .map((item) => item.textContent),
    last: [...asking.querySelectorAll('p')].at(-1)?.textContent,
  };
}

test('a paused Calendar’s changes need attention and wait for “Send”, not the next start', async () => {
  const { lines, last } = await askedWith(statuses(11, 0, { kind: 'synced' }, paused));

  expect(lines).toEqual(['“⁨Team⁩”: paused, needs your attention']);
  expect(last).toBe(pausedOnly);
});

test('with a paused Calendar among others, the last sentence tells them apart', async () => {
  const { lines, last } = await askedWith(statuses(11, 1, { kind: 'synced' }, paused));

  expect(lines).toEqual(['“⁨Team⁩”: paused, needs your attention', '“⁨Family⁩”: not sent yet']);
  expect(last).toBe(
    'Changes in a paused calendar are sent only after you click the pause mark beside it and choose “Send”. FreeCal will try to send the others the next time it starts.',
  );
});

test('a paused Calendar of an Offline Account waits for “Send” too', async () => {
  const { lines, last } = await askedWith(statuses(11, 0, { kind: 'offline' }, paused));

  expect(lines).toEqual(['“⁨Team⁩”: offline']);
  expect(last).toBe(pausedOnly);
});

test('a paused Calendar whose last sync failed still counts as paused', async () => {
  const left = statuses(11);
  const error = { code: 'writesRefused' } as const;
  left.calendars[0].report = {
    status: { kind: 'syncError', error },
    lastSync: {
      at: '2026-10-03T10:00:00Z',
      outcome: { kind: 'syncError', error, heldBack: { toChange: 0, toDelete: 11 } },
    },
    unsentChanges: 11,
  };

  const { lines, last } = await askedWith(left);

  expect(lines).toEqual(['“⁨Team⁩”: paused, needs your attention']);
  expect(last).toBe(pausedOnly);
});

test('a paused Calendar with nothing unsent doesn’t change the last sentence', async () => {
  const { last } = await askedWith(statuses(0, 1, { kind: 'synced' }, paused));

  expect(last).toBe('FreeCal will try to send them the next time it starts.');
});

test('a hostile Calendar name in the quit dialog stays text', async () => {
  const hostileCalendar = { ...team, name: hostile.calendarName };
  const offline = statuses(1, 0, { kind: 'offline' });
  const core = firstLaunch();
  core.answer('listAccounts', [localAccount, account]);
  core.answer('listCalendars', [hostileCalendar, family]);
  core.answer('syncStatuses', offline);
  core.answer('sendBeforeQuit', offline);
  const { user } = await showApp(core);

  await chooseQuit(user);

  const line = within(await screen.findByRole('alertdialog')).getByRole('listitem');
  expect(line.textContent).toBe(hostile.expected.quitCalendar);
  expect(line.querySelector('img')).toBeNull();
});

test('Cancel keeps FreeCal running, and Quit anyway quits', async () => {
  const { core, user } = await showWith(statuses(1));
  core.answer('sendBeforeQuit', statuses(1));
  await chooseQuit(user);

  await user.click(await screen.findByRole('button', { name: 'Cancel' }));

  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  expect(core.callsOf('quit')).toEqual([]);

  await chooseQuit(user);
  await user.click(await screen.findByRole('button', { name: 'Quit anyway' }));

  expect(core.callsOf('sendBeforeQuit')).toHaveLength(2);
  expect(core.callsOf('quit')).toEqual([[]]);
});

test('closing the window with unsent changes quits as Quit does', async () => {
  const { core } = await showWith(statuses(1));
  core.answer('sendBeforeQuit', statuses(1));

  core.askToQuit();

  expect(await screen.findByRole('alertdialog')).toHaveTextContent(
    '1 change hasn’t reached the server yet:',
  );
  expect(core.callsOf('sendBeforeQuit')).toEqual([[]]);
});

test('a close the window can’t follow says so', async () => {
  const core = firstLaunch();
  core.answer('onQuitAsked', failure({ code: 'windowNotShown' }));

  await showApp(core);

  expect(await screen.findByRole('alert')).toHaveTextContent(
    'Closing the window, or Quit in the tray, may not quit FreeCal: the window couldn’t be shown. Use Quit in the main menu instead.',
  );
});
