<script lang="ts">
  import {
    Download,
    File,
    FileMusic,
    FileSpreadsheet,
    FileText,
    FileVideoCamera,
    ImageOff,
    Presentation,
  } from '@lucide/svelte'
  import type { Call } from '../lib/call.svelte'
  import { ending, isShown, sizeText } from '../lib/files'
  import { i18n } from '../lib/i18n.svelte'
  import type { SentFile } from '../lib/protocol'

  /** A file in a message: pictures as they are, and everything else as a card. */
  let {
    call,
    file,
    mine,
    onopen,
  }: { call: Call; file: SentFile; mine: boolean; onopen: () => void } = $props()

  const m = $derived(i18n.m.files)
  const got = $derived(call.files.got.get(file.id))
  const picture = $derived(typeof got === 'object' ? got : null)
  const end = $derived(ending(file.name))

  const ICONS: [RegExp, typeof File][] = [
    [/^(xlsx|ods|csv)$/, FileSpreadsheet],
    [/^(pptx|odp)$/, Presentation],
    [/^(mp3|m4a)$/, FileMusic],
    [/^(mp4|webm)$/, FileVideoCamera],
    [/./, FileText],
  ]
  const Icon = $derived(ICONS.find(([ends]) => ends.test(end))?.[1] ?? File)

  /** Known before the picture is here, so that nothing jumps when it comes. */
  const size = $derived.by(() => {
    const { width = 4, height = 3 } = file
    const scale = Math.min(1, 256 / width, 288 / height)
    return { width: Math.max(56, width * scale), height: Math.max(56, height * scale) }
  })

  /** Fetches the picture when somebody is about to see it. */
  function watch(element: HTMLElement) {
    const watcher = new IntersectionObserver(
      ([entry]) => {
        if (!entry?.isIntersecting) return
        watcher.disconnect()
        void call.files.show(file)
      },
      { rootMargin: '400px' },
    )
    watcher.observe(element)
    return () => watcher.disconnect()
  }
</script>

{#if isShown(file.mime)}
  <button
    class="picture"
    style:inline-size="{size.width}px"
    style:aspect-ratio="{size.width} / {size.height}"
    aria-label={picture ? m.open(file.name) : m.picture(file.name)}
    aria-busy={got === 'loading'}
    aria-describedby={got === 'gone' || got === 'failed' ? `trouble-${file.id}` : undefined}
    onclick={() => (picture ? onopen() : void call.files.show(file))}
    {@attach watch}
  >
    {#if picture}
      <img src={picture.url} alt="" width={file.width} height={file.height} draggable="false" />
    {:else if got === 'gone' || got === 'failed'}
      <ImageOff size={24} />
    {/if}
  </button>
{:else}
  <div class="card-file">
    <span class="kind"><Icon size={22} /></span>
    <div class="about">
      <p class="name" dir="auto">{file.name}</p>
      <p class="size">{end.toUpperCase()} · {sizeText(file.size, i18n.lang)}</p>
      {#if !mine}<p class="size">{m.expect}</p>{/if}
    </div>
    <button
      class="icon-button"
      aria-label={m.download(file.name)}
      data-tip={m.save}
      aria-busy={got === 'loading'}
      disabled={got === 'gone'}
      onclick={() => void call.files.save(file)}
    >
      <Download size={19} />
    </button>
  </div>
{/if}
{#if got === 'gone' || got === 'failed'}
  <p class="error" id="trouble-{file.id}" role="status">{m[got]}</p>
{/if}

<style>
  .picture {
    display: grid;
    place-items: center;
    max-inline-size: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: var(--fill);
    color: var(--text-soft);
    overflow: hidden;
  }
  .picture img {
    inline-size: 100%;
    block-size: 100%;
    object-fit: cover;
  }
  .card-file {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    max-inline-size: 100%;
    padding: 0.5rem 0.5rem 0.5rem 0.625rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .card-file:dir(rtl) {
    padding: 0.5rem 0.625rem 0.5rem 0.5rem;
  }
  .kind {
    display: grid;
    place-items: center;
    flex: none;
    inline-size: 2.5rem;
    block-size: 2.5rem;
    border-radius: var(--radius-s);
    background: var(--fill);
    color: var(--accent-text);
  }
  .about {
    min-inline-size: 0;
  }
  .name {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    font-weight: 560;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .size {
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .error {
    font-size: 0.8125rem;
  }
  @media (prefers-reduced-motion: no-preference) {
    .picture img {
      animation: appear 200ms;
    }
    [aria-busy='true'] {
      animation: wait 1.2s ease-in-out infinite alternate;
    }
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @keyframes wait {
    to {
      opacity: 0.55;
    }
  }
</style>
