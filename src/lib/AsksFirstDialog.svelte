<!--
  Asks first where an Undo or a redo would leave Events out (ADR 0020,
  "Asking first"): it names the Snapshot and lists each Event left out with
  why, each with "Open", and "Restore my version" for one the server's
  version replaced. "Undo the others" with their number while any can be
  taken back, "Undo all over the later changes" while a Conflict leaves any
  out, and "Cancel", which Escape also means and which has the focus. A
  redo's says "Redo" in their place. The list scrolls for a large import.
-->
<script lang="ts">
  import type {
    AsksFirst,
    CombinedEventKey,
    LaterChange,
    LeftOut,
    UndoAnswer,
  } from '../core/types';
  import { t } from '../i18n';
  import Dialog from './Dialog.svelte';
  import { askingTitle, leftOutText, replacement } from './undoTexts';
  import type { Directory } from './windowModel.svelte';

  interface Props {
    asking: AsksFirst;
    redo: boolean;
    names: Directory;
    /** Now, for the Snapshot's time: without its date when it is today. */
    now: Date;
    onanswer: (answer: UndoAnswer) => void;
    onopen: (key: CombinedEventKey) => void;
    onrestore: (leftOut: LeftOut, replacement: LaterChange) => void;
    oncancel: () => void;
  }

  let { asking, redo, names, now, onanswer, onopen, onrestore, oncancel }: Props = $props();

  const conflicts = $derived(asking.leftOut.some((leftOut) => leftOut.reason.kind === 'conflict'));
</script>

<Dialog title={askingTitle(asking, redo, now)} role="alertdialog" onclose={oncancel}>
  <p>{t(redo ? 'undo.ask.redoBody' : 'undo.ask.undoBody')}</p>
  <ul class="left-out">
    {#each asking.leftOut as leftOut, index (index)}
      {@const replaced = replacement(leftOut)}
      <li>
        <span>{leftOutText(leftOut, names)}</span>
        <span class="line-actions">
          {#if replaced}
            <button
              type="button"
              class="button outline"
              onclick={() => onrestore(leftOut, replaced)}
            >
              {t('undo.ask.restore')}
            </button>
          {/if}
          <button type="button" class="button outline" onclick={() => onopen(leftOut.key)}>
            {t('undo.ask.open')}
          </button>
        </span>
      </li>
    {/each}
  </ul>
  {#snippet actions()}
    <button type="button" class="button outline" data-initial-focus onclick={oncancel}>
      {t('common.cancel')}
    </button>
    {#if conflicts}
      <button
        type="button"
        class="button outline"
        onclick={() => onanswer('allOverTheLaterChanges')}
      >
        {t(redo ? 'undo.ask.redoAll' : 'undo.ask.undoAll')}
      </button>
    {/if}
    {#if asking.others > 0}
      <button type="button" class="button solid" onclick={() => onanswer('theOthers')}>
        {t(redo ? 'undo.ask.redoOthers' : 'undo.ask.undoOthers', { count: String(asking.others) })}
      </button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .left-out {
    max-height: 50vh;
    overflow-y: auto;
    padding: 0;
    list-style: none;
  }
  .left-out li {
    display: flex;
    gap: var(--space-6);
    align-items: center;
    justify-content: space-between;
    padding-block: var(--space-3);
  }
  .line-actions {
    display: flex;
    flex-shrink: 0;
    gap: var(--space-4);
  }
</style>
