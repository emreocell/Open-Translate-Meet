<script lang="ts">
  import { Check, ChevronDown, Search } from '@lucide/svelte'
  import { tick } from 'svelte'
  import { search, type Choice } from '../lib/choices'
  import { i18n } from '../lib/i18n.svelte'
  import { composing } from '../lib/keys'

  let {
    value = $bindable(),
    choices,
    id: ownId,
    label,
    searchable = false,
    quiet = false,
    placeholder = '',
    onchange,
  }: {
    value: string
    choices: Choice[]
    id?: string
    /** Only without a <label> */
    label?: string
    searchable?: boolean
    /** Looks like plain text until someone points at it */
    quiet?: boolean
    placeholder?: string
    onchange?: (value: string) => void
  } = $props()

  const uid = $props.id()
  const id = $derived(ownId ?? `${uid}-select`)
  let panel: HTMLElement
  let list = $state<HTMLElement>()
  let input = $state<HTMLInputElement>()
  let open = $state(false)
  let text = $state('')
  let active = $state(0)
  let typed = ''
  let typedAt = 0

  const chosen = $derived(choices.find((c) => c.value === value))
  const found = $derived(searchable ? search(choices, text) : choices)

  function move(to: number) {
    if (!found.length) return
    active = Math.max(0, Math.min(to, found.length - 1))
    void tick().then(() =>
      document.getElementById(`${uid}-${active}`)?.scrollIntoView({ block: 'nearest' }),
    )
  }

  function pick(choice: Choice | undefined) {
    if (!choice) return
    panel.hidePopover()
    if (choice.value === value) return
    value = choice.value
    onchange?.(choice.value)
  }

  function opening(event: ToggleEvent) {
    // The toggle event comes later. A key pressed in between would still find the list open.
    open = event.newState === 'open'
    if (!open) return
    text = ''
    active = Math.max(
      0,
      choices.findIndex((c) => c.value === value),
    )
  }

  async function show() {
    panel.showPopover()
    await tick()
    enter()
  }

  function enter() {
    if (panel.contains(document.activeElement)) return
    document.getElementById(`${uid}-${active}`)?.scrollIntoView({ block: 'center' })
    // On a phone the keyboard would cover half of the list.
    if (searchable && !matchMedia('(pointer: coarse)').matches) input?.focus()
    else list?.focus()
  }

  function toggled(event: ToggleEvent) {
    open = event.newState === 'open'
    if (open) enter()
  }

  /** Letters typed in a row jump to the choice that starts with them. */
  function jump(key: string) {
    const now = Date.now()
    typed = now - typedAt < 700 ? typed + key : key
    typedAt = now
    const match = search(choices, typed)[0]
    if (match) move(found.findIndex((c) => c.value === match.value))
  }

  function keys(event: KeyboardEvent) {
    if (composing(event)) return
    const inText = event.target === input
    const next = {
      ArrowDown: active + 1,
      ArrowUp: active - 1,
      PageDown: active + 8,
      PageUp: active - 8,
      ...(!inText && { Home: 0, End: found.length - 1 }),
    }[event.key]
    if (next !== undefined) move(next)
    else if (event.key === 'Enter' || (event.key === ' ' && !inText)) pick(found[active])
    else if (event.key === 'Tab') return panel.hidePopover()
    else if (!inText && event.key.length === 1 && !event.ctrlKey && !event.metaKey) jump(event.key)
    else return
    event.preventDefault()
    // Other shortcuts of the page must not hear these keys.
    event.stopPropagation()
  }

  function triggerKeys(event: KeyboardEvent) {
    if (open || !['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(event.key)) return
    // Faster than the click that would follow, so that no typed letter gets lost.
    event.preventDefault()
    void show()
  }
</script>

<button
  type="button"
  {id}
  class={quiet ? 'quiet' : 'input'}
  role="combobox"
  aria-label={label}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls="{uid}-list"
  popovertarget="{uid}-panel"
  style:anchor-name="--{uid}"
  data-value={value}
  onkeydown={triggerKeys}
>
  {#if chosen?.flag}<img src={chosen.flag} alt="" width="20" height="20" />{/if}
  <span class="value">{chosen?.label ?? placeholder}</span>
  <ChevronDown size={18} aria-hidden="true" />
</button>
<div
  bind:this={panel}
  id="{uid}-panel"
  class={['panel', { quiet }]}
  popover="auto"
  style:position-anchor="--{uid}"
  onbeforetoggle={opening}
  ontoggle={toggled}
>
  {#if searchable && open}
    <div class="search">
      <Search size={17} aria-hidden="true" />
      <input
        bind:this={input}
        bind:value={text}
        role="combobox"
        aria-label={i18n.m.search}
        aria-autocomplete="list"
        aria-expanded="true"
        aria-controls="{uid}-list"
        aria-activedescendant={found.length ? `${uid}-${active}` : undefined}
        placeholder={i18n.m.search}
        autocomplete="off"
        autocapitalize="none"
        spellcheck="false"
        oninput={() => move(0)}
        onkeydown={keys}
      />
    </div>
  {/if}
  <div
    bind:this={list}
    id="{uid}-list"
    class="list"
    role="listbox"
    aria-label={label ?? chosen?.label ?? i18n.m.search}
    aria-activedescendant={open && found.length ? `${uid}-${active}` : undefined}
    tabindex="-1"
    onkeydown={keys}
  >
    {#if open}
      {#each found as choice, i (choice.value)}
        {#if choice.group && choice.group !== found[i - 1]?.group}
          <div class="group" role="presentation">{choice.group}</div>
        {/if}
        <!-- The list has the focus and handles the keys. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="{uid}-{i}"
          class={['option', { active: i === active }]}
          role="option"
          tabindex="-1"
          aria-selected={choice.value === value}
          data-value={choice.value}
          onclick={() => pick(choice)}
          onpointermove={() => (active = i)}
        >
          {#if choice.flag}
            <img src={choice.flag} alt="" width="22" height="22" loading="lazy" />
          {/if}
          <span>{choice.label}</span>
          {#if choice.detail}<small>{choice.detail}</small>{/if}
          {#if choice.value === value}<Check size={17} aria-hidden="true" />{/if}
        </div>
      {/each}
    {/if}
  </div>
  {#if open && !found.length}<p>{i18n.m.nothingFound}</p>{/if}
</div>

<style>
  button {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    text-align: start;
  }
  .value {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  img {
    flex: none;
    align-self: center;
    border-radius: 50%;
  }
  button :global(svg) {
    flex: none;
    color: var(--text-soft);
  }
  button.quiet {
    gap: 0.5rem;
    min-block-size: 2.5rem;
    padding: 0 0.625rem 0 0.875rem;
    border: 0;
    border-radius: var(--round);
    background: none;
    color: var(--text-soft);
    font-weight: 540;
  }
  button.quiet:is(:hover, [aria-expanded='true']) {
    background: var(--fill);
    color: var(--text);
  }
  .panel {
    flex-direction: column;
    max-block-size: min(22rem, 100dvb - 6rem);
    padding: 0.375rem;
    border-radius: 1.25rem;
    overflow: hidden;
    /* Without anchor positioning it becomes a sheet at the bottom. */
    inset: auto 0.75rem 0.75rem;
    inline-size: auto;
  }
  .panel:popover-open {
    display: flex;
  }
  @supports (position-area: bottom) {
    .panel {
      inset: auto;
      margin-block: 0.375rem;
      position-area: block-end span-inline-end;
      position-try-fallbacks: flip-block;
      min-inline-size: anchor-size(inline);
      max-inline-size: min(26rem, 100%);
    }
    .panel.quiet {
      position-area: block-end span-inline-start;
      min-inline-size: 11rem;
    }
  }
  .search {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-block-end: 0.375rem;
    padding-inline: 0.75rem;
    border-radius: var(--radius-s);
    background: var(--fill);
    color: var(--text-soft);
  }
  .search:focus-within {
    outline: 2px solid var(--accent-text);
    outline-offset: -2px;
  }
  .search input {
    flex: 1;
    min-inline-size: 0;
    min-block-size: 2.5rem;
    border: 0;
    outline: 0;
    background: none;
    color: var(--text);
  }
  .search input::placeholder {
    color: var(--text-soft);
    opacity: 1;
  }
  .list {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
    overscroll-behavior: contain;
    outline: 0;
  }
  .group {
    padding: 0.625rem 0.75rem 0.25rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .option {
    display: flex;
    align-items: baseline;
    gap: 0.625rem;
    padding: 0.5rem 0.75rem;
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  .option span {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
  .option small {
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .option :global(svg) {
    align-self: center;
    flex: none;
    margin-inline-start: auto;
    color: var(--accent-text);
  }
  .option[aria-selected='true'] {
    font-weight: 600;
  }
  .active {
    background: var(--fill-hover);
  }
  p {
    padding: 0.75rem;
    color: var(--text-soft);
  }
  /* In a tight bar the flag says enough. */
  @media (width < 30rem) {
    .quiet img + .value {
      display: none;
    }
  }
  @media (pointer: coarse) {
    .option {
      padding-block: 0.6875rem;
    }
  }
</style>
