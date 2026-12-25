<script lang="ts">
  import { tick } from 'svelte'
  import { place } from '../lib/tip'

  // One hint for the whole page, for every element with `data-tip`. The elements have their own
  // accessible names, so this is only for the eye.
  const DELAY = 450
  /** Moving on to the next button shows its hint at once */
  const WARM = 400

  let box: HTMLElement
  let text = $state('')
  let keys = $state<string>()
  let x = $state(0)
  let y = $state(0)
  let target: HTMLElement | null = null
  let timer = 0
  let closedAt = 0

  async function show(element: HTMLElement) {
    text = element.dataset.tip!
    keys = element.dataset.keys
    await tick()
    if (target !== element || !element.isConnected) return
    box.showPopover()
    const { offsetWidth: width, offsetHeight: height } = box
    const at = place(element.getBoundingClientRect(), { width, height }, innerWidth)
    x = at.x
    y = at.y
  }

  function hide() {
    clearTimeout(timer)
    target = null
    if (!box.matches(':popover-open')) return
    box.hidePopover()
    closedAt = Date.now()
  }

  function look(from: EventTarget | null) {
    const element = from instanceof Element ? from.closest<HTMLElement>('[data-tip]') : null
    if (element === target) return
    // The pointer may rest on the hint itself, so that magnifiers can read it.
    if (from instanceof Node && box.contains(from)) return
    hide()
    // An open menu already says what its button does.
    if (!element || element.getAttribute('aria-expanded') === 'true') return
    target = element
    timer = window.setTimeout(() => void show(element), Date.now() - closedAt < WARM ? 0 : DELAY)
  }
</script>

<svelte:document
  onpointerover={(e) => e.pointerType !== 'touch' && look(e.target)}
  onpointerleave={hide}
  onpointerdown={hide}
  onfocusin={(e) => (e.target as Element).matches(':focus-visible') && look(e.target)}
  onfocusout={hide}
  onkeydown={(e) => e.key === 'Escape' && hide()}
  onscrollcapture={hide}
/>

<div
  bind:this={box}
  class="tip"
  popover="manual"
  aria-hidden="true"
  style:left="{x}px"
  style:top="{y}px"
>
  {text}{#if keys}<kbd>{keys}</kbd>{/if}
</div>

<style>
  .tip {
    inset: auto;
    margin: 0;
    max-inline-size: min(18rem, 100vw - 1rem);
    padding: 0.375rem 0.6875rem;
    border: 1px solid oklch(1 0 0 / 0.14);
    border-radius: 0.625rem;
    background: oklch(0.2 0.014 262 / 0.88);
    color: white;
    font-size: 0.8125rem;
    font-weight: 540;
    line-height: 1.35;
    box-shadow: 0 6px 20px oklch(0 0 0 / 0.3);
    backdrop-filter: blur(14px);
  }
  kbd {
    margin-inline-start: 0.5rem;
    padding: 0.0625rem 0.375rem;
    border-radius: 0.3125rem;
    background: oklch(1 0 0 / 0.16);
    font: inherit;
    font-size: 0.75rem;
  }
  @media (prefers-reduced-motion: no-preference) {
    .tip:popover-open {
      animation: tip 130ms ease-out;
    }
  }
  @keyframes tip {
    from {
      opacity: 0;
      scale: 0.94;
    }
  }
</style>
