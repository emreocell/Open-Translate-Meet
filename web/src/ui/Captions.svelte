<script lang="ts">
  import { untrack } from 'svelte'
  import type { Call } from '../lib/call.svelte'
  import { direction } from '../lib/languages'
  import { settings } from '../lib/settings.svelte'
  import { ending, shown } from '../lib/transcript'
  import Avatar from './Avatar.svelte'

  /** Compact shows a single short line, for the mini window */
  let { call, compact = false }: { call: Call; compact?: boolean } = $props()

  const KEEP = 7000
  let now = $state(Date.now())
  // Lines from before joining are history, not captions.
  const seen = untrack(
    () =>
      new Map(call.lines.map((l) => [l.id, { text: shown(l, settings.lang ?? 'en').text, at: 0 }])),
  )

  // Server clocks can differ from this one, so age counts from when the words arrived here.
  function freshness(id: number, text: string) {
    const known = seen.get(id)
    if (known?.text === text) return known.at
    seen.set(id, { text, at: Date.now() })
    return Date.now()
  }

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(timer)
  })

  const visible = $derived(
    call.lines
      .slice(-6)
      // What was said before the server started over is history, too.
      .filter((line) => line.id > 0 && line.speaker !== call.me)
      .map((line) => ({ line, ...shown(line, settings.lang ?? 'en') }))
      .filter((c) => c.text)
      .filter((c) => now - freshness(c.line.id, c.text) < KEEP)
      .slice(compact ? -1 : -2),
  )
</script>

<div class={['captions', { compact }]} style:--size={settings.captionSize}>
  {#each visible as { line, text, original, lang } (line.id)}
    {const person = $derived(call.people.find((p) => p.id === line.speaker))}
    <div class="caption">
      <Avatar name={line.name} seed={line.speaker} ai={person?.role === 'agent'} size="2rem" />
      <div>
        <p class="who">
          {line.name}{#if original}<span dir="auto">
              {ending(original, compact ? 40 : 90)}
            </span>{/if}
        </p>
        <p class="text" lang={lang ?? undefined} dir={direction(lang ?? 'en')}>
          {ending(text, compact ? 100 : 240)}
        </p>
      </div>
    </div>
  {/each}
</div>

<style>
  .captions {
    display: grid;
    align-content: end;
    gap: 0.5rem;
    inline-size: min(54rem, 100%);
    margin-inline: auto;
  }
  .caption {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.75rem;
    justify-self: center;
    inline-size: fit-content;
    max-inline-size: 100%;
    padding: 0.625rem 1.125rem 0.75rem 0.75rem;
    border-radius: var(--radius);
    background: oklch(0.17 0.014 262 / 0.78);
    backdrop-filter: blur(16px);
  }
  .who {
    display: flex;
    gap: 0.625rem;
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .who span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    opacity: 0.8;
  }
  .caption > div {
    min-inline-size: 0;
  }
  .text {
    font-size: calc(clamp(1rem, 0.9rem + 0.5vw, 1.3125rem) * var(--size));
    font-weight: 500;
    line-height: 1.35;
  }
  /* Half a caption is worse than none, so the older one leaves when there is no room for both. */
  @container subtitles (height < 8.9rem) {
    .caption:not(:last-child) {
      display: none;
    }
  }
  @media (height < 40rem) {
    .caption:not(:last-child) {
      display: none;
    }
  }
  @media (width < 30rem) {
    .caption {
      padding: 0.4375rem 0.875rem 0.5625rem;
      grid-template-columns: 1fr;
    }
    .caption > :global(.avatar) {
      display: none;
    }
    .text {
      display: block;
      max-block-size: calc(3 * 1.35em);
      overflow: hidden;
    }
  }
  .compact .caption {
    padding: 0.375rem 0.75rem 0.5rem;
    grid-template-columns: 1fr;
  }
  .compact .caption > :global(.avatar) {
    display: none;
  }
  .compact .text {
    font-size: calc(0.9375rem * var(--size));
  }
  @media (prefers-reduced-motion: no-preference) {
    .caption {
      animation: rise 220ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
  }
</style>
