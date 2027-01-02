<script lang="ts">
  import { MailCheck } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { route } from '../lib/route.svelte'
  import Backdrop from './Backdrop.svelte'
  import Keep from './Keep.svelte'
  import Logo from './Logo.svelte'

  let { call, again }: { call: Call; again: () => void } = $props()

  const reason = $derived(call.reason ?? 'left')
  const canReturn = $derived(
    !['ended', 'removed', 'blocked', 'denied', 'notFound'].includes(reason),
  )
  /** A mail leaves when the meeting is over, and only if there is something in it. */
  const mail = $derived.by(() => {
    const { state, address } = call.mail
    if (state !== 'on' || !address || ['removed', 'blocked'].includes(reason)) return ''
    if (reason !== 'ended') return i18n.m.mailOn(address)
    return call.lines.length || call.chat.length ? i18n.m.mailComing(address) : ''
  })
</script>

<Backdrop>
  <main>
    <div class="card">
      <Logo size={56} />
      <h1>{i18n.m.over[reason]}</h1>
      {#if reason === 'left' && call.lines.length}<p>{i18n.m.transcriptGone}</p>{/if}
      {#if mail}<p class="mail"><MailCheck size={20} />{mail}</p>{/if}
      <Keep {call} />
      <div class="actions">
        {#if canReturn}
          <button class="button primary" onclick={again}>{i18n.m.joinAgain}</button>
        {/if}
        {#if !route.now.embedded}
          <button class="button" onclick={() => route.go('/')}>{i18n.m.backHome}</button>
        {/if}
      </div>
    </div>
  </main>
</Backdrop>

<style>
  main {
    display: grid;
    flex: 1;
    place-items: center;
    padding: 1rem;
  }
  .card {
    display: grid;
    justify-items: center;
    gap: clamp(0.875rem, 2.6dvb, 1.25rem);
    inline-size: min(36rem, 100%);
    padding: clamp(1.5rem, min(6vw, 5dvb), 3.5rem) clamp(1rem, 4vw, 2.5rem);
    border-radius: var(--radius-l);
    text-align: center;
  }
  h1 {
    font-size: clamp(1.75rem, 1.3rem + 2vw, 2.5rem);
  }
  p {
    max-inline-size: 30rem;
    color: var(--text-soft);
  }
  .mail {
    display: flex;
    gap: 0.625rem;
    color: var(--text);
    text-align: start;
    overflow-wrap: anywhere;
  }
  .mail > :global(svg) {
    flex: none;
    margin-block-start: 0.125rem;
    color: var(--accent-text);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.625rem;
  }
</style>
