<script lang="ts">
  import { ChevronDown } from '@lucide/svelte'
  import type { Snippet } from 'svelte'

  /** A heading that opens what is rarely needed. */
  let {
    title,
    children,
    open = $bindable(false),
  }: { title: Snippet; children: Snippet; open?: boolean } = $props()

  const id = $props.id()
</script>

<div class="fold">
  <h3>
    <button
      type="button"
      aria-expanded={open}
      aria-controls="{id}-body"
      onclick={() => (open = !open)}
    >
      {@render title()}
      <ChevronDown size={18} />
    </button>
  </h3>
  <div class="body" id="{id}-body" hidden={!open}>
    {#if open}{@render children()}{/if}
  </div>
</div>

<style>
  .fold {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--fill);
  }
  h3 {
    font-family: var(--font-body);
    letter-spacing: 0;
  }
  button {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    inline-size: 100%;
    min-block-size: 2.875rem;
    padding: 0.375rem 0.875rem;
    border: 0;
    border-radius: inherit;
    background: none;
    font-size: 0.9375rem;
    font-weight: 560;
    text-align: start;
  }
  .fold > h3 {
    border-radius: inherit;
  }
  button > :global(svg) {
    flex: none;
    color: var(--accent-text);
  }
  button > :global(svg:last-child) {
    margin-inline-start: auto;
    color: var(--text-soft);
  }
  [aria-expanded='true'] > :global(svg:last-child) {
    rotate: 180deg;
  }
  @media (hover: hover) {
    button:hover {
      background: var(--fill-hover);
    }
  }
  .body {
    padding: 0 0.875rem 0.75rem;
  }
  @media (prefers-reduced-motion: no-preference) {
    button > :global(svg:last-child) {
      transition: rotate var(--quick);
    }
  }
</style>
