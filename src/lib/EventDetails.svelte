<!--
  An Event's details: its title, time, repeat, location, description and
  Calendar, with a History icon that lists the Event's Journal Event
  Modifications, each with Undo, and Edit and Delete icons for Events of writable Calendars
  without guests; the others say they are read-only and why: a Read-only
  Calendar, or guests, with where to edit it instead. An Event with an
  Unsent Change says "Not yet synced", and why. Delete deletes at once, as it
  can be undone; for an Event that repeats it asks whether to delete the
  Occurrence alone or all. A click
  on the backdrop closes the details.
-->
<script lang="ts">
  import Calendar from '@lucide/svelte/icons/calendar';
  import Clock from '@lucide/svelte/icons/clock';
  import History from '@lucide/svelte/icons/history';
  import CloudUpload from '@lucide/svelte/icons/cloud-upload';
  import Lock from '@lucide/svelte/icons/lock';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Repeat from '@lucide/svelte/icons/repeat';
  import Text from '@lucide/svelte/icons/text';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Users from '@lucide/svelte/icons/users';
  import type {
    Calendar as CalendarType,
    Event,
    ListedJournalEventModification,
    SyncStatuses,
    ShownTimes,
  } from '../core/types';
  import { errorText, t } from '../i18n';
  import Dialog from './Dialog.svelte';
  import JournalEventList from './JournalEventList.svelte';
  import { describeRepeat } from './repeat';
  import StructuredTextView from './StructuredTextView.svelte';
  import type { Undoing } from './undo';
  import { notYetSyncedText } from './unsent';
  import { describeShownTimes } from './shownTimes';
  import { canEdit } from './windowModel.svelte';

  interface Props {
    event: Event;
    /** The Event's Calendar, if it is still there. */
    calendar: CalendarType | undefined;
    /** Every Calendar, to name those of the Event's History. */
    calendars: CalendarType[];
    /** For why an Unsent Change of the Event waits, once read. */
    syncStatuses?: SyncStatuses;
    /** When the Occurrence that was opened takes place, if it isn't the Event's first. */
    shownTimes?: ShownTimes;
    /** A failure to report, such as a delete the core refused. */
    failure?: string;
    onedit: () => void;
    /** Deletes the Event; for a Recurring Event, all its Occurrences. */
    ondelete: () => void;
    /** Deletes only the Occurrence that was opened, if it is one of a Recurring Event. */
    ondeleteoccurrence?: () => void;
    onclose: () => void;
    onopenlink: (url: string) => void;
    /** Reads the Event's History. */
    onhistory: () => Promise<ListedJournalEventModification[]>;
    /** Runs an undo from the History, asking first if it is a Dangerous Undo; resolves once it is done. */
    onundo: (undoing: Undoing) => Promise<void>;
  }

  let {
    event,
    calendar,
    calendars,
    syncStatuses,
    shownTimes = event.shownTimes,
    failure,
    onedit,
    ondelete,
    ondeleteoccurrence,
    onclose,
    onopenlink,
    onhistory,
    onundo,
  }: Props = $props();

  const writable = $derived(canEdit(calendar, event.hasGuests));
  const title = $derived(event.title || t('event.untitled'));
  const repeat = $derived(describeRepeat(event.repeat, event.customRepeat));
  /** Whether Delete asks which Occurrences to delete: for an Event that repeats or is an Exception. */
  const recurring = $derived(
    repeat !== undefined || event.recurrenceId !== null || ondeleteoccurrence !== undefined,
  );
  /** Whether Delete is asking which Occurrences to delete. */
  let asking = $state(false);

  /** The Event's History while it is shown: `null` while it is read, or why reading failed. */
  let history = $state<ListedJournalEventModification[] | { failure: string } | null>();

  async function readHistory() {
    try {
      history = await onhistory();
    } catch (error) {
      history = { failure: t('journal.readFailed', { error: errorText(error) }) };
    }
  }

  function toggleHistory() {
    if (history !== undefined) {
      history = undefined;
      return;
    }
    history = null;
    void readHistory();
  }

  async function undo(undoing: Undoing) {
    await onundo(undoing);
    if (history !== undefined) await readHistory();
  }

  /** Closes the question, then deletes as answered. */
  function answer(deleting: () => void) {
    asking = false;
    deleting();
  }
</script>

<Dialog {title} {onclose} backdropCloses>
  {#snippet tools()}
    <button
      type="button"
      class="icon-button"
      aria-label={t('journal.history')}
      aria-expanded={history !== undefined}
      title={t('journal.history')}
      onclick={toggleHistory}
    >
      <History size={16} aria-hidden="true" />
    </button>
    {#if writable}
      <button
        type="button"
        class="icon-button"
        aria-label={t('event.edit')}
        title={t('event.edit')}
        onclick={onedit}
      >
        <Pencil size={16} aria-hidden="true" />
      </button>
      <button
        type="button"
        class="icon-button"
        aria-label={t('event.delete')}
        title={t('event.delete')}
        onclick={() => (recurring ? (asking = true) : ondelete())}
      >
        <Trash size={16} aria-hidden="true" />
      </button>
    {/if}
  {/snippet}

  <dl class="details">
    <div class="row">
      <dt><Clock size={14} aria-label={t('event.starts')} /></dt>
      <dd>
        {describeShownTimes(shownTimes)}
        {#if event.pinnedZone !== null}
          <p class="note">{t('event.pinnedZone', { zone: event.pinnedZone })}</p>
        {/if}
      </dd>
    </div>
    {#if repeat}
      <div class="row">
        <dt><Repeat size={14} aria-label={t('event.repeat')} /></dt>
        <dd>{repeat}</dd>
      </div>
    {/if}
    {#if event.location.paragraphs.length > 0}
      <div class="row">
        <dt><MapPin size={14} aria-label={t('event.location')} /></dt>
        <dd><StructuredTextView content={event.location} {onopenlink} /></dd>
      </div>
    {/if}
    {#if event.description.paragraphs.length > 0}
      <div class="row">
        <dt><Text size={14} aria-label={t('event.description')} /></dt>
        <dd><StructuredTextView content={event.description} {onopenlink} /></dd>
      </div>
    {/if}
    {#if calendar}
      <div class="row">
        <dt><Calendar size={14} aria-label={t('event.calendar')} /></dt>
        <dd class="calendar">
          <span class="dot" style:--colour={calendar.colour} aria-hidden="true"></span>
          <span class="text">{calendar.name}</span>
        </dd>
      </div>
      {#if calendar.readOnly}
        <div class="row">
          <dt><Lock size={14} aria-label={t('event.readOnly')} /></dt>
          <dd>{t('event.readOnlyCalendar')}</dd>
        </div>
      {/if}
    {/if}
    {#if event.hasGuests}
      <div class="row">
        <dt><Users size={14} aria-label={t('event.readOnly')} /></dt>
        <dd>{t('event.hasGuests')}</dd>
      </div>
    {/if}
    {#if event.unsentChange}
      <div class="row">
        <dt><CloudUpload size={14} aria-label={t('unsent.notYetSynced')} /></dt>
        <dd>{notYetSyncedText(event.unsentChange, syncStatuses, calendar)}</dd>
      </div>
    {/if}
  </dl>
  {#if failure}
    <p class="failure" role="alert">{failure}</p>
  {/if}

  {#if history !== undefined}
    <div class="history">
      {#if history === null}
        <p class="note" aria-busy="true">{t('journal.reading')}</p>
      {:else if history && 'failure' in history}
        <p class="failure" role="alert">{history.failure}</p>
      {:else if history?.length === 0}
        <p class="note">{t('journal.historyEmpty')}</p>
      {:else if history}
        <JournalEventList
          modifications={history}
          {calendars}
          history={true}
          undoEach={true}
          label={t('journal.historyOf', { title })}
          onundo={(undoing) => void undo(undoing)}
        />
      {/if}
    </div>
  {/if}

  {#if asking}
    <Dialog role="alertdialog" title={t('event.deleteTitle')} onclose={() => (asking = false)}>
      <p>{t('event.deleteRecurring', { title })}</p>
      <p>{t('event.deleteWhich')}</p>
      {#snippet actions()}
        <button
          type="button"
          class="button outline"
          data-initial-focus
          onclick={() => (asking = false)}
        >
          {t('common.cancel')}
        </button>
        <button type="button" class="button danger" onclick={() => answer(ondelete)}>
          {t('event.deleteAll')}
        </button>
        {#if ondeleteoccurrence}
          {@const deleteOccurrence = ondeleteoccurrence}
          <button type="button" class="button danger" onclick={() => answer(deleteOccurrence)}>
            {t('event.deleteThis')}
          </button>
        {/if}
      {/snippet}
    </Dialog>
  {/if}
</Dialog>

<style>
  .history {
    margin-top: var(--space-6);
    padding-top: var(--space-6);
    border-top: 1px solid var(--border);
  }

  .details {
    display: grid;
    gap: var(--space-5);
    margin: 0;
    color: var(--foreground);
  }

  .row {
    display: grid;
    grid-template-columns: 1rem 1fr;
    gap: var(--space-5);
    align-items: start;
  }

  dt {
    display: flex;
    padding-top: 0.15em;
    color: var(--foreground-muted);
  }

  dd {
    min-width: 0;
    margin: 0;
  }

  .note {
    margin: var(--space-2) 0 0;
    overflow-wrap: anywhere;
  }

  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .calendar {
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }

  .dot {
    flex: none;
    width: 0.625rem;
    height: 0.625rem;
    border-radius: 50%;
    background: var(--colour);
  }

  .failure {
    margin: var(--space-6) 0 0;
    color: var(--danger);
  }

  p + p {
    margin-top: var(--space-4);
  }
</style>
