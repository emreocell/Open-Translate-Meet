<script lang="ts">
  import { X } from '@lucide/svelte'
  import type { Snippet } from 'svelte'
  import { i18n } from '../lib/i18n.svelte'

  let {
    open = $bindable(false),
    title,
    wide = false,
    children,
  }: { open: boolean; title: string; wide?: boolean; children: Snippet } = $props()

  const id = $props.id()
  let dialog: HTMLDialogElement

  $effect(() => {
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  })
</script>

<dialog
  class={['sheet', { wide }]}
  bind:this={dialog}
  aria-labelledby="{id}-title"
  {...{ closedby: 'any' } as object}
  onclose={() => (open = false)}
>
  {#if open}
    <header>
      <h2 id="{id}-title">{title}</h2>
      <form method="dialog">
        <button class="icon-button" aria-label={i18n.m.close}><X /></button>
      </form>
    </header>
    <div class="body">{@render children()}</div>
  {/if}
</dialog>
