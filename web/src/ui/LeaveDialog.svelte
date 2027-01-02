<script lang="ts">
  import { LogOut, OctagonX } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { heirs } from '../lib/hosting'
  import { i18n } from '../lib/i18n.svelte'
  import type { Person } from '../lib/protocol'
  import Avatar from './Avatar.svelte'
  import Dialog from './Dialog.svelte'
  import Keep from './Keep.svelte'
  import MailMe from './MailMe.svelte'

  /** For the host: what becomes of the meeting. */
  let {
    open = $bindable(false),
    call,
    recording,
  }: { open: boolean; call: Call; recording: boolean } = $props()

  const next = $derived(heirs(call.people, call.me))

  function handOver(person: Person) {
    call.send({ type: 'promote', id: person.id, on: true })
    call.leave()
  }
</script>

<Dialog bind:open title={i18n.m.leaveTitle}>
  <div class="choices">
    <button class="button" onclick={() => call.leave()}>
      <LogOut size={18} />{i18n.m.justLeave}
    </button>
    <button class="button danger" onclick={() => call.send({ type: 'end' })}>
      <OctagonX size={18} />{i18n.m.endForAll}
    </button>
  </div>
  {#if recording}<p>{i18n.m.recordingStops}</p>{/if}
  <Keep {call} />
  {#if call.features.mail}<MailMe {call} />{/if}
  {#if next.length}
    <section aria-labelledby="hand-over">
      <h3 id="hand-over">{i18n.m.handOver}</h3>
      <p>{i18n.m.handOverHint}</p>
      <ul>
        {#each next as person (person.id)}
          <li>
            <button aria-describedby="hand-over" onclick={() => handOver(person)}>
              <Avatar name={person.name} seed={person.id} />
              <span>{person.name}</span>
              <LogOut size={18} />
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</Dialog>

<style>
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }
  .choices button {
    flex: 1;
  }
  section {
    display: grid;
    gap: 0.5rem;
    padding-block-start: 1.25rem;
    border-block-start: 1px solid var(--border);
  }
  h3 {
    font-size: 1.0625rem;
  }
  p {
    color: var(--text-soft);
    font-size: 0.9375rem;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    inline-size: 100%;
    min-block-size: 3.25rem;
    padding: 0.375rem 0.75rem;
    border: 0;
    border-radius: var(--radius);
    background: none;
    text-align: start;
  }
  li button > :global(svg) {
    flex: none;
    color: var(--text-soft);
  }
  li button:is(:hover, :focus-visible) {
    background: var(--fill-hover);
  }
  span {
    flex: 1;
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
</style>
