<script lang="ts">
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'
  import Dialog from './Dialog.svelte'

  /** The questions behind some entries of a person's menu. One place, since menus come and go. */
  let { call }: { call: Call } = $props()

  const asking = $derived(call.asking)
  const person = $derived(call.people.find((p) => p.id === asking?.id))
  const ai = $derived(person?.role === 'agent')
  let block = $state(false)
  let name = $state('')

  $effect(() => {
    if (!asking) return
    block = false
    name = call.self?.name ?? ''
  })

  const close = () => (call.asking = null)

  function remove() {
    if (person) call.remove(person, block)
    close()
  }

  function rename(event: SubmitEvent) {
    event.preventDefault()
    const wanted = name.trim()
    if (!wanted) return
    if (wanted !== call.self?.name) call.rename((settings.name = wanted))
    close()
  }
</script>

<Dialog
  bind:open={() => asking?.action === 'remove' && !!person, (open) => open || close()}
  title={i18n.m.removeTitle(person?.name ?? '')}
>
  <p class="soft">{ai ? i18n.m.removeAiHint : i18n.m.removeHint}</p>
  {#if person?.role !== 'host'}
    <div class="block">
      <label class="switch">
        {ai ? i18n.m.blockAiToo : i18n.m.blockToo}
        <input type="checkbox" role="switch" bind:checked={block} />
      </label>
      {#if block}
        <p class="soft small">{ai ? i18n.m.blockAiHint : i18n.m.blockHint}</p>
        {#if !ai}
          <label class="switch">
            {i18n.m.approveGuests}
            <input
              type="checkbox"
              role="switch"
              checked={call.room?.lobby}
              onchange={(e) => call.setRules({ lobby: e.currentTarget.checked })}
            />
          </label>
        {/if}
      {/if}
    </div>
  {/if}
  <div class="choices">
    <!-- svelte-ignore a11y_autofocus -->
    <button class="button" autofocus onclick={close}>{i18n.m.cancel}</button>
    <button class="button danger" onclick={remove}>{i18n.m.removeNow}</button>
  </div>
</Dialog>

<Dialog
  bind:open={() => asking?.action === 'rename', (open) => open || close()}
  title={i18n.m.nameTitle}
>
  <form onsubmit={rename}>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      class="input"
      maxlength="60"
      autocomplete="off"
      aria-label={i18n.m.yourName}
      autofocus
      bind:value={name}
      onfocus={(e) => e.currentTarget.select()}
    />
    <button class="button primary" disabled={!name.trim()}>{i18n.m.save}</button>
  </form>
</Dialog>

<style>
  .soft {
    color: var(--text-soft);
  }
  .small {
    font-size: 0.9375rem;
  }
  .block {
    display: grid;
    gap: 0.5rem;
    padding: 0.625rem 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .choices {
    display: flex;
    gap: 0.75rem;
  }
  .choices button {
    flex: 1;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }
  form .input {
    flex: 1 1 14rem;
  }
</style>
