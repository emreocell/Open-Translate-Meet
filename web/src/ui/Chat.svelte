<script lang="ts">
  import {
    Download,
    EllipsisVertical,
    File as FileIcon,
    Paperclip,
    SendHorizontal,
    Trash2,
    X,
  } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { ACCEPT, isRedrawn, sizeText } from '../lib/files'
  import { clock, i18n } from '../lib/i18n.svelte'
  import { composing } from '../lib/keys'
  import type { SentFile as Sent } from '../lib/protocol'
  import { settings } from '../lib/settings.svelte'
  import { shown } from '../lib/transcript'
  import Dialog from './Dialog.svelte'
  import Menu from './Menu.svelte'
  import OutgoingFile from './OutgoingFile.svelte'
  import SentFile from './SentFile.svelte'

  let { call }: { call: Call } = $props()

  let text = $state('')
  const allowed = $derived(call.self?.may.chat ?? true)
  const files = $derived(call.files)
  /** Whether this server takes files at all */
  const takes = $derived(call.features.files > 0)
  const maySend = $derived(allowed && (call.self?.may.files ?? true))
  let list: HTMLElement
  let box: HTMLTextAreaElement
  let picker = $state<HTMLInputElement>()
  /** Files are over the panel, and would be sent if they were let go */
  let over = $state(false)
  /** The picture in the large view */
  let large = $state<Sent | null>(null)
  const picture = $derived(large && files.got.get(large.id))
  /** Tried without a connection. The text stays until it can go out. */
  let held = $state(false)
  const unsent = $derived(held && call.status !== 'live')
  let originals = $state<Record<number, boolean>>({})

  // Follow new messages, unless someone scrolled up to read.
  let follow = true
  $effect(() => {
    void call.chat.length
    void call.chat.at(-1)?.translations
    void files.outgoing.length
    if (follow) list.scrollTop = list.scrollHeight
  })

  function send(event?: Event) {
    event?.preventDefault()
    if (!allowed) return
    if (files.drafts.length && maySend) {
      // These wait for the connection by themselves.
      files.post(text)
    } else {
      if (!text.trim()) return
      held = call.status !== 'live' || !call.send({ type: 'chat', text })
      if (held) return
    }
    text = ''
    follow = true
  }

  function keys(event: KeyboardEvent) {
    // Enter also confirms a word in Japanese or Chinese input, and must not send then.
    if (event.key === 'Enter' && !event.shiftKey && !composing(event)) send(event)
  }

  function choose(chosen: Iterable<File>) {
    files.choose(chosen)
    box.focus()
  }

  function paste(event: ClipboardEvent) {
    const data = event.clipboardData
    // Office programs add a picture of the text that somebody copied.
    if (!data?.files.length || data.types.includes('text/plain') || !takes || !maySend) return
    event.preventDefault()
    choose(data.files)
  }

  const carriesFiles = (event: DragEvent) => !!event.dataTransfer?.types.includes('Files')
  /** Next to the panel nothing happens. The browser would leave the meeting and open the file. */
  function astray(event: DragEvent) {
    if (!carriesFiles(event) || event.defaultPrevented) return
    event.preventDefault()
    event.dataTransfer!.dropEffect = 'none'
  }
  function drag(event: DragEvent) {
    if (!carriesFiles(event) || !takes || !maySend) return
    event.preventDefault()
    event.dataTransfer!.dropEffect = 'copy'
    over = true
  }
  function drop(event: DragEvent) {
    if (over) event.preventDefault()
    if (over && event.dataTransfer) choose(event.dataTransfer.files)
    over = false
  }

  /** The button that was pressed goes away, and what was written comes back. */
  function remove(key: number) {
    const written = files.remove(key)
    text ||= written
    box.focus()
  }

  /** Splits out links, so they can be clicked without ever treating text as HTML. */
  const parts = (value: string) =>
    value
      .split(/(https?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]])/g)
      .map((part, i) => ({ part, link: i % 2 === 1 }))
</script>

<svelte:window ondragover={astray} ondrop={astray} />

<div
  class="chat"
  role="presentation"
  onpaste={paste}
  ondragover={drag}
  ondragleave={(e) => {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) over = false
  }}
  ondrop={drop}
>
  <div
    class="messages"
    role="log"
    aria-label={i18n.m.chat}
    bind:this={list}
    onscroll={() => (follow = list.scrollHeight - list.scrollTop - list.clientHeight < 60)}
  >
    {#each call.chat as message, i (message.id)}
      {const mine = $derived(message.from === call.me)}
      {const view = $derived(shown(message, settings.lang ?? 'en'))}
      {const previous = $derived(call.chat[i - 1])}
      {const joined = $derived(
        previous?.from === message.from && message.at - previous.at < 120_000,
      )}
      <article class={{ mine, joined }}>
        {#if !joined}
          <p class="who">
            {mine ? i18n.m.you : message.name}<time>{clock(message.at)}</time>
          </p>
        {/if}
        <div class="line">
          <div class="said">
            {#if message.file}
              {const file = $derived(message.file)}
              <SentFile {call} {file} {mine} onopen={() => (large = file)} />
            {/if}
            {#if view.text}
              <p class="text" dir="auto">
                {#each parts(originals[message.id] && view.original ? view.original : view.text) as { part, link }}
                  {#if link}<a href={part} target="_blank" rel="noreferrer">
                      {part}
                    </a>{:else}{part}{/if}
                {/each}
              </p>
            {/if}
          </div>
          {#if message.id > 0 && (mine || call.isHost)}
            <Menu
              label={mine ? i18n.m.yourMessageActions : i18n.m.messageActions(message.name)}
              hint={false}
              below={mine ? 'end' : 'start'}
            >
              {#snippet trigger()}<EllipsisVertical size={17} />{/snippet}
              {#snippet children(close)}
                <button
                  class="delete"
                  role="menuitem"
                  onclick={() => {
                    close()
                    call.send({ type: 'deleteChat', id: message.id })
                  }}
                >
                  <Trash2 />{i18n.m.deleteMessage}
                </button>
              {/snippet}
            </Menu>
          {/if}
        </div>
        {#if view.original}
          <button class="other" onclick={() => (originals[message.id] = !originals[message.id])}>
            {originals[message.id] ? i18n.m.showTranslation : i18n.m.showOriginal}
          </button>
        {/if}
      </article>
    {:else}
      {#if !files.outgoing.length}
        <p class="empty">{call.features.text ? i18n.m.chatEmptyTranslated : i18n.m.chatEmpty}</p>
      {/if}
    {/each}
    {#each files.outgoing as item (item.key)}
      <OutgoingFile
        {item}
        max={call.features.files}
        onretry={() => {
          files.retry(item.key)
          box.focus()
        }}
        onremove={() => remove(item.key)}
      />
    {/each}
  </div>
  {#if unsent}<p class="error unsent" id="unsent" role="alert">{i18n.m.notSent}</p>{/if}
  {#if files.refused.length}
    <div class="refused" role="alert">
      {#each files.refused as { name, problem }, i (i)}
        {const words = $derived(i18n.m.files.problems[problem])}
        <p class="error">
          <bdi>{name}</bdi>: {typeof words === 'string'
            ? words
            : words(sizeText(call.features.files, i18n.lang))}
        </p>
      {/each}
    </div>
  {/if}
  {#if files.drafts.length}
    <div class="drafts">
      <ul aria-label={i18n.m.files.chosen}>
        {#each files.drafts as { key, source, url } (key)}
          <li>
            {#if url}<img src={url} alt="" />{:else}<FileIcon size={18} />{/if}
            <span class="name" dir="auto">{source.name}</span>
            <button
              class="icon-button"
              aria-label={i18n.m.files.remove(source.name)}
              onclick={() => remove(key)}
            >
              <X size={16} />
            </button>
          </li>
        {/each}
      </ul>
      {#if files.drafts.some((d) => isRedrawn(d.source))}<p>{i18n.m.files.smaller}</p>{/if}
    </div>
  {/if}
  <form onsubmit={send}>
    {#if takes}
      <input
        type="file"
        multiple
        hidden
        accept={ACCEPT}
        bind:this={picker}
        onchange={() => {
          choose(picker?.files ?? [])
          // So that the same file can be chosen again.
          if (picker) picker.value = ''
        }}
      />
      <button
        type="button"
        class="icon-button"
        aria-label={maySend ? i18n.m.files.attach : i18n.m.files.notAllowed}
        data-tip={maySend ? i18n.m.files.attach : i18n.m.files.notAllowed}
        aria-disabled={!maySend}
        onclick={() => maySend && picker?.click()}
      >
        <Paperclip size={20} />
      </button>
    {/if}
    <textarea
      class="input"
      rows="1"
      maxlength="4000"
      aria-label={i18n.m.writeMessage}
      placeholder={allowed ? i18n.m.writeMessage : i18n.m.notAllowed.chat}
      readonly={!allowed}
      aria-disabled={!allowed}
      aria-describedby={unsent ? 'unsent' : undefined}
      bind:this={box}
      bind:value={text}
      onkeydown={keys}></textarea>
    <button
      class="icon-button"
      aria-label={i18n.m.send}
      data-tip={i18n.m.send}
      disabled={!allowed || (!text.trim() && !(files.drafts.length && maySend))}
    >
      <SendHorizontal size={20} />
    </button>
  </form>
  {#if over}<p class="drop">{i18n.m.files.drop}</p>{/if}
</div>

<Dialog
  bind:open={() => !!large, (open) => (large = open ? large : null)}
  title={large?.name ?? ''}
  wide
>
  {#if large && typeof picture === 'object'}
    {const file = $derived(large)}
    <img
      class="large"
      src={picture?.url}
      alt={i18n.m.files.picture(file.name)}
      width={file.width}
      height={file.height}
    />
    <button class="button save" onclick={() => void files.save(file)}>
      <Download size={18} />{i18n.m.files.save}
    </button>
  {/if}
</Dialog>

<style>
  .chat {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .said {
    display: grid;
    gap: 0.25rem;
    justify-items: start;
    min-inline-size: 0;
  }
  .mine .said {
    justify-items: end;
  }
  .drop {
    position: absolute;
    inset: 0.5rem;
    display: grid;
    place-items: center;
    border: 2px dashed var(--accent-text);
    border-radius: var(--radius);
    background: color-mix(in oklab, light-dark(var(--paper-0), var(--coal-1)), transparent 10%);
    font-weight: 600;
    text-align: center;
    pointer-events: none;
  }
  .refused {
    display: grid;
    gap: 0.25rem;
    padding: 0.5rem 1rem;
    overflow-wrap: anywhere;
  }
  .drafts {
    padding: 0.625rem 0.75rem 0;
    border-block-start: 1px solid var(--border);
  }
  .drafts + form {
    border: 0;
  }
  .drafts ul {
    display: flex;
    flex-wrap: wrap;
    gap: 0.375rem;
    max-block-size: 9rem;
    overflow: auto;
  }
  .drafts li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    max-inline-size: 100%;
    padding-inline-start: 0.5rem;
    border-radius: var(--radius-s);
    background: var(--fill);
    font-size: 0.875rem;
  }
  .drafts li img {
    inline-size: 1.75rem;
    block-size: 1.75rem;
    border-radius: 0.375rem;
    object-fit: cover;
  }
  .drafts li :global(svg) {
    flex: none;
  }
  .drafts .name {
    max-inline-size: 12rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .drafts p {
    padding-block-start: 0.5rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .large {
    justify-self: center;
    inline-size: auto;
    block-size: auto;
    max-inline-size: 100%;
    max-block-size: calc(100dvb - 12rem);
    border-radius: var(--radius-s);
  }
  .save {
    justify-self: center;
  }
  .messages {
    display: flex;
    flex-direction: column;
    gap: 0.875rem;
    flex: 1;
    padding: 0.25rem 1rem 1rem;
    overflow: auto;
    overscroll-behavior: contain;
  }
  article {
    display: grid;
    justify-items: start;
    gap: 0.1875rem;
  }
  .joined {
    margin-block-start: -0.5rem;
  }
  .mine {
    justify-items: end;
  }
  .who {
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  time {
    margin-inline-start: 0.5rem;
    opacity: 0.8;
  }
  .text {
    min-inline-size: 0;
    padding: 0.5rem 0.8125rem;
    border-radius: 0.3rem 1rem 1rem;
    background: var(--fill);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .mine .text {
    border-radius: 1rem 0.3rem 1rem 1rem;
    background: var(--accent);
    color: var(--on-accent);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 0.125rem;
    max-inline-size: 100%;
  }
  .mine .line {
    flex-direction: row-reverse;
  }
  /* Quiet until someone comes near. Fingers cannot, so there it always shows. */
  @media (hover: hover) {
    .line > :global(.icon-button:not([aria-expanded='true'], :focus-visible)) {
      opacity: 0;
    }
    .line:hover > :global(.icon-button) {
      opacity: 1;
    }
  }
  .line button.delete,
  .line button.delete :global(svg) {
    color: var(--danger-text);
  }
  textarea[aria-disabled='true'] {
    border-style: dashed;
    cursor: default;
  }
  .other {
    padding: 0.125rem 0.25rem;
    border: 0;
    background: none;
    color: var(--text-soft);
    font-size: 0.8125rem;
    text-decoration: underline;
    text-underline-offset: 0.2em;
  }
  .empty {
    margin: auto;
    max-inline-size: 16rem;
    color: var(--text-soft);
    text-align: center;
  }
  .unsent {
    padding: 0.5rem 1rem;
  }
  form {
    display: flex;
    align-items: end;
    gap: 0.375rem;
    padding: 0.75rem;
    border-block-start: 1px solid var(--border);
  }
  textarea {
    field-sizing: content;
    max-block-size: 9rem;
    padding-block: 0.6875rem;
    resize: none;
  }
  form button {
    block-size: 2.875rem;
    color: var(--accent-text);
  }
  form button:disabled,
  form button[aria-disabled='true'] {
    color: var(--text-soft);
    opacity: 0.5;
  }
</style>
