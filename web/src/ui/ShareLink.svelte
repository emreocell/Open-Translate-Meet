<script lang="ts">
  import { onlyHere } from '../lib/api'
  import { i18n } from '../lib/i18n.svelte'
  import { roomLink } from '../lib/route.svelte'
  import Copy from './Copy.svelte'
  import Qr from './Qr.svelte'

  /** The way into this meeting for others: to copy, or to scan with a phone. */
  let { id }: { id: string } = $props()

  const link = $derived(roomLink(id))
</script>

<div class="share">
  <Copy text={link} label={i18n.m.shareLink} />
  {#if onlyHere(link)}
    <p class="hint">
      {#each i18n.m.linkOnlyHere.split(/(--\w+)/) as part, i (i)}{#if i % 2}<span class="option">
            {part}
          </span>{:else}{part}{/if}{/each}
    </p>
  {:else}
    <div class="scan">
      <Qr text={link} label={i18n.m.scan} />
      <p class="hint">{i18n.m.scan} {i18n.m.shareLinkHint}</p>
    </div>
  {/if}
</div>

<style>
  .share {
    display: grid;
    gap: 0.75rem;
    min-inline-size: 0;
  }
  /* Keeps the two dashes of an option apart. */
  .hint {
    font-feature-settings:
      'calt' 0,
      'liga' 0,
      'ccmp' 0;
  }
  .option {
    white-space: nowrap;
  }
  .scan {
    display: grid;
    grid-template-columns: minmax(6rem, 8.5rem) minmax(0, 1fr);
    align-items: center;
    gap: 1rem;
  }
  /* Whoever holds the phone cannot scan its own screen. */
  @media (width < 30rem) {
    .scan {
      grid-template-columns: 1fr;
    }
    .scan :global(svg) {
      display: none;
    }
  }
</style>
