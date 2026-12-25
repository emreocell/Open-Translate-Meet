<script lang="ts">
  import { Captions, Download, NotebookPen } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { clock, i18n } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'
  import { download, shown, toSrt, toText } from '../lib/transcript'
  import Menu from './Menu.svelte'

  let { call }: { call: Call } = $props()

  let list: HTMLElement
  let follow = true
  const reader = $derived(settings.lang ?? 'en')
  const lines = $derived(call.lines.filter((l) => l.text.trim() || l.translations[reader]?.trim()))
  const file = $derived(
    `${call.room?.name || call.room?.id || 'meeting'}-${new Date().toISOString().slice(0, 10)}`,
  )

  $effect(() => {
    void call.lines.at(-1)?.text
    if (follow) list.scrollTop = list.scrollHeight
  })
</script>

<div class="tools">
  {#if call.features.text}
    <button
      class="button small"
      disabled={call.notes.busy || (!lines.length && !call.chat.length)}
      onclick={() => call.askNotes()}
    >
      <NotebookPen size={16} />{call.notes.busy ? i18n.m.writingNotes : i18n.m.makeNotes}
    </button>
  {/if}
  <Menu label={i18n.m.saveTranscript} class="button small quiet">
    {#snippet trigger()}<Download size={16} />{i18n.m.save}{/snippet}
    {#snippet children(close)}
      <button
        role="menuitem"
        onclick={() => {
          download(`${file}.txt`, toText(lines, reader))
          close()
        }}
      >
        {i18n.m.asText}
      </button>
      <button
        role="menuitem"
        onclick={() => {
          download(`${file}.srt`, toSrt(lines, reader))
          close()
        }}
      >
        {i18n.m.asSubtitles}
      </button>
      {#if call.notes.text}
        <button
          role="menuitem"
          onclick={() => {
            download(`${file}-notes.md`, call.notes.text!)
            close()
          }}
        >
          {i18n.m.notesAsMarkdown}
        </button>
      {/if}
    {/snippet}
  </Menu>
</div>
{#if call.notes.error}
  <p class="error" role="alert">
    {i18n.m.notesErrors[call.notes.error as keyof typeof i18n.m.notesErrors] ??
      i18n.m.notesErrors.failed}
  </p>
{/if}
<div
  class="lines"
  bind:this={list}
  onscroll={() => (follow = list.scrollHeight - list.scrollTop - list.clientHeight < 60)}
>
  {#if call.notes.text}
    <section class="notes" aria-label={i18n.m.notes} dir="auto">
      {#each call.notes.text.split('\n') as row}
        {#if /^#+ /.test(row)}<h3>{row.replace(/^#+ /, '')}</h3>
        {:else if row.trim()}<p class={{ item: /^\s*[-*] /.test(row) }}>
            {row.replace(/^\s*[-*] /, '').replaceAll('**', '')}
          </p>{/if}
      {/each}
    </section>
  {/if}
  {#each lines as line (line.id)}
    {const view = $derived(shown(line, reader))}
    <article class={{ open: !line.done }}>
      <p class="who">{line.name}<time>{clock(line.at)}</time></p>
      <p dir="auto">{view.text}</p>
      {#if view.original}<p class="original" dir="auto">{view.original}</p>{/if}
    </article>
  {:else}
    <div class="empty">
      <Captions size={28} />
      <p>{call.features.speech ? i18n.m.transcriptEmpty : i18n.m.noSpeech}</p>
    </div>
  {/each}
</div>

<style>
  .tools {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0 1rem 0.75rem;
  }
  .tools :global(.quiet) {
    margin-inline-start: auto;
  }
  .error {
    padding: 0 1rem 0.5rem;
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    flex: 1;
    padding: 0.25rem 1rem 1.25rem;
    overflow: auto;
    overscroll-behavior: contain;
  }
  .who {
    color: var(--text-soft);
    font-size: 0.8125rem;
    font-weight: 560;
  }
  time {
    margin-inline-start: 0.5rem;
    font-weight: 400;
    opacity: 0.85;
  }
  .original {
    margin-block-start: 0.125rem;
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  .open {
    border-inline-start: 2px solid var(--accent);
    padding-inline-start: 0.625rem;
  }
  .notes {
    display: grid;
    gap: 0.375rem;
    padding: 0.875rem 1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--fill);
    font-size: 0.9375rem;
  }
  .notes h3 {
    margin-block-start: 0.375rem;
    font-size: 1rem;
  }
  .item {
    display: list-item;
    margin-inline-start: 1.125rem;
    list-style: disc;
  }
  .empty {
    display: grid;
    justify-items: center;
    gap: 0.75rem;
    margin: auto;
    max-inline-size: 16rem;
    color: var(--text-soft);
    text-align: center;
  }
</style>
