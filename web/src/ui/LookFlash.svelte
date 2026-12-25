<script lang="ts">
  import { Aperture } from '@lucide/svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Looks } from '../lib/looks.svelte'

  /** A short flash on the own tile when an AI got a picture. */
  let { looks, screen }: { looks: Looks; screen: boolean } = $props()
</script>

{#if looks.taken?.screen === screen}
  {#key looks.taken.key}
    <div class="flash">
      <span><Aperture size={16} aria-hidden="true" />{i18n.m.pictureTaken}</span>
    </div>
  {/key}
{/if}

<style>
  .flash {
    position: absolute;
    inset: 0;
    z-index: 4;
    display: grid;
    place-items: end center;
    padding: 0.5rem;
    border: 3px solid var(--glow);
    border-radius: inherit;
    pointer-events: none;
  }
  span {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    max-inline-size: 100%;
    padding: 0.1875rem 0.625rem;
    border-radius: var(--round);
    background: var(--glow);
    color: var(--on-glow);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  @media (prefers-reduced-motion: no-preference) {
    .flash {
      animation: flash 700ms ease-out;
    }
    span {
      animation: rise 200ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
  }
  @keyframes flash {
    from {
      background: oklch(1 0 0 / 0.85);
    }
  }
</style>
