<script lang="ts">
  import { Sparkles } from '@lucide/svelte'
  import { hueOf, initials } from '../lib/faces'

  let {
    name,
    seed,
    size = '2.25rem',
    ai = false,
  }: { name: string; seed: number; size?: string; ai?: boolean } = $props()
</script>

<span class={['avatar', { ai }]} style:--size={size} style:--hue={hueOf(seed)} aria-hidden="true">
  {#if ai}<Sparkles />{:else}{initials(name)}{/if}
</span>

<style>
  .avatar {
    display: inline-grid;
    place-items: center;
    flex: none;
    inline-size: var(--size);
    block-size: var(--size);
    border-radius: 50%;
    background: oklch(0.8 0.09 var(--hue));
    color: oklch(0.27 0.06 var(--hue));
    font-weight: 640;
    font-size: calc(var(--size) * 0.38);
    line-height: 1;
    user-select: none;
  }
  .ai {
    background: var(--glow);
    color: var(--on-glow);
    border-radius: 32%;
  }
  .avatar :global(svg) {
    inline-size: 52%;
    block-size: 52%;
  }
</style>
