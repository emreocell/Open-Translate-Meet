<script lang="ts">
  import { Mail, MailCheck } from '@lucide/svelte'
  import { tick, untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import Fold from './Fold.svelte'

  /** Somebody types an address, proves with a code that it is theirs, and gets the meeting by mail. */
  let { call }: { call: Call } = $props()

  const id = $props.id()
  let address = $state(untrack(() => call.mail.address ?? ''))
  let code = $state('')
  /** What is missing or did not get through, before the server saw anything */
  let problem = $state<string | null>(null)
  /** Another address, although a code is on its way */
  let other = $state(false)
  let waiting = $state(false)
  let box = $state<HTMLElement>()

  const typing = $derived(call.mail.state === 'off' || other)
  const error = $derived(
    problem ?? (call.mail.error && !waiting ? i18n.m.mailErrors[call.mail.error] : null),
  )
  const label = $derived(call.features.text ? i18n.m.mailMe : i18n.m.mailMeTranscript)

  // Every question gets an answer, and the next step is there with it.
  $effect(() => {
    const { state, error } = call.mail
    untrack(() => {
      if (!waiting) return
      waiting = false
      if (!error && state === 'code') {
        code = ''
        other = false
      }
      // The button that was pressed is gone, or something has to be typed again.
      if (error || state !== 'off') void focus()
    })
  })

  async function focus() {
    await tick()
    box?.querySelector<HTMLElement>('input, button')?.focus()
  }

  function ask(sent: boolean) {
    waiting = sent
    problem = sent ? null : i18n.m.notSent
  }

  function start(event?: SubmitEvent) {
    event?.preventDefault()
    if (waiting) return
    if (!address.includes('@')) {
      problem = i18n.m.mailErrors.address
      return void focus()
    }
    const zone = -new Date().getTimezoneOffset()
    ask(call.send({ type: 'mailCode', address: address.trim(), ui: i18n.lang, zone }))
  }

  function prove(event: SubmitEvent) {
    event.preventDefault()
    if (waiting) return
    if (!code.trim()) {
      problem = i18n.m.mailErrors.wrong
      return void focus()
    }
    ask(call.send({ type: 'mailProve', code }))
  }
</script>

<Fold>
  {#snippet title()}
    {#if call.mail.state === 'on'}<MailCheck size={18} />{:else}<Mail size={18} />{/if}
    <span>{label}</span>
  {/snippet}
  <div class="mail" bind:this={box}>
    {#if call.mail.state === 'on' && !other}
      <p role="status">{i18n.m.mailOn(call.mail.address ?? '')}</p>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <button class="button small" onclick={() => ask(call.send({ type: 'mailStop' }))}>
        {i18n.m.mailStop}
      </button>
    {:else if typing}
      <form onsubmit={start} novalidate>
        <label for="{id}-address">{i18n.m.mailAddress}</label>
        <div class="row">
          <input
            class="input"
            id="{id}-address"
            type="email"
            dir="ltr"
            autocomplete="email"
            autocapitalize="none"
            spellcheck="false"
            maxlength="254"
            aria-invalid={!!error}
            aria-describedby={error ? `${id}-error ${id}-hint` : `${id}-hint`}
            bind:value={address}
            oninput={() => (problem = null)}
          />
          <button class="button" aria-disabled={waiting}>{i18n.m.mailSendCode}</button>
        </div>
        {#if error}<p class="error" id="{id}-error" role="alert">{error}</p>{/if}
        <p class="hint" id="{id}-hint">{i18n.m.mailHint}</p>
      </form>
    {:else}
      <form onsubmit={prove} novalidate>
        <p role="status" id="{id}-sent">{i18n.m.mailCodeSent(call.mail.address ?? '')}</p>
        <label for="{id}-code">{i18n.m.mailCode}</label>
        <div class="row">
          <input
            class="input code"
            id="{id}-code"
            dir="ltr"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength="12"
            aria-invalid={!!error}
            aria-describedby={error ? `${id}-error ${id}-sent` : `${id}-sent`}
            bind:value={code}
            oninput={() => (problem = null)}
          />
          <button class="button" aria-disabled={waiting}>{i18n.m.mailConfirm}</button>
        </div>
        {#if error}<p class="error" id="{id}-error" role="alert">{error}</p>{/if}
        <div class="instead">
          <button
            type="button"
            class="button small quiet"
            onclick={() => {
              address = call.mail.address ?? address
              start()
            }}
          >
            {i18n.m.mailAgain}
          </button>
          <button
            type="button"
            class="button small quiet"
            onclick={() => {
              other = true
              void focus()
            }}
          >
            {i18n.m.mailOther}
          </button>
        </div>
      </form>
    {/if}
  </div>
</Fold>

<style>
  .mail,
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }
  .mail > .button {
    justify-self: start;
  }
  p {
    font-size: 0.9375rem;
    overflow-wrap: anywhere;
  }
  label {
    font-size: 0.9375rem;
    font-weight: 560;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .row .input {
    flex: 1 1 10rem;
    inline-size: 0;
  }
  .row .button {
    flex: 0 1 auto;
  }
  .code {
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.2em;
  }
  .hint {
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  .instead {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    margin-inline: -0.5rem;
  }
  /* Long words in a narrow panel */
  .instead .button {
    white-space: normal;
  }
</style>
