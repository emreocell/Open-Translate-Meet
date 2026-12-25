<script lang="ts">
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { route } from '../lib/route.svelte'
  import { settings } from '../lib/settings.svelte'
  import { download, toText } from '../lib/transcript'
  import Backdrop from './Backdrop.svelte'
  import Logo from './Logo.svelte'

  let { call, again }: { call: Call; again: () => void } = $props()

  const reason = $derived(call.reason ?? 'left')
  const canReturn = $derived(
    !['ended', 'removed', 'blocked', 'denied', 'notFound'].includes(reason),
  )
</script>

<Backdrop>
  <main>
    <div class="card">
      <Logo size={56} />
      <h1>{i18n.m.over[reason]}</h1>
      {#if reason === 'left' && call.lines.length}<p>{i18n.m.transcriptGone}</p>{/if}
      <div class="actions">
        {#if canReturn}
          <button class="button primary" onclick={again}>{i18n.m.joinAgain}</button>
        {/if}
        {#if call.lines.length}
          <button
            class="button"
            onclick={() => download('transcript.txt', toText(call.lines, settings.lang ?? 'en'))}
          >
            {i18n.m.saveTranscript}
          </button>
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
    gap: 1.25rem;
    inline-size: min(36rem, 100%);
    padding: clamp(1.75rem, 6vw, 3.5rem) clamp(1rem, 4vw, 2.5rem);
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.625rem;
  }
</style>
