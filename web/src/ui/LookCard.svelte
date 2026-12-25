<script lang="ts">
  import { i18n } from '../lib/i18n.svelte'
  import { PATIENCE, type Looks } from '../lib/looks.svelte'
  import type { Media } from '../lib/media.svelte'

  /** Asks the person whether an AI may see one picture, and shows what that would be. */
  let { looks, media, mini = false }: { looks: Looks; media: Media; mini?: boolean } = $props()

  // One after the other: a pile of questions would be answered without reading.
  const question = $derived(looks.open[0])
  const stream = $derived.by(() => {
    if (!question) return undefined
    if (question.screen) return media.screen ?? undefined
    return media.cameraOn && media.camera ? new MediaStream([media.camera]) : undefined
  })
  const show = (stream: MediaStream) => (video: HTMLVideoElement) => {
    video.srcObject = stream
    return () => (video.srcObject = null)
  }
</script>

{#if question}
  {#key question.token}
    <div class={['look card', { mini }]} role="alertdialog" aria-labelledby="look-{question.token}">
      {#if stream}
        <!-- As others see it, so not like a mirror. -->
        <video
          {@attach show(stream)}
          autoplay
          muted
          playsinline
          aria-label={i18n.m.lookPreview}
          data-tip={i18n.m.lookPreview}
        ></video>
      {/if}
      <div class="words">
        <p id="look-{question.token}" role="alert">
          <span class="badge">AI</span>
          {i18n.m.lookAsks(question.by, question.screen)}
        </p>
        {#if !mini}<small>{i18n.m.lookHint}</small>{/if}
      </div>
      <div class="answers">
        <button
          class={['button quiet', { small: mini }]}
          onclick={() => looks.refuse(question.token)}
        >
          {i18n.m.lookNo}
        </button>
        {#if !mini}
          <button class="button" onclick={() => looks.allow(question.token, true)}>
            {i18n.m.lookAlways}
          </button>
        {/if}
        <button
          class={['button primary', { small: mini }]}
          onclick={() => looks.allow(question.token)}
        >
          {i18n.m.lookOnce}
        </button>
      </div>
      <i
        aria-hidden="true"
        style:animation-duration="{PATIENCE}s"
        style:animation-delay="{question.at - Date.now()}ms"
      ></i>
    </div>
  {/key}
{/if}

<style>
  .look {
    position: relative;
    z-index: 6;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.75rem 1rem;
    inline-size: min(31rem, 100%);
    padding: 0.875rem 0.875rem 1rem;
    border-radius: var(--radius-l);
    overflow: hidden;
    pointer-events: auto;
  }
  video {
    inline-size: 8.5rem;
    max-block-size: 8.5rem;
    border-radius: var(--radius-s);
    background: var(--coal-0);
    object-fit: contain;
  }
  .words {
    display: grid;
    gap: 0.25rem;
  }
  .words:first-child {
    grid-column: 1 / -1;
  }
  p {
    font-weight: 560;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .badge {
    margin-inline-end: 0.125rem;
    padding: 0.0625rem 0.4375rem;
    border-radius: var(--round);
    background: var(--glow);
    color: var(--on-glow);
    font-size: 0.75rem;
    font-weight: 600;
  }
  small {
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  .answers {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  /* The time that is left */
  i {
    position: absolute;
    inset: auto 0 0;
    block-size: 3px;
    background: var(--accent-text);
    transform-origin: 0 50%;
  }
  i:dir(rtl) {
    transform-origin: 100% 50%;
  }
  .mini {
    inline-size: 100%;
    gap: 0.375rem;
    padding: 0.5rem 0.625rem 0.625rem;
    border-radius: var(--radius);
    --pane: oklch(0.21 0.015 262 / 0.94);
    font-size: 0.875rem;
  }
  .mini video {
    inline-size: 4.5rem;
    max-block-size: 3.5rem;
    border-radius: 0.5rem;
  }
  /* Three buttons in a row do not fit on a phone. The last one gets a row of its own. */
  @media (width < 30rem) {
    .look:not(.mini) .answers {
      display: grid;
      grid-template-columns: auto 1fr;
    }
    .look:not(.mini) .answers :last-child {
      grid-column: 1 / -1;
    }
    .look:not(.mini) video {
      inline-size: 6.5rem;
    }
  }
  i {
    animation: shrink linear forwards;
  }
  @media (prefers-reduced-motion: no-preference) {
    .look {
      animation: rise 200ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
  }
  @keyframes shrink {
    to {
      transform: scaleX(0);
    }
  }
</style>
