<!--
  Asks which Occurrences of a Recurring Event a change to one of them
  changes: this event, this and following events, or all events, whether
  the Exceptions with values of their own in that scope take the change of
  their title, location and description too, which it names,
  and whether those whose Occurrence the change drops are removed or kept as
  single Events. It names the values of its own the changed Occurrence, an
  Exception, gives the Recurring Event beyond the edit, says how many cancelled
  Occurrences come back, and why
  "all events" is missing when the change moves another Occurrence than
  the first to another day.
  It opens over the editor on Save, and over the grid when an Occurrence is
  dropped.
-->
<script module lang="ts">
  /**
   * The change asked about: an edit, an edit of the repeat rule, which
   * can't be for "this event" alone, or a drag or a resize.
   */
  export type ScopeChange = 'edit' | 'editRepeat' | 'move';
</script>

<script lang="ts">
  import type { ExceptionCounts, Scope, ScopeChoice, TakenFields } from '../core/types';
  import { t, tCount, type CountKey, type MessageKey } from '../i18n';
  import Dialog, { enterSubmits } from './Dialog.svelte';

  interface Props {
    change: ScopeChange;
    /** The Exceptions with values of their own each scope reaches, those that stay and those dropped, the cancelled Occurrences that come back, the fields those that stay take, and the changed Exception's own values the Recurring Event takes beyond the edit; `all` is `null` where "all events" isn't offered. */
    counts: ExceptionCounts;
    /** The user chose, or `null` to cancel. */
    onchoose: (choice: ScopeChoice | null) => void;
  }

  let { change, counts, onchoose }: Props = $props();

  const id = $props.id();
  const questions = {
    edit: 'scope.editWhich',
    editRepeat: 'scope.editWhichOfAll',
    move: 'scope.moveWhich',
  } as const;
  const scopes = [
    { value: 'this', label: 'scope.this' },
    { value: 'thisAndFollowing', label: 'scope.thisAndFollowing' },
    { value: 'all', label: 'scope.all' },
  ] as const;
  // The dialog is shown anew for each change, so its first value is enough.
  // svelte-ignore state_referenced_locally
  const alone = change !== 'editRepeat';
  const first: Scope = alone ? 'this' : 'thisAndFollowing';
  let scope = $state(first);
  let exceptionsToo = $state(true);
  let removeDropped = $state(true);
  const allOffered = $derived(counts.all !== null);
  /** The counts the checkboxes name: the chosen scope's; for "this event" those of all events, or of this and following events where "all events" isn't offered. */
  const count = $derived(
    scope === 'thisAndFollowing'
      ? counts.thisAndFollowing
      : (counts.all ?? counts.thisAndFollowing),
  );
  const dropped = $derived(Math.max(counts.all?.dropped ?? 0, counts.thisAndFollowing.dropped));
  const staying = $derived(Math.max(counts.all?.stay ?? 0, counts.thisAndFollowing.stay));
  const reaches = $derived(scope !== 'this' && count.stay > 0);
  /** The fields named, by title, location and description, as the end of a message key; none where none is. */
  const fieldNames = {
    'true,false,false': 'title',
    'false,true,false': 'location',
    'false,false,true': 'description',
    'true,true,false': 'titleLocation',
    'true,false,true': 'titleDescription',
    'false,true,true': 'locationDescription',
    'true,true,true': 'titleLocationDescription',
    'false,false,false': null,
  } as const satisfies Record<`${boolean},${boolean},${boolean}`, string | null>;
  const named = (fields: TakenFields) =>
    fieldNames[`${fields.title},${fields.location},${fields.description}`];
  /** The text of "Also change …" for the fields taken; none where none is. */
  const exceptionsTooText = $derived.by((): CountKey | null => {
    const names = named(counts.taken);
    return names === null ? null : `scope.exceptionsToo.${names}`;
  });
  /** The line naming the values of its own the Recurring Event takes beyond the edit; none where it takes none. */
  const ownValuesText = $derived.by((): MessageKey | null => {
    const names = named(counts.ownValues);
    return names === null ? null : `scope.ownValues.${names}`;
  });
  const drops = $derived(scope !== 'this' && count.dropped > 0);

  function confirm(submitted: SubmitEvent) {
    submitted.preventDefault();
    if (scope === 'this') {
      onchoose({ scope });
      return;
    }
    // The counts' Event Fingerprint, so that the core refuses the change
    // where the Event changed since they were counted.
    onchoose({
      scope,
      fingerprint: counts.fingerprint,
      exceptionsToo: reaches && exceptionsToo,
      removeDropped: !drops || removeDropped,
    });
  }
</script>

<Dialog title={t('scope.title')} onclose={() => onchoose(null)}>
  <form id="{id}-form" class="form" onsubmit={confirm}>
    <fieldset class="choices">
      <legend>{t(questions[change])}</legend>
      {#each scopes as choice (choice.value)}
        <label class="check">
          <input
            type="radio"
            name="{id}-scope"
            value={choice.value}
            disabled={(choice.value === 'this' && !alone) ||
              (choice.value === 'all' && !allOffered)}
            data-initial-focus={choice.value === first ? '' : undefined}
            bind:group={scope}
            onkeydown={enterSubmits}
          />
          {t(choice.label)}
        </label>
      {/each}
    </fieldset>
    {#if !allOffered}
      <p class="note">{t('scope.dayOnlyFromFirst')}</p>
    {/if}
    {#if scope !== 'this' && ownValuesText !== null}
      <p class="note">{t(ownValuesText)}</p>
    {/if}
    {#if scope !== 'this' && count.cancelledBack > 0}
      <p class="note">{tCount('scope.cancelledBack', count.cancelledBack)}</p>
    {/if}

    {#if dropped > 0}
      <label class="check">
        <input
          type="checkbox"
          disabled={!drops}
          bind:checked={removeDropped}
          onkeydown={enterSubmits}
        />
        {tCount('scope.removeDropped', count.dropped)}
      </label>
    {/if}
    {#if staying > 0 && exceptionsTooText !== null}
      <label class="check">
        <input
          type="checkbox"
          disabled={!reaches}
          bind:checked={exceptionsToo}
          onkeydown={enterSubmits}
        />
        {tCount(exceptionsTooText, count.stay)}
      </label>
    {/if}
  </form>

  {#snippet actions()}
    <button type="button" class="button outline" onclick={() => onchoose(null)}>
      {t('common.cancel')}
    </button>
    <button type="submit" class="button solid" form="{id}-form">
      {t(change === 'move' ? 'scope.move' : 'scope.change')}
    </button>
  {/snippet}
</Dialog>
