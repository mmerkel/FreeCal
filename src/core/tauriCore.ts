import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { CoreApi } from './CoreApi';
import type { Signal } from './types';

/** The Tauri event on which the shell forwards the core's Signals. */
const SIGNAL_EVENT = 'freecal://signal';

/**
 * The Tauri event on which the shell asks the window to quit, as the tray's Quit
 * and closing it do while Unsent Changes wait.
 */
const QUIT_ASKED_EVENT = 'freecal://quit-asked';

/** The core application interface, reached through the Tauri shell's commands. */
export const tauriCore: CoreApi = {
  startupFailure: () => invoke('startup_failure'),
  subscribe: (onSignal) => listen<Signal>(SIGNAL_EVENT, (message) => onSignal(message.payload)),
  // The shell sends dates as ISO strings (YYYY-MM-DD).
  today: async () => Temporal.PlainDate.from(await invoke<string>('today')),
  lastUsedView: () => invoke('last_used_view'),
  setLastUsedView: (view) => invoke('set_last_used_view', { view }),
  sidebar: () => invoke('sidebar'),
  setSidebar: (sidebar) => invoke('set_sidebar', { sidebar }),
  settings: () => invoke('settings'),
  updateSettings: (update) => invoke('update_settings', { update }),
  listAccounts: () => invoke('list_accounts'),
  addCalDavAccount: (url, username, password) =>
    invoke('add_caldav_account', { login: { url, username, password } }),
  availableCalendars: (accountId) => invoke('available_calendars', { accountId }),
  addCalendars: (accountId, urls) => invoke('add_calendars', { accountId, urls }),
  removeAccount: (id) => invoke('remove_account', { id }),
  listCalendars: () => invoke('list_calendars'),
  syncStatuses: () => invoke('sync_statuses'),
  syncNow: (accountId) => invoke('sync_now', { accountId }),
  sendPaused: (id, shown) => invoke('send_paused', { id, shown }),
  sendBeforeQuit: () => invoke('send_before_quit'),
  onQuitAsked: (onAsked) => listen(QUIT_ASKED_EVENT, () => onAsked()),
  createCalendar: (accountId, name, colour) =>
    invoke('create_calendar', { accountId, name, colour }),
  renameCalendar: (id, name) => invoke('rename_calendar', { id, name }),
  recolourCalendar: (id, colour) => invoke('recolour_calendar', { id, colour }),
  deleteCalendar: (id) => invoke('delete_calendar', { id }),
  removeCalendar: (id) => invoke('remove_calendar', { id }),
  setCalendarShown: (id, shown) => invoke('set_calendar_shown', { id, shown }),
  setCalendarReadOnly: (id, readOnly) => invoke('set_calendar_read_only', { id, readOnly }),
  showOnlyCalendar: (id) => invoke('show_only_calendar', { id }),
  listOccurrences: (from, to) =>
    invoke('list_occurrences', { from: from.toString(), to: to.toString() }),
  occurrenceDetails: (identity) => invoke('occurrence_details', { identity }),
  isReadCurrent: (reference) => invoke('is_read_current', { reference }),
  eventHistory: (id) => invoke('event_history', { id }),
  createEvent: (draft) => invoke('create_event', { draft }),
  editEvent: (reference, draft) => invoke('edit_event', { reference, draft }),
  rescheduleEvent: (reference, shownTimes) => invoke('reschedule_event', { reference, shownTimes }),
  editOccurrence: (reference, choice, draft) =>
    invoke('edit_occurrence', { reference, choice, draft }),
  rescheduleOccurrence: (reference, choice, shownTimes) =>
    invoke('reschedule_occurrence', { reference, choice, shownTimes }),
  exceptionCounts: (reference, draft) => invoke('exception_counts', { reference, draft }),
  rescheduleExceptionCounts: (reference, shownTimes) =>
    invoke('reschedule_exception_counts', { reference, shownTimes }),
  deleteEvent: (reference) => invoke('delete_event', { reference }),
  deleteOccurrence: (reference) => invoke('delete_occurrence', { reference }),
  pickImportFile: (title, filter) => invoke('pick_import_file', { title, filter }),
  previewImport: (calendarId) => invoke('preview_import', { calendarId }),
  runImport: (calendarId, existing) => invoke('run_import', { calendarId, existing }),
  discardImport: () => invoke('discard_import'),
  ctrlZ: () => invoke('ctrl_z'),
  redo: () => invoke('redo'),
  openLink: (url) => invoke('open_link', { url }),
  appName: () => invoke('app_name'),
  version: () => invoke('version'),
  showWindow: () => invoke('show_window'),
  windowFailedToStart: () => invoke('window_failed_to_start'),
  logWindowFailure: (text) => invoke('log_window_failure', { text }),
  quit: () => invoke('quit'),
};
