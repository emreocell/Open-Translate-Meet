<script lang="ts">
  import { Captions, MessageSquare, NotebookPen } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { recordings } from '../lib/recordings.svelte'
  import { settings } from '../lib/settings.svelte'
  import { chatToText, download, fileName, toSrt, toText } from '../lib/transcript'
  import Recordings from './Recordings.svelte'

  /** Everything somebody can take from a meeting, in one place. */
  let { call }: { call: Call } = $props()

  const id = $props.id()
  const reader = $derived(settings.lang ?? 'en')
  const file = $derived(fileName(call.room))
  const lines = $derived(call.lines.filter((l) => l.text.trim() || l.translations[reader]?.trim()))
  const something = $derived(
    lines.length ||
      call.chat.length ||
      call.notes.text ||
      recordings.list.some((r) => r.state !== 'running'),
  )
</script>

{#snippet take(what: string, name: string, kind: string, content: () => string)}
  <button
    class="button small"
    aria-label="{what}: {kind}"
    onclick={() => download(`${file}${name}`, content())}
  >
    {kind}
  </button>
{/snippet}

{#if something}
  <section aria-labelledby="{id}-title">
    <h2 id="{id}-title">{i18n.m.keepTitle}</h2>
    <div class="rows">
      {#if lines.length}
        {const what = $derived(i18n.m.transcript)}
        <div class="row">
          <Captions size={20} /><span>{what}</span>
          <div class="do">
            {@render take(what, '.txt', i18n.m.asText, () => toText(lines, reader))}
            {@render take(what, '.srt', i18n.m.asSubtitles, () => toSrt(lines, reader))}
          </div>
        </div>
      {/if}
      {#if call.notes.text}
        {const what = $derived(i18n.m.notes)}
        <div class="row">
          <NotebookPen size={20} /><span>{what}</span>
          <div class="do">
            {@render take(what, '-notes.md', i18n.m.save, () => call.notes.text!)}
          </div>
        </div>
      {/if}
      {#if call.chat.length}
        {const what = $derived(i18n.m.chat)}
        <div class="row">
          <MessageSquare size={20} /><span>{what}</span>
          <div class="do">
            {@render take(what, '-chat.txt', i18n.m.asText, () => chatToText(call.chat, reader))}
          </div>
        </div>
      {/if}
      <Recordings />
    </div>
  </section>
{/if}

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.625rem;
    inline-size: 100%;
    text-align: start;
  }
  /* Dialogs have larger headings of their own. */
  section > h2 {
    font-size: 1.0625rem;
  }
  .rows {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--fill);
  }
  .rows > :global(* + *),
  .rows > :global(.row + ul > li),
  .rows :global(li + li) {
    border-block-start: 1px solid var(--border);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem 0.75rem;
    min-block-size: 3.25rem;
    padding: 0.5rem 0.875rem;
    font-size: 0.9375rem;
    font-weight: 560;
  }
  .row > :global(svg) {
    flex: none;
    color: var(--accent-text);
  }
  .do {
    display: flex;
    flex-wrap: wrap;
    justify-content: end;
    gap: 0.5rem;
    margin-inline-start: auto;
  }
</style>
