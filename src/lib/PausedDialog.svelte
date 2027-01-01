<!--
  Asks whether to send the changes the Mass-Change Guard holds back in a paused
  Calendar: what would change on the server, and that undoing them is the way
  back. "Cancel", which Escape also means, has the focus; "Send" sends them.
-->
<script lang="ts">
  import type { ServerChanges } from '../core/types';
  import { t } from '../i18n';
  import Dialog from './Dialog.svelte';
  import { pausedText } from './syncDisplay.svelte';

  interface Props {
    /** The Calendar's name. */
    name: string;
    /** What it held back as the dialog opened. */
    changes: ServerChanges;
    /** What it holds back now, undefined once it isn't paused: the last numbers stay. */
    now: ServerChanges | undefined;
    oncancel: () => void;
    onsend: () => void;
  }

  let { name, changes, now, oncancel, onsend }: Props = $props();

  let last: ServerChanges | undefined;
  const shown = $derived((last = now ?? last ?? changes));
</script>

<Dialog title={t('paused.title', { name })} role="alertdialog" onclose={oncancel}>
  <p>{pausedText(shown)}</p>
  <p>{t('paused.undoInstead')}</p>
  {#snippet actions()}
    <button type="button" class="button outline" data-initial-focus onclick={oncancel}>
      {t('common.cancel')}
    </button>
    <button type="button" class="button solid" onclick={onsend}>{t('paused.send')}</button>
  {/snippet}
</Dialog>
