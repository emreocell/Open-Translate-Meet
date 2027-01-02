<script lang="ts">
  import { EllipsisVertical, SendHorizontal, Trash2 } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { clock, i18n } from '../lib/i18n.svelte'
  import { composing } from '../lib/keys'
  import { settings } from '../lib/settings.svelte'
  import { shown } from '../lib/transcript'
  import Menu from './Menu.svelte'

  let { call }: { call: Call } = $props()

  let text = $state('')
  const allowed = $derived(call.self?.may.chat ?? true)
  let list: HTMLElement
  /** Tried without a connection. The text stays until it can go out. */
  let held = $state(false)
  const unsent = $derived(held && call.status !== 'live')
  let originals = $state<Record<number, boolean>>({})

  // Follow new messages, unless someone scrolled up to read.
  let follow = true
  $effect(() => {
    void call.chat.length
    void call.chat.at(-1)?.translations
    if (follow) list.scrollTop = list.scrollHeight
  })

  function send(event?: Event) {
    event?.preventDefault()
    if (!text.trim() || !allowed) return
    held = call.status !== 'live' || !call.send({ type: 'chat', text })
    if (held) return
    text = ''
    follow = true
  }

  function keys(event: KeyboardEvent) {
    // Enter also confirms a word in Japanese or Chinese input, and must not send then.
    if (event.key === 'Enter' && !event.shiftKey && !composing(event)) send(event)
  }

  /** Splits out links, so they can be clicked without ever treating text as HTML. */
  const parts = (value: string) =>
    value
      .split(/(https?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]])/g)
      .map((part, i) => ({ part, link: i % 2 === 1 }))
</script>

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
    {const joined = $derived(previous?.from === message.from && message.at - previous.at < 120_000)}
    <article class={{ mine, joined }}>
      {#if !joined}
        <p class="who">
          {mine ? i18n.m.you : message.name}<time>{clock(message.at)}</time>
        </p>
      {/if}
      <div class="line">
        <p class="text" dir="auto">
          {#each parts(originals[message.id] && view.original ? view.original : view.text) as { part, link }}
            {#if link}<a href={part} target="_blank" rel="noreferrer">{part}</a>{:else}{part}{/if}
          {/each}
        </p>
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
    <p class="empty">{call.features.text ? i18n.m.chatEmptyTranslated : i18n.m.chatEmpty}</p>
  {/each}
</div>
{#if unsent}<p class="error unsent" id="unsent" role="alert">{i18n.m.notSent}</p>{/if}
<form onsubmit={send}>
  <textarea
    class="input"
    rows="1"
    maxlength="4000"
    aria-label={i18n.m.writeMessage}
    placeholder={allowed ? i18n.m.writeMessage : i18n.m.notAllowed.chat}
    readonly={!allowed}
    aria-disabled={!allowed}
    aria-describedby={unsent ? 'unsent' : undefined}
    bind:value={text}
    onkeydown={keys}></textarea>
  <button
    class="icon-button"
    aria-label={i18n.m.send}
    data-tip={i18n.m.send}
    disabled={!text.trim() || !allowed}
  >
    <SendHorizontal size={20} />
  </button>
</form>

<style>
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
  form button:disabled {
    color: var(--text-soft);
    opacity: 0.5;
  }
</style>
