<script lang="ts">
  import { Eye, EyeOff } from '@lucide/svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Looks } from '../lib/looks.svelte'
  import Menu from './Menu.svelte'

  /** Stays in sight while an AI may look without asking, and takes that back. */
  let { looks }: { looks: Looks } = $props()
</script>

{#if looks.passes.length}
  <Menu label={i18n.m.mayLookHint} class="passes" below="start">
    {#snippet trigger()}<Eye size={16} aria-hidden="true" /><span>{i18n.m.mayLook}</span>{/snippet}
    {#snippet children(close)}
      {#each looks.passes as pass (`${pass.agent}:${pass.screen}`)}
        <button
          role="menuitem"
          onclick={() => {
            close()
            looks.revoke(pass)
          }}
        >
          <EyeOff aria-hidden="true" />{i18n.m.stopLook(pass.by, pass.screen)}
        </button>
      {/each}
    {/snippet}
  </Menu>
{/if}

<style>
  :global(.passes) {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 0.4375rem;
    min-block-size: 1.875rem;
    padding: 0 0.75rem;
    border: 0;
    border-radius: var(--round);
    background: color-mix(in oklab, var(--glow) 24%, transparent);
    color: var(--text);
    font-size: 0.875rem;
    font-weight: 560;
    white-space: nowrap;
  }
  :global(.passes:is(:hover, [aria-expanded='true'])) {
    background: color-mix(in oklab, var(--glow) 36%, transparent);
  }
  :global([role='menuitem'] > .lucide-eye-off) {
    flex: none;
  }
  @media (width < 36rem) {
    :global(.passes) {
      inline-size: 2.75rem;
      min-block-size: 2.75rem;
      padding: 0;
    }
    :global(.passes > span) {
      position: absolute;
      inline-size: 1px;
      block-size: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
