<script lang="ts">
  import { SwitchCamera } from '@lucide/svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Media } from '../lib/media.svelte'

  /** Changes between the front and the back camera. Only there where a device has both. */
  let { media, class: className = 'round plain' }: { media: Media; class?: string } = $props()

  const label = $derived(i18n.m.flipTo[media.facing === 'user' ? 'environment' : 'user'])
</script>

{#if media.canFlip}
  <button
    type="button"
    class={[className, 'flip', { turning: media.flipping }]}
    aria-label={label}
    aria-disabled={media.flipping || !media.cameraOn}
    data-tip={label}
    onclick={() => media.flip()}
  >
    <SwitchCamera />
  </button>
{/if}

<style>
  .flip[aria-disabled='true']:not(.turning) {
    opacity: 0.45;
    cursor: default;
  }
  @media (prefers-reduced-motion: no-preference) {
    .turning :global(svg) {
      animation: flip 700ms ease-in-out infinite;
    }
  }
  @keyframes flip {
    to {
      transform: rotateY(360deg);
    }
  }
</style>
