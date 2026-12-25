<script lang="ts">
  let {
    id,
    value = $bindable(),
    min,
    max,
    step,
    disabled = false,
  }: {
    id: string
    value: number
    min: number
    max: number
    step: number
    disabled?: boolean
  } = $props()
</script>

<span class="slider" style:--at="{((value - min) / (max - min)) * 100}%">
  <input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    aria-valuetext="{Math.round(value * 100)}%"
    bind:value
  />
  <output for={id} aria-hidden="true">{Math.round(value * 100)}%</output>
</span>

<style>
  .slider {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  output {
    min-inline-size: 2.75rem;
    color: var(--text-soft);
    font-size: 0.875rem;
    font-variant-numeric: tabular-nums;
    text-align: end;
  }
  input {
    --track: linear-gradient(to right, var(--accent-text) var(--at), var(--track-rest) var(--at));
    --track-rest: color-mix(in oklab, var(--text) 24%, transparent);
    flex: 1;
    min-inline-size: 0;
    block-size: 2rem;
    margin: 0;
    appearance: none;
    background: none;
    cursor: pointer;
  }
  input:dir(rtl) {
    --track: linear-gradient(to left, var(--accent-text) var(--at), var(--track-rest) var(--at));
  }
  input:focus-visible {
    border-radius: var(--round);
  }
  input::-webkit-slider-runnable-track {
    block-size: 0.375rem;
    border-radius: var(--round);
    background: var(--track);
  }
  input::-moz-range-track {
    block-size: 0.375rem;
    border-radius: var(--round);
    background: var(--track);
  }
  input::-webkit-slider-thumb {
    appearance: none;
    inline-size: 1.25rem;
    block-size: 1.25rem;
    margin-block-start: calc((0.375rem - 1.25rem) / 2);
    border: 0.25rem solid white;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 1px 5px oklch(0 0 0 / 0.4);
  }
  input::-moz-range-thumb {
    box-sizing: border-box;
    inline-size: 1.25rem;
    block-size: 1.25rem;
    border: 0.25rem solid white;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 1px 5px oklch(0 0 0 / 0.4);
  }
  input:disabled {
    cursor: default;
  }
  @media (prefers-reduced-motion: no-preference) {
    input::-webkit-slider-thumb {
      transition: scale var(--quick);
    }
    input:active::-webkit-slider-thumb {
      scale: 1.2;
    }
  }
</style>
