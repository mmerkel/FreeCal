import type { ErrorCode } from '../core/types';
import { en } from './en';

export type MessageKey = keyof typeof en;

/** The app's locale, for the `Intl` formats that word things. v1 ships English only. */
export const LOCALE = 'en';

/** Looks up a UI string and fills in its `{name}` placeholders. v1 ships English only. */
export function t(key: MessageKey, params: Record<string, string> = {}): string {
  return en[key].replace(/\{(\w+)\}/g, (placeholder, name: string) => params[name] ?? placeholder);
}

/** An Event's title as the window shows it: "(No title)" where it is empty. */
export function titleText(title: string): string {
  return title || t('event.untitled');
}

/** The keys of messages about a count, without their `.one` and `.other`. */
export type CountKey = WithoutOne<MessageKey>;
type WithoutOne<Key> = Key extends `${infer Base}.one` ? Base : never;

/**
 * A message about `count` things, in its form for one or for any other
 * number, with `{count}` and its other placeholders filled in.
 */
export function tCount(key: CountKey, count: number, params: Record<string, string> = {}): string {
  const form = new Intl.PluralRules(LOCALE).select(count) === 'one' ? 'one' : 'other';
  return t(`${key}.${form}`, { ...params, count: String(count) });
}

/** The words for each code a failure crosses the core interface as. */
const errorMessages: Record<ErrorCode['code'], MessageKey> = {
  localStoreFailed: 'error.localStoreFailed',
  dataDirectoryFailed: 'error.dataDirectoryFailed',
  localStoreInUse: 'error.localStoreInUse',
  accountNotFound: 'error.accountNotFound',
  calendarNotFound: 'error.calendarNotFound',
  calendarReadOnly: 'error.calendarReadOnly',
  eventHasGuests: 'error.eventHasGuests',
  eventNotFound: 'error.eventNotFound',
  changedSinceRead: 'error.changedSinceRead',
  endBeforeStart: 'error.endBeforeStart',
  invalidRepeat: 'error.invalidRepeat',
  occurrenceNotFound: 'error.occurrenceNotFound',
  dayOnlyFromFirst: 'error.dayOnlyFromFirst',
  unreadableServerObject: 'error.unreadableServerObject',
  emptyCalendarName: 'error.emptyCalendarName',
  invalidColour: 'error.invalidColour',
  localAccountCannotBeRemoved: 'error.localAccountCannotBeRemoved',
  newerLocalStore: 'error.newerLocalStore',
  invalidSidebarWidth: 'error.invalidSidebarWidth',
  importUnreadable: 'error.importUnreadable',
  importNotCalendar: 'error.importNotCalendar',
  importZipWithoutCalendars: 'error.importZipWithoutCalendars',
  importTooLarge: 'error.importTooLarge',
  snapshotNotFound: 'error.snapshotNotFound',
  snapshotTakenBack: 'error.snapshotTakenBack',
  undoChangesNothing: 'error.undoChangesNothing',
  undoUidNotChanged: 'error.undoUidNotChanged',
  notLocalAccount: 'error.notLocalAccount',
  notLocalCalendar: 'error.notLocalCalendar',
  notServerCalendar: 'error.notServerCalendar',
  calendarNotAvailable: 'error.calendarNotAvailable',
  invalidServerUrl: 'error.invalidServerUrl',
  wrongCredentials: 'error.wrongCredentials',
  serverUnreachable: 'error.serverUnreachable',
  secureConnectionFailed: 'error.secureConnectionFailed',
  notCalDavServer: 'error.notCalDavServer',
  serverRefused: 'error.serverRefused',
  writesRefused: 'error.writesRefused',
  keyringUnavailable: 'error.keyringUnavailable',
  passwordNotInKeyring: 'error.passwordNotInKeyring',
  redirectedElsewhere: 'error.redirectedElsewhere',
  internal: 'error.internal',
  noFileToImport: 'error.noFileToImport',
  linkNotAllowed: 'error.linkNotAllowed',
  linkNotOpened: 'error.linkNotOpened',
  windowNotShown: 'error.windowNotShown',
  startAtLoginRefused: 'error.startAtLoginRefused',
  startAtLoginFailed: 'error.startAtLoginFailed',
};

/** The startup error screen's own words for why the core couldn't open. */
const startupMessages: Partial<Record<ErrorCode['code'], MessageKey>> = {
  localStoreInUse: 'startup.localStoreInUse',
  newerLocalStore: 'startup.newerLocalStore',
  localStoreFailed: 'startup.localStoreFailed',
  dataDirectoryFailed: 'startup.dataDirectoryFailed',
};

/** Why FreeCal couldn't start, in words, for the startup error screen. */
export function startupText(failure: ErrorCode): string {
  const key = startupMessages[failure.code];
  return key ? t(key) : t('app.loadFailed', { error: errorText(failure) });
}

/**
 * A failure in words, for the `{error}` of a message. The core reports
 * failures as codes, some with the name of the file they are about, a
 * server's status and own text, or the address a server redirected to;
 * anything else, such as a failure inside the frontend, is shown as it is.
 */
export function errorText(error: unknown): string {
  if (
    typeof error === 'object' &&
    error !== null &&
    'code' in error &&
    typeof error.code === 'string' &&
    Object.hasOwn(errorMessages, error.code)
  ) {
    const params: Record<string, string> = {};
    if ('file' in error && typeof error.file === 'string') params.file = error.file;
    if ('status' in error && typeof error.status === 'number') params.status = String(error.status);
    if ('message' in error && typeof error.message === 'string') params.message = error.message;
    if ('url' in error && typeof error.url === 'string') params.url = error.url;
    if (error.code === 'serverRefused' && !params.message) {
      return t('error.serverRefusedWithoutText', params);
    }
    if (error.code === 'changedSinceRead' && deletedMeanwhile(error)) {
      return t('error.eventNotFound', params);
    }
    return t(errorMessages[error.code as ErrorCode['code']], params);
  }
  return String(error);
}

/** Whether a `changedSinceRead` refusal says the Event was deleted meanwhile. */
function deletedMeanwhile(error: object): boolean {
  if (!('meanwhile' in error)) return false;
  const { meanwhile } = error;
  return (
    typeof meanwhile === 'object' &&
    meanwhile !== null &&
    'kind' in meanwhile &&
    meanwhile.kind === 'deleted'
  );
}
