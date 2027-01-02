// The status indicator and the sidebar's Sync Status markers, run against
// the fake core with a stand-in grid: they follow "Sync status
// changed", which the tests emit with the Sync Statuses they script.
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import App from './App.svelte';
import type {
  AccountId,
  CalendarId,
  SyncStatus,
  SyncStatusReport,
  SyncStatuses,
} from './core/types';
import { SYNCING_DELAY_MS } from './lib/syncDisplay.svelte';
import { caldavAccount, calendar, firstLaunch, localAccount } from './test/answers';
import { showApp } from './test/showApp';
import { failure, settled } from './test/fakeCore';

vi.mock('./lib/CalendarGrid.svelte', () => import('./test/StubGrid.svelte'));

// Three minutes after the last sync, at noon in Berlin.
beforeEach(() => vi.setSystemTime('2026-10-03T10:03:00Z'));
afterEach(() => vi.useRealTimers());

/** A sync finished at noon in Berlin. */
const noon = { at: '2026-10-03T10:00:00Z', outcome: { kind: 'synced' } } as const;

function report(status: SyncStatus, unsentChanges = 0): SyncStatusReport {
  return { status, lastSync: noon, unsentChanges };
}

/**
 * A CalDAV Account with the Calendar "Team", both synced at noon, and the
 * Signals the core sends as their Sync Status changes.
 */
function withServer() {
  const core = firstLaunch();
  const account = caldavAccount('ada');
  const team = calendar({ accountId: account.id, name: 'Team', colour: '#33aa66', readOnly: true });
  let statuses: SyncStatuses = {
    overall: { state: { kind: 'synced' }, lastSync: noon.at },
    accounts: [{ accountId: account.id, report: report({ kind: 'synced' }) }],
    calendars: [{ calendarId: team.id, report: report({ kind: 'synced' }), hasSynced: true }],
  };
  core.answer('listAccounts', [localAccount, account]);
  core.answer('listCalendars', [team]);
  core.answer('syncStatuses', statuses);
  /** Scripts the overall status of the next "Sync status changed". */
  const setOverall = (overall: SyncStatuses['overall']) => {
    statuses = { ...statuses, overall };
    core.answer('syncStatuses', statuses);
  };
  /** Scripts a new Sync Status Report of the Account and emits "Sync status changed". */
  const reportAccount = (id: AccountId, accountReport: SyncStatusReport) => {
    statuses = {
      ...statuses,
      accounts: [
        ...statuses.accounts.filter((found) => found.accountId !== id),
        { accountId: id, report: accountReport },
      ],
    };
    core.answer('syncStatuses', statuses);
    core.emit({ kind: 'accountSyncStatusChanged', accountId: id, report: accountReport });
  };
  /**
   * Scripts a new Sync Status Report of the Calendar, with whether it has
   * finished a sync, and emits "Sync status changed".
   */
  const reportCalendar = (id: CalendarId, calendarReport: SyncStatusReport, hasSynced = true) => {
    statuses = {
      ...statuses,
      calendars: [
        ...statuses.calendars.filter((found) => found.calendarId !== id),
        { calendarId: id, report: calendarReport, hasSynced },
      ],
    };
    core.answer('syncStatuses', statuses);
    core.emit({
      kind: 'calendarSyncStatusChanged',
      calendarId: id,
      report: calendarReport,
      hasSynced,
    });
  };
  return {
    core,
    account: account.id,
    team: team.id,
    setOverall,
    reportAccount,
    reportCalendar,
  };
}

function indicator() {
  return screen.getByRole('group', { name: 'Sync status' });
}

/**
 * What the status indicator says: as the toolbar icon's name and tooltip,
 * and as the line at the bottom of the sidebar, which must agree.
 */
function statusText(): string {
  const icon = within(indicator()).getByRole('img');
  const text = icon.getAttribute('aria-label') ?? '';
  expect(indicator()).toHaveAttribute('title', text);
  expect(sidebarStatusText()).toBe(text);
  return text;
}

/** The status text at the bottom of the sidebar, if it shows. */
function sidebarStatusText(): string | undefined {
  return document.querySelector('.overall-text')?.textContent?.trim();
}

/** The sidebar's section of the Account "ada (CalDAV)". */
function accountSection() {
  return within(
    screen.getByRole('heading', { name: '\u2068ada\u2069 (CalDAV)' }).closest('section')!,
  );
}

function team() {
  return screen.getByRole('switch', { name: 'Team' });
}

test('with no server Accounts the indicator says synced, with no time', async () => {
  await showApp(firstLaunch());

  expect(statusText()).toBe('Synced');
});

test('the indicator shows the overall status and how long ago the last sync finished', async () => {
  const { core } = withServer();
  await showApp(core);

  expect(statusText()).toBe('Synced 3 minutes ago');
});

test('under a minute the indicator shows no time, then the time ago in minutes', async () => {
  vi.useFakeTimers();
  vi.setSystemTime('2026-10-03T10:00:05Z');
  const { core } = withServer();
  render(App, { core });
  await vi.waitFor(() => screen.getByRole('list', { name: 'Grid' }));

  expect(statusText()).toBe('Synced');

  await vi.advanceTimersByTimeAsync(54_000);
  expect(statusText()).toBe('Synced');

  await vi.advanceTimersByTimeAsync(1000);
  expect(statusText()).toBe('Synced 1 minute ago');

  await vi.advanceTimersByTimeAsync(29_000);
  expect(statusText()).toBe('Synced 1 minute ago');

  await vi.advanceTimersByTimeAsync(1000);
  expect(statusText()).toBe('Synced 2 minutes ago');
});

test('while the sidebar is hidden, only the toolbar icon’s tooltip says the status', async () => {
  const { core } = withServer();
  core.answer('sidebar', { shown: false, width: null });
  await showApp(core);

  expect(indicator()).toHaveAttribute('title', 'Synced 3 minutes ago');
  expect(within(indicator()).getByRole('img')).toHaveAccessibleName('Synced 3 minutes ago');
  // Its line in the sidebar is hidden with the sidebar.
  const line = document.querySelector('.overall-text')!;
  expect(line.parentElement!.closest('[aria-hidden="true"]')).not.toBeNull();
});

test('the indicator and the Account row follow "Sync status changed" to Offline and back', async () => {
  const { core, account, setOverall, reportAccount } = withServer();
  await showApp(core);

  setOverall({ state: { kind: 'offline' }, lastSync: '2026-10-03T10:01:00Z' });
  reportAccount(account, {
    status: { kind: 'offline' },
    lastSync: { at: '2026-10-03T10:01:00Z', outcome: { kind: 'offline' } },
    unsentChanges: 0,
  });

  await vi.waitFor(() => expect(statusText()).toBe('Offline · last sync 2 minutes ago'));
  expect(accountSection().getByText('Offline')).toBeInTheDocument();
  // Shown once on the Account, not on its Calendars.
  expect(team()).not.toHaveAccessibleDescription(/Offline/);

  setOverall({ state: { kind: 'synced' }, lastSync: '2026-10-03T10:02:00Z' });
  reportAccount(account, report({ kind: 'synced' }));

  await vi.waitFor(() => expect(statusText()).toBe('Synced 1 minute ago'));
  expect(accountSection().queryByText('Offline')).toBeNull();
});

test('a Sync Error shows on the Calendar where it happened, with its message', async () => {
  const { core, team: id, setOverall, reportCalendar } = withServer();
  await showApp(core);

  setOverall({ state: { kind: 'syncError' }, lastSync: noon.at });
  reportCalendar(
    id,
    report({ kind: 'syncError', error: { code: 'serverRefused', status: 403, message: 'No' } }),
  );

  await vi.waitFor(() => expect(statusText()).toBe('Sync error · last sync 3 minutes ago'));
  expect(team()).toHaveAccessibleDescription(/Sync error: .*403/);
});

test('the sidebar shows a Calendar’s unsent changes when there are any', async () => {
  const { core, team: id, reportCalendar } = withServer();
  await showApp(core);

  reportCalendar(id, report({ kind: 'synced' }, 3));

  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/3 changes not yet sent/));

  reportCalendar(id, report({ kind: 'synced' }, 0));

  await vi.waitFor(() => expect(team()).not.toHaveAccessibleDescription(/not yet sent/));
});

test('a sync FreeCal started shows as Syncing only after about a second', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const { core, account, setOverall, reportAccount } = withServer();
  await showApp(core);

  setOverall({ state: { kind: 'syncing', byUser: false }, lastSync: noon.at });
  reportAccount(account, report({ kind: 'syncing', byUser: false }));
  await vi.waitFor(() => expect(core.callsOf('syncStatuses')).toHaveLength(2));
  await vi.advanceTimersByTimeAsync(SYNCING_DELAY_MS / 2);

  expect(statusText()).toBe('Synced 3 minutes ago');
  expect(accountSection().queryByText('Syncing…')).toBeNull();

  await vi.advanceTimersByTimeAsync(SYNCING_DELAY_MS / 2);

  expect(statusText()).toBe('Syncing… · last sync 3 minutes ago');
  expect(accountSection().getByText('Syncing…')).toBeInTheDocument();
});

test('a sync the user started shows as Syncing at once', async () => {
  const { core, account, setOverall, reportAccount } = withServer();
  await showApp(core);

  setOverall({ state: { kind: 'syncing', byUser: true }, lastSync: noon.at });
  reportAccount(account, report({ kind: 'syncing', byUser: true }));

  await vi.waitFor(() => expect(statusText()).toBe('Syncing… · last sync 3 minutes ago'));
  expect(accountSection().getByText('Syncing…')).toBeInTheDocument();
});

test('a Calendar that hasn’t finished a sync says so, whatever its Sync Status', async () => {
  const { core, team: id, reportCalendar } = withServer();
  await showApp(core);
  const notSynced = (status: SyncStatus, lastSync: SyncStatusReport['lastSync']) =>
    reportCalendar(id, { status, lastSync, unsentChanges: 0 }, false);
  const refused = { code: 'serverRefused', status: 404, message: 'Not Found' } as const;

  notSynced({ kind: 'syncing', byUser: true }, null);
  await vi.waitFor(() =>
    expect(team()).toHaveAccessibleDescription(/^Loading for the first time… /),
  );

  // Waiting for the next sync, as after a relaunch or a sync that didn't reach it.
  notSynced({ kind: 'synced' }, null);
  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/^Not loaded yet /));

  notSynced(
    { kind: 'syncError', error: refused },
    { at: noon.at, outcome: { kind: 'syncError', error: refused, heldBack: null } },
  );
  await vi.waitFor(() =>
    expect(team()).toHaveAccessibleDescription(/^Sync error: .*404.* · not loaded yet /),
  );

  // Once it finishes, it says nothing.
  reportCalendar(id, report({ kind: 'synced' }));
  await vi.waitFor(() => expect(team()).not.toHaveAccessibleDescription(/loaded/));
});

test('the overall status doesn’t show a Calendar that hasn’t finished a sync', async () => {
  const { core, team: id, reportCalendar } = withServer();
  await showApp(core);

  reportCalendar(id, report({ kind: 'synced' }), false);

  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/^Not loaded yet /));
  expect(statusText()).toBe('Synced 3 minutes ago');
});

test('a Calendar that hasn’t finished a sync says “Not loaded yet” while its Account is Offline', async () => {
  const { core, account, team: id, reportAccount, reportCalendar } = withServer();
  await showApp(core);
  const offline = { at: '2026-10-03T10:01:00Z', outcome: { kind: 'offline' } } as const;

  reportAccount(account, { status: { kind: 'offline' }, lastSync: offline, unsentChanges: 0 });
  reportCalendar(id, { status: { kind: 'synced' }, lastSync: null, unsentChanges: 0 }, false);

  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/^Not loaded yet /));
  expect(accountSection().getByText('Offline')).toBeInTheDocument();
});

test('“Sync now” in the main menu syncs every server Account', async () => {
  const user = userEvent.setup();
  const { core } = withServer();
  await showApp(core);

  await user.click(screen.getByRole('button', { name: 'Main menu' }));
  const menu = screen.getByRole('menu', { name: 'Main menu' });
  await user.click(within(menu).getByRole('menuitem', { name: 'Sync now' }));

  expect(core.callsOf('syncNow')).toEqual([[null]]);
});

test('R syncs every server Account, but not while typing', async () => {
  const user = userEvent.setup();
  const { core } = withServer();
  await showApp(core);

  await user.keyboard('r');
  expect(core.callsOf('syncNow')).toEqual([[null]]);

  await user.click(screen.getByRole('button', { name: 'Main menu' }));
  await user.keyboard('r');
  expect(core.callsOf('syncNow')).toEqual([[null]]);
});

test('a Sync now that fails to start is a Log line, as the core has no answer to show', async () => {
  const user = userEvent.setup();
  const { core } = withServer();
  core.answer('syncNow', failure({ code: 'localStoreFailed' }));
  await showApp(core);

  await user.keyboard('r');
  await settled();

  expect(core.callsOf('logWindowFailure')).toEqual([
    ['Sync now failed to start: {"code":"localStoreFailed"}'],
  ]);
});

test('“Sync now” in an Account’s menu syncs that Account', async () => {
  const user = userEvent.setup();
  const { core, account } = withServer();
  await showApp(core);

  await user.click(
    accountSection().getByRole('button', { name: 'Options for \u2068ada\u2069 (CalDAV)' }),
  );
  const menu = screen.getByRole('menu', { name: 'Options for \u2068ada\u2069 (CalDAV)' });
  await user.click(within(menu).getByRole('menuitem', { name: 'Sync now' }));

  expect(core.callsOf('syncNow')).toEqual([[account]]);
});

const heldBack = { toChange: 30, toDelete: 120 };
const paused = { kind: 'paused', changes: heldBack } as const;
const pausedSentence = 'Paused: 30 events would be changed and 120 deleted on the server.';
const nothingSent = 'Nothing was sent, as there are more changes now than you were shown.';

/** The pause mark of the Calendar "Team", if it shows. */
function pauseMark() {
  return accountSection().queryByRole('button', { name: /^Paused: / });
}

/** {@link withServer} showing "Team" paused. */
async function withPausedCalendar() {
  const server = withServer();
  await showApp(server.core);
  server.setOverall({ state: { kind: 'paused' }, lastSync: noon.at });
  server.reportCalendar(server.team, report(paused, 150));
  await vi.waitFor(() => expect(pauseMark()).toBeInTheDocument());
  return server;
}

test('a paused Calendar has the word and a pause mark beside its switch, and the indicator says so', async () => {
  await withPausedCalendar();

  expect(statusText()).toBe('Paused · last sync 3 minutes ago');
  expect(team()).toHaveAccessibleDescription(/^Paused /);
  expect(pauseMark()).toHaveAttribute('title', `${pausedSentence} Click to review.`);
  expect(team()).not.toContainElement(pauseMark());
  expect(accountSection().getAllByRole('button').indexOf(pauseMark()!)).toBeLessThan(
    accountSection()
      .getAllByRole('button')
      .indexOf(accountSection().getByRole('button', { name: /^Options for .*Team/ })),
  );
});

test('the pause mark stays while the paused Calendar syncs, and goes once it isn’t paused', async () => {
  const { team: id, reportCalendar } = await withPausedCalendar();

  reportCalendar(id, {
    status: { kind: 'syncing', byUser: true },
    lastSync: { at: noon.at, outcome: paused },
    unsentChanges: 150,
  });
  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/^Syncing…/));
  expect(pauseMark()).toBeInTheDocument();

  reportCalendar(id, report({ kind: 'synced' }));
  await vi.waitFor(() => expect(pauseMark()).not.toBeInTheDocument());
});

test('the pause mark and its “Send” stay beside a Sync Error of the paused Calendar', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();
  const error = { code: 'serverRefused', status: 503, message: 'Busy' } as const;

  reportCalendar(id, {
    status: { kind: 'syncError', error },
    lastSync: { at: noon.at, outcome: { kind: 'syncError', error, heldBack } },
    unsentChanges: 150,
  });
  await vi.waitFor(() => expect(team()).toHaveAccessibleDescription(/^Sync error: /));
  await user.click(pauseMark()!);
  await user.click(screen.getByRole('button', { name: 'Send' }));
  await settled();
  expect(core.callsOf('sendPaused')).toEqual([[id, heldBack]]);

  reportCalendar(id, {
    status: { kind: 'syncError', error },
    lastSync: { at: noon.at, outcome: { kind: 'syncError', error, heldBack: null } },
    unsentChanges: 0,
  });
  await vi.waitFor(() => expect(pauseMark()).not.toBeInTheDocument());
});

test('the pause mark opens the dialog, where Cancel has the focus and sends nothing', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();

  await user.click(pauseMark()!);

  const dialog = screen.getByRole('alertdialog', {
    name: 'Send the changes to “\u2068Team\u2069”?',
  });
  expect(dialog).toHaveTextContent(pausedSentence);
  expect(dialog).not.toHaveTextContent(nothingSent);
  expect(dialog).toHaveTextContent('If you didn’t mean this, cancel and undo the changes.');
  const cancel = within(dialog).getByRole('button', { name: 'Cancel' });
  expect(cancel).toHaveFocus();

  // A sync meanwhile brings the numbers up to date.
  reportCalendar(id, report({ kind: 'paused', changes: { toChange: 0, toDelete: 121 } }, 121));
  await vi.waitFor(() =>
    expect(dialog).toHaveTextContent('Paused: 121 events would be deleted on the server.'),
  );

  // The pause ending meanwhile leaves the last ones.
  reportCalendar(id, report({ kind: 'synced' }));
  await vi.waitFor(() => expect(pauseMark()).not.toBeInTheDocument());
  expect(dialog).toHaveTextContent('Paused: 121 events would be deleted on the server.');

  await user.click(cancel);
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  expect(core.callsOf('sendPaused')).toEqual([]);
});

test('“Send” sends the changes of that Calendar and closes the dialog', async () => {
  const user = userEvent.setup();
  const { core, team: id } = await withPausedCalendar();

  await user.click(pauseMark()!);
  await user.click(screen.getByRole('button', { name: 'Send' }));
  await settled();

  expect(core.callsOf('sendPaused')).toEqual([[id, heldBack]]);
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
});

test('where more would change than the dialog showed, “Send” opens it again, saying that nothing was sent, with the new numbers for the next one', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();
  const grown = { toChange: 0, toDelete: 121 };
  const evenMore = { toChange: 0, toDelete: 122 };
  await user.click(pauseMark()!);

  const sending = core.pending('sendPaused');
  await user.click(screen.getByRole('button', { name: 'Send' }));
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  reportCalendar(id, report({ kind: 'paused', changes: grown }, 121));
  sending.resolve(grown);
  await settled();

  const dialog = screen.getByRole('alertdialog');
  expect(dialog).toHaveTextContent(
    `${nothingSent} Paused: 121 events would be deleted on the server.`,
  );
  expect(within(dialog).getByRole('button', { name: 'Cancel' })).toHaveFocus();

  // "Send" means the numbers that show then, not those the dialog opened with.
  reportCalendar(id, report({ kind: 'paused', changes: evenMore }, 122));
  await vi.waitFor(() =>
    expect(dialog).toHaveTextContent('Paused: 122 events would be deleted on the server.'),
  );
  core.answer('sendPaused', null);
  await user.click(within(dialog).getByRole('button', { name: 'Send' }));
  await settled();

  expect(core.callsOf('sendPaused')).toEqual([
    [id, heldBack],
    [id, evenMore],
  ]);
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
});

test('the dialog opened by the pause mark after it had opened again doesn’t say that nothing was sent', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();
  const grown = { toChange: 0, toDelete: 121 };
  await user.click(pauseMark()!);
  const sending = core.pending('sendPaused');
  await user.click(screen.getByRole('button', { name: 'Send' }));
  reportCalendar(id, report({ kind: 'paused', changes: grown }, 121));
  sending.resolve(grown);
  await settled();
  expect(screen.getByRole('alertdialog')).toHaveTextContent(nothingSent);
  await user.click(screen.getByRole('button', { name: 'Cancel' }));

  await user.click(pauseMark()!);

  expect(screen.getByRole('alertdialog')).not.toHaveTextContent(nothingSent);
});

test('what the user opened while “Send” ran stays open where the Calendar holds back more by then', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();
  const grown = { toChange: 31, toDelete: 120 };
  await user.click(pauseMark()!);
  const sending = core.pending('sendPaused');
  await user.click(screen.getByRole('button', { name: 'Send' }));
  await user.click(screen.getByRole('button', { name: 'Main menu' }));
  await user.click(screen.getByRole('menuitem', { name: 'Settings…' }));

  reportCalendar(id, report({ kind: 'paused', changes: grown }, 151));
  sending.resolve(grown);
  await settled();

  expect(screen.getByRole('dialog', { name: 'Settings' })).toBeInTheDocument();
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  expect(pauseMark()).toHaveAccessibleName(/31 events would be changed/);
});

test('the dialog doesn’t open again over a Quit chosen while “Send” ran', async () => {
  const user = userEvent.setup();
  const { core, team: id, reportCalendar } = await withPausedCalendar();
  const grown = { toChange: 31, toDelete: 120 };
  await user.click(pauseMark()!);
  const sending = core.pending('sendPaused');
  core.pending('sendBeforeQuit');
  await user.click(screen.getByRole('button', { name: 'Send' }));
  await user.click(screen.getByRole('button', { name: 'Main menu' }));
  await user.click(screen.getByRole('menuitem', { name: 'Quit' }));

  reportCalendar(id, report({ kind: 'paused', changes: grown }, 151));
  sending.resolve(grown);
  await settled();

  expect(screen.getByRole('dialog', { name: 'Working…' })).toBeInTheDocument();
  expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
});

test.each([
  { code: 'calendarNotPaused', says: undefined },
  { code: 'localStoreFailed', says: /^The changes couldn’t be sent: / },
] as const)(
  'after a “Send” failing with $code the Sync Status is read again, and only a refusal shows nothing more',
  async ({ code, says }) => {
    const user = userEvent.setup();
    const { core } = await withPausedCalendar();
    core.answer('sendPaused', failure({ code }));
    await user.click(pauseMark()!);
    const before = core.callsOf('syncStatuses').length;

    await user.click(screen.getByRole('button', { name: 'Send' }));
    await settled();

    expect(core.callsOf('syncStatuses')).toHaveLength(before + 1);
    expect(core.callsOf('logWindowFailure')).toEqual([]);
    if (says) expect(screen.getByText(says)).toBeInTheDocument();
    else expect(screen.queryByText(/couldn’t be sent/)).not.toBeInTheDocument();
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  },
);

test('a hostile Calendar name is only text in the dialog of a paused Calendar', async () => {
  const user = userEvent.setup();
  const name = '<img src=x onerror=alert(1)>';
  const { core } = await withPausedCalendar();
  const [shown] = await core.listCalendars();
  core.answer('listCalendars', [{ ...shown, name }]);
  core.emit({ kind: 'calendarsChanged' });
  await vi.waitFor(() => expect(screen.getByRole('switch', { name })).toBeInTheDocument());

  await user.click(pauseMark()!);

  const dialog = screen.getByRole('alertdialog');
  expect(dialog).toHaveTextContent(name);
  expect(dialog.querySelector('img')).toBeNull();
});
