import { describe, expect, test } from 'vitest';
import { samples } from '../core/samples.generated';
import type {
  Account,
  AsksFirst,
  Calendar,
  OccurrenceDetails,
  EventDraft,
  Occurrence,
  Repeat,
  Signal,
  Undone,
  UndoReply,
} from '../core/types';
import hostile from '../../fixtures/hostile-event.json';
import { t } from '../i18n';
import {
  caldavAccount,
  calendar,
  dateChanged,
  event,
  localAccount,
  scriptWindow,
} from '../test/answers';
import { calendarId, eventEntryId, occurrenceReference, snapshotId } from '../test/ids';
import { branded, failure, FakeCore, first, settled } from '../test/fakeCore';
import { WindowDialogs } from './windowDialogs.svelte';
import { WindowModel } from './windowModel.svelte';

const sampleEvent = first<OccurrenceDetails>(samples.OccurrenceDetails);
/** The sample Occurrence of a Recurring Event. */
const recurring = branded<Occurrence>(
  samples.Occurrence.find((occurrence) => occurrence.reference.kind === 'ofTheRule')!,
);
const identity = recurring.reference.identity;
/** The sample details of that Occurrence, as the core reads them by its identity. */
const recurringDetails = branded<OccurrenceDetails>(
  samples.OccurrenceDetails.find((details) => 'recurrenceId' in details.reference.identity)!,
);
/** A single-kind Event's ID, Occurrence Identity and Occurrence Reference. */
const single = eventEntryId(3);
const singleIdentity = { event: single };
const singleReference = occurrenceReference(singleIdentity, 'single');
const weekly = first<Repeat>(samples.Repeat);
const shownTimes = branded<OccurrenceDetails['shownTimes']>(samples.ShownTimes[1]);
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

/** Opens the editor for the Occurrence `identity` of a Recurring Event repeating `repeat`. */
async function editingOccurrence(repeat: Repeat | null = weekly) {
  const opened = started();
  const { core, dialogs } = await opened;
  core.answer('occurrenceDetails', { ...recurringDetails, repeat });
  dialogs.openDetails(identity);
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

/** The Snapshot the counts carry. */
const counted = snapshotId(7);
/** Counts of 4 Exceptions that stay from the Occurrence on, and 5 for all events. */
const fourAndFive = {
  thisAndFollowing: { stay: 4, dropped: 0, cancelledBack: 0 },
  all: { stay: 5, dropped: 0, cancelledBack: 0 },
  taken: { title: true, location: false, description: false },
  ownValues: { title: false, location: false, description: false },
  snapshot: counted,
};

describe('the Scope Prompt of an edit', () => {
  test('asks once the Exceptions are counted, and saves for the scope chosen', async () => {
    const { core, dialogs } = await editingOccurrence();
    const draft = { ...draftOf(dialogs), title: 'Changed' };
    const counts = core.pending('exceptionCounts');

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

    dialogs.chooseScope({
      scope: 'thisAndFollowing',
      snapshot: counted,
      exceptionsToo: true,
      removeDropped: true,
    });
    await saved;

    expect(core.callsOf('exceptionCounts')).toEqual([[recurringDetails.reference, draft]]);
    expect(core.callsOf('editOccurrence')).toEqual([
      [
        recurringDetails.reference,
        {
          scope: 'thisAndFollowing',
          snapshot: counted,
          exceptionsToo: true,
          removeDropped: true,
        },
        draft,
      ],
    ]);
    expect(dialogs.scopePrompt).toBeUndefined();
    expect(dialogs.isOpen).toBe(false);
  });

  test('a Save that makes an Exception leaves nothing open to follow its new ID', async () => {
    const { core, model, dialogs } = await editingOccurrence();
    core.answer('editOccurrence', eventEntryId(99));

    const saved = dialogs.save({ ...draftOf(dialogs), title: 'Changed' });
    await settled();
    dialogs.chooseScope({ scope: 'this' });
    await saved;

    expect(dialogs.isOpen).toBe(false);
    expect(dialogs.selected).toBeUndefined();
    expect(model.selectionKey).toBeUndefined();
    expect(core.callsOf('occurrenceDetails')).toEqual([]);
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

    await dialogs.save(draft);

    expect(dialogs.scopePrompt).toBeUndefined();
    expect(core.callsOf('editOccurrence')).toEqual([
      [recurringDetails.reference, { scope: 'this' }, draft],
    ]);
    expect(dialogs.isOpen).toBe(false);
  });

  test('an edit of an Occurrence of the rule asks the Scope Prompt', async () => {
    // No Recurring Event is changed whole (ADR 0020): the Occurrence Kind alone decides.
    const { core, dialogs } = await started();
    dialogs.openDetails(sampleEvent.reference.identity);
    await settled();
    dialogs.startEditing();
    const draft = draftOf(dialogs);
    core.answer('exceptionCounts', fourAndFive);

    void dialogs.save(draft);
    await settled();

    expect(dialogs.scopePrompt).toBeDefined();
    expect(core.callsOf('exceptionCounts')).toEqual([[sampleEvent.reference, draft]]);
    expect(core.callsOf('editEvent')).toEqual([]);
  });

  test('an edit of an Exception opened by its ID alone asks the Scope Prompt', async () => {
    const { core, dialogs } = await started();
    const exception = branded<OccurrenceDetails>(
      samples.OccurrenceDetails.find((details) => details.reference.kind === 'exception')!,
    );
    core.answer('occurrenceDetails', exception);
    dialogs.openDetails({ event: exception.reference.identity.event });
    await settled();
    dialogs.startEditing();
    const draft = draftOf(dialogs);
    core.answer('exceptionCounts', fourAndFive);

    const saved = dialogs.save(draft);
    await settled();

    expect(dialogs.scopePrompt).toBeDefined();
    expect(core.callsOf('exceptionCounts')).toEqual([[exception.reference, draft]]);
    dialogs.chooseScope({ scope: 'this' });
    await saved;
    expect(core.callsOf('editOccurrence')).toEqual([
      [exception.reference, { scope: 'this' }, draft],
    ]);
    expect(core.callsOf('editEvent')).toEqual([]);
  });

  test('saving an edit of a single Event closes the editor, opens no details and says so', async () => {
    const { core, dialogs } = await started();
    const single = branded<OccurrenceDetails>(
      samples.OccurrenceDetails.find((details) => details.reference.kind === 'single')!,
    );
    core.answer('occurrenceDetails', single);
    dialogs.openDetails(single.reference.identity);
    await settled();
    dialogs.startEditing();
    core.calls.splice(0);

    await dialogs.save(draftOf(dialogs));
    await settled();

    expect(dialogs.isOpen).toBe(false);
    expect(core.callsOf('occurrenceDetails')).toEqual([]);
    expect(dialogs.toast).toEqual({ message: t('undo.done.edited'), stays: false });
  });

  test.each(['this', 'thisAndFollowing', 'all'] as const)(
    'saving an edit of an Occurrence for scope %s closes the editor, opens no details and says so',
    async (scope) => {
      const { core, dialogs } = await editingOccurrence();
      core.answer('exceptionCounts', fourAndFive);

      const saved = dialogs.save({ ...draftOf(dialogs), title: 'Changed' });
      await settled();
      dialogs.chooseScope(
        scope === 'this'
          ? { scope }
          : { scope, snapshot: counted, exceptionsToo: false, removeDropped: true },
      );
      await saved;
      await settled();

      expect(core.callsOf('editOccurrence')).toHaveLength(1);
      expect(dialogs.isOpen).toBe(false);
      expect(core.callsOf('occurrenceDetails')).toEqual([]);
      expect(dialogs.toast).toEqual({ message: t('undo.done.edited'), stays: false });
    },
  );

  test('cancelling the editor opens the details it was opened from again', async () => {
    const { core, dialogs } = await editingOccurrence();

    dialogs.cancelEditing();
    await settled();

    expect(dialogs.open).toEqual({ kind: 'details' });
    expect(dialogs.selected).toEqual(identity);
    expect(core.callsOf('occurrenceDetails')).toEqual([[identity]]);
  });
});

describe('the Scope Prompt of a changed repeat', () => {
  test('asks about the repeat, and saves for the scope chosen', async () => {
    const { core, dialogs } = await editingOccurrence();
    const draft = { ...draftOf(dialogs), repeat: { ...weekly, interval: 3 } };

    const saved = dialogs.save(draft);
    await settled();

    expect(dialogs.scopePrompt?.change).toBe('editRepeat');

    dialogs.chooseScope({
      scope: 'all',
      snapshot: counted,
      exceptionsToo: false,
      removeDropped: true,
    });
    await saved;

    expect(core.callsOf('editOccurrence')).toEqual([
      [
        recurringDetails.reference,
        { scope: 'all', snapshot: counted, exceptionsToo: false, removeDropped: true },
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

    const moved = dialogs.reschedule(recurring.reference, shownTimes);
    await settled();

    expect(dialogs.scopePrompt?.change).toBe('move');
    expect(dialogs.dropHeld).toBe(true);

    dialogs.chooseScope({ scope: 'this' });
    await moved;

    expect(core.callsOf('rescheduleExceptionCounts')).toEqual([[recurring.reference, shownTimes]]);
    expect(core.callsOf('rescheduleOccurrence')).toEqual([
      [recurring.reference, { scope: 'this' }, shownTimes],
    ]);
    expect(dialogs.dropHeld).toBe(false);
  });

  test('Cancel rejects, so that the grid puts the Occurrence back, and moves nothing', async () => {
    const { core, dialogs } = await started();

    const moved = dialogs.reschedule(recurring.reference, shownTimes);
    await settled();
    dialogs.chooseScope(null);

    await expect(moved).rejects.toThrow();
    expect(core.callsOf('rescheduleOccurrence')).toEqual([]);
    expect(dialogs.scopePrompt).toBeUndefined();
    expect(dialogs.rescheduleFailure).toBeUndefined();
  });

  test('holds a "Date changed" from the start until it is answered', async () => {
    const { core, model, dialogs } = await started();
    const counts = core.pending('rescheduleExceptionCounts');

    const moved = dialogs.reschedule(recurring.reference, shownTimes);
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

    await dialogs.reschedule(singleReference, shownTimes);

    expect(core.callsOf('rescheduleExceptionCounts')).toEqual([]);
    expect(core.callsOf('rescheduleEvent')).toEqual([[singleReference, 'refuse', shownTimes]]);
  });

  test('a failed move says why and rejects, until a move succeeds', async () => {
    const { core, dialogs } = await started();
    core.answer('rescheduleEvent', failure({ code: 'localStoreFailed' }));

    await expect(dialogs.reschedule(singleReference, shownTimes)).rejects.toBeDefined();

    expect(dialogs.rescheduleFailure).toBeTruthy();

    core.answer('rescheduleEvent', { event: single, combinedWith: [] });
    await dialogs.reschedule(singleReference, shownTimes);

    expect(dialogs.rescheduleFailure).toBeUndefined();
  });

  test('counts refused as changed since the read say why and reject, and ask nothing', async () => {
    const { core, dialogs } = await started();
    core.answer(
      'rescheduleExceptionCounts',
      failure({ code: 'changedSinceRead', meanwhile: { kind: 'changed', groups: [] } }),
    );

    await expect(dialogs.reschedule(recurring.reference, shownTimes)).rejects.toBeDefined();

    expect(dialogs.rescheduleFailure).toBeTruthy();
    expect(dialogs.scopePrompt).toBeUndefined();
    expect(core.callsOf('rescheduleOccurrence')).toEqual([]);
  });
});

describe('what the grid marks', () => {
  const exception = branded<OccurrenceDetails>(
    samples.OccurrenceDetails.find((details) => details.reference.kind === 'exception')!,
  );
  const occurrencesChanged = () =>
    samples.Signal.find((found) => found.kind === 'occurrencesChanged') as Signal;

  test('is the Exception the details followed, and the Occurrence again once it is gone', async () => {
    const { core, model, dialogs } = await started();
    core.answer('occurrenceDetails', recurringDetails);
    dialogs.openDetails(identity);
    await settled();
    expect(dialogs.selected).toEqual(identity);

    core.answer('occurrenceDetails', exception);
    core.emit(occurrencesChanged());
    await settled();
    expect(dialogs.selected).toEqual(exception.reference.identity);
    expect(model.selectionKey).toEqual(identity);

    core.answer('occurrenceDetails', recurringDetails);
    core.emit(occurrencesChanged());
    await settled();
    expect(dialogs.selected).toEqual(identity);
  });

  test('is the Exception the editor started from, after the details followed it', async () => {
    const { core, dialogs } = await started();
    core.answer('occurrenceDetails', exception);
    dialogs.openDetails(identity);
    await settled();

    dialogs.startEditing();

    expect(dialogs.selected).toEqual(exception.reference.identity);
  });

  test('is the Selection Key until the details are read', async () => {
    const { core, dialogs } = await started();
    core.pending('occurrenceDetails');

    dialogs.openDetails(identity);

    expect(dialogs.selected).toEqual(identity);
  });
});

describe('one dialog at a time', () => {
  test('opening one closes the one open, and the Window Model stops reading closed details', async () => {
    const { model, dialogs } = await started();
    dialogs.openDetails(singleIdentity);
    await settled();

    expect(model.opened).toBeDefined();

    dialogs.openSettings();

    expect(dialogs.open).toEqual({ kind: 'settings' });
    expect(model.opened).toBeUndefined();
    expect(dialogs.selected).toBeUndefined();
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
    void dialogs.reschedule(recurring.reference, shownTimes).catch(() => {});
    await settled();
    picked.resolve(file);
    await importing;

    expect(dialogs.open).toBeUndefined();
    expect(core.callsOf('discardImport')).toEqual([[]]);

    dialogs.chooseScope(null);
  });

  test('a drop while details are open is refused before asking, and moves nothing', async () => {
    const { core, dialogs } = await started();
    dialogs.openDetails(identity);
    await settled();

    await expect(dialogs.reschedule(recurring.reference, shownTimes)).rejects.toThrow();
    await expect(dialogs.reschedule(singleReference, shownTimes)).rejects.toThrow();

    expect(dialogs.scopePrompt).toBeUndefined();
    expect(core.callsOf('rescheduleExceptionCounts')).toEqual([]);
    expect(core.callsOf('rescheduleOccurrence')).toEqual([]);
    expect(core.callsOf('rescheduleEvent')).toEqual([]);
    expect(dialogs.open).toEqual({ kind: 'details' });
  });

  test('a drop while another drop’s Scope Prompt is open is refused', async () => {
    const { core, dialogs } = await started();
    const earlier = dialogs.reschedule(recurring.reference, shownTimes);
    await settled();

    await expect(dialogs.reschedule(singleReference, shownTimes)).rejects.toThrow();

    expect(core.callsOf('rescheduleEvent')).toEqual([]);
    expect(dialogs.scopePrompt?.change).toBe('move');
    dialogs.chooseScope(null);
    await expect(earlier).rejects.toThrow();
  });

  test('a drop while Quit sends under "Working…" is refused', async () => {
    const { core, dialogs } = await started();
    core.answer('syncStatuses', {
      overall: { state: { kind: 'synced' }, lastSync: null },
      accounts: [],
      calendars: [
        {
          calendarId: calendarId(1),
          report: { status: { kind: 'synced' }, lastSync: null, unsentChanges: 1 },
          firstSyncUnfinished: false,
        },
      ],
    });
    core.pending('sendBeforeQuit');
    void dialogs.quit();
    await settled();
    expect(dialogs.working).toBeDefined();

    await expect(dialogs.reschedule(singleReference, shownTimes)).rejects.toThrow();

    expect(core.callsOf('rescheduleEvent')).toEqual([]);
  });

  test.each(['eventNotFound', 'occurrenceNotFound'] as const)(
    'details close once their Event or its Occurrence is gone (%s)',
    async (code) => {
      const { core, dialogs } = await started();
      dialogs.openDetails(identity);
      await settled();

      core.answer('occurrenceDetails', failure({ code }));
      core.emit(samples.Signal.find((found) => found.kind === 'occurrencesChanged') as Signal);
      await settled();

      expect(dialogs.open).toBeUndefined();
    },
  );

  test('details of a single Event close, showing nothing, once it repeats', async () => {
    // Its ID alone names no Occurrence of a Recurring Event (ticket 321).
    const { core, model, dialogs } = await started();
    core.answer(
      'occurrenceDetails',
      event({ calendarId: calendarId(2), title: 'Dentist', shownTimes, identity: singleIdentity }),
    );
    dialogs.openDetails(singleIdentity);
    await settled();
    expect(dialogs.open).toBeDefined();

    core.answer('occurrenceDetails', failure({ code: 'occurrenceNotFound' }));
    core.emit(samples.Signal.find((found) => found.kind === 'occurrencesChanged') as Signal);
    await settled();

    expect(dialogs.open).toBeUndefined();
    expect(model.readFailure).toBeUndefined();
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
    core.answer('occurrenceDetails', recurringDetails);
    dialogs.openDetails(identity);
    await settled();

    await dialogs.removeOccurrence();

    expect(core.callsOf('deleteOccurrence')).toEqual([[recurringDetails.reference]]);
    expect(dialogs.failure).toBeTruthy();
    expect(dialogs.open?.kind).toBe('details');
  });

  test('a refused drag says the Calendar is read-only in the toast', async () => {
    const core = new FakeCore();
    const calendar = first<Calendar>(samples.Calendar);
    core.answer('listCalendars', [{ ...calendar, readOnly: true }]);
    const { dialogs } = await started(core);

    dialogs.refuseDrag(identity);

    expect(dialogs.toast?.message).toContain(`its calendar “⁨${calendar.name}⁩” is read-only`);
    expect(dialogs.toast?.stays).toBe(true);
    dialogs.dismissToast();
    expect(dialogs.toast).toBeUndefined();
  });

  test('a refused drag of an Event with guests in a writable Calendar says so', async () => {
    const { dialogs } = await started();
    const exception = branded<Occurrence>(
      samples.Occurrence.find((occurrence) => occurrence.reference.kind === 'exception')!,
    );
    expect(exception.hasGuests).toBe(true);

    dialogs.refuseDrag(exception.reference.identity);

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

describe('Ctrl+Z and redo', () => {
  const work = calendar({ id: calendarId(7), name: 'Work', accountId: caldavAccount('me').id });
  const server = caldavAccount('me', work.accountId);
  const madeAt = new Date(2026, 9, 3, 14, 2).toISOString();
  const undone = (fields: Partial<Undone> = {}): UndoReply => ({
    kind: 'undone',
    undo: snapshotId(12),
    takenBack: snapshotId(11),
    namedChange: { origin: { kind: 'userAction', action: 'deleted' }, madeAt },
    title: 'Standup',
    changed: [{ calendar: work.id, events: 1 }],
    ...fields,
  });
  const deleted = { origin: { kind: 'userAction', action: 'deleted' } as const, madeAt };
  const asksFirst: { kind: 'asksFirst' } & AsksFirst = {
    kind: 'asksFirst',
    takenBack: snapshotId(11),
    namedChange: { origin: { kind: 'import' }, madeAt },
    title: null,
    uid: null,
    leftOut: [
      {
        event: eventEntryId(21),
        calendar: work.id,
        uid: 'standup@example.org',
        title: 'Standup',
        reason: {
          kind: 'conflict',
          later_changes: [
            {
              event: eventEntryId(21),
              snapshot: snapshotId(13),
              origin: { kind: 'incomingSync' },
              replaced: true,
            },
          ],
        },
      },
    ],
    others: 2,
  };

  /** Window Dialogs whose Directory holds `account` and its Calendar `shown`. */
  async function withCalendar(account: Account, shown: Calendar) {
    const core = new FakeCore();
    scriptWindow(core, { accounts: [account], calendars: [shown] });
    return started(core);
  }

  /** Window Dialogs whose Directory holds the server Calendar "Work". */
  const withWork = () => withCalendar(server, work);

  test('an Undo of an Event without a title names it "(No title)"', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', undone({ title: '' }));

    await dialogs.undo();

    expect(dialogs.toast?.message).toBe('Undone: deleting “\u2068(No title)\u2069”.');
  });

  test('an Undo says what it undid and offers Redo, which redoes exactly that Undo', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', undone());

    await dialogs.undo();

    expect(dialogs.toast).toMatchObject({
      message: 'Undone: deleting “\u2068Standup\u2069”.',
      stays: false,
    });
    core.answer(
      'undoSnapshot',
      undone({
        undo: snapshotId(14),
        takenBack: snapshotId(12),
        namedChange: deleted,
      }),
    );
    expect(dialogs.toast?.action?.label).toBe('Redo');
    dialogs.toast?.action?.run();
    await settled();

    expect(core.callsOf('undoSnapshot')).toEqual([[snapshotId(12), null, null]]);
    expect(dialogs.toast).toEqual({
      message: 'Redone: deleting “\u2068Standup\u2069”.',
      stays: false,
    });
  });

  test('the Undo of a change on the server names its Calendar, time and Events', async () => {
    const { core, dialogs } = await withWork();
    const changed = [{ calendar: work.id, events: 3 }];
    core.answer(
      'ctrlZ',
      undone({ namedChange: { origin: { kind: 'incomingSync' }, madeAt }, title: null, changed }),
    );

    await dialogs.undo();

    expect(dialogs.toast?.message).toMatch(
      /^Undone in “\u2068Work\u2069”: the change on the server from .*14:02, 3 events, also on the server\.$/,
    );
  });

  test('the Undo of a change on the server in a Calendar without a server doesn’t say “also on the server”', async () => {
    const home = calendar({ id: calendarId(8), name: 'Home', accountId: localAccount.id });
    const { core, dialogs } = await withCalendar(localAccount, home);
    const changed = [{ calendar: home.id, events: 2 }];
    core.answer(
      'ctrlZ',
      undone({ namedChange: { origin: { kind: 'incomingSync' }, madeAt }, title: null, changed }),
    );

    await dialogs.undo();

    expect(dialogs.toast?.message).toMatch(
      /^Undone in “\u2068Home\u2069”: the change on the server from .*14:02, 2 events\.$/,
    );
  });

  test('Redo is gone once another Undo is the newest in effect', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', undone());
    await dialogs.undo();
    core.answer('ctrlZ', undone({ undo: snapshotId(15), title: 'Review' }));

    await dialogs.undo();

    expect(dialogs.toast?.message).toBe('Undone: deleting “\u2068Review\u2069”.');
    expect(dialogs.toast?.action?.label).toBe('Redo');
    dialogs.toast?.action?.run();
    await settled();
    expect(core.callsOf('undoSnapshot')).toEqual([[snapshotId(15), null, null]]);
  });

  test('the toast’s Redo does nothing while a dialog is open', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', undone());
    await dialogs.undo();
    const redo = dialogs.toast?.action;
    dialogs.openSettings();

    redo?.run();
    await settled();

    expect(core.callsOf('undoSnapshot')).toEqual([]);
  });

  test('a redo names the change it brings back, as its Undo did, without a button', async () => {
    const { core, dialogs } = await withWork();
    core.answer(
      'redo',
      undone({
        namedChange: { origin: { kind: 'import' }, madeAt },
        title: null,
        changed: [{ calendar: work.id, events: 4 }],
      }),
    );

    await dialogs.redo();

    expect(dialogs.toast?.message).toMatch(/^Redone: the import from .*14:02, 4 events\.$/);
    expect(dialogs.toast?.action).toBeUndefined();
  });

  test('a redo whose change the line no longer holds says what was undone', async () => {
    const { core, dialogs } = await withWork();
    core.answer(
      'redo',
      undone({
        namedChange: { origin: { kind: 'undo' }, madeAt },
        title: null,
        changed: [{ calendar: work.id, events: 4 }],
      }),
    );

    await dialogs.redo();

    expect(dialogs.toast?.message).toMatch(/^Redone: what was undone at .*14:02, 4 events\.$/);
  });

  test('with nothing to take back, the toast says so', async () => {
    const { core, dialogs } = await started();
    core.answer('ctrlZ', null);
    core.answer('redo', null);

    await dialogs.undo();
    expect(dialogs.toast).toEqual({ message: 'Nothing to undo.', stays: false });
    await dialogs.redo();
    expect(dialogs.toast).toEqual({ message: 'Nothing to redo.', stays: false });
  });

  test('a refused Ctrl+Z stays as a toast saying why, and Ctrl+Z again tries again', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', failure({ code: 'undoChangesNothing' }));

    await dialogs.undo();

    expect(dialogs.toast).toEqual({
      message: 'Couldn’t undo: undoing it would change nothing',
      stays: true,
    });
    core.answer('ctrlZ', undone());
    await dialogs.undo();
    expect(dialogs.toast?.message).toBe('Undone: deleting “\u2068Standup\u2069”.');
  });

  test('a refused redo from the toast stays as a toast saying why', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', undone());
    await dialogs.undo();
    core.answer('undoSnapshot', failure({ code: 'undoChangesNothing' }));

    dialogs.toast?.action?.run();
    await settled();

    expect(dialogs.toast).toEqual({
      message: 'Couldn’t redo: undoing it would change nothing',
      stays: true,
    });
  });

  test('a second Ctrl+Z while an Undo runs waits for it', async () => {
    const { core, dialogs } = await withWork();
    const first = core.pending('ctrlZ');
    core.answer('ctrlZ', null);

    const firstUndo = dialogs.undo();
    const secondUndo = dialogs.undo();
    await settled();

    expect(core.callsOf('ctrlZ')).toHaveLength(1);
    first.resolve(undone());
    await Promise.all([firstUndo, secondUndo]);

    expect(core.callsOf('ctrlZ')).toHaveLength(2);
    expect(dialogs.toast?.message).toBe('Nothing to undo.');
  });

  test('an Undo leaving Events out asks first, and its answer takes the rest back', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', asksFirst);

    await dialogs.undo();

    expect(dialogs.open).toEqual({
      kind: 'asksFirst',
      asking: asksFirst,
      redo: false,
    });
    core.answer('undoSnapshot', undone({ namedChange: { origin: { kind: 'import' }, madeAt } }));

    await dialogs.answerAsksFirst('theOthers');

    expect(core.callsOf('undoSnapshot')).toEqual([[snapshotId(11), null, 'theOthers']]);
    expect(dialogs.open).toBeUndefined();
    expect(dialogs.toast?.message).toMatch(/^Undone: the import from .*14:02, 1 event\.$/);
  });

  test('a Ctrl+Z queued behind an Undo that asks first does nothing', async () => {
    const { core, dialogs } = await withWork();
    const first = core.pending('ctrlZ');

    const firstUndo = dialogs.undo();
    const secondUndo = dialogs.undo();
    first.resolve(asksFirst);
    await Promise.all([firstUndo, secondUndo]);

    expect(core.callsOf('ctrlZ')).toHaveLength(1);
    expect(dialogs.open?.kind).toBe('asksFirst');
  });

  test('a redo’s dialog answers with a redo', async () => {
    const { core, dialogs } = await withWork();
    const asked = { ...asksFirst, namedChange: deleted };
    core.answer('redo', asked);
    await dialogs.redo();
    core.answer('undoSnapshot', undone({ namedChange: deleted }));

    await dialogs.answerAsksFirst('allOverTheLaterChanges');

    expect(dialogs.toast).toEqual({
      message: 'Redone: deleting “\u2068Standup\u2069”.',
      stays: false,
    });
  });

  test('"Restore my version" undoes the replacement for that Event alone', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', asksFirst);
    await dialogs.undo();
    const [leftOut] = asksFirst.leftOut;
    const replacement =
      leftOut.reason.kind === 'conflict' ? leftOut.reason.later_changes[0] : undefined;
    core.answer(
      'undoSnapshot',
      undone({ namedChange: { origin: { kind: 'incomingSync' }, madeAt }, title: 'Standup' }),
    );

    await dialogs.restoreMyVersion(leftOut, replacement!);

    expect(core.callsOf('undoSnapshot')).toEqual([[snapshotId(13), 'standup@example.org', null]]);
    expect(dialogs.toast?.message).toMatch(
      /^Undone in “\u2068Work\u2069”: the change on the server/,
    );
  });

  test('Cancel takes nothing back', async () => {
    const { core, dialogs } = await withWork();
    core.answer('ctrlZ', asksFirst);
    await dialogs.undo();

    dialogs.close();

    expect(dialogs.open).toBeUndefined();
    expect(core.callsOf('undoSnapshot')).toEqual([]);
  });
});
