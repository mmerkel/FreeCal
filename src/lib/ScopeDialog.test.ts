// The Scope Prompt as the Scope Dialog shows it: its choices, which one is preselected, and
// the checkboxes for Exceptions with values of their own: whether those
// whose Occurrence goes are removed, and whether those that stay change too.
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, test, vi } from 'vitest';
import type { ExceptionCounts, TakenFields } from '../core/types';
import { eventFingerprint } from '../test/ids';
import ScopeDialog, { type ScopeChange } from './ScopeDialog.svelte';

/** The Event Fingerprint the counts carry. */
const counted = eventFingerprint('counted');
const title: TakenFields = { title: true, location: false, description: false };
const nothingTaken: TakenFields = { title: false, location: false, description: false };

/** Counts of Exceptions that stay in each scope, none dropped, for a change of the title from an Occurrence with no values of its own. */
const staying = (thisAndFollowing: number, all: number): ExceptionCounts => ({
  thisAndFollowing: { stay: thisAndFollowing, dropped: 0, cancelledBack: 0 },
  all: { stay: all, dropped: 0, cancelledBack: 0 },
  taken: title,
  ownValues: nothingTaken,
  fingerprint: counted,
});

function show(change: ScopeChange, counts: ExceptionCounts = staying(0, 0)) {
  const onchoose = vi.fn();
  render(ScopeDialog, { change, counts, onchoose });
  return onchoose;
}

const radio = (name: string) => screen.getByRole('radio', { name });
const exceptionsToo = () => screen.getByRole('checkbox', { name: /^Also change/ });
const removeDropped = () => screen.getByRole('checkbox', { name: /^Remove/ });

test('the scopes come in order, with "This event" chosen and focused, so Enter confirms', async () => {
  const user = userEvent.setup();
  const onchoose = show('edit');

  expect(screen.getAllByRole('radio').map((choice) => choice.getAttribute('value'))).toEqual([
    'this',
    'thisAndFollowing',
    'all',
  ]);
  expect(radio('This event')).toBeChecked();
  expect(radio('This event')).toHaveFocus();
  expect(screen.getByRole('button', { name: 'Change' })).toHaveClass('solid');
  await user.keyboard('{Enter}');

  expect(onchoose).toHaveBeenCalledExactlyOnceWith({ scope: 'this' });
});

test('a changed repeat rule can’t be for this event alone', async () => {
  const user = userEvent.setup();
  const onchoose = show('editRepeat');

  expect(radio('This event')).toBeDisabled();
  expect(radio('This and following events')).toBeChecked();
  expect(radio('This and following events')).toHaveFocus();
  await user.click(screen.getByRole('button', { name: 'Change' }));

  expect(onchoose).toHaveBeenCalledExactlyOnceWith({
    scope: 'thisAndFollowing',
    fingerprint: counted,
    exceptionsToo: false,
    removeDropped: true,
  });
});

test.each([
  ['This event', { scope: 'this' }],
  ['This and following events', { scope: 'thisAndFollowing', fingerprint: counted }],
  ['All events', { scope: 'all', fingerprint: counted }],
])(
  'choosing %s hands back the Event Fingerprint of the counts for a wider scope only',
  async (name, chosen) => {
    const user = userEvent.setup();
    const onchoose = show('edit');

    await user.click(radio(name));
    await user.click(screen.getByRole('button', { name: 'Change' }));

    expect(onchoose).toHaveBeenCalledOnce();
    const [choice] = onchoose.mock.calls[0];
    expect(choice).toMatchObject(chosen);
    if (chosen.scope === 'this') expect(choice).not.toHaveProperty('fingerprint');
  },
);

test('a move confirms with "Move", and Cancel chooses nothing', async () => {
  const user = userEvent.setup();
  const onchoose = show('move');

  expect(screen.getByRole('button', { name: 'Move' })).toBeInTheDocument();
  await user.click(screen.getByRole('button', { name: 'Cancel' }));

  expect(onchoose).toHaveBeenCalledExactlyOnceWith(null);
});

test('without Exceptions of their own in any scope there is no checkbox, as the question was before', () => {
  show('edit');

  expect(screen.queryByRole('checkbox')).toBeNull();
});

test('the checkbox counts the Exceptions in the chosen scope, ticked, greyed out for this event', async () => {
  const user = userEvent.setup();
  const onchoose = show('edit', staying(1, 3));

  expect(exceptionsToo()).toBeDisabled();
  expect(exceptionsToo()).toBeChecked();
  await user.click(radio('This and following events'));
  expect(exceptionsToo()).toBeEnabled();
  expect(exceptionsToo()).toHaveAccessibleName(
    'Also change the title of the 1 event changed on its own',
  );
  await user.click(radio('All events'));
  expect(exceptionsToo()).toHaveAccessibleName(
    'Also change the title of the 3 events changed on their own',
  );
  await user.click(screen.getByRole('button', { name: 'Change' }));

  expect(onchoose).toHaveBeenCalledExactlyOnceWith({
    scope: 'all',
    fingerprint: counted,
    exceptionsToo: true,
    removeDropped: true,
  });
});

test('unticked, the Exceptions keep their own values', async () => {
  const user = userEvent.setup();
  const onchoose = show('edit', staying(1, 3));

  await user.click(radio('All events'));
  await user.click(exceptionsToo());
  await user.click(screen.getByRole('button', { name: 'Change' }));

  expect(onchoose).toHaveBeenCalledExactlyOnceWith({
    scope: 'all',
    fingerprint: counted,
    exceptionsToo: false,
    removeDropped: true,
  });
});

test.each([
  [{ ...nothingTaken, location: true }, 'the location'],
  [{ ...nothingTaken, description: true }, 'the description'],
  [{ ...title, location: true }, 'the title and location'],
  [{ ...title, description: true }, 'the title and description'],
  [{ ...nothingTaken, location: true, description: true }, 'the location and description'],
  [{ title: true, location: true, description: true }, 'the title, location and description'],
])('the checkbox names the fields the change touches: %o', (taken, fields) => {
  show('edit', { ...staying(2, 2), taken });

  expect(exceptionsToo()).toHaveAccessibleName(
    `Also change ${fields} of the 2 events changed on their own`,
  );
});

test('a change that touches none of the fields shows no "Also change …"', () => {
  show('edit', { ...staying(2, 2), taken: nothingTaken });

  expect(screen.queryAllByRole('checkbox')).toEqual([]);
});

test.each([
  ['All events', 'all'],
  ['This and following events', 'thisAndFollowing'],
] as const)(
  'for %s, a line names the values of its own the Recurring Event takes beyond the edit',
  async (label, scope) => {
    const user = userEvent.setup();
    const ownLocation = { ...nothingTaken, location: true };
    const onchoose = show('edit', {
      ...staying(0, 0),
      taken: { ...title, location: true },
      ownValues: ownLocation,
      fingerprint: counted,
    });
    const line = 'The series takes this event’s location';

    expect(screen.queryByText(line)).toBeNull();
    await user.click(radio(label));
    expect(screen.getByText(line)).toBeVisible();
    expect(screen.queryAllByRole('checkbox')).toEqual([]);
    await user.click(screen.getByRole('button', { name: 'Change' }));

    expect(onchoose).toHaveBeenCalledExactlyOnceWith({
      scope,
      fingerprint: counted,
      exceptionsToo: false,
      removeDropped: true,
    });
  },
);

test.each([
  [{ ...title, location: true }, 'title and location'],
  [{ title: true, location: true, description: true }, 'title, location and description'],
])(
  'the line names each value the Recurring Event takes beyond the edit: %o',
  async (ownValues, fields) => {
    const user = userEvent.setup();
    show('edit', { ...staying(0, 0), taken: ownValues, ownValues });

    await user.click(radio('All events'));
    expect(screen.getByText(`The series takes this event’s ${fields}`)).toBeVisible();
  },
);

test('no line names values taken beyond the edit where the Recurring Event takes none', async () => {
  const user = userEvent.setup();
  show('edit', staying(1, 1));

  await user.click(radio('All events'));
  expect(screen.queryByText(/^The series takes/)).toBeNull();
});

test('greyed out, the checkbox keeps its value and is ignored', async () => {
  const user = userEvent.setup();
  const onchoose = show('move', staying(0, 2));

  await user.click(radio('All events'));
  await user.click(exceptionsToo());
  await user.click(exceptionsToo());
  await user.click(radio('This and following events'));
  expect(exceptionsToo()).toBeDisabled();
  expect(exceptionsToo()).toBeChecked();
  await user.click(screen.getByRole('button', { name: 'Move' }));
  await user.click(radio('This event'));
  expect(exceptionsToo()).toBeDisabled();
  expect(exceptionsToo()).toBeChecked();
  await user.click(screen.getByRole('button', { name: 'Move' }));

  expect(onchoose.mock.calls).toEqual([
    [
      {
        scope: 'thisAndFollowing',
        fingerprint: counted,
        exceptionsToo: false,
        removeDropped: true,
      },
    ],
    [{ scope: 'this' }],
  ]);
});

test('a change that drops Exceptions asks to remove them, ticked at first, counting each scope’s', async () => {
  const user = userEvent.setup();
  const onchoose = show('editRepeat', {
    thisAndFollowing: { stay: 0, dropped: 1, cancelledBack: 0 },
    all: { stay: 1, dropped: 3, cancelledBack: 0 },
    taken: title,
    ownValues: nothingTaken,
    fingerprint: counted,
  });

  expect(removeDropped()).toBeChecked();
  expect(removeDropped()).toHaveAccessibleName(
    'Remove the 1 event changed on its own that doesn’t fit the new series',
  );
  expect(exceptionsToo()).toBeDisabled();
  await user.click(radio('All events'));
  expect(removeDropped()).toHaveAccessibleName(
    'Remove the 3 events changed on their own that don’t fit the new series',
  );
  expect(exceptionsToo()).toHaveAccessibleName(
    'Also change the title of the 1 event changed on its own',
  );
  await user.click(removeDropped());
  await user.click(screen.getByRole('button', { name: 'Change' }));

  expect(onchoose).toHaveBeenCalledExactlyOnceWith({
    scope: 'all',
    fingerprint: counted,
    exceptionsToo: true,
    removeDropped: false,
  });
});

test('where none stay, only the checkbox for those dropped shows', () => {
  show('editRepeat', {
    thisAndFollowing: { stay: 0, dropped: 2, cancelledBack: 0 },
    all: { stay: 0, dropped: 2, cancelledBack: 0 },
    taken: nothingTaken,
    ownValues: nothingTaken,
    fingerprint: counted,
  });

  expect(screen.getAllByRole('checkbox')).toEqual([removeDropped()]);
});

test('the cancelled events that come back are named for the chosen scope only', async () => {
  const user = userEvent.setup();
  show('move', {
    thisAndFollowing: { stay: 0, dropped: 0, cancelledBack: 1 },
    all: { stay: 0, dropped: 0, cancelledBack: 2 },
    taken: nothingTaken,
    ownValues: nothingTaken,
    fingerprint: counted,
  });

  expect(screen.queryByText(/come.? back/)).toBeNull();
  await user.click(radio('This and following events'));
  expect(screen.getByText('1 cancelled event comes back')).toBeVisible();
  await user.click(radio('All events'));
  expect(screen.getByText('2 cancelled events come back')).toBeVisible();
});

test('no line names cancelled events where none come back', async () => {
  const user = userEvent.setup();
  show('move', staying(1, 1));

  await user.click(radio('All events'));
  expect(screen.queryByText(/come.? back/)).toBeNull();
});

test('"All events" isn’t offered where the change moves another than the first to another day, and says why', () => {
  show('move', {
    thisAndFollowing: { stay: 0, dropped: 0, cancelledBack: 0 },
    all: null,
    taken: nothingTaken,
    ownValues: nothingTaken,
    fingerprint: counted,
  });

  expect(radio('All events')).toBeDisabled();
  expect(screen.getByText('Only the first event can move all events to another day')).toBeVisible();
});

test('"All events" is offered with no line about it where the core counts it', () => {
  show('move');

  expect(radio('All events')).toBeEnabled();
  expect(screen.queryByText(/Only the first event/)).toBeNull();
});
