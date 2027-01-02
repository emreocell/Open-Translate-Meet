<script lang="ts">
  import { Captions, Download, NotebookPen } from '@lucide/svelte'
  import { tick, untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { clock, i18n } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'
  import { chatToText, download, fileName, shown, toSrt, toText } from '../lib/transcript'
  import MailMe from './MailMe.svelte'
  import Menu from './Menu.svelte'

  let { call }: { call: Call } = $props()

  let list = $state<HTMLElement>()
  let follow = true
  let view = $state<'transcript' | 'notes'>('transcript')
  let page = $state<HTMLElement>()
  let writer = $state<HTMLElement>()
  let told = $state('')
  const id = $props.id()
  const reader = $derived(settings.lang ?? 'en')
  const lines = $derived(call.lines.filter((l) => l.text.trim() || l.translations[reader]?.trim()))
  const file = $derived(fileName(call.room))

  $effect(() => {
    void call.lines.at(-1)?.text
    if (follow && list) list.scrollTop = list.scrollHeight
  })

  // New notes open by themselves. Whoever asked for them goes on reading there.
  $effect(() => {
    if (!call.notes.fresh) return
    untrack(() => {
      const waiting = document.activeElement === writer
      view = 'notes'
      call.notes.fresh = false
      told = i18n.m.notesReady
      void tick().then(() => {
        if (page) page.scrollTop = 0
        if (waiting) page?.focus({ preventScroll: true })
      })
    })
  })

  function write() {
    if (call.notes.busy) return
    told = ''
    call.askNotes()
  }
</script>

<div class="tools">
  {#if call.features.text}
    <button
      class="button small"
      bind:this={writer}
      disabled={!lines.length && !call.chat.length}
      aria-disabled={call.notes.busy}
      onclick={write}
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
      {#if call.chat.length}
        <button
          role="menuitem"
          onclick={() => {
            download(`${file}-chat.txt`, chatToText(call.chat, reader))
            close()
          }}
        >
          {i18n.m.saveChat}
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
<div class="sr-only" role="status">{told}</div>
{#if call.notes.text}
  <div class="segments" role="radiogroup" aria-label={i18n.m.transcript}>
    {#each ['transcript', 'notes'] as const as value (value)}
      <label>
        <input
          class="sr-only"
          type="radio"
          name="{id}-view"
          {value}
          bind:group={view}
          onchange={() => (follow = true)}
        />
        {i18n.m[value]}
      </label>
    {/each}
  </div>
{/if}
{#if view === 'notes' && call.notes.text}
  <!-- It scrolls, so the keyboard has to reach it. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="notes"
    role="region"
    aria-label={i18n.m.notes}
    dir="auto"
    tabindex="0"
    bind:this={page}
  >
    {#each call.notes.text.split('\n') as row}
      {#if /^#+ /.test(row)}<h3>{row.replace(/^#+ /, '')}</h3>
      {:else if row.trim()}<p class={{ item: /^\s*[-*] /.test(row) }}>
          {row.replace(/^\s*[-*] /, '').replaceAll('**', '')}
        </p>{/if}
    {/each}
  </div>
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="lines"
    role="region"
    aria-label={i18n.m.transcript}
    tabindex="0"
    bind:this={list}
    onscroll={(e) => {
      const { scrollHeight, scrollTop, clientHeight } = e.currentTarget
      follow = scrollHeight - scrollTop - clientHeight < 60
    }}
  >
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
{/if}
{#if call.features.mail}<div class="mail"><MailMe {call} /></div>{/if}

<style>
  .mail {
    flex: none;
    padding: 0.5rem 1rem 1rem;
  }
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
  .segments {
    margin: 0 1rem 0.75rem;
  }
  .lines,
  .notes {
    display: flex;
    flex-direction: column;
    flex: 1;
    padding: 0.25rem 1rem 1.25rem;
    overflow: auto;
    overscroll-behavior: contain;
  }
  .lines {
    gap: 1rem;
  }
  .notes {
    gap: 0.5rem;
    line-height: 1.55;
  }
  :is(.lines, .notes):focus-visible {
    outline-offset: -2px;
  }
  /* In a column that scrolls, rows would be squeezed instead. */
  .notes > * {
    flex: none;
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
  .notes h3 {
    margin-block-start: 0.625rem;
    font-size: 1.0625rem;
  }
  .notes h3:first-child {
    margin-block-start: 0;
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
