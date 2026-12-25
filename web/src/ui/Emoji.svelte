<script lang="ts">
  import { play, still } from '../lib/emoji'

  let { emoji, moving = false }: { emoji: string; moving?: boolean } = $props()

  const picture = $derived(still(emoji))
  let stage = $state<HTMLElement>()
  let ready = $state(false)

  $effect(() => {
    if (!moving || !stage) return
    const stop = play(emoji, stage, () => (ready = true))
    return () => {
      stop()
      ready = false
    }
  })
</script>

<span class={['emoji', { ready }]}>
  {#if picture}
    <img src={picture} alt={emoji} draggable="false" />
    <span class="stage" bind:this={stage} aria-hidden="true"></span>
  {:else}
    {emoji}
  {/if}
</span>

<style>
  .emoji {
    position: relative;
    display: inline-grid;
    place-items: center;
    inline-size: 1em;
    block-size: 1em;
    line-height: 1;
    user-select: none;
  }
  img,
  .stage {
    position: absolute;
    inset: 0;
    inline-size: 100%;
    block-size: 100%;
  }
  .ready img {
    opacity: 0;
  }
</style>
