<script lang="ts">
  import { Eye, EyeOff } from '@lucide/svelte'
  import type { HTMLInputAttributes } from 'svelte/elements'
  import { i18n } from '../lib/i18n.svelte'

  let {
    value = $bindable(''),
    ...rest
  }: { value: string } & Omit<HTMLInputAttributes, 'value' | 'type'> = $props()

  let shown = $state(false)
  const label = $derived(shown ? i18n.m.hidePassword : i18n.m.showPassword)
</script>

<span>
  <input class="input" {...rest} type={shown ? 'text' : 'password'} spellcheck="false" bind:value />
  <button
    type="button"
    class="icon-button"
    aria-label={label}
    data-tip={label}
    onclick={() => (shown = !shown)}
  >
    {#if shown}<EyeOff size={19} />{:else}<Eye size={19} />{/if}
  </button>
</span>

<style>
  span {
    position: relative;
    display: block;
  }
  .input {
    padding-inline-end: 3.25rem;
  }
  button {
    position: absolute;
    inset-block: 0;
    inset-inline-end: 0.25rem;
    margin-block: auto;
  }
</style>
