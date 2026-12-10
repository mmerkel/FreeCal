import { describe, expect, test } from 'vitest';
import { samples } from '../core/samples.generated';
import type { Calendar, Event, EventDraft, Occurrence, Repeat, Signal } from '../core/types';
import hostile from '../../fixtures/hostile-event.json';
import { dateChanged } from '../test/answers';
import { calendarId, combinedEventKey, recurrenceId as recurrenceIdOf } from '../test/ids';
import { branded, failure, FakeCore, first, settled } from '../test/fakeCore';
import { WindowDialogs } from './windowDialogs.svelte';
import { WindowModel } from './windowModel.svelte';

const sampleEvent = first<Event>(samples.Event);
/** The sample Occurrence of a Recurring Event. */
const recurring = branded<Occurrence>(
  samples.Occurrence.find((occurrence) => occurrence.recurrenceId !== null)!,
);
const recurrenceId = recurring.recurrenceId!;
/** The Exception that `recurring` is an Occurrence of. */
const exception = branded<Event>(
  samples.Event.find((event) => event.combinedEventKey === recurring.combinedEventKey)!,
);
/** `recurring` after a change put its recurrence ID into another form, as a date. */
const rewritten: Occurrence = {
  ...recurring,
  combinedEventKey: combinedEventKey('["2","dentist@example.org","2026-10-05"]'),
  recurrenceId: recurrenceIdOf('2026-10-05'),
};
const weekly = first<Repeat>(samples.Repeat);
const shownTimes = branded<Event['shownTimes']>(samples.ShownTimes[1]);
const file = '/home/user/a.ics';

/** Window Dialogs on a started Window Model, which shows the sample Occurrences. */
async function started(core = new FakeCore()) {
  const model = new WindowModel(core);
  model.start();
  await settled();
  model.showRange({
    from: Temporal.PlainDate.from('2026-10-05'),
    to: Temporal.PlainDate.from('2026-10-12'),
  });
  await settled();
  const dialogs = new WindowDialogs(core, model);
  core.calls.splice(0);
  return { core, model, dialogs };
}

/** Opens the editor for the Occurrence `recurrenceId` of a Recurring Event repeating `repeat`. */
async function editingOccurrence(repeat: Repeat | null = weekly) {
  const opened = started();
  const { core, dialogs } = await opened;
  core.answer('event', { ...sampleEvent, repeat });
  dialogs.openDetails(sampleEvent.combinedEventKey, recurrenceId);
  await settled();
  dialogs.startEditing();
  core.calls.splice(0);
  return opened;
}

/** The draft the open editor started from. */
const draftOf = (dialogs: WindowDialogs): EventDraft => {
  const open = dialogs.open;
  if (open?.kind !== 'editing' && open?.kind !== 'creating') throw new Error('No editor is open');
  return open.draft;
};

/** Counts of 4 Exceptions that stay from the Occurrence on, and 5 for all events. */
const fourAndFive = {
  thisAndFollowing: { stay: 4, dropped: 0 },
  all: { stay: 5, dropped: 0 },
};

describe('the Scope Prompt of an edit', () => {
  test('asks once the Exceptions are counted, and saves for the scope chosen', async () => {
    const { core, dialogs } = await editingOccurrence();
    const draft = { ...draftOf(dialogs), title: 'Changed' };
    const counts = core.pending('exceptionCounts');
    core.answer('editOccurrence', recurring);

    const saved = dialogs.save(draft);
    await settled();

    expect(dialogs.scopePrompt).toEqual({ change: 'edit' });
    expect(dialogs.isOpen).toBe(true);

    counts.resolve(fourAndFive);
    await settled();

    expect(dialogs.scopePrompt).toEqual({
      change: 'edit',
      counts: fourAndFive,
    });

    dialogs.chooseScope({ scope: 'thisAndFollowing', exceptionsToo: true, removeDropped: true });
    await saved;

    expect(core.callsOf('exceptionCounts')).toEqual([
      [sampleEvent.combinedEventKey, recurrenceId, draft],
    ]);
    expect(core.callsOf('editOccurrence')).toEqual([
      [
        sampleEvent.combinedEventKey,
        recurrenceId,
        { scope: 'thisAndFollowing', exceptionsToo: true, removeDropped: true },
        draft,
      ],
    ]);
    expect(dialogs.scopePrompt).toBeUndefined();
    expect(dialogs.open).toEqual({ kind: 'details' });
    expect(dialogs.selectedEventKey).toBe(recurring.combinedEventKey);
    expect(dialogs.selectedRecurrenceId).toBe(recurrenceId);
  });

  test('Cancel leaves the editor open and saves nothing', async () => {
    const { core, dialogs } = await editingOccurrence();
    const editor = dialogs.open;

    const saved = dialogs.save(draftOf(dialogs));
    await settled();
    dialogs.chooseScope(null);
    await saved;

    expect(core.callsOf('editOccurrence')).toEqual([]);
    expect(dialogs.scopePrompt).toBeUndefined();
    expect(dialogs.open).toEqual(editor);
  });

  test('an edit the core counts nothing for, of an Exception naming no Occurrence, asks nothing and changes it alone', async () => {
    const { core, dialogs } = await editingOccurrence();
    const draft = { ...draftOf(dialogs), title: 'Changed' };
    core.answer('exceptionCounts', null);
    core.answer('editOccurrence', recurring);

    await dialogs.save(draft);

    expect(dialogs.scopePrompt).toBeUndefined();
    expect(core.callsOf('editOccurrence')).toEqual([
      [
        sampleEvent.combinedEventKey,
        recurrenceId,
        { scope: 'this', exceptionsToo: false, removeDropped: true },
        draft,
      ],
    ]);
    expect(dialogs.open?.kind).toBe('details');
  });

  test('an edit of a single Event asks nothing', async () => {
    const { core, dialogs } = await started();
    dialogs.openDetails(sampleEvent.combinedEventKey);
    await settled();
    dialogs.startEditing();
    const draft = draftOf(dialogs);

    await dialogs.save(draft);

    expect(core.callsOf('exceptionCounts')).toEqual([]);
    expect(core.callsOf('editEvent')).toEqual([[sampleEvent.combinedEventKey, draft]]);
    expect(dialogs.open?.kind).toBe('details');
  });

  test('after an edit the details follow the key the core answers, as a move to another Calendar gives', async () => {
    const { core, dialogs } = await started();
    dialogs.openDetails(combinedEventKey('in-home'));
    await settled();
    dialogs.startEditing();
    const moved = combinedEventKey('in-work');
    core.answer('editEvent', { ...sampleEvent, combinedEventKey: moved });
    core.answer('event', { ...sampleEvent, combinedEventKey: moved });
    core.calls.splice(0);

    await dialogs.save(draftOf(dialogs));
    await settled();

    expect(dialogs.open?.kind).toBe('details');
    expect(dialogs.selectedEventKey).toBe(moved);
    expect(core.callsOf('event')).toContainEqual([moved]);
  });

  test('after a drag rewrites the open Exception’s recurrence ID in another form, the details and the grid hold its new key', async () => {
    const { core, dialogs } = await started();
    core.answer('event', exception);
    dialogs.openDetails(recurring.combinedEventKey, recurrenceId);
    await settled();
    core.answer('rescheduleOccurrence', rewritten);

    const moved = dialogs.reschedule(recurring.combinedEventKey, recurrenceId, shownTimes);
    await settled();
    dialogs.chooseScope({ scope: 'all', exceptionsToo: false, removeDropped: true });
    await moved;
    await settled();
    const selected = [dialogs.selectedEventKey, dialogs.selectedRecurrenceId];
    core.answer('deleteOccurrence', undefined);
    await dialogs.removeOccurrence();

    expect(selected).toEqual([rewritten.combinedEventKey, rewritten.recurrenceId]);
    expect(core.callsOf('event').at(-1)).toEqual([rewritten.combinedEventKey]);
    expect(core.callsOf('deleteOccurrence')).toEqual([
      [rewritten.combinedEventKey, rewritten.recurrenceId],
    ]);
  });

  test('after a drag rewrites the recurrence ID of the Exception being edited, the editor and the grid hold its new key', async () => {
    const { core, dialogs } = await started();
    core.answer('event', exception);
    dialogs.openDetails(recurring.combinedEventKey, recurrenceId);
    await settled();
    dialogs.startEditing();
    const draft = draftOf(dialogs);
    core.answer('rescheduleOccurrence', rewritten);

    const moved = dialogs.reschedule(recurring.combinedEventKey, recurrenceId, shownTimes);
    await settled();
    dialogs.chooseScope({ scope: 'all', exceptionsToo: false, removeDropped: true });
    await moved;
    const selected = [dialogs.selectedEventKey, dialogs.selectedRecurrenceId];
    const saved = dialogs.save(draft);
    await settled();
    dialogs.chooseScope({ scope: 'this', exceptionsToo: false, removeDropped: true });
    await saved;

    expect(selected).toEqual([rewritten.combinedEventKey, rewritten.recurrenceId]);
    expect(core.callsOf('exceptionCounts').at(-1)).toEqual([
      rewritten.combinedEventKey,
      rewritten.recurrenceId,
      draft,
    ]);
    expect(core.callsOf('editOccurrence')).toEqual([
      [
        rewritten.combinedEventKey,
        rewritten.recurrenceId,
        { scope: 'this', exceptionsToo: false, removeDropped: true },
        draft,
      ],
    ]);
  });

  test('after an edit rewrites the open Exception’s recurrence ID in another form, the details, the editor and the grid hold its new key', async () => {
    const { core, dialogs } = await started();
    core.answer('event', exception);
    dialogs.openDetails(recurring.combinedEventKey, recurrenceId);
    await settled();
    dialogs.startEditing();
    core.answer('editOccurrence', rewritten);

    const saved = dialogs.save(draftOf(dialogs));
    await settled();
    dialogs.chooseScope({ scope: 'all', exceptionsToo: false, removeDropped: true });
    await saved;
    await settled();
    const selected = [dialogs.selectedEventKey, dialogs.selectedRecurrenceId];
    dialogs.startEditing();
    const draft = draftOf(dialogs);
    const savedAgain = dialogs.save(draft);
    await settled();
    dialogs.chooseScope({ scope: 'this', exceptionsToo: false, removeDropped: true });
    await savedAgain;

    expect(selected).toEqual([rewritten.combinedEventKey, rewritten.recurrenceId]);
    expect(core.callsOf('event').at(-1)).toEqual([rewritten.combinedEventKey]);
    expect(core.callsOf('editOccurrence').at(-1)).toEqual([
      rewritten.combinedEventKey,
      rewritten.recurrenceId,
      { scope: 'this', exceptionsToo: false, removeDropped: true },
      draft,
    ]);
  });

  test('a drag of another Occurrence leaves the open key as it is', async () => {
    const { core, dialogs } = await started();
    dialogs.openDetails(sampleEvent.combinedEventKey, recurrenceId);
    await settled();
    core.answer('rescheduleOccurrence', rewritten);

    const moved = dialogs.reschedule(
      sampleEvent.combinedEventKey,
      recurrenceIdOf('2026-10-12T09:30:00[Europe/Berlin]'),
      shownTimes,
    );
    await settled();
    dialogs.chooseScope({ scope: 'this', exceptionsToo: false, removeDropped: true });
    await moved;

    expect([dialogs.selectedEventKey, dialogs.selectedRecurrenceId]).toEqual([
      sampleEvent.combinedEventKey,
      recurrenceId,
    ]);
  });
});

describe('the Scope Prompt of a changed repeat', () => {
  test('asks about the repeat, and saves for the scope chosen', async () => {
    const { core, dialogs } = await editingOccurrence();
    const draft = { ...draftOf(dialogs), repeat: { ...weekly, interval: 3 } };

    const saved = dialogs.save(draft);
    await settled();

    expect(dialogs.scopePrompt?.change).toBe('editRepeat');

    dialogs.chooseScope({ scope: 'all', exceptionsToo: false, removeDropped: true });
    await saved;

    expect(core.callsOf('editOccurrence')).toEqual([
      [
        sampleEvent.combinedEventKey,
        recurrenceId,
        { scope: 'all', exceptionsToo: false, removeDropped: true },
        draft,
      ],
    ]);
  });

  test('Cancel leaves the editor open and saves nothing', async () => {
    const { core, dialogs } = await editingOccurrence();

    const saved = dialogs.save({ ...draftOf(dialogs), repeat: null });
    await settled();

    expect(dialogs.scopePrompt?.change).toBe('editRepeat');

    dialogs.chooseScope(null);
    await saved;

    expect(core.callsOf('editOccurrence')).toEqual([]);
    expect(dialogs.open?.kind).toBe('editing');
  });
});

describe('the Scope Prompt of a drop', () => {
  test('asks which Occurrences move, and moves those chosen', async () => {
    const { core, dialogs } = await started();

    const moved = dialogs.reschedule(combinedEventKey('event-3'), recurrenceId, shownTimes);
    await settled();

    expect(dialogs.scopePrompt?.change).toBe('move');
    expect(dialogs.dropHeld).toBe(true);

    dialogs.chooseScope({ scope: 'this', exceptionsToo: false, removeDropped: true });
    await moved;

    expect(core.callsOf('rescheduleOccurrence')).toEqual([
      [
        combinedEventKey('event-3'),
        recurrenceId,
        { scope: 'this', exceptionsToo: false, removeDropped: true },
        shownTimes,
      ],
    ]);
    expect(dialogs.dropHeld).toBe(false);
  });

  test('Cancel rejects, so that the grid puts the Occurrence back, and moves nothing', async () => {
    const { core, dialogs } = await started();

    const moved = dialogs.reschedule(combinedEventKey('event-3'), recurrenceId, shownTimes);
    await settled();
    dialogs.chooseScope(null);

    await expect(moved).rejects.toThrow();
    expect(core.callsOf('rescheduleOccurrence')).toEqual([]);
    expect(dialogs.scopePrompt).toBeUndefined();
  });

  test('holds a "Date changed" from the start until it is answered', async () => {
    const { core, model, dialogs } = await started();
    const counts = core.pending('rescheduleExceptionCounts');

    const moved = dialogs.reschedule(combinedEventKey('event-3'), recurrenceId, shownTimes);
    dateChanged(core, '2026-10-06');
    counts.resolve();
    await settled();

    expect(model.navigation?.date.toString()).toBe('2026-10-04');

    dialogs.chooseScope(null);
    await expect(moved).rejects.toThrow();

    expect(model.navigation?.date.toString()).toBe('2026-10-06');
  });

  test('a single Event moves without asking', async () => {
    const { core, dialogs } = await started();

    await dialogs.reschedule(combinedEventKey('event-3'), null, shownTimes);

    expect(core.callsOf('rescheduleExceptionCounts')).toEqual([]);
    expect(core.callsOf('rescheduleEvent')).toEqual([[combinedEventKey('event-3'), shownTimes]]);
  });

  test('a failed move says why and rejects, until a move succeeds', async () => {
    const { core, dialogs } = await started();
    core.answer('rescheduleEvent', failure({ code: 'localStoreFailed' }));

    await expect(
      dialogs.reschedule(combinedEventKey('event-3'), null, shownTimes),
    ).rejects.toBeDefined();

    expect(dialogs.rescheduleFailure).toBeTruthy();

    core.answer('rescheduleEvent', sampleEvent);
    await dialogs.reschedule(combinedEventKey('event-3'), null, shownTimes);

    expect(dialogs.rescheduleFailure).toBeUndefined();
  });
});

describe('one dialog at a time', () => {
  test('opening one closes the one open, and the Window Model stops reading closed details', async () => {
    const { model, dialogs } = await started();
    dialogs.openDetails(combinedEventKey('event-3'));
    await settled();

    expect(model.opened).toBeDefined();

    dialogs.openSettings();

    expect(dialogs.open).toEqual({ kind: 'settings' });
    expect(model.opened).toBeUndefined();
    expect(dialogs.selectedEventKey).toBeUndefined();
  });

  test('a file picked while something else opened is let go', async () => {
    const { core, dialogs } = await started();
    const picked = core.pending('pickImportFile');

    const importing = dialogs.startImport();
    await settled();
    dialogs.openAbout();
    picked.resolve(file);
    await importing;

    expect(dialogs.open).toEqual({ kind: 'about' });
    expect(core.callsOf('discardImport')).toEqual([[]]);
  });

  test('a file the shell fails to let go of is a Log line', async () => {
    const { core, dialogs } = await started();
    core.answer('discardImport', failure({ code: 'noFileToImport' }));
    const picked = core.pending('pickImportFile');

    const importing = dialogs.startImport();
    await settled();
    dialogs.openAbout();
    picked.resolve(file);
    await importing;
    await settled();

    expect(core.callsOf('logWindowFailure')).toEqual([
      ['Letting go of the file picked to import failed: {"code":"noFileToImport"}'],
    ]);
  });

  test('About without the version it failed to read writes a Log line', async () => {
    const { core, dialogs } = await started();
    core.answer('version', failure({ code: 'localStoreFailed' }));

    dialogs.openAbout();
    await settled();

    expect(dialogs.open).toEqual({ kind: 'about' });
    expect(core.callsOf('logWindowFailure')).toEqual([
      ['Reading FreeCal’s version for About failed: {"code":"localStoreFailed"}'],
    ]);
  });

  test('so is one picked while a drop’s Scope Prompt opened', async () => {
    const { core, dialogs } = await started();
    const picked = core.pending('pickImportFile');

    const importing = dialogs.startImport();
    await settled();
    void dialogs.reschedule(combinedEventKey('event-3'), recurrenceId, shownTimes).catch(() => {});
    await settled();
    picked.resolve(file);
    await importing;

    expect(dialogs.open).toBeUndefined();
    expect(core.callsOf('discardImport')).toEqual([[]]);

    dialogs.chooseScope(null);
  });

  test('details close once their Event is gone', async () => {
    const { core, dialogs } = await started();
    dialogs.openDetails(combinedEventKey('event-3'));
    await settled();

    core.answer('event', failure({ code: 'eventNotFound' }));
    core.emit(samples.Signal.find((found) => found.kind === 'occurrencesChanged') as Signal);
    await settled();

    expect(dialogs.open).toBeUndefined();
  });
});

describe('writes', () => {
  test('a new Event goes into the first shown writable Calendar', async () => {
    const { core, dialogs } = await started();
    dialogs.startCreating(shownTimes);
    const draft = draftOf(dialogs);

    expect(draft.calendarId).toBe(calendarId(2));

    await dialogs.save(draft);

    expect(core.callsOf('createEvent')).toEqual([[draft]]);
    expect(dialogs.open).toBeUndefined();
  });

  test('without a writable Calendar, a notice says where to create one', async () => {
    const core = new FakeCore();
    core.answer('listCalendars', []);
    const { dialogs } = await started(core);

    dialogs.startCreating(shownTimes);

    expect(dialogs.open?.kind).toBe('notice');
  });

  test('a failed delete says why and leaves the details open', async () => {
    const { core, dialogs } = await started();
    core.answer('deleteOccurrence', failure({ code: 'localStoreFailed' }));
    dialogs.openDetails(sampleEvent.combinedEventKey, recurrenceId);
    await settled();

    await dialogs.removeOccurrence();

    expect(core.callsOf('deleteOccurrence')).toEqual([
      [sampleEvent.combinedEventKey, recurrenceId],
    ]);
    expect(dialogs.failure).toBeTruthy();
    expect(dialogs.open?.kind).toBe('details');
  });

  test('a refused drag says the Calendar is read-only in the toast', async () => {
    const core = new FakeCore();
    const calendar = first<Calendar>(samples.Calendar);
    core.answer('listCalendars', [{ ...calendar, readOnly: true }]);
    const { dialogs } = await started(core);

    dialogs.refuseDrag(recurring.combinedEventKey, recurrenceId);

    expect(dialogs.toast?.message).toContain(`its calendar “⁨${calendar.name}⁩” is read-only`);
    expect(dialogs.toast?.stays).toBe(true);
    dialogs.dismissToast();
    expect(dialogs.toast).toBeUndefined();
  });

  test('a refused drag of an Event with guests in a writable Calendar says so', async () => {
    const { dialogs } = await started();
    expect(recurring.hasGuests).toBe(true);

    dialogs.refuseDrag(recurring.combinedEventKey, recurrenceId);

    expect(dialogs.toast?.message).toContain('has guests');
  });
});

describe('the import flow', () => {
  /** Window Dialogs with the import dialog open for `file`. */
  async function importing() {
    const opened = await started();
    opened.core.answer('pickImportFile', file);
    await opened.dialogs.startImport();
    opened.core.calls.splice(0);
    return opened;
  }

  test('the file picked opens the import dialog, into the first shown writable Calendar', async () => {
    const { core, dialogs } = await started();
    core.answer('pickImportFile', file);

    await dialogs.startImport();

    expect(dialogs.open).toEqual({ kind: 'importing', file, calendarId: calendarId(2) });
    expect(dialogs.isOpen).toBe(true);
  });

  test('no file picked opens nothing', async () => {
    const { core, dialogs } = await started();

    await dialogs.startImport();

    expect(dialogs.open).toBeUndefined();
    expect(core.callsOf('discardImport')).toEqual([]);
  });

  test('a file that can’t be picked says why', async () => {
    const { core, dialogs } = await started();
    core.answer('pickImportFile', failure({ code: 'localStoreFailed' }));

    await dialogs.startImport();

    expect(dialogs.open?.kind).toBe('notice');
  });

  test('without a writable Calendar, a notice says where to create one, and no file is asked for', async () => {
    const core = new FakeCore();
    core.answer('listCalendars', []);
    const { dialogs } = await started(core);

    await dialogs.startImport();

    expect(dialogs.open?.kind).toBe('notice');
    expect(core.callsOf('pickImportFile')).toEqual([]);
  });

  test('says "Working…" while it runs, then closes and says what changed in the toast', async () => {
    const { core, dialogs } = await importing();
    const ran = core.pending('runImport');

    const run = dialogs.runImport(calendarId(2), 'update');
    await settled();

    expect(dialogs.working).toContain('a.ics');
    // Nothing closes the dialog while its import runs.
    dialogs.cancelImport();
    expect(dialogs.open?.kind).toBe('importing');
    expect(core.callsOf('discardImport')).toEqual([]);

    ran.resolve();
    await run;

    expect(core.callsOf('runImport')).toEqual([[calendarId(2), 'update']]);
    expect(dialogs.working).toBeUndefined();
    expect(dialogs.open).toBeUndefined();
    expect(dialogs.toast?.message).toContain('a.ics');
  });

  // until ticket 183: an import offers Undo again, whereas one that changed nothing doesn't
  test.skip('an import that changed nothing offers no Undo', async () => {
    const { core, dialogs } = await importing();
    core.answer('runImport', { imported: 0, updated: 0, skipped: 3, removed: 0 });

    await dialogs.runImport(calendarId(2), 'skip');

    expect(dialogs.toast).toBeDefined();
    expect(dialogs.toast?.action).toBeUndefined();
  });

  test('a failed import says why in the dialog, which stays open', async () => {
    const { core, dialogs } = await importing();
    core.answer('runImport', failure({ code: 'localStoreFailed' }));

    await dialogs.runImport(calendarId(2), 'update');

    expect(dialogs.importFailure).toBeTruthy();
    expect(dialogs.working).toBeUndefined();
    expect(dialogs.open?.kind).toBe('importing');
    expect(dialogs.toast).toBeUndefined();
  });

  test('Cancel discards the import and closes the dialog', async () => {
    const { core, dialogs } = await importing();

    dialogs.cancelImport();

    expect(core.callsOf('discardImport')).toEqual([[]]);
    expect(dialogs.open).toBeUndefined();
  });
});
