<!--
  Asks whether to send the changes the Mass-Change Guard holds back in a paused
  Calendar: what would change on the server, and that undoing them is the way
  back. "Cancel", which Escape also means, has the focus; "Send" sends them.
  Opened again after a "Send" that sent nothing, it says so first.
-->
<script lang="ts">
  import type { ChangesToServer } from '../core/types';
  import { t } from '../i18n';
  import Dialog from './Dialog.svelte';
  import { pausedText } from './syncDisplay.svelte';

  interface Props {
    /** The Calendar's name. */
    name: string;
    /** What it held back as the dialog opened. */
    changes: ChangesToServer;
    /** What it holds back now, undefined once it isn't paused: the last numbers stay. */
    now: ChangesToServer | undefined;
    /** Whether it opens again after a "Send" that sent nothing, as a number had grown. */
    nothingSent: boolean;
    oncancel: () => void;
    /** "Send", for the numbers `shown` at that moment. */
    onsend: (shown: ChangesToServer) => void;
  }

  let { name, changes, now, nothingSent, oncancel, onsend }: Props = $props();

  let last: ChangesToServer | undefined;
  const shown = $derived((last = now ?? last ?? changes));
</script>

<Dialog title={t('paused.title', { name })} role="alertdialog" onclose={oncancel}>
  {#if nothingSent}
    <p>{t('paused.nothingSent')}</p>
  {/if}
  <p>{pausedText(shown)}</p>
  <p>{t('paused.undoInstead')}</p>
  {#snippet actions()}
    <button type="button" class="button outline" data-initial-focus onclick={oncancel}>
      {t('common.cancel')}
    </button>
    <button type="button" class="button solid" onclick={() => onsend(shown)}
      >{t('paused.send')}</button
    >
  {/snippet}
</Dialog>
