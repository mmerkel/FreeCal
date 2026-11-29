<script lang="ts">
  import type { CoreApi } from './core/CoreApi';
  import type { AccountId, View } from './core/types';
  import { t } from './i18n';
  import AboutDialog from './lib/AboutDialog.svelte';
  import CalendarGrid from './lib/CalendarGrid.svelte';
  import ChangeJournalDialog from './lib/ChangeJournalDialog.svelte';
  import { followAppearance } from './lib/colourScheme';
  import Dialog from './lib/Dialog.svelte';
  import { logFailure } from './lib/logFailure';
  import EventDetails from './lib/EventDetails.svelte';
  import EventEditor from './lib/EventEditor.svelte';
  import ImportDialog from './lib/ImportDialog.svelte';
  import {
    goToToday,
    openDay,
    openMonth,
    periodTitle,
    step,
    switchView,
    toggleToday,
  } from './lib/navigation';
  import ScopeDialog from './lib/ScopeDialog.svelte';
  import SettingsDialog from './lib/SettingsDialog.svelte';
  import { shortcutFor, type ShortcutAction } from './lib/shortcuts';
  import Sidebar from './lib/Sidebar.svelte';
  import { nextSyncTextChange, overallSyncText } from './lib/syncDisplay.svelte';
  import SidebarPane from './lib/SidebarPane.svelte';
  import StartupError from './lib/StartupError.svelte';
  import Toast from './lib/Toast.svelte';
  import Toolbar from './lib/Toolbar.svelte';
  import UndoDialog from './lib/UndoDialog.svelte';
  import { whenForShortcut } from './lib/when';
  import { WindowDialogs } from './lib/windowDialogs.svelte';
  import { WindowModel } from './lib/windowModel.svelte';
  import WorkingDialog from './lib/WorkingDialog.svelte';
  import QuitDialog from './lib/QuitDialog.svelte';
  import { offlineAccounts } from './lib/unsent';

  interface Props {
    core: CoreApi;
  }

  let { core }: Props = $props();

  // The core stays the same for the window's life.
  // svelte-ignore state_referenced_locally
  const model = new WindowModel(core);
  // svelte-ignore state_referenced_locally
  const dialogs = new WindowDialogs(core, model);

  /**
   * Releases the hold on "Date changed" while the user presses on the grid,
   * as for a drag, so that the grid doesn't move under the pointer.
   */
  let releasePress: (() => void) | undefined;
  /**
   * Now, as of the last moment the status indicator's text could change,
   * so that the time since the last sync counts up.
   */
  let now = $state(Temporal.Now.instant());
  /** Counts the times the window got the focus or became visible again. */
  let woken = $state(0);
  /** What the status indicator says, once the Sync Statuses are read. */
  const overallText = $derived(
    model.syncStatuses && overallSyncText(model.syncStatuses.overall, now),
  );

  // Updates `now` only when the text may change: a timer for each such
  // moment, none before the first sync. A timer can fire late after the
  // computer slept, so waking the window updates it at once too.
  $effect(() => {
    void woken;
    const lastSync = model.syncStatuses?.overall.lastSync;
    if (!lastSync) return;
    const since = Temporal.Instant.from(lastSync);
    let timer: ReturnType<typeof setTimeout>;
    const update = () => {
      // A local, as reading `now` here would make it this effect's own
      // dependency.
      const current = Temporal.Now.instant();
      now = current;
      const due = nextSyncTextChange(since, current).epochMilliseconds - current.epochMilliseconds;
      timer = setTimeout(update, due);
    };
    update();
    return () => clearTimeout(timer);
  });

  function onwake() {
    if (document.visibilityState === 'visible') woken++;
  }

  function oninteract(active: boolean) {
    releasePress?.();
    releasePress = active ? model.hold() : undefined;
  }

  $effect(() => followAppearance(model.settings.appearance));

  $effect(() => model.start());

  // Closing the window while Unsent Changes wait quits as Quit in the main
  // menu does.
  $effect(() => {
    const stopping = core.onQuitAsked(() => void dialogs.quit());
    return () => void stopping.then((stop) => stop());
  });

  /**
   * The server Accounts that are Offline, whose Unsent Changes the grid
   * outlines at once; the same Set while they stay the same, so that a Sync
   * Status change that keeps them doesn't draw the grid again.
   */
  let lastOffline: Set<AccountId> | undefined;
  const offline = $derived((lastOffline = offlineAccounts(model.syncStatuses, lastOffline)));

  /** Sync now of every server Account; the Sync Status shows how it goes. */
  function syncNow() {
    core.syncNow(null).catch(logFailure(core, 'Sync now failed to start'));
  }

  /** What each keyboard shortcut does (see `shortcuts.ts` for the keys). */
  const shortcutActions: Record<ShortcutAction, () => void> = {
    create: () => dialogs.startCreating(whenForShortcut(Temporal.Now.plainDateTimeISO())),
    day: () => showView('day'),
    week: () => showView('week'),
    month: () => showView('month'),
    next: () => model.navigate(step(model.navigation!, 1)),
    previous: () => model.navigate(step(model.navigation!, -1)),
    // Unlike the Today button, `t` doesn't toggle: it always goes to today.
    today: () => model.navigate(goToToday(model.navigation!, model.today!)),
    sync: syncNow,
    settings: () => dialogs.openSettings(),
    sidebar: () => model.toggleSidebar(),
    undo: () => void dialogs.undo(),
    redo: () => void dialogs.redo(),
  };

  function showView(view: View) {
    model.navigate(switchView(model.navigation!, view));
  }

  /**
   * Shortcuts act unless a dialog or menu is open. Most of those without
   * Ctrl also wait while the user is typing, and those a text field has too.
   */
  function onkeydown(key: KeyboardEvent) {
    const shortcut = shortcutFor(key);
    if (!shortcut) return;
    // The Sidebar's own dialogs are not Window Dialogs' yet.
    if (!model.navigation || dialogs.isOpen || document.querySelector('dialog[open]')) return;
    const target = key.target;
    const typing = 'input, textarea, select, [contenteditable]';
    if (
      target instanceof Element &&
      target.closest(shortcut.whileTyping ? '[role="menu"]' : `${typing}, [role="menu"]`)
    ) {
      return;
    }
    key.preventDefault();
    shortcutActions[shortcut.action]();
  }
</script>

<svelte:window {onkeydown} onfocus={onwake} />
<svelte:document onvisibilitychange={onwake} />

{#if model.startupReason}
  <StartupError reason={model.startupReason} onquit={() => dialogs.quitAnyway()} />
{:else if model.today && model.navigation && model.directory && model.sidebar}
  {@const today = model.today}
  {@const shown = model.navigation}
  {@const directory = model.directory}
  <div class="app">
    <SidebarPane sidebar={model.sidebar} onchange={(next) => model.changeSidebar(next)}>
      <Sidebar
        {core}
        accounts={directory.accounts}
        calendars={directory.calendars}
        syncStatuses={model.syncStatuses}
        {overallText}
      />
    </SidebarPane>
    <main class="grid">
      <Toolbar
        view={shown.view}
        tracking={shown.tracking}
        title={periodTitle(shown)}
        ontoday={() => model.navigate(toggleToday(shown, today))}
        onstep={(by) => model.navigate(step(shown, by))}
        onview={(view) => model.navigate(switchView(shown, view))}
        onmonth={(month) => model.navigate(openMonth(shown, month))}
        syncState={model.syncStatuses?.overall.state}
        {overallText}
        onsyncnow={syncNow}
        onimport={() => dialogs.startImport()}
        onsettings={() => dialogs.openSettings()}
        onchangejournal={() => dialogs.openChangeJournal()}
        onabout={() => dialogs.openAbout()}
        onquit={() => void dialogs.quit()}
      />
      {#if model.readFailure}
        <p role="alert">{t('app.readFailed', { error: model.readFailure })}</p>
      {/if}
      {#if model.viewSaveFailure}
        <p role="alert">{model.viewSaveFailure}</p>
      {/if}
      {#if model.sidebarSaveFailure}
        <p role="alert">{model.sidebarSaveFailure}</p>
      {/if}
      {#if dialogs.quitFailure}
        <p role="alert">{dialogs.quitFailure}</p>
      {/if}
      {#if dialogs.rescheduleFailure}
        <p role="alert">{dialogs.rescheduleFailure}</p>
      {/if}
      <CalendarGrid
        view={shown.view}
        date={shown.date}
        {today}
        occurrences={model.occurrences}
        calendars={directory.calendars}
        selectedEventKey={dialogs.selectedEventKey}
        selectedRecurrenceId={dialogs.selectedRecurrenceId}
        onrangechange={(range) => model.showRange(range)}
        onselectslot={(when) => dialogs.startCreating(when)}
        onopenevent={(key, recurrenceId) => dialogs.openDetails(key, recurrenceId)}
        onopenday={(date) => model.navigate(openDay(date))}
        onreschedule={(key, recurrenceId, when) => dialogs.reschedule(key, recurrenceId, when)}
        onrefusedrag={(key, recurrenceId) => dialogs.refuseDrag(key, recurrenceId)}
        {oninteract}
        held={dialogs.dropHeld}
        offlineAccounts={offline}
      />
    </main>
  </div>

  {#if dialogs.open?.kind === 'details' && model.opened}
    {@const event = model.opened}
    <EventDetails
      {event}
      calendar={directory.calendars.find((calendar) => calendar.id === event.calendarId)}
      calendars={directory.calendars}
      syncStatuses={model.syncStatuses}
      when={dialogs.openedOccurrence?.when}
      failure={dialogs.failure}
      onedit={() => dialogs.startEditing()}
      ondelete={() => dialogs.remove()}
      ondeleteoccurrence={dialogs.open.recurrenceId === null
        ? undefined
        : () => dialogs.removeOccurrence()}
      onclose={() => dialogs.close()}
      onopenlink={(url) => dialogs.openLink(url)}
      onhistory={() => core.eventHistory(event.combinedEventKey)}
      onundo={(undoing) => dialogs.undoChange(undoing)}
    />
  {:else if dialogs.open?.kind === 'creating' || dialogs.open?.kind === 'editing'}
    {@const editing = dialogs.open}
    {#key dialogs.editorSession}
      <EventEditor
        mode={editing.kind === 'creating' ? 'create' : 'edit'}
        initial={editing.draft}
        calendars={dialogs.writableCalendars}
        customRepeat={editing.kind === 'editing' && editing.customRepeat}
        repeatable={editing.kind === 'creating' || editing.repeatable}
        onsave={(draft) => dialogs.save(draft)}
        oncancel={() => dialogs.cancelEditing()}
      />
    {/key}
  {:else if dialogs.open?.kind === 'settings'}
    <SettingsDialog
      settings={model.settings}
      failure={model.settingsFailure}
      startAtLoginPending={model.startAtLoginPending}
      onchange={(update) => model.changeSettings(update)}
      onclose={() => dialogs.close()}
    />
  {:else if dialogs.open?.kind === 'about'}
    <AboutDialog
      version={dialogs.version}
      failure={dialogs.failure}
      onopenlink={(url) => dialogs.openLink(url)}
      onclose={() => dialogs.close()}
    />
  {:else if dialogs.open?.kind === 'importing'}
    {@const importing = dialogs.open}
    <ImportDialog
      {core}
      file={importing.file}
      calendars={dialogs.writableCalendars}
      initialCalendarId={importing.calendarId}
      failure={dialogs.importFailure}
      onimport={(calendarId, existing) => dialogs.runImport(calendarId, existing)}
      oncancel={() => dialogs.cancelImport()}
    />
  {:else if dialogs.open?.kind === 'changeJournal'}
    <ChangeJournalDialog
      {core}
      calendars={directory.calendars}
      writableCalendars={dialogs.writableCalendars}
      onundo={(undoing) => dialogs.undoChange(undoing)}
      onclose={() => dialogs.close()}
    />
  {:else if dialogs.open?.kind === 'notice'}
    <Dialog title={dialogs.open.title} onclose={() => dialogs.close()}>
      <p>{dialogs.open.body}</p>
      {#snippet actions()}
        <button
          type="button"
          class="button solid"
          data-initial-focus
          onclick={() => dialogs.close()}
        >
          {t('common.ok')}
        </button>
      {/snippet}
    </Dialog>
  {/if}

  {#if dialogs.scopePrompt?.counts}
    <ScopeDialog
      change={dialogs.scopePrompt.change}
      counts={dialogs.scopePrompt.counts}
      onchoose={(choice) => dialogs.chooseScope(choice)}
    />
  {/if}

  {#if dialogs.undoQuestion}
    {@const question = dialogs.undoQuestion}
    <UndoDialog
      danger={question.danger}
      action={question.change}
      redo={question.redo}
      onanswer={(approved) => dialogs.answerUndo(approved)}
    />
  {/if}

  {#if dialogs.toast}
    {@const shown = dialogs.toast}
    <!-- A new toast is a new Toast, whose time starts anew. -->
    {#key shown}
      <Toast
        message={shown.message}
        action={shown.action}
        stays={shown.stays}
        ondismiss={() => dialogs.dismissToast()}
      />
    {/key}
  {/if}
  {#if dialogs.working}
    <WorkingDialog message={dialogs.working} />
  {/if}
  {#if dialogs.quitting}
    <QuitDialog
      unsent={dialogs.quitting}
      oncancel={() => dialogs.cancelQuit()}
      onquit={() => dialogs.quitAnyway()}
    />
  {/if}
{:else}
  <p>{t('app.loading')}</p>
{/if}

<style>
  .app {
    display: flex;
    height: 100vh;
    /* The window's minimum size from `tauri.conf.json`. KWin on X11 lets a
       tiled window get smaller than that; the page then scrolls rather than
       squeezing the layout (ticket 39). */
    min-width: 880px;
    min-height: 560px;
  }

  .grid {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    padding: var(--space-6);
  }
</style>
