<script lang="ts">
  import {
    Captions as CaptionsIcon,
    CaptionsOff,
    Hand,
    LogOut,
    Mic,
    MicOff,
    MonitorX,
    Video,
    VideoOff,
  } from '@lucide/svelte'
  import { untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Media } from '../lib/media.svelte'
  import { follow, frame, NOBODY } from '../lib/mini'
  import { settings } from '../lib/settings.svelte'
  import Captions from './Captions.svelte'
  import LookCard from './LookCard.svelte'
  import Tile from './Tile.svelte'
  import Tips from './Tips.svelte'

  /** The meeting in a small window above all others, for the time its tab is in the background. */
  let { call, media, leave }: { call: Call; media: Media; leave: () => void } = $props()

  let floor = $state.raw(NOBODY)
  $effect(() => {
    const look = () => {
      const others = call.speaking.filter((id) => id !== call.me)
      floor = follow(floor, others, Date.now())
    }
    untrack(look)
    const timer = setInterval(look, 200)
    return () => clearInterval(timer)
  })

  const view = $derived(frame(call.people, call.me, floor.id))
  const hand = $derived(call.self?.hand ?? false)
  const guest = $derived(call.knocking[0])
  const reactions = $derived(call.reactions.filter((r) => r.id !== view.main?.person.id))
</script>

<Tips />
<div class="mini">
  <div class="picture">
    {#if view.main}
      <Tile {call} {media} person={view.main.person} screen={view.main.screen} mini />
    {/if}
    {#if view.corner}
      <div class="corner"><Tile {call} {media} person={view.corner} mini /></div>
    {/if}
    {#if settings.captions && call.features.speech}
      <div class="captions"><Captions {call} compact /></div>
    {/if}
    <div class="reactions" aria-hidden="true">
      {#each reactions as reaction (reaction.key)}<span>{reaction.emoji}</span>{/each}
    </div>
    <div class="look"><LookCard looks={call.looks} {media} mini /></div>
    {#if guest}
      <div class="guest" role="status">
        <span>{i18n.m.wantsToJoin(guest.name)}</span>
        <button
          class="button primary small"
          onclick={() => call.send({ type: 'admit', id: guest.id, ok: true })}
        >
          {i18n.m.admit}
        </button>
      </div>
    {/if}
  </div>
  <div class="bar" role="group" aria-label={i18n.m.controls}>
    <button
      class="round"
      aria-pressed={media.micOn}
      aria-disabled={call.self?.may.mic === false}
      aria-label={i18n.m.microphone}
      data-tip={call.self?.may.mic === false ? i18n.m.notAllowed.mic : i18n.m.microphone}
      onclick={() => media.setMic(!media.micOn)}
    >
      {#if media.micOn}<Mic />{:else}<MicOff />{/if}
    </button>
    <button
      class="round"
      aria-pressed={media.cameraOn}
      aria-disabled={call.self?.may.camera === false}
      aria-label={i18n.m.camera}
      data-tip={call.self?.may.camera === false ? i18n.m.notAllowed.camera : i18n.m.camera}
      onclick={() => media.setCamera(!media.cameraOn)}
    >
      {#if media.cameraOn}<Video />{:else}<VideoOff />{/if}
    </button>
    {#if media.screen}
      <button
        class="round plain"
        aria-pressed="true"
        aria-label={i18n.m.stopSharing}
        data-tip={i18n.m.stopSharing}
        onclick={() => media.stopScreen()}
      >
        <MonitorX />
      </button>
    {/if}
    {#if call.features.speech}
      <button
        class="round plain"
        aria-pressed={settings.captions}
        aria-label={i18n.m.captions}
        data-tip={i18n.m.captions}
        onclick={() => call.setCaptions((settings.captions = !settings.captions))}
      >
        {#if settings.captions}<CaptionsIcon />{:else}<CaptionsOff />{/if}
      </button>
    {/if}
    <button
      class="round plain"
      aria-pressed={hand}
      aria-label={i18n.m.raiseHand}
      data-tip={i18n.m.raiseHand}
      onclick={() => call.send({ type: 'hand', up: !hand })}
    >
      <Hand />
    </button>
    <button class="round leave" aria-label={i18n.m.leave} data-tip={i18n.m.leave} onclick={leave}>
      <LogOut />
    </button>
  </div>
</div>

<style>
  .mini {
    color-scheme: dark;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 0.5rem;
    block-size: 100dvb;
    padding: 0.5rem;
    background: var(--bg);
    color: var(--text);
    overflow: hidden;
  }
  .picture {
    position: relative;
    min-block-size: 0;
  }
  .corner {
    position: absolute;
    inset-block-start: 0.5rem;
    inset-inline-end: 0.5rem;
    inline-size: 30%;
    max-inline-size: 11rem;
    aspect-ratio: 16 / 10;
    border-radius: var(--radius);
    background: var(--coal-1);
    box-shadow: 0 4px 16px oklch(0 0 0 / 0.45);
  }
  .captions {
    position: absolute;
    inset-inline: 0.5rem;
    inset-block-end: 0.5rem;
    pointer-events: none;
  }
  .reactions {
    position: absolute;
    inset-inline-start: 0.625rem;
    inset-block-end: 0.5rem;
    display: grid;
    gap: 0.25rem;
    font-size: 1.75rem;
    line-height: 1;
    pointer-events: none;
  }
  .guest {
    position: absolute;
    inset-inline: 0.5rem;
    inset-block-start: 0.5rem;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.375rem 0.375rem 0.375rem 0.875rem;
    border-radius: var(--round);
    background: oklch(0.21 0.015 262 / 0.92);
    font-size: 0.875rem;
  }
  .guest span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .look {
    position: absolute;
    inset: 0.5rem 0.5rem auto;
    z-index: 6;
  }
  .bar {
    display: flex;
    justify-content: center;
    gap: 0.5rem;
  }
  .round {
    --size: clamp(2.25rem, 12vw, 2.75rem);
    inline-size: var(--size);
    block-size: var(--size);
  }
  .round :global(svg) {
    inline-size: 1.25rem;
    block-size: 1.25rem;
  }
  .leave {
    inline-size: calc(var(--size) * 1.35);
  }
</style>
