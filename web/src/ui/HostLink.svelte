<script lang="ts">
  import { MonitorSmartphone, TriangleAlert } from '@lucide/svelte'
  import { onlyHere } from '../lib/api'
  import { i18n } from '../lib/i18n.svelte'
  import { hostLink } from '../lib/route.svelte'
  import { hostKeyFor } from '../lib/settings.svelte'
  import Copy from './Copy.svelte'
  import Qr from './Qr.svelte'

  /** The way back in with all rights, for the host's other devices. Never part of the invitation. */
  let { id }: { id: string } = $props()

  let shown = $state(false)
  const key = $derived(hostKeyFor(id))
  const link = $derived(key ? hostLink(id, key) : '')
</script>

{#if link}
  <section>
    <h3><MonitorSmartphone size={18} />{i18n.m.hostElsewhere}</h3>
    {#if !shown}
      <p>{i18n.m.hostElsewhereHint}</p>
      <button class="button" onclick={() => (shown = true)}>{i18n.m.showHostLink}</button>
    {:else}
      <p class="warning"><TriangleAlert size={18} />{i18n.m.hostLinkWarning}</p>
      <!-- The dialog above already says when the address only opens on this computer. -->
      {#if !onlyHere(link)}
        <div class="scan"><Qr text={link} label={i18n.m.hostLinkScan} /></div>
        <p>{i18n.m.hostLinkScan}</p>
      {/if}
      <div class="copy"><Copy text={link} label={i18n.m.hostLink} /></div>
    {/if}
  </section>
{/if}

<style>
  section {
    display: grid;
    gap: 0.75rem;
    justify-items: start;
    padding-block-start: 1.25rem;
    border-block-start: 1px solid var(--border);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 1.0625rem;
  }
  h3 :global(svg) {
    flex: none;
    color: var(--accent-text);
  }
  p {
    color: var(--text-soft);
    font-size: 0.9375rem;
  }
  .warning {
    display: flex;
    gap: 0.625rem;
    padding: 0.75rem 0.875rem;
    border: 1px solid color-mix(in oklab, var(--danger) 45%, transparent);
    border-radius: var(--radius);
    background: color-mix(in oklab, var(--danger) 14%, transparent);
    color: var(--text);
  }
  .warning :global(svg) {
    flex: none;
    margin-block-start: 0.125rem;
    color: var(--danger-text);
  }
  .copy {
    inline-size: 100%;
  }
  .scan {
    inline-size: 9.5rem;
  }
</style>
