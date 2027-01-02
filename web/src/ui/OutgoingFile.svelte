<script lang="ts">
  import { File } from '@lucide/svelte'
  import { sizeText } from '../lib/files'
  import type { Item } from '../lib/files.svelte'
  import { i18n } from '../lib/i18n.svelte'

  /** A file on its way out, or one that did not get through. */
  let {
    item,
    max,
    onretry,
    onremove,
  }: {
    item: Item
    max: number
    onretry: () => void
    onremove: () => void
  } = $props()

  const m = $derived(i18n.m.files)
  const problem = $derived.by(() => {
    if (!item.problem) return ''
    const words = m.problems[item.problem]
    return typeof words === 'string' ? words : words(sizeText(max, i18n.lang))
  })
</script>

<div class="out" role="group" aria-label={m.sending(item.source.name)}>
  <div class="top">
    {#if item.url}<img src={item.url} alt="" />{:else}<File size={20} />{/if}
    <p class="name" dir="auto">{item.source.name}</p>
  </div>
  {#if item.text}<p class="words" dir="auto">{item.text}</p>{/if}
  {#if item.problem}
    <p class="error" role="alert">{problem}</p>
  {:else}
    <progress max="1" value={item.done} aria-label={m.sending(item.source.name)}></progress>
  {/if}
  <div class="buttons">
    {#if item.problem}
      <button class="button small" onclick={onretry}>{i18n.m.tryAgain}</button>
    {/if}
    <button class="button small" onclick={onremove}>{i18n.m.cancel}</button>
  </div>
</div>

<style>
  .out {
    display: grid;
    gap: 0.5rem;
    justify-self: end;
    inline-size: min(17rem, 100%);
    padding: 0.625rem;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-inline-size: 0;
  }
  .top :global(svg) {
    flex: none;
  }
  img {
    flex: none;
    inline-size: 2.25rem;
    block-size: 2.25rem;
    border-radius: 0.5rem;
    object-fit: cover;
  }
  .name {
    min-inline-size: 0;
    font-weight: 560;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .words {
    color: var(--text-soft);
    font-size: 0.9375rem;
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: 0.375rem;
  }
  progress {
    appearance: none;
    inline-size: 100%;
    block-size: 0.375rem;
    border: 0;
    border-radius: var(--round);
    background: var(--fill-hover);
    overflow: hidden;
  }
  /* Each browser has its own name for the parts, and ignores a rule with one it does not know. */
  progress::-webkit-progress-bar {
    background: var(--fill-hover);
  }
  progress::-webkit-progress-value {
    border-radius: var(--round);
    background: var(--accent-text);
  }
  progress::-moz-progress-bar {
    border-radius: var(--round);
    background: var(--accent-text);
  }
  @media (prefers-reduced-motion: no-preference) {
    progress::-webkit-progress-value {
      transition: inline-size var(--quick);
    }
  }
</style>
