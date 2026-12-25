<script lang="ts">
  import { Check, Copy } from '@lucide/svelte'
  import { i18n } from '../lib/i18n.svelte'

  let { text, label, block = false }: { text: string; label: string; block?: boolean } = $props()

  let state = $state<'idle' | 'copied' | 'failed'>('idle')

  async function copy() {
    try {
      await navigator.clipboard.writeText(text)
      state = 'copied'
    } catch {
      state = 'failed'
    }
    setTimeout(() => (state = 'idle'), 2000)
  }
</script>

<div class={['copy', { block }]}>
  {#if block}<pre>{text}</pre>{:else}<input
      class="input"
      readonly
      value={text}
      aria-label={label}
      onfocus={(e) => e.currentTarget.select()}
    />{/if}
  <button type="button" class="button small" onclick={copy}>
    {#if state === 'copied'}<Check size={16} />{:else}<Copy size={16} />{/if}
    {i18n.m.copyStates[state]}
  </button>
  <span class="sr-only" role="status">{state === 'idle' ? '' : i18n.m.copyStates[state]}</span>
</div>

<style>
  .copy {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-inline-size: 0;
  }
  .block {
    position: relative;
    display: block;
  }
  pre {
    margin: 0;
    padding: 0.875rem 1rem 3rem;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--fill);
    font-size: 0.8125rem;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .block button {
    position: absolute;
    inset-block-end: 0.5rem;
    inset-inline-end: 0.5rem;
  }
</style>
