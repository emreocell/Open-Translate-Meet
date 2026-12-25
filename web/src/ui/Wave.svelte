<script lang="ts">
  /** A small voice wave. It moves while someone speaks. */
  let { on = true, bars = 4 }: { on?: boolean; bars?: number } = $props()
</script>

<span class={['wave', { on }]} aria-hidden="true">
  {#each { length: bars } as _, i (i)}
    <i style:--i={i}></i>
  {/each}
</span>

<style>
  .wave {
    display: inline-flex;
    align-items: center;
    gap: 0.125em;
    block-size: 1em;
  }
  i {
    inline-size: 0.15em;
    block-size: 100%;
    border-radius: 1em;
    background: currentColor;
    scale: 1 0.25;
  }
  @media (prefers-reduced-motion: no-preference) {
    .on i {
      animation: talk calc(620ms + var(--i) * 90ms) calc(var(--i) * -170ms) ease-in-out infinite
        alternate;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .on i:nth-child(even) {
      scale: 1 0.8;
    }
  }
  @keyframes talk {
    to {
      scale: 1 1;
    }
  }
</style>
