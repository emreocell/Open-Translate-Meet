<script lang="ts" module>
  import { prepare } from '../lib/background/gl'

  let works: boolean | undefined
  /** Asked once. Without a graphics card that can do it, backgrounds are not offered. */
  export function canPaint() {
    if (works === undefined) {
      const gl = prepare(document.createElement('canvas'))
      works = !!gl
      gl?.getExtension('WEBGL_lose_context')?.loseContext()
    }
    return works
  }
</script>

<script lang="ts">
  import { Ban, ImagePlus, Trash2, UserRound } from '@lucide/svelte'
  import { onMount, tick } from 'svelte'
  import { BACKGROUNDS, isScene, type Background, type Scene } from '../lib/background/choices'
  import { loadPicture, removePicture, savePicture } from '../lib/background/picture'
  import type { Thumb, ThumbOrder } from '../lib/background/thumbs.worker'
  import { i18n } from '../lib/i18n.svelte'
  import { look } from '../lib/look.svelte'
  import type { Media } from '../lib/media.svelte'
  import { settings } from '../lib/settings.svelte'

  let { media }: { media: Media } = $props()

  const id = $props.id()
  const scenes = BACKGROUNDS.filter(isScene)
  const canvases: Partial<Record<Scene, HTMLCanvasElement>> = {}
  let painted = $state<Partial<Record<Scene, true>>>({})
  /** The address of the own picture */
  let own = $state<string | null>(null)
  let problem = $state(false)
  let file: HTMLInputElement

  $effect(() => {
    const worker = new Worker(new URL('../lib/background/thumbs.worker.ts', import.meta.url), {
      type: 'module',
    })
    worker.onmessage = ({ data: { name, picture } }: MessageEvent<Thumb>) => {
      canvases[name]?.getContext('bitmaprenderer')?.transferFromImageBitmap(picture)
      painted[name] = true
    }
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches
    const order: ThumbOrder = { names: scenes, theme: look.theme, still, width: 256, height: 160 }
    worker.postMessage(order)
    return () => worker.terminate()
  })

  const keep = (name: Scene) => (canvas: HTMLCanvasElement) => {
    canvases[name] = canvas
  }

  function showOwn(picture: Blob | null) {
    if (own) URL.revokeObjectURL(own)
    own = picture && URL.createObjectURL(picture)
  }
  onMount(() => {
    void loadPicture().then(showOwn)
    return () => showOwn(null)
  })

  const choose = (choice: Background) => void media.setBackground(choice)

  async function add() {
    const picked = file.files?.[0]
    file.value = ''
    if (!picked) return
    problem = false
    try {
      showOwn(await savePicture(picked))
      choose('picture')
    } catch {
      problem = true
    }
  }

  async function remove() {
    // Something else first, so that the room never shows in between.
    if (settings.background === 'picture') choose('strong')
    await removePicture()
    showOwn(null)
    await tick()
    document.getElementById(`${id}-add`)?.focus()
  }
</script>

{#snippet option(name: Background)}
  <label>
    <input
      type="radio"
      name="{id}-background"
      value={name}
      checked={settings.background === name}
      onchange={() => choose(name)}
    />
    <span class={['tile', name, { ready: isScene(name) && painted[name] }]}>
      {#if name === 'none'}
        <Ban size={20} />
      {:else if isScene(name)}
        <canvas {@attach keep(name)}></canvas>
      {:else if name === 'picture'}
        <img src={own} alt="" />
      {:else}
        <UserRound fill="currentColor" strokeWidth={1} />
      {/if}
    </span>
    {i18n.m.backgrounds[name]}
  </label>
{/snippet}

<fieldset aria-describedby="{id}-hint">
  <legend>
    {i18n.m.background}
    {#if media.preparing}<small role="status">{i18n.m.backgroundStarting}</small>{/if}
  </legend>
  <div class="grid">
    {#each BACKGROUNDS as name (name)}
      {#if name !== 'picture' || own}
        {@render option(name)}
      {:else}
        <button id="{id}-add" type="button" class="add" onclick={() => file.click()}>
          <span class="tile"><ImagePlus size={20} /></span>
          {i18n.m.backgrounds.picture}
        </button>
      {/if}
    {/each}
  </div>
  <input bind:this={file} type="file" accept="image/*" hidden onchange={add} />
  {#if problem}<p class="error" role="alert">{i18n.m.pictureProblem}</p>{/if}
  {#if own}
    <div class="own">
      <button type="button" class="button small" onclick={() => file.click()}>
        <ImagePlus size={17} />{i18n.m.pictureChange}
      </button>
      <button type="button" class="button small" onclick={remove}>
        <Trash2 size={17} />{i18n.m.pictureRemove}
      </button>
    </div>
  {/if}
  <p class="hint" id="{id}-hint">
    {settings.background === 'picture' ? i18n.m.pictureHint : i18n.m.backgroundHint}
  </p>
</fieldset>

<style>
  fieldset {
    container-type: inline-size;
    min-inline-size: 0;
  }
  legend {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.75rem;
    inline-size: 100%;
    margin-block-end: 0.625rem;
    padding: 0;
    font-size: 0.9375rem;
    font-weight: 600;
  }
  legend small {
    color: var(--text-soft);
    font-size: 0.8125rem;
    font-weight: 400;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.75rem 0.625rem;
  }
  /* Names need the room in the dialog of a small phone. */
  @container (width < 18rem) {
    .grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  label,
  .add {
    position: relative;
    display: grid;
    align-content: start;
    gap: 0.3125rem;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-soft);
    font-size: 0.75rem;
    line-height: 1.25;
    text-align: center;
    overflow-wrap: anywhere;
    hyphens: auto;
    cursor: pointer;
  }
  label:has(:checked) {
    color: var(--text);
    font-weight: 600;
  }
  label input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .tile {
    display: grid;
    place-items: center;
    inline-size: 100%;
    aspect-ratio: 16 / 10;
    min-block-size: 2.75rem;
    border-radius: var(--radius-s);
    background: var(--fill);
    color: var(--text);
    outline: 2px solid transparent;
    outline-offset: 2px;
    overflow: hidden;
    forced-color-adjust: none;
  }
  .tile > :global(*) {
    grid-area: 1 / 1;
  }
  canvas,
  img {
    inline-size: 100%;
    block-size: 100%;
    object-fit: cover;
  }
  canvas {
    opacity: 0;
  }
  .ready canvas {
    opacity: 1;
  }
  .add .tile {
    border: 1px dashed var(--border-strong);
    background: none;
  }
  label:hover .tile,
  .add:hover .tile {
    background-color: var(--fill-hover);
  }
  /* A room with a window, more or less out of focus */
  .soft,
  .strong {
    align-items: end;
    color: oklch(0.97 0.01 80);
  }
  .soft::before,
  .strong::before {
    content: '';
    grid-area: 1 / 1;
    inline-size: 130%;
    block-size: 130%;
    background:
      linear-gradient(oklch(0.93 0.05 95) 0 0) 22% 22% / 9% 26% no-repeat,
      linear-gradient(oklch(0.93 0.05 95) 0 0) 34% 22% / 9% 26% no-repeat,
      linear-gradient(oklch(0.72 0.13 60) 0 0) 78% 30% / 15% 20% no-repeat,
      linear-gradient(oklch(0.52 0.07 50) 0 0) 50% 100% / 100% 26% no-repeat,
      oklch(0.66 0.05 230);
    filter: blur(1.5px);
  }
  .strong::before {
    filter: blur(6px);
  }
  .soft :global(svg),
  .strong :global(svg) {
    position: relative;
    inline-size: 42%;
    block-size: auto;
    margin-block-end: -5%;
    filter: drop-shadow(0 0 3px oklch(0.2 0.02 260 / 0.4));
  }
  input:checked + .tile {
    outline-color: var(--accent-text);
  }
  input:focus-visible + .tile,
  .add:focus-visible .tile {
    outline: 3px solid var(--text);
  }
  .add:focus-visible {
    outline: none;
  }
  .own {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-block-start: 0.875rem;
  }
  .hint,
  .error {
    margin-block-start: 0.75rem;
    font-size: 0.8125rem;
  }
  .hint {
    color: var(--text-soft);
  }
  @media (prefers-reduced-motion: no-preference) {
    canvas {
      transition: opacity 250ms ease-out;
    }
    .tile {
      transition: outline-color 150ms ease-out;
    }
  }
</style>
