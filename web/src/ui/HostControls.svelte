<script lang="ts">
  import { ArrowDownToLine, MicOff, Pencil, ShieldCheck } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { entries } from '../lib/glossary'
  import { i18n } from '../lib/i18n.svelte'
  import type { Power } from '../lib/protocol'
  import Fold from './Fold.svelte'
  import GlossaryDialog from './GlossaryDialog.svelte'
  import Password from './Password.svelte'

  /** What hosts can do for the whole meeting. */
  let { call }: { call: Call } = $props()

  const POWERS: Power[] = ['mic', 'camera', 'screen', 'chat']
  const room = $derived(call.room)
  const guests = $derived(call.people.filter((p) => p.role === 'guest'))
  const hands = $derived(call.people.some((p) => p.hand))

  let editing = $state<'name' | 'password' | null>(null)
  let name = $state('')
  let password = $state('')
  let glossary = $state(false)

  function edit(what: typeof editing) {
    editing = editing === what ? null : what
    name = room?.name ?? ''
    password = ''
  }

  function save(event: SubmitEvent) {
    event.preventDefault()
    if (editing === 'name') call.send({ type: 'renameRoom', name: name.trim() })
    else if (password) call.send({ type: 'password', password })
    else return
    editing = null
  }

  const start = (form: HTMLElement) => form.querySelector('input')?.focus()
</script>

{#if guests.length || hands}
  <div class="bar">
    {#if guests.length}
      <button class="button small" onclick={() => call.muteAll()}>
        <MicOff size={16} />{i18n.m.muteAll}
      </button>
    {/if}
    {#if hands}
      <button class="button small" onclick={() => call.lowerHands()}>
        <ArrowDownToLine size={16} />{i18n.m.lowerHands}
      </button>
    {/if}
  </div>
{/if}

<Fold>
  {#snippet title()}<ShieldCheck size={18} />{i18n.m.hostControls}{/snippet}
  {#snippet children()}
    <label class="switch">
      {i18n.m.approveGuests}
      <input
        type="checkbox"
        role="switch"
        checked={room?.lobby}
        onchange={(e) => call.setRules({ lobby: e.currentTarget.checked })}
      />
    </label>
    <label class="switch">
      {i18n.m.lockMeeting}
      <input
        type="checkbox"
        role="switch"
        checked={room?.locked}
        onchange={(e) => call.setRules({ locked: e.currentTarget.checked })}
      />
    </label>

    <div class="part" role="group" aria-labelledby="guests-may">
      <h4 id="guests-may">{i18n.m.guestsMay}</h4>
      {#each POWERS as power (power)}
        <label class="switch">
          {i18n.m.powers[power]}
          <input
            type="checkbox"
            role="switch"
            checked={room?.allowed[power]}
            onchange={(e) =>
              room &&
              call.setRules({
                allowed: { ...room.allowed, [power]: e.currentTarget.checked },
              })}
          />
        </label>
      {/each}
      {#if call.features.files}
        <label class="switch">
          {i18n.m.files.power}
          <input
            type="checkbox"
            role="switch"
            checked={room?.allowed.files}
            onchange={(e) =>
              room &&
              call.setRules({
                allowed: { ...room.allowed, files: e.currentTarget.checked },
              })}
          />
        </label>
      {/if}
    </div>

    <div class="part">
      <h4>{i18n.m.nameAndPassword}</h4>
      <div class="row">
        <span>{i18n.m.meetingName}<small>{room?.name || i18n.m.noName}</small></span>
        <button
          class="icon-button"
          aria-expanded={editing === 'name'}
          aria-label="{i18n.m.change}: {i18n.m.meetingName}"
          data-tip={i18n.m.change}
          onclick={() => edit('name')}
        >
          <Pencil size={17} />
        </button>
      </div>
      {#if editing === 'name'}
        <form onsubmit={save} {@attach start}>
          <input
            class="input"
            maxlength="80"
            autocomplete="off"
            aria-label={i18n.m.meetingName}
            bind:value={name}
          />
          <button class="button primary small">{i18n.m.save}</button>
        </form>
      {/if}
      <div class="row">
        <span>
          {i18n.m.password}<small>
            {room?.hasPassword ? i18n.m.passwordSet : i18n.m.noPassword}
          </small>
        </span>
        <button
          class="icon-button"
          aria-expanded={editing === 'password'}
          aria-label={room?.hasPassword
            ? `${i18n.m.change}: ${i18n.m.password}`
            : i18n.m.setPassword}
          data-tip={room?.hasPassword ? i18n.m.change : i18n.m.setPassword}
          onclick={() => edit('password')}
        >
          <Pencil size={17} />
        </button>
      </div>
      {#if editing === 'password'}
        <form onsubmit={save} {@attach start}>
          <Password
            maxlength={200}
            autocomplete="new-password"
            aria-label={i18n.m.newPassword}
            placeholder={i18n.m.newPassword}
            bind:value={password}
          />
          <button class="button primary small" disabled={!password}>{i18n.m.save}</button>
          {#if room?.hasPassword}
            <button
              type="button"
              class="button small"
              onclick={() => {
                call.send({ type: 'password', password: null })
                editing = null
              }}
            >
              {i18n.m.removePassword}
            </button>
          {/if}
        </form>
      {/if}
    </div>

    {#if call.features.speech || call.features.text}
      <div class="part row">
        <span>{i18n.m.glossary}<small>{i18n.m.glossaryCount(entries(call.glossary))}</small></span>
        <button
          class="icon-button"
          aria-haspopup="dialog"
          aria-label="{i18n.m.change}: {i18n.m.glossary}"
          data-tip={i18n.m.change}
          onclick={() => (glossary = true)}
        >
          <Pencil size={17} />
        </button>
      </div>
    {/if}

    {#if call.blocked.length}
      <div class="part">
        <h4 id="blocked">{i18n.m.blockedPeople}</h4>
        <ul aria-labelledby="blocked">
          {#each call.blocked as person (person.id)}
            <li class="row">
              <span>{person.name}</span>
              <button
                class="button small"
                aria-label={i18n.m.allowAgainFor(person.name)}
                onclick={() => call.send({ type: 'unblock', id: person.id })}
              >
                {i18n.m.allowAgain}
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  {/snippet}
</Fold>
<GlossaryDialog
  value={call.glossary}
  onsave={(text) => call.send({ type: 'glossary', text })}
  bind:open={glossary}
/>

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .bar button {
    flex: 1 1 auto;
  }
  .part {
    margin-block-start: 0.5rem;
    padding-block-start: 0.625rem;
    border-block-start: 1px solid var(--border);
  }
  h4 {
    margin: 0;
    color: var(--text-soft);
    font-size: 0.8125rem;
    font-weight: 560;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    min-block-size: 3rem;
  }
  .row span {
    min-inline-size: 0;
    overflow-wrap: anywhere;
    line-height: 1.3;
  }
  small {
    display: block;
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  form {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    padding-block: 0.25rem 0.625rem;
  }
  form > :global(:is(.input, span)) {
    flex: 1 1 100%;
  }
</style>
