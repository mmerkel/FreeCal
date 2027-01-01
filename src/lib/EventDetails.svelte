<!--
  An Event's details: its title, time, repeat, location, description and
  Calendar, with a History icon for every Event, and Edit and Delete icons
  for Events of writable Calendars without guests; the others say they are
  read-only and why: a Read-only Calendar, or guests, with where to edit it
  instead. The History lists the Event's versions, newest first, with when
  and how each came and the old and new value of each Field Group that
  changed; it shows old values as text only and offers no undo. A single-kind
  Exception says, where a repeat would be, why it changes alone. An Event with an
  Unsent Change says "Not yet synced", and why. Delete deletes at once, as it
  can be undone; for an Event not of the kind single, a Recurring Event or an
  Exception that names one of its Occurrences, it asks whether to delete the
  Occurrence alone or all. A click
  on the backdrop closes the details.
-->
<script lang="ts">
  import { untrack } from 'svelte';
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
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Users from '@lucide/svelte/icons/users';
  import type {
    Calendar as CalendarType,
    EventHistoryLine,
    OccurrenceDetails,
    SyncStatuses,
  } from '../core/types';
  import { errorText, t, titleText } from '../i18n';
  import Dialog from './Dialog.svelte';
  import { fieldGroupChangeTexts, lineOriginText } from './historyTexts';
  import { NewestRead } from './newestRead';
  import { describeRepeat } from './repeat';
  import StructuredTextView from './StructuredTextView.svelte';
  import { notYetSyncedText } from './unsent';
  import { describeShownTimes } from './shownTimes';
  import { madeAtText } from './undoTexts';
  import { canEdit } from './windowModel.svelte';

  interface Props {
    /** The details of the Occurrence opened: a single Event, an Exception or an Occurrence of the rule. */
    event: OccurrenceDetails;
    /** The Event's Calendar, if it is still there. */
    calendar: CalendarType | undefined;
    /** For why an Unsent Change of the Event waits, once read. */
    syncStatuses?: SyncStatuses;
    /** A failure to report, such as a delete the core refused. */
    failure?: string;
    onedit: () => void;
    /** Deletes the Event; for a Recurring Event, all its Occurrences. */
    ondelete: () => void;
    /** Deletes only the Occurrence that was opened; offered where Delete asks. */
    ondeleteoccurrence: () => void;
    onclose: () => void;
    onopenlink: (url: string) => void;
    /** Reads the Event's History. */
    onhistory: () => Promise<EventHistoryLine[]>;
  }

  let {
    event,
    calendar,
    syncStatuses,
    failure,
    onedit,
    ondelete,
    ondeleteoccurrence,
    onclose,
    onopenlink,
    onhistory,
  }: Props = $props();

  const writable = $derived(canEdit(calendar, event.hasGuests));
  const title = $derived(titleText(event.title));
  const repeat = $derived(describeRepeat(event.repeat, event.customRepeat));
  /** Whether Delete asks which Occurrences to delete: for an Event not of the kind single. */
  const recurring = $derived(event.reference.kind !== 'single');
  /** Whether Delete is asking which Occurrences to delete. */
  let asking = $state(false);

  /**
   * The Event's History while it is shown: `null` while it is read, or why
   * reading failed; `undefined` while it is hidden.
   */
  let history = $state<EventHistoryLine[] | { failure: string } | null>();

  const historyRead = new NewestRead();

  /** Reads the History; its answer is shown unless the History was hidden or read again meanwhile. */
  function readHistory(): Promise<void> {
    return historyRead.run(
      () =>
        onhistory().catch((error: unknown) => ({
          failure: t('history.readFailed', { error: errorText(error) }),
        })),
      (answer) => {
        if (history !== undefined) history = answer;
      },
    );
  }

  function toggleHistory() {
    if (history !== undefined) {
      history = undefined;
      return;
    }
    history = null;
    // No failure: `readHistory` shows its own.
    void readHistory();
  }

  /**
   * The Event and the Snapshot that made it as it is now: a change to either
   * changes its History. Derived, so that a Signal that reads the Event again
   * unchanged doesn't read the History again.
   */
  const historyKey = $derived(`${event.reference.identity.event} ${event.madeBy ?? ''}`);

  // A shown History follows the Event: a change to it is a new line.
  $effect(() => {
    void historyKey;
    // No failure: `readHistory` shows its own.
    if (untrack(() => history) !== undefined) void readHistory();
  });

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
      aria-label={t('history.button')}
      aria-expanded={history !== undefined}
      title={t('history.button')}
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
        {describeShownTimes(event.shownTimes)}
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
    {:else if event.apart !== null}
      <!-- A single-kind Exception: why it doesn't change with its series. -->
      <div class="row">
        <dt><Repeat size={14} aria-label={t('event.repeat')} /></dt>
        <dd class="note">{t(`event.apart.${event.apart}`)}</dd>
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
    {#if event.roundTripLoss}
      <div class="row">
        <dt><TriangleAlert size={14} aria-label={t('event.warning')} /></dt>
        <dd>{t('event.roundTripLoss')}</dd>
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
    <section class="history" aria-label={t('history.of', { title })}>
      {#if history === null}
        <p class="note">{t('history.reading')}</p>
      {:else if 'failure' in history}
        <p class="failure" role="alert">{history.failure}</p>
      {:else}
        {@const now = new Date()}
        <ol>
          {#each history as line, index (index)}
            <li>
              <p class="when">
                <time datetime={line.madeAt}>{madeAtText(line.madeAt, now)}</time>
                {lineOriginText(line)}
                {#if line.ofRecurringEvent}
                  <span class="note">{t('history.series')}</span>
                {/if}
              </p>
              {#if line.change.kind === 'appeared'}
                <p class="text">
                  {t('history.appeared', { title: titleText(line.change.title) })}
                </p>
              {:else if line.change.kind === 'deleted'}
                <p>{t('history.deleted')}</p>
              {:else if line.change.changes.length === 0}
                <p class="note">{t('history.noShownChange')}</p>
              {:else}
                <dl class="changes">
                  {#each line.change.changes.map(fieldGroupChangeTexts) as change (change.group)}
                    <dt>{change.group}</dt>
                    {#if 'unshown' in change}
                      <dd class="note">{change.unshown}</dd>
                    {:else if change.stacked}
                      <dd class="text stacked">
                        {#if change.cutStart}<span class="cut">…</span>{/if}<del
                          >{change.before}</del
                        ><ins>→ {change.after}</ins>{#if change.cutEnd}<span class="cut">…</span
                          >{/if}
                      </dd>
                    {:else}
                      <dd class="text"><del>{change.before}</del> → <ins>{change.after}</ins></dd>
                    {/if}
                  {/each}
                </dl>
              {/if}
            </li>
          {/each}
        </ol>
        {#if event.reference.kind === 'ofTheRule'}
          <!-- A Recurring Event's History is its own versions only (ticket 184, decision 2). -->
          <p class="note">{t('history.singleOccurrences')}</p>
        {/if}
      {/if}
    </section>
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
        <!-- A sync may leave the Event single while this asks. -->
        {#if recurring}
          <button type="button" class="button danger" onclick={() => answer(ondeleteoccurrence)}>
            {t('event.deleteThis')}
          </button>
        {/if}
      {/snippet}
    </Dialog>
  {/if}
</Dialog>

<style>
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

  .history {
    margin-top: var(--space-6);
    padding-top: var(--space-6);
    border-top: 1px solid var(--border);
  }

  .history ol {
    display: grid;
    gap: var(--space-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .history p {
    margin: 0;
  }

  .when {
    color: var(--foreground-muted);
  }

  .changes {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: var(--space-2) var(--space-4);
    margin: var(--space-2) 0 0;
  }

  .changes dt {
    padding-top: 0;
  }

  del,
  ins {
    text-decoration: none;
  }

  del {
    color: var(--foreground-muted);
  }

  .stacked > * {
    display: block;
  }

  .cut {
    color: var(--foreground-muted);
  }
</style>
