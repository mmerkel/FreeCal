// Scripted Answers for the tests of the whole window (`App.svelte`): a
// FakeCore scripted as a first launch, and builders for the core's types.
// The builders only fill in fields the test leaves out; the test gives
// everything the core would decide, such as an Occurrence's time or an
// Event's structured text.
import type {
  Account,
  AccountId,
  Calendar,
  EventEntryId,
  OccurrenceKind,
  Occurrence,
  OccurrenceDetails,
  OccurrenceIdentity,
  StructuredText,
  SyncStatuses,
} from '../core/types';
import { DEFAULT_SETTINGS } from '../lib/settings';
import {
  accountId,
  calendarId,
  eventEntryId,
  occurrenceReference,
  recurrenceId,
  snapshotId,
} from './ids';
import { FakeCore } from './fakeCore';

/** The Local Account, as every Local Store has it. */
export const localAccount: Account = { id: accountId(1), provider: 'local', server: null };

/** The Sync Statuses with no server Account. */
const noSyncStatuses: SyncStatuses = {
  overall: { state: { kind: 'synced' }, lastSync: null },
  accounts: [],
  calendars: [],
};

/**
 * What the window reads of the Local Store: the server Accounts besides the
 * Local Account, the Calendars, and the Events or Occurrences of the visible
 * range. An Event's details stand for its Occurrence at their own time.
 */
export interface ScriptedWindow {
  accounts?: Account[];
  calendars?: Calendar[];
  events?: (OccurrenceDetails | Occurrence)[];
}

/**
 * A FakeCore answering as on a first launch on Saturday, October 3,
 * 2026: month view, the sidebar shown at its default width, the default
 * settings, and only the Local Account, with no Calendars and no Events,
 * unless `window` gives them.
 */
export function firstLaunch(window: ScriptedWindow = {}): FakeCore {
  const core = new FakeCore();
  core.answer('today', Temporal.PlainDate.from('2026-10-03'));
  core.answer('lastUsedView', 'month');
  core.answer('sidebar', { shown: true, width: null });
  core.answer('settings', { ...DEFAULT_SETTINGS });
  core.answer('listAccounts', [localAccount]);
  core.answer('listCalendars', []);
  core.answer('syncStatuses', noSyncStatuses);
  core.answer('listOccurrences', []);
  scriptWindow(core, window);
  return core;
}

let nextId = 100;

/** A writable, shown Calendar of the Local Account, with `fields`. */
export function calendar(fields: Partial<Calendar> & Pick<Calendar, 'name'>): Calendar {
  return {
    id: calendarId(nextId++),
    accountId: localAccount.id,
    colour: '#3366cc',
    shown: true,
    readOnly: false,
    serverReadOnly: false,
    ...fields,
  };
}

/** A CalDAV Account of `username` on dav.example.org. */
export function caldavAccount(username: string, id: AccountId = accountId(nextId++)): Account {
  return { id, provider: 'caldav', server: { url: 'https://dav.example.org/', username } };
}

/**
 * The parts of an Occurrence Reference a test may give: its identity and
 * Occurrence Kind. Its Snapshot is the one `occurrenceReference` gives by
 * default, which `occurrence` keeps from the details whatever identity it
 * gives.
 */
interface ReferenceParts {
  identity?: OccurrenceIdentity;
  kind?: OccurrenceKind;
}

/**
 * The details of a single Event with `fields`, by a new ID alone, or when
 * they give a `repeat`, of the Occurrence of the rule at their start of a
 * Recurring Event with a new ID, unless the test gives the `identity`. Its
 * Occurrence Kind follows the identity, an Occurrence of the rule with a
 * recurrence ID and else single, unless the test gives the `kind`. Its
 * location and description are one line of plain text unless the test
 * gives the structured text the core would build.
 */
export function event(
  fields: Partial<Omit<OccurrenceDetails, 'location' | 'description' | 'reference'>> &
    Pick<OccurrenceDetails, 'calendarId' | 'title' | 'shownTimes'> &
    ReferenceParts & {
      location?: StructuredText | string;
      description?: StructuredText | string;
    },
): OccurrenceDetails {
  const id = eventEntryId(nextId++);
  const {
    location = '',
    description = '',
    identity = fields.repeat ? seriesIdentity(id, fields.shownTimes.start) : { event: id },
    kind = 'recurrenceId' in identity ? 'ofTheRule' : 'single',
    ...rest
  } = fields;
  return {
    reference: occurrenceReference(identity, kind),
    pinnedZone: null,
    repeat: null,
    customRepeat: false,
    repeatEditable: true,
    apart: null,
    hasGuests: false,
    roundTripLoss: false,
    unsentChange: null,
    madeBy: snapshotId(1),
    ...rest,
    location: typeof location === 'string' ? plainText(location) : location,
    description: typeof description === 'string' ? plainText(description) : description,
  };
}

/** Structured text with no links: each line a paragraph of one text piece. */
export function plainText(text: string): StructuredText {
  return {
    paragraphs:
      text === ''
        ? []
        : text.split('\n').map((line) => (line ? [{ kind: 'text', text: line }] : [])),
    text,
  };
}

/** The Occurrence Identity of the Occurrence of the Recurring Event `of`, or of the one with that ID, with the recurrence ID `id`. */
export function seriesIdentity(
  of: OccurrenceDetails | EventEntryId,
  id: string,
): OccurrenceIdentity {
  return {
    event: typeof of === 'object' ? of.reference.identity.event : of,
    recurrenceId: recurrenceId(id),
  };
}

/**
 * The details of the Occurrence of the Recurring Event `of` with the
 * recurrence ID `id` at `shownTimes`, as the core reads them by its
 * identity.
 */
export function seriesDetails(
  of: OccurrenceDetails,
  id: string,
  shownTimes: OccurrenceDetails['shownTimes'],
): OccurrenceDetails {
  const reference = { ...of.reference, identity: seriesIdentity(of, id) };
  return { ...of, reference, shownTimes };
}

/**
 * The Occurrence of the details `of` at their own time, by their reference,
 * or at `fields.shownTimes` with the `fields.identity` the test gives for an
 * Occurrence of a Recurring Event (`seriesIdentity`).
 */
export function occurrence(
  of: OccurrenceDetails,
  fields: Partial<Occurrence> & ReferenceParts = {},
): Occurrence {
  const { identity = of.reference.identity, kind = of.reference.kind, ...rest } = fields;
  return {
    reference: { ...of.reference, identity, kind },
    calendarId: of.calendarId,
    title: of.title,
    shownTimes: of.shownTimes,
    hasGuests: of.hasGuests,
    unsentSince: of.unsentChange?.since ?? null,
    ...rest,
  };
}

/** Scripts what `window` gives for the next reads, and leaves the rest as it was scripted. */
export function scriptWindow(core: FakeCore, { accounts, calendars, events }: ScriptedWindow) {
  if (accounts) core.answer('listAccounts', [localAccount, ...accounts]);
  if (calendars) core.answer('listCalendars', calendars);
  if (events) {
    core.answer(
      'listOccurrences',
      events.map((shown) => ('unsentSince' in shown ? shown : occurrence(shown))),
    );
  }
}

/** Emits "Date changed" to `date`, as the core does at midnight. */
export function dateChanged(core: FakeCore, date: string) {
  core.emit({ kind: 'dateChanged', date });
}

/** Scripts `window` and emits "Calendars changed", as the core does after a change to them. */
export function calendarsChanged(core: FakeCore, window: ScriptedWindow) {
  scriptWindow(core, window);
  core.emit({ kind: 'calendarsChanged' });
}

/**
 * Scripts the Occurrences of `events` and emits "Occurrences changed" for
 * `calendars`, as the core does after a change to Events.
 */
export function occurrencesChanged(
  core: FakeCore,
  calendars: Calendar[],
  events: ScriptedWindow['events'],
) {
  scriptWindow(core, { events });
  core.emit({ kind: 'occurrencesChanged', calendarIds: calendars.map((each) => each.id) });
}
