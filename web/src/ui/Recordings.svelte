<script lang="ts">
  import { CircleDot, Trash2 } from '@lucide/svelte'
  import { tick } from 'svelte'
  import { sizeText } from '../lib/files'
  import { day, i18n } from '../lib/i18n.svelte'
  import { recordings, type Recording } from '../lib/recordings.svelte'

  /** What this browser recorded: to save it, or to get rid of it. One that still runs is not here. */
  let { left = false }: { left?: boolean } = $props()

  const shown = $derived(recordings.list.filter((r) => r.state !== 'running' && (!left || r.left)))
  /** The one about to be deleted */
  let sure = $state('')
  let list = $state<HTMLElement>()

  const focus = async (id: string, what: string) => {
    await tick()
    list?.querySelector<HTMLElement>(`[data-id="${id}"] .${what}`)?.focus()
  }

  function ask({ id }: Recording, on: boolean) {
    sure = on ? id : ''
    void focus(id, on ? 'stay' : 'delete')
  }
</script>

{#if shown.length}
  <ul bind:this={list}>
    {#each shown as recording (recording.id)}
      {const { id, name, at, size, state } = $derived(recording)}
      <li data-id={id}>
        <CircleDot size={20} />
        <div class="what">
          <p class="title">{i18n.m.recordingFrom(day(at))}</p>
          <p class="more" role="status">
            {#if state === 'saving'}{i18n.m.recordingSaving}
            {:else if state === 'failed'}<span class="error">{i18n.m.recordingUnsaved}</span>
            {:else if state === 'kept'}{i18n.m.recordingLeftHint}
            {:else if recording.here}{i18n.m.recordingSaved}
            {:else}{i18n.m.recordingKept(name)}{/if}
            {#if size}<bdi>{sizeText(size, i18n.lang)}</bdi>{/if}
          </p>
        </div>
        {#if state !== 'saving' && recording.here}
          <div class="do">
            {#if sure === id}
              <button class="button small stay" onclick={() => ask(recording, false)}>
                {i18n.m.keep}
              </button>
              <button class="button small danger" onclick={() => recordings.remove(recording)}>
                {i18n.m.deleteSure}
              </button>
            {:else}
              <button class="button small" onclick={() => recordings.save(recording)}>
                {state === 'kept' ? i18n.m.save : i18n.m.saveAgain}
              </button>
              <button
                class="icon-button delete"
                aria-label={i18n.m.deleteRecording}
                data-tip={i18n.m.deleteRecording}
                onclick={() => ask(recording, true)}
              >
                <Trash2 size={18} />
              </button>
            {/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  /* Looks like the rows of Keep.svelte, where it is one of them. */
  ul {
    display: contents;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem 0.75rem;
    min-block-size: 3.25rem;
    padding: 0.5rem 0.875rem;
  }
  li > :global(svg) {
    flex: none;
    color: var(--accent-text);
  }
  .what {
    flex: 1 1 11rem;
    min-inline-size: 0;
    text-align: start;
  }
  .title {
    font-weight: 560;
    font-size: 0.9375rem;
  }
  .more {
    color: var(--text-soft);
    font-size: 0.875rem;
    overflow-wrap: anywhere;
  }
  .more .error {
    font-size: inherit;
  }
  .do {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.5rem;
    margin-inline-start: auto;
  }
</style>
