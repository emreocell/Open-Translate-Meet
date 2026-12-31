<script lang="ts">
  import { Hand, MicOff, Wifi, WifiOff } from '@lucide/svelte'
  import type { Snippet } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { nativeName, sameLanguage, shortCode } from '../lib/languages'
  import { loses, NO_ZOOM, qualityFor, type Zoom } from '../lib/layout'
  import type { Media } from '../lib/media.svelte'
  import { page } from '../lib/page.svelte'
  import type { Person } from '../lib/protocol'
  import { settings } from '../lib/settings.svelte'
  import Avatar from './Avatar.svelte'
  import Emoji from './Emoji.svelte'
  import LookFlash from './LookFlash.svelte'
  import Wave from './Wave.svelte'

  let {
    call,
    media,
    person,
    screen = false,
    mini = false,
    zoom = NO_ZOOM,
    notes,
    tools,
    onshape,
  }: {
    call: Call
    media: Media
    person: Person
    screen?: boolean
    /** In the mini window, which stays in sight while the tab does not */
    mini?: boolean
    zoom?: Zoom
    /** Stands next to the name */
    notes?: Snippet | undefined
    /** Buttons in the corner. A mouse shows them, on touch screens they are always there */
    tools?: Snippet | undefined
    /** Told how wide the picture is for its height */
    onshape?: ((ratio: number) => void) | undefined
  } = $props()

  const mine = $derived(person.id === call.me)
  // People know themselves from the mirror. What the back camera of a phone sees is no mirror.
  const mirrored = $derived(mine && !screen && media.facing === 'user')
  // On its own, so that the video stays the same while everything else about the tile changes.
  const ownCamera = $derived(
    media.cameraOn && media.camera ? new MediaStream([media.camera]) : undefined,
  )
  const stream = $derived.by(() => {
    if (!mine) {
      const on = screen ? person.screen : person.camera
      return on ? call.stream(person.id, screen ? 'screen' : 'camera') : undefined
    }
    if (screen) return media.screen ?? undefined
    return ownCamera
  })
  const speaking = $derived(!screen && person.mic && call.speaking.includes(person.id))
  const interpreter = $derived(call.interpreters.get(person.id))
  const translated = $derived(
    call.features.speech &&
      !mine &&
      !screen &&
      settings.interpret &&
      !sameLanguage(person.spoken, settings.lang ?? 'en'),
  )
  const reaction = $derived(screen ? undefined : call.reactions.findLast((r) => r.id === person.id))

  /** Stands for this tile where several show the same person */
  const place = {}
  let height = $state(0)
  let width = $state(0)
  let ratio = $state(0)
  let playing = $state(false)

  // Nobody sees this tab in the background, so nobody has to send pictures to it.
  const quality = $derived(
    mini || !page.hidden ? qualityFor(height * devicePixelRatio) : ('off' as const),
  )
  $effect(() => {
    if (mine || screen) return
    const id = person.id
    call.want(place, id, quality)
    return () => call.want(place, id, 'off')
  })

  const show = (stream: MediaStream) => (video: HTMLVideoElement) => {
    video.srcObject = stream
    return () => (video.srcObject = null)
  }
</script>

<div
  class={['tile', { speaking, screen, mine, away: person.away }]}
  bind:clientHeight={height}
  bind:clientWidth={width}
  data-person={person.id}
>
  {#if stream}
    {#key stream}
      <video
        {@attach show(stream)}
        class={{
          mirror: mirrored,
          ready: playing || mine,
          whole: ratio && height && loses(ratio, width / height),
        }}
        style:transform={zoom.scale > 1
          ? `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.scale})`
          : undefined}
        autoplay
        muted
        playsinline
        onplaying={() => (playing = true)}
        onresize={(e) => {
          const { videoWidth, videoHeight } = e.currentTarget
          if (!videoHeight) return
          ratio = videoWidth / videoHeight
          onshape?.(ratio)
        }}
        onemptied={() => (playing = false)}
      ></video>
    {/key}
  {/if}
  {#if !stream || (!playing && !mine)}
    <div class="face">
      <Avatar
        name={person.name}
        seed={person.id}
        ai={person.role === 'agent'}
        size="clamp(2.5rem, 34cqmin, 7.5rem)"
      />
    </div>
  {/if}

  {#if reaction}
    {#key reaction.key}<span class="reaction">
        <Emoji emoji={reaction.emoji} moving={!mini} />
      </span>{/key}
  {/if}
  {#if mine}<LookFlash looks={call.looks} {screen} />{/if}

  <div class="top">
    <div class="names">
      <div class="label">
        {#if person.hand && !screen}
          <span class="hand" data-tip={i18n.m.handRaised}>
            <Hand size={15} /><span class="sr-only">{i18n.m.handRaised}</span>
          </span>
        {/if}
        {#if person.away}
          <WifiOff size={15} aria-label={i18n.m.reconnecting} />
        {:else}
          {#if person.weak && !screen}
            <span class="weak" data-tip={i18n.m.badConnection}>
              <Wifi size={15} /><span class="sr-only">{i18n.m.badConnection}</span>
            </span>
          {/if}
          {#if !person.mic && !screen && person.role !== 'agent'}
            <MicOff size={15} aria-label={i18n.m.muted} />
          {:else if speaking}
            <Wave />
          {/if}
        {/if}
        <span class="name">
          {screen ? i18n.m.screenOf(person.name) : mine ? i18n.m.you : person.name}
        </span>
        {#if person.role === 'agent'}<span class="badge">AI</span>{/if}
        {#if translated}
          <span
            class={[
              'badge langs',
              {
                live: interpreter?.state === 'live' && !interpreter.same,
                failed: ['failed', 'busy', 'unavailable'].includes(interpreter?.state ?? ''),
              },
            ]}
            data-tip={interpreter?.state === 'failed'
              ? i18n.m.interpreterFailed
              : interpreter?.state === 'busy'
                ? i18n.m.interpreterBusy
                : interpreter?.state === 'unavailable'
                  ? i18n.m.interpreterUnavailable
                  : i18n.m.interpretedFrom(nativeName(person.spoken))}
          >
            {shortCode(person.spoken)}<span aria-hidden="true">→</span>{shortCode(
              settings.lang ?? 'en',
            )}
          </span>
        {/if}
      </div>
      {@render notes?.()}
    </div>
    {#if tools}<div class="tools">{@render tools()}</div>{/if}
  </div>
</div>

<style>
  .tile {
    container-type: size;
    position: relative;
    inline-size: 100%;
    block-size: 100%;
    border-radius: var(--radius);
    background: oklch(1 0 0 / 0.07);
    overflow: hidden;
    isolation: isolate;
  }
  .tile::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 2;
    border: 3px solid transparent;
    border-radius: inherit;
    pointer-events: none;
  }
  .speaking::after {
    border-color: var(--glow);
  }
  video {
    position: absolute;
    inset: 0;
    inline-size: 100%;
    block-size: 100%;
    object-fit: cover;
    opacity: 0;
  }
  video.ready {
    opacity: 1;
  }
  .screen {
    background: var(--coal-0);
  }
  /* An upright phone in a wide tile: rather the whole person than a chin and a nose. */
  .screen video,
  video.whole {
    object-fit: contain;
  }
  .mirror {
    scale: -1 1;
  }
  .away {
    opacity: 0.5;
  }
  .face {
    display: grid;
    place-items: center;
    block-size: 100%;
  }
  /* At the top, because captions sit at the bottom. The small picture of two may cover one end. */
  .top {
    position: absolute;
    inset-block-start: 0.5rem;
    inset-inline: calc(0.5rem + var(--start, 0px)) calc(0.5rem + var(--end, 0px));
    z-index: 3;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.375rem;
  }
  .names {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
    min-inline-size: 0;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 0.4375rem;
    max-inline-size: 100%;
    min-block-size: 1.875rem;
    padding: 0.1875rem 0.6875rem;
    border-radius: var(--round);
    background: oklch(0.165 0.012 262 / 0.8);
    color: white;
    font-size: 0.875rem;
    font-weight: 500;
  }
  .label :global(svg) {
    flex: none;
  }
  .label :global(.wave) {
    color: var(--glow);
    font-size: 0.9375rem;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex: none;
    display: inline-flex;
    gap: 0.1875rem;
    margin-inline-end: -0.3125rem;
    padding: 0.0625rem 0.4375rem;
    border-radius: var(--round);
    background: oklch(1 0 0 / 0.16);
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .langs:dir(rtl) > span {
    scale: -1 1;
  }
  .live {
    background: var(--glow);
    color: var(--on-glow);
  }
  .failed {
    background: var(--danger);
  }
  .hand {
    flex: none;
    display: grid;
    place-items: center;
    inline-size: 1.5rem;
    block-size: 1.5rem;
    margin-inline-start: -0.375rem;
    border-radius: 50%;
    background: var(--glow);
    color: var(--on-glow);
  }
  .weak {
    display: grid;
    color: oklch(0.84 0.14 80);
  }
  .weak :global(path:is(:nth-of-type(2), :nth-of-type(3))) {
    opacity: 0.35;
  }
  .tools {
    flex: none;
    display: flex;
    gap: 0.25rem;
  }
  /* The menu for a person brings its own button, which looks like the others here. */
  .tools > :global(button) {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    inline-size: 2.25rem;
    block-size: 2.25rem;
    /* On touch screens a larger area around them counts, see below. */
    min-inline-size: 0;
    min-block-size: 0;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: oklch(0.165 0.012 262 / 0.8);
    color: white;
  }
  .tools > :global(button > svg) {
    inline-size: 1.125rem;
    block-size: 1.125rem;
  }
  @media (hover: hover) {
    .tools > :global(button:hover) {
      background: oklch(0.32 0.02 262 / 0.95);
    }
    /* No width either, so that names have all the room while nobody points here. */
    .tile:not(:hover) .tools:not(:has(:focus-visible, [aria-expanded='true'])) {
      inline-size: 0;
      opacity: 0;
      overflow: hidden;
    }
  }
  @media (hover: none) {
    .tools > :global(button) {
      background: oklch(0.165 0.012 262 / 0.6);
    }
    .tools > :global(button)::after {
      content: '';
      position: absolute;
      inset: -0.25rem;
    }
  }
  .reaction {
    position: absolute;
    inset-block-end: 22%;
    inset-inline-start: 50%;
    z-index: 4;
    font-size: clamp(2.5rem, 30cqmin, 6rem);
    filter: drop-shadow(0 4px 10px oklch(0 0 0 / 0.35));
    line-height: 1;
    translate: -50%;
    pointer-events: none;
  }
  /* On small tiles the name matters more. The wave and the frame still show who speaks. */
  @container (width < 8.5rem) {
    .mine .name {
      display: none;
    }
    .mine .label:not(:has(:global(svg), :global(.wave))) {
      display: none;
    }
  }
  /* On a phone the notes go below the name and the buttons. */
  @container (width < 26rem) {
    .top {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .names {
      display: contents;
    }
    .label {
      justify-self: start;
    }
    .tools {
      grid-area: 1 / 2;
    }
    .names > :global(:not(.label)) {
      grid-column: 1 / -1;
      justify-self: start;
    }
  }
  @container (width < 12rem) {
    .langs {
      display: none;
    }
    .label {
      font-size: 0.75rem;
      min-block-size: 1.5rem;
      padding: 0.125rem 0.5rem;
      gap: 0.25rem;
    }
    .hand {
      inline-size: 1.25rem;
      block-size: 1.25rem;
    }
    .tools > :global(button) {
      inline-size: 1.75rem;
      block-size: 1.75rem;
    }
    .tools > :global(button)::after {
      inset: -0.5rem;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .tile::after,
    video {
      transition:
        border-color var(--quick),
        opacity 180ms;
    }
    .reaction {
      animation: float 4s ease-in-out forwards;
    }
  }
  @keyframes float {
    0% {
      opacity: 0;
      translate: -50% 40%;
      scale: 0.3;
    }
    9% {
      opacity: 1;
      scale: 1.18;
      translate: -50% 0;
    }
    15% {
      scale: 1;
    }
    82% {
      opacity: 1;
      translate: -50% -12%;
    }
    100% {
      opacity: 0;
      scale: 0.8;
      translate: -50% -55%;
    }
  }
</style>
