<script lang="ts" module>
  /** The items people can see. On a wide window the reactions in a menu are hidden, for one. */
  const itemsOf = (menu: HTMLElement) =>
    [...menu.querySelectorAll<HTMLElement>('[role^="menuitem"]')].filter((i) => i.checkVisibility())

  /** Arrow keys, Home and End move between the items of a menu. */
  export function menuKeys(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    const items = itemsOf(event.currentTarget)
    const at = items.indexOf(document.activeElement as HTMLElement)
    const next = {
      ArrowDown: at + 1,
      ArrowUp: at < 0 ? items.length - 1 : at - 1,
      Home: 0,
      End: items.length - 1,
    }[event.key]
    if (next === undefined || !items.length) return
    event.preventDefault()
    items[(next + items.length) % items.length]?.focus()
  }
</script>

<script lang="ts">
  import { tick, type Snippet } from 'svelte'

  let {
    label,
    trigger,
    children,
    class: className = 'icon-button',
    menu = true,
    pressed,
    below,
    beside,
    hint = true,
  }: {
    label: string
    trigger: Snippet
    /** Gets a function that closes the menu */
    children: Snippet<[() => void]>
    class?: string
    /** False for a panel of controls, which people move through with Tab */
    menu?: boolean
    pressed?: boolean
    /** Opens downwards first, from this edge of the button */
    below?: 'start' | 'end'
    /** The anchor name of something that has to stay visible. The panel opens next to it */
    beside?: string
    /** False where the button already shows its label */
    hint?: boolean
  } = $props()

  const id = $props.id()
  let panel: HTMLElement
  let open = $state(false)
  /** Opened with a key. Such a click counts no presses of the mouse. */
  let byKey = false
  const close = () => panel.hidePopover()
  const enter = () => itemsOf(panel)[0]?.focus()

  async function toggled(event: ToggleEvent) {
    open = event.newState === 'open'
    if (!open || !menu || !byKey) return
    // The items are only there once the open menu is drawn.
    await tick()
    if (open) enter()
  }

  /** The arrow opens a menu too, and goes into one that a click has opened. */
  function arrow(event: KeyboardEvent & { currentTarget: HTMLElement }) {
    if (!menu || event.key !== 'ArrowDown') return
    event.preventDefault()
    if (event.repeat) return
    // `open` follows a moment later, and a key can be faster.
    if (panel.matches(':popover-open')) enter()
    else event.currentTarget.click()
  }
</script>

<button
  type="button"
  class={className}
  aria-label={label}
  data-tip={hint ? label : undefined}
  aria-haspopup={menu ? 'menu' : 'dialog'}
  aria-expanded={open}
  aria-pressed={pressed}
  popovertarget="{id}-menu"
  onclick={(e) => (byKey = e.detail === 0)}
  onkeydown={arrow}
  style:anchor-name="--{id}"
>
  {@render trigger()}
</button>
<div
  bind:this={panel}
  id="{id}-menu"
  class={['menu', below, { beside }]}
  popover="auto"
  role={menu ? 'menu' : 'dialog'}
  aria-label={label}
  tabindex="-1"
  style:position-anchor={beside ?? `--${id}`}
  ontoggle={toggled}
  onkeydown={(e) => menu && menuKeys(e)}
>
  {#if open}{@render children(close)}{/if}
</div>

<style>
  .menu {
    min-inline-size: 13rem;
    max-inline-size: min(24rem, 100vw - 1.5rem);
    max-block-size: calc(100dvb - 7rem);
    padding: 0.375rem;
    border-radius: var(--radius-l);
    overflow: auto;
    /* Without anchor positioning the menu sits above the bar, in the middle. */
    inset: auto 0 6rem;
    margin-inline: auto;
  }
  @supports (position-area: top) {
    .menu {
      inset: auto;
      margin: 0.5rem;
      position-area: block-start;
      position-try-fallbacks:
        block-start span-inline-end,
        block-start span-inline-start,
        block-end,
        block-end span-inline-start,
        block-end span-inline-end;
    }
    /* Lined up with one edge of the button */
    .menu.start {
      position-area: block-end span-inline-end;
      position-try-fallbacks:
        flip-block,
        flip-inline,
        flip-block flip-inline;
    }
    .menu.end {
      position-area: block-end span-inline-start;
      position-try-fallbacks:
        flip-block,
        flip-inline,
        flip-block flip-inline;
    }
    .menu.beside {
      max-block-size: calc(100% - 1rem);
      position-area: center inline-end;
      position-try-fallbacks: block-end;
    }
    @media (width < 52rem) and (height >= 32rem) {
      .menu.beside {
        position-area: block-end;
        position-try-fallbacks: none;
      }
    }
  }
  .menu :global([role^='menuitem']) {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    inline-size: 100%;
    min-block-size: 2.5rem;
    padding: 0.375rem 0.75rem;
    border: 0;
    border-radius: 1.0625rem;
    background: none;
    text-align: start;
    font-size: 0.9375rem;
  }
  .menu :global([role^='menuitem']:is(:hover, :focus-visible)) {
    background: var(--fill-hover);
  }
  .menu :global([role^='menuitem'] svg) {
    inline-size: 1.125rem;
    block-size: 1.125rem;
    color: var(--text-soft);
  }
  .menu :global([role='menuitemcheckbox'])::after {
    --at: 0.625rem;
    --knob: var(--text-soft);
    content: '';
    flex: none;
    inline-size: 2.125rem;
    block-size: 1.25rem;
    margin-inline-start: auto;
    border: 1px solid var(--border-strong);
    border-radius: var(--round);
    background: radial-gradient(
        circle at var(--at) 50%,
        var(--knob) 0.375rem,
        transparent 0.4375rem
      )
      border-box;
  }
  .menu :global([role='menuitemcheckbox'][aria-checked='true'])::after {
    --at: calc(100% - 0.625rem);
    --knob: var(--on-accent);
    border-color: var(--accent-text);
    background-color: var(--accent);
  }
  .menu :global([role^='menuitem'] kbd) {
    margin-inline-start: auto;
    padding: 0.0625rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 0.375rem;
    color: var(--text-soft);
    font: inherit;
    font-size: 0.8125rem;
  }
  @media (pointer: coarse) {
    .menu :global([role^='menuitem']) {
      min-block-size: 2.75rem;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .menu:popover-open {
      animation: menu 200ms cubic-bezier(0.2, 0.9, 0.3, 1.1);
    }
  }
  @keyframes menu {
    from {
      opacity: 0;
      scale: 0.96;
      translate: 0 0.375rem;
    }
  }
</style>
