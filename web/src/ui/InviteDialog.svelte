<script lang="ts">
  import { Sparkles } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import Copy from './Copy.svelte'
  import Dialog from './Dialog.svelte'
  import HostLink from './HostLink.svelte'
  import ShareLink from './ShareLink.svelte'

  let { open = $bindable(false), call }: { open: boolean; call: Call } = $props()

  const id = $derived(call.room?.id ?? '')
  let kind = $state<'claude' | 'json' | 'bot'>('claude')

  const mcp = $derived(`${location.origin}/mcp`)
  const snippet = $derived.by(() => {
    const key = call.agentKey ?? ''
    if (kind === 'claude') {
      return `claude mcp add --transport http meeting ${mcp} --header "Authorization: Bearer ${key}"`
    }
    if (kind === 'json') {
      const server = { type: 'http', url: mcp, headers: { Authorization: `Bearer ${key}` } }
      return JSON.stringify({ mcpServers: { meeting: server } }, null, 2)
    }
    const socket = `${location.origin.replace(/^http/, 'ws')}/api/bot`
    const join = {
      type: 'join',
      room: id,
      name: 'My bot',
      language: 'en',
      token: key,
      listen: true,
    }
    return `${socket}\n\n${JSON.stringify(join, null, 2)}`
  })
</script>

<Dialog bind:open title={i18n.m.invite}>
  <div class="field">
    <span class="label">{i18n.m.shareLink}</span>
    <ShareLink {id} />
  </div>
  {#if call.isHost}
    <section>
      <h3><Sparkles size={18} />{i18n.m.inviteAi}</h3>
      <p>{i18n.m.inviteAiHint}</p>
      {#if call.agentKey}
        <div class="kinds" role="group" aria-label={i18n.m.inviteAi}>
          {#each ['claude', 'json', 'bot'] as const as option (option)}
            <button
              type="button"
              class="button small"
              aria-pressed={kind === option}
              onclick={() => (kind = option)}
            >
              {i18n.m.agentKinds[option]}
            </button>
          {/each}
        </div>
        <Copy text={snippet} label={i18n.m.inviteAi} block />
        {#if kind !== 'bot'}
          <p>{i18n.m.thenAsk}</p>
          <Copy text={i18n.m.agentPrompt(id)} label={i18n.m.thenAsk} block />
        {/if}
        <p class="hint">{i18n.m.agentKeyHint}</p>
      {:else}
        <button class="button" onclick={() => call.send({ type: 'agentKey' })}>
          {i18n.m.makeAgentKey}
        </button>
      {/if}
    </section>
  {/if}
  {#if call.owns}<HostLink {id} />{/if}
</Dialog>

<style>
  section {
    display: grid;
    gap: 0.75rem;
    justify-items: start;
    padding-block-start: 1.25rem;
    border-block-start: 1px solid var(--border);
  }
  section > :global(.block) {
    inline-size: 100%;
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 1.0625rem;
  }
  h3 :global(svg) {
    color: var(--accent-text);
  }
  p {
    color: var(--text-soft);
    font-size: 0.9375rem;
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 0.375rem;
  }
  .kinds [aria-pressed='true'] {
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
