<script lang="ts">
  import {
    ChevronLeft,
    ChevronRight,
    EyeOff,
    Maximize,
    Maximize2,
    Minimize,
    Minimize2,
    Pin,
    Spotlight,
    Undo2,
    Video,
    VideoOff,
  } from '@lucide/svelte'
  import { untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { hands } from '../lib/hands'
  import { i18n } from '../lib/i18n.svelte'
  import {
    arrange,
    bringForward,
    cornerBox,
    mirrorBox,
    moveCorner,
    nearestCorner,
    NO_ZOOM,
    zoomAt,
    type Box,
    type Zoom,
  } from '../lib/layout'
  import type { Media } from '../lib/media.svelte'
  import { follow, NOBODY } from '../lib/mini'
  import type { PeerId, Spot } from '../lib/protocol'
  import { settings } from '../lib/settings.svelte'
  import {
    afterChange,
    choose,
    front,
    isDuo,
    keyOf,
    pictures,
    same,
    sharingOrder,
    type Picture,
  } from '../lib/stage'
  import FlipButton from './FlipButton.svelte'
  import PersonMenu from './PersonMenu.svelte'
  import Tile from './Tile.svelte'

  let {
    call,
    media,
    invite,
    invited = false,
    hidden = $bindable(false),
    full = $bindable(false),
  }: {
    call: Call
    media: Media
    invite: () => void
    /** The way in for others is already on screen */
    invited?: boolean
    /** Leaves out the own picture, only here */
    hidden?: boolean
    /** The large picture fills the window */
    full?: boolean
  } = $props()

  const uid = $props.id()
  const GAP = 10
  let width = $state(0)
  let height = $state(0)
  let wantedPage = $state(0)
  let section: HTMLElement
  const rtl = () => getComputedStyle(section).direction === 'rtl'

  // ---- Which picture is large ------------------------------------------------------------------

  let own = $state.raw<Spot | null>(null)
  let sharing = $state.raw<PeerId[]>([])
  let floor = $state.raw(NOBODY)
  /** The floor keeps time and changes all the time, but its owner does not */
  const speaker = $derived(floor.id)
  const now = $derived({
    pictures: pictures(call.people, call.me, hidden),
    me: call.me,
    own,
    spotlight: call.room?.spotlight ?? null,
    sharing,
    view: settings.view,
    floor: speaker,
  })
  let spotlightBefore = untrack(() => now.spotlight)
  $effect.pre(() => {
    const order = sharingOrder(sharing, call.people)
    if (order.join() !== sharing.join()) sharing = order
    own = afterChange(now, spotlightBefore)
    spotlightBefore = now.spotlight
  })

  const alone = $derived(call.people.length === 1)
  const inFront = $derived(front(now))
  const duo = $derived(isDuo(now))
  const large = $derived.by(() => {
    if (inFront) return now.pictures.find((p) => same(p, inFront))
    return duo ? now.pictures.find((p) => p.id !== call.me) : undefined
  })
  const isLarge = (picture: Spot) => same(picture, large ?? null)

  function act(picture: Picture) {
    if (!alone) own = choose(now, picture)
  }

  // ---- Where everything goes ---------------------------------------------------------------------

  const small = $derived(now.pictures.filter((p) => !isLarge(p)))
  const plan = $derived(
    arrange(!!large, duo || full ? 0 : small.length, wantedPage, width, height, GAP),
  )

  // Who has the floor matters when one person is large, or when not everybody is in sight.
  const listening = $derived(settings.view === 'speaker' || plan.pages > 1)
  $effect(() => {
    if (!listening) return
    const look = () => {
      const others = call.speaking.filter((id) => id !== call.me)
      floor = follow(floor, others, Date.now())
    }
    untrack(look)
    const timer = setInterval(look, 200)
    return () => clearInterval(timer)
  })
  /** Whoever speaks moves to the first page, in place of someone quiet. */
  let promoted = $state.raw<PeerId[]>([])
  $effect(() => {
    if (plan.pages < 2 || speaker === null || promoted[0] === speaker) return
    promoted = [speaker, ...promoted.filter((id) => id !== speaker)].slice(0, plan.perPage)
  })

  /** Width of a picture for its height. Upright ones get an upright corner */
  let shapes = $state<Record<string, number>>({})
  // On wide stages the captions have both corners at the bottom free.
  const captioned = $derived(settings.captions && call.features.speech && width < 1424)
  const corner = $derived.by(() => {
    const picture = duo ? small[0] : undefined
    if (!picture) return null
    const lift = captioned ? 104 : 0
    const box = cornerBox(settings.corner, shapes[keyOf(picture)] ?? 1.6, width, height, lift)
    return { picture, box }
  })
  const placed = $derived.by(() => {
    const places = new Map<string, Box>()
    if (large && plan.front) places.set(keyOf(large), plan.front)
    if (corner) {
      places.set(keyOf(corner.picture), corner.box)
    } else if (!full) {
      const first = promoted.flatMap((id) => small.find((p) => p.id === id && !p.screen) ?? [])
      const ordered = plan.pages > 1 ? bringForward(small, first, plan.perPage) : small
      const start = plan.page * plan.perPage
      plan.tiles.forEach((box, i) => {
        const picture = ordered[start + i]
        if (picture) places.set(keyOf(picture), box)
      })
      if (alone && !large && small.length === 1) {
        places.set(keyOf(small[0]!), mirrorBox(width, height))
      }
    }
    // Always in the same order: a video that moves in the page would stop for a moment.
    return now.pictures.flatMap((picture) => {
      const box = places.get(keyOf(picture))
      return box ? [{ picture, box, key: keyOf(picture) }] : []
    })
  })

  // Whoever is not on this page sends nothing to this browser. Tiles speak for those who are.
  const place = {}
  $effect(() => {
    for (const { id } of call.others) call.want(place, id, 'off')
  })

  // Tiles glide to a new place, but they do not lag behind while the window changes its size.
  let still = $state(true)
  $effect.pre(() => {
    void [width, height]
    still = true
    const timer = setTimeout(() => (still = false), 150)
    return () => clearTimeout(timer)
  })

  // ---- Full screen -------------------------------------------------------------------------------

  // The whole page goes full screen and the picture fills it, so captions, notices and menus stay.
  // An iPhone cannot do the first part. There the picture fills the window.
  let entered = false
  async function setFull(on: boolean) {
    full = on
    if (on && document.fullscreenEnabled && !document.fullscreenElement) {
      entered = true
      await document.documentElement.requestFullscreen().catch(() => (entered = false))
    } else if (!on && entered) {
      entered = false
      if (document.fullscreenElement) await document.exitFullscreen().catch(() => {})
    }
  }
  $effect(() => {
    if (full && (!large || alone)) void setFull(false)
  })
  $effect(() => () => void setFull(false))
  function fullscreenChanged() {
    if (document.fullscreenElement) return
    entered = false
    full = false
  }
  function escape(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !full) return
    // Escape closes what is on top first.
    if (!document.querySelector('dialog[open], [popover="auto"]:popover-open')) void setFull(false)
  }

  // ---- Fingers and the mouse ---------------------------------------------------------------------

  let drag = $state.raw<{ x: number; y: number } | null>(null)
  let zoom = $state.raw<Zoom>(NO_ZOOM)
  const largeKey = $derived(large ? keyOf(large) : '')
  $effect(() => {
    void largeKey
    zoom = NO_ZOOM
  })
  const zoomable = (picture: Picture) => picture.screen && isLarge(picture)
  const find = (key: string) => now.pictures.find((p) => keyOf(p) === key)

  /** A tap on the large picture waits, because a second one means full screen */
  let waiting = 0
  $effect(() => () => clearTimeout(waiting))
  function tap(key: string, twice: boolean) {
    const picture = find(key)
    if (!picture || alone) return
    const pending = waiting
    clearTimeout(waiting)
    waiting = 0
    if (twice) {
      if (!pending || !isLarge(picture)) return
      if (zoom.scale > 1) zoom = NO_ZOOM
      else void setFull(!full)
    } else if (isLarge(picture)) {
      waiting = window.setTimeout(() => {
        waiting = 0
        const byItself = inFront?.why === 'host' || inFront?.why === 'screen'
        if (!full && (duo || !byItself)) act(picture)
      }, 300)
    } else {
      act(picture)
    }
  }

  const gestures = hands({
    grabs(key) {
      if (corner && keyOf(corner.picture) === key) return 'move'
      const picture = find(key)
      return picture && zoomable(picture) ? 'look' : null
    },
    tap,
    swipe(step) {
      if (zoom.scale === 1) turn(step)
    },
    move: (x, y) => (drag = { x, y }),
    drop() {
      if (!corner || !drag) return
      const { box } = corner
      const x = box.x + box.width / 2 + (rtl() ? -drag.x : drag.x)
      settings.corner = nearestCorner(x, box.y + box.height / 2 + drag.y, width, height)
      drag = null
    },
    look(factor, x, y, dx, dy) {
      const box = plan.front
      if (!box) return
      const near = zoomAt(zoom, factor, x, y, box.width, box.height)
      const shifted = { ...near, x: near.x + dx, y: near.y + dy }
      zoom = zoomAt(shifted, 1, 0, 0, box.width, box.height)
    },
  })
  const turn = (step: number) =>
    (wantedPage = Math.min(Math.max(plan.page + step, 0), plan.pages - 1))

  let said = $state('')
  function moveByKey(event: KeyboardEvent) {
    const to = moveCorner(settings.corner, event.key, rtl())
    if (!to) return
    event.preventDefault()
    settings.corner = to
    said = `${i18n.m.smallPicture}: ${i18n.m.corners[to]}`
  }

  /** The button that changes the size of a picture, or null where nothing can change */
  function sizing(picture: Picture) {
    const { m } = i18n
    const { person, screen, id } = picture
    if (alone || full) return null
    if (isLarge(picture)) {
      if (inFront?.why === 'own') return { label: m.makeSmall, Icon: Minimize2 }
      if (inFront?.why === 'speaker') return { label: m.keepLarge(person.name), Icon: Pin }
      return null
    }
    const label = screen
      ? m.makeScreenLarge(person.name)
      : id === call.me
        ? m.makeMeLarge
        : m.makeLarge(person.name)
    return { label, Icon: Maximize2 }
  }
</script>

<svelte:window onkeydown={escape} />
<svelte:document onfullscreenchange={fullscreenChanged} />

{#snippet noted(picture: Picture)}
  {const chosen = $derived(isLarge(picture) && inFront?.why === 'own')}
  {const elsewhere = $derived(now.pictures.some((p) => same(p, now.spotlight)))}
  {#if same(picture, now.spotlight)}
    <span class={['note', { short: !isLarge(picture) }]} data-tip={i18n.m.frontForAll}>
      <Spotlight size={15} /><span>{i18n.m.frontForAll}</span>
    </span>
  {/if}
  {#if chosen && !full}
    {const host = $derived(elsewhere && !same(picture, now.spotlight))}
    <span class={['note own', { host }]}>
      <span>{i18n.m.largeForYou}</span>
      <button type="button" onclick={() => (own = null)}>
        <Undo2 size={15} />{host ? i18n.m.backToHost : i18n.m.undo}
      </button>
    </span>
  {/if}
{/snippet}

{#snippet tooled(picture: Picture)}
  {const size = $derived(sizing(picture))}
  {const inCorner = $derived(same(picture, corner?.picture ?? null))}
  {#if picture.id === call.me && !picture.screen && !alone}
    <button
      type="button"
      class="mouse"
      aria-label={i18n.m.hideMe}
      data-tip={i18n.m.hideMe}
      onclick={() => (hidden = true)}
    >
      <EyeOff />
    </button>
  {/if}
  {#if size}
    {const { label, Icon } = $derived(size)}
    <button
      type="button"
      class="mouse"
      aria-label={label}
      aria-describedby={inCorner ? `${uid}-arrows` : undefined}
      data-tip={label}
      onclick={() => act(picture)}
      onkeydown={(e) => inCorner && moveByKey(e)}
    >
      <Icon />
    </button>
  {/if}
  {#if isLarge(picture) && !alone}
    <button
      type="button"
      aria-label={full ? i18n.m.leaveFullscreen : i18n.m.fullscreen}
      data-tip={full ? i18n.m.leaveFullscreen : i18n.m.fullscreen}
      onclick={() => setFull(!full)}
    >
      {#if full}<Minimize />{:else}<Maximize />{/if}
    </button>
  {/if}
  {#if picture.id === call.me && !picture.screen}<FlipButton {media} class="" />{/if}
  <PersonMenu {call} person={picture.person} screen={picture.screen} />
{/snippet}

<section
  bind:this={section}
  class={['stage', { still, full }]}
  aria-label={i18n.m.participants}
  bind:clientWidth={width}
  bind:clientHeight={height}
  {@attach gestures}
>
  {#each placed as { picture, box, key } (key)}
    {const inCorner = $derived(corner?.picture === picture)}
    {const big = $derived(isLarge(picture))}
    {const beside = $derived(corner && big ? corner.box.width + 12 : 0)}
    <div
      class={[
        'cell',
        {
          focus: big && !duo,
          corner: inCorner,
          dragged: inCorner && drag,
          zoomable: zoomable(picture),
          tappable: !alone && !full && !(big && !duo && !sizing(picture)),
        },
      ]}
      data-picture={key}
      style:inset-inline-start="{box.x}px"
      style:inset-block-start="{box.y}px"
      style:inline-size="{box.width}px"
      style:block-size="{box.height}px"
      style:translate={inCorner && drag ? `${drag.x}px ${drag.y}px` : undefined}
      style:--start={beside && settings.corner === 'topStart' ? `${beside}px` : undefined}
      style:--end={beside && settings.corner === 'topEnd' ? `${beside}px` : undefined}
    >
      <Tile
        {call}
        {media}
        person={picture.person}
        screen={picture.screen}
        zoom={big ? zoom : undefined}
        onshape={(ratio) => (shapes[key] = ratio)}
      >
        {#snippet notes()}{@render noted(picture)}{/snippet}
        {#snippet tools()}{@render tooled(picture)}{/snippet}
      </Tile>
    </div>
  {/each}
  {#if alone && !invited}
    <div class="alone card">
      <p>{i18n.m.alone}</p>
      <button class="button primary small" onclick={invite}>{i18n.m.invite}</button>
    </div>
  {/if}
  {#if hidden && !alone}
    <button
      type="button"
      class={['back', { lifted: captioned && call.others.length === 1 }]}
      data-tip={i18n.m.showMe}
      onclick={() => (hidden = false)}
    >
      {#if media.cameraOn}<Video size={16} />{i18n.m.cameraIsOn}
      {:else}<VideoOff size={16} />{i18n.m.meHidden}{/if}
      <span class="sr-only">{i18n.m.showMe}</span>
    </button>
  {/if}
  {#if plan.pager && !full}
    {const [before, after] = $derived(plan.pager)}
    {const sides = $derived(before.x === 0)}
    <nav aria-label={i18n.m.pages}>
      <button
        class="icon-button"
        aria-label={i18n.m.previousPage}
        data-tip={i18n.m.previousPage}
        disabled={plan.page === 0}
        style:inset-inline-start="{before.x}px"
        style:inset-block-start="{before.y}px"
        onclick={() => turn(-1)}
      >
        <ChevronLeft />
      </button>
      <span
        style:inset-inline-start="{sides ? after.x : before.x + before.width}px"
        style:inset-block-start="{sides ? after.y + after.height : after.y}px"
        style:inline-size="{sides ? after.width : after.x - before.x - before.width}px"
        style:block-size="{sides ? 24 : after.height}px"
      >
        {plan.page + 1} / {plan.pages}
      </span>
      <button
        class="icon-button"
        aria-label={i18n.m.nextPage}
        data-tip={i18n.m.nextPage}
        disabled={plan.page === plan.pages - 1}
        style:inset-inline-start="{after.x}px"
        style:inset-block-start="{after.y}px"
        onclick={() => turn(1)}
      >
        <ChevronRight />
      </button>
    </nav>
  {/if}
  <p class="sr-only" role="status">{said}</p>
  <p hidden id="{uid}-arrows">{i18n.m.arrowsMove}</p>
</section>

<style>
  .stage {
    position: relative;
    display: grid;
    min-inline-size: 0;
    min-block-size: 0;
    overflow: hidden;
    touch-action: pinch-zoom;
  }
  .cell {
    position: absolute;
    -webkit-user-select: none;
    user-select: none;
  }
  .tappable {
    cursor: zoom-in;
  }
  .zoomable {
    touch-action: none;
  }
  /* At the top by default, because captions sit at the bottom. */
  .corner {
    z-index: 2;
    border-radius: var(--radius);
    background: var(--coal-1);
    box-shadow:
      0 0 0 1px oklch(1 0 0 / 0.14),
      0 8px 28px oklch(0 0 0 / 0.45);
  }
  .corner.dragged {
    cursor: grabbing;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    max-inline-size: 100%;
    min-block-size: 1.875rem;
    padding: 0.1875rem 0.6875rem;
    border-radius: var(--round);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 0.8125rem;
    font-weight: 560;
  }
  .note :global(svg) {
    flex: none;
  }
  /* On a small picture the sign alone has to do. */
  .short {
    min-block-size: 1.5rem;
    padding: 0.1875rem 0.375rem;
  }
  .short > span {
    position: absolute;
    clip-path: inset(50%);
  }
  .own {
    gap: 0.5rem;
    padding: 0 0 0 0.75rem;
    background: oklch(0.165 0.012 262 / 0.8);
    color: white;
  }
  .own button {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.375rem;
    min-block-size: 1.875rem;
    padding: 0.125rem 0.75rem;
    border: 0;
    border-radius: var(--round);
    background: oklch(1 0 0 / 0.16);
    font-weight: 600;
    white-space: nowrap;
  }
  /* The way back says it all where there is no room for both. */
  @container (width < 26rem) {
    .host > span {
      display: none;
    }
    .host {
      padding: 0;
    }
  }
  .own button:hover {
    background: oklch(1 0 0 / 0.26);
  }
  .alone {
    position: absolute;
    inset-block-start: 1rem;
    justify-self: center;
    display: flex;
    align-items: center;
    gap: 1rem;
    max-inline-size: calc(100% - 2rem);
    padding: 0.625rem 0.625rem 0.625rem 1.25rem;
    border-radius: var(--round);
  }
  .back {
    position: absolute;
    inset-block-end: 0.75rem;
    inset-inline-start: 0.75rem;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-block-size: 2.25rem;
    padding: 0.25rem 0.875rem;
    border: 1px solid oklch(1 0 0 / 0.16);
    border-radius: var(--round);
    background: oklch(0.165 0.012 262 / 0.85);
    font-size: 0.875rem;
    font-weight: 560;
  }
  .back:hover {
    background: oklch(0.32 0.02 262 / 0.95);
  }
  .lifted {
    inset-block-end: 7rem;
  }
  nav > * {
    position: absolute;
  }
  nav button {
    inline-size: 2.75rem;
    block-size: 2.75rem;
    background: var(--fill);
    color: var(--text);
  }
  nav button:disabled {
    opacity: 0.35;
  }
  nav span {
    display: grid;
    place-items: center;
    font-variant-numeric: tabular-nums;
    font-size: 0.875rem;
  }
  nav :global(svg:dir(rtl)) {
    scale: -1 1;
  }
  @media (hover: none) {
    /* A tap on the picture does the same. Screen readers still find the button. */
    .mouse {
      position: absolute !important;
      opacity: 0;
      pointer-events: none;
    }
    .own button::after {
      content: '';
      position: absolute;
      inset: -0.4375rem 0;
    }
    .back {
      min-block-size: 2.75rem;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .cell {
      animation: appear 200ms;
      transition:
        inset 280ms cubic-bezier(0.2, 0.8, 0.3, 1),
        inline-size 280ms cubic-bezier(0.2, 0.8, 0.3, 1),
        block-size 280ms cubic-bezier(0.2, 0.8, 0.3, 1),
        translate 280ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
    .still .cell,
    .cell.dragged {
      transition: none;
    }
  }
</style>
