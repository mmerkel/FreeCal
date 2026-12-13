// The dialog asking first (ADR 0020, "Asking first"): a line for each Event
// left out with why, its buttons, and those of the dialog for an Undo and a redo.
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import type { AsksFirst, LaterChange, LeftOut, LeftOutReason, SnapshotOrigin } from '../core/types';
import hostile from '../../fixtures/hostile-event.json';
import { calendar, localAccount } from '../test/answers';
import { calendarId, combinedEventKey, snapshotId } from '../test/ids';
import AsksFirstDialog from './AsksFirstDialog.svelte';

const home = calendar({ id: calendarId(1), name: 'Home' });
const work = calendar({ id: calendarId(2), name: 'Work' });
const names = { accounts: [localAccount], calendars: [home, work] };
const madeAt = new Date(2026, 9, 3, 14, 2).toISOString();
const now = new Date(2026, 9, 3, 18, 0);
const resize: SnapshotOrigin = { kind: 'userAction', action: 'rescheduled' };

const later = (origin: SnapshotOrigin, replaced = false): LaterChange => ({
  key: combinedEventKey('standup'),
  snapshot: snapshotId(9),
  origin,
  replaced,
});

const leftOut = (reason: LeftOutReason, title = 'Standup'): LeftOut => ({
  key: combinedEventKey(`key of ${title}`),
  calendar: home.id,
  uid: `${title}@example.org`,
  title,
  reason,
});

const asking = (lines: LeftOut[], others = 2): AsksFirst => ({
  takenBack: snapshotId(7),
  origin: { kind: 'userAction', action: 'edited' },
  madeAt,
  title: 'Standup',
  original: null,
  uid: null,
  leftOut: lines,
  others,
});

function show(asked: AsksFirst, redo = false) {
  const props = {
    asking: asked,
    redo,
    names,
    now,
    onanswer: vi.fn(),
    onopen: vi.fn(),
    onrestore: vi.fn(),
    oncancel: vi.fn(),
  };
  render(AsksFirstDialog, props);
  return props;
}

const lines = () => screen.getAllByRole('listitem').map((item) => item.firstChild?.textContent);

test.each<[string, LeftOutReason, string]>([
  [
    'a later change on the server',
    { kind: 'conflict', later_changes: [later({ kind: 'incomingSync' })] },
    '“⁨Standup⁩” was changed on the server since.',
  ],
  [
    'a later change of the user’s own',
    { kind: 'conflict', later_changes: [later(resize)] },
    '“⁨Standup⁩” was changed since by rescheduling it.',
  ],
  [
    'a later import',
    { kind: 'conflict', later_changes: [later({ kind: 'import' })] },
    '“⁨Standup⁩” was changed since by an import.',
  ],
  [
    'a replacement by the server’s version, before the user’s later change',
    { kind: 'conflict', later_changes: [later(resize), later({ kind: 'incomingSync' }, true)] },
    '“⁨Standup⁩” was replaced by the server’s version.',
  ],
  ['a read-only Calendar', { kind: 'readOnly' }, '“⁨Standup⁩”: “⁨Home⁩” is read-only.'],
  [
    'a move into a read-only Calendar',
    {
      kind: 'moveSide',
      other_side: { kind: 'readOnly', calendar: work.id },
      then: 'restoredInOrigin',
    },
    '“⁨Work⁩” is read-only. Restore “⁨Standup⁩” in “⁨Home⁩”? It stays in “⁨Work⁩” too.',
  ],
  [
    'a move out of a read-only Calendar',
    {
      kind: 'moveSide',
      other_side: { kind: 'readOnly', calendar: work.id },
      then: 'deletedFromTarget',
    },
    '“⁨Work⁩” is read-only. Delete “⁨Standup⁩” from “⁨Home⁩”?',
  ],
  [
    'a move into a removed Calendar',
    { kind: 'moveSide', other_side: { kind: 'removed' }, then: 'restoredInOrigin' },
    'The calendar it was moved to no longer exists. Restore “⁨Standup⁩” in “⁨Home⁩”?',
  ],
  [
    'a move out of a removed Calendar',
    { kind: 'moveSide', other_side: { kind: 'removed' }, then: 'deletedFromTarget' },
    'The calendar it came from no longer exists. Delete “⁨Standup⁩” from “⁨Home⁩”?',
  ],
])('the line for %s says why', (_, reason, text) => {
  show(asking([leftOut(reason)]));

  expect(lines()).toEqual([text]);
});

test('it names the Snapshot, and "Undo the others" takes back the rest', async () => {
  const user = userEvent.setup();
  const props = show(asking([leftOut({ kind: 'readOnly' })], 3));

  expect(
    screen.getByRole('alertdialog', { name: 'Undo the changes to “⁨Standup⁩”?' }),
  ).toBeVisible();
  expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
  // Nothing in a Conflict, so nothing to undo over.
  expect(screen.queryByRole('button', { name: /all over/ })).not.toBeInTheDocument();
  await user.click(screen.getByRole('button', { name: 'Undo the others (3)' }));

  expect(props.onanswer).toHaveBeenCalledExactlyOnceWith('theOthers');
});

test('"Undo all over the later changes" is offered while a Conflict leaves an Event out', async () => {
  const user = userEvent.setup();
  const conflict: LeftOutReason = { kind: 'conflict', later_changes: [later(resize)] };
  const props = show(asking([leftOut(conflict)], 0));

  // None can be taken back, so there are no others.
  expect(screen.queryByRole('button', { name: /the others/ })).not.toBeInTheDocument();
  await user.click(screen.getByRole('button', { name: 'Undo all over the later changes' }));

  expect(props.onanswer).toHaveBeenCalledExactlyOnceWith('allOverTheLaterChanges');
});

test('a redo’s dialog says "Redo" and names the change it brings back', () => {
  const conflict: LeftOutReason = { kind: 'conflict', later_changes: [later(resize)] };
  const original = { origin: { kind: 'userAction', action: 'deleted' } as const, madeAt };
  show({ ...asking([leftOut(conflict)]), origin: { kind: 'undo' }, original }, true);

  expect(screen.getByRole('alertdialog', { name: 'Redo deleting “⁨Standup⁩”?' })).toBeVisible();
  expect(screen.getByText('These events can’t be redone as they are:')).toBeVisible();
  expect(screen.getByRole('button', { name: 'Redo the others (2)' })).toBeVisible();
  expect(screen.getByRole('button', { name: 'Redo all over the later changes' })).toBeVisible();
});

test('each line opens its Event, and a replaced one restores the user’s version', async () => {
  const user = userEvent.setup();
  const replacement = later({ kind: 'incomingSync' }, true);
  const replaced = leftOut({ kind: 'conflict', later_changes: [replacement] });
  const readOnly = leftOut({ kind: 'readOnly' }, 'Lunch');
  const props = show(asking([replaced, readOnly]));
  const [first, second] = screen.getAllByRole('listitem');

  expect(within(second).queryByRole('button', { name: 'Restore my version' })).toBeNull();
  await user.click(within(second).getByRole('button', { name: 'Open' }));
  await user.click(within(first).getByRole('button', { name: 'Restore my version' }));

  expect(props.onopen).toHaveBeenCalledExactlyOnceWith(readOnly.key);
  expect(props.onrestore).toHaveBeenCalledExactlyOnceWith(replaced, replacement);
});

test('Cancel and Escape answer nothing', async () => {
  const user = userEvent.setup();
  const props = show(asking([leftOut({ kind: 'readOnly' })]));

  await user.click(screen.getByRole('button', { name: 'Cancel' }));
  await user.keyboard('{Escape}');

  expect(props.oncancel).toHaveBeenCalledTimes(2);
  expect(props.onanswer).not.toHaveBeenCalled();
});

test('an Event without a title is named "(No title)", in the title and in its line', () => {
  show({ ...asking([leftOut({ kind: 'readOnly' }, '')]), title: '' });

  expect(
    screen.getByRole('alertdialog', { name: 'Undo the changes to “⁨(No title)⁩”?' }),
  ).toBeVisible();
  expect(lines()).toEqual(['“⁨(No title)⁩”: “⁨Home⁩” is read-only.']);
});

test('a hostile title and Calendar name are shown as text', () => {
  const names = { accounts: [localAccount], calendars: [{ ...home, name: hostile.calendarName }] };
  render(AsksFirstDialog, {
    asking: asking([leftOut({ kind: 'readOnly' }, hostile.title)]),
    redo: false,
    names,
    now,
    onanswer: vi.fn(),
    onopen: vi.fn(),
    onrestore: vi.fn(),
    oncancel: vi.fn(),
  });

  expect(lines()).toEqual([hostile.expected.undoLeftOutReadOnly]);
  expect(document.querySelector('script, img')).toBeNull();
});
