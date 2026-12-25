<script lang="ts">
  import { encode } from 'uqr'

  let { text, label }: { text: string; label: string } = $props()

  const code = $derived(encode(text, { ecc: 'M', border: 0 }))
  const path = $derived(
    code.data
      .flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : '')))
      .join(''),
  )
</script>

<!-- Always dark on white, because many cameras do not read it the other way round. -->
<svg viewBox="-3 -3 {code.size + 6} {code.size + 6}" role="img" aria-label={label}>
  <path d={path} />
</svg>

<style>
  svg {
    inline-size: 100%;
    max-inline-size: 12rem;
    aspect-ratio: 1;
    border-radius: var(--radius);
    background: white;
    fill: #10131b;
    shape-rendering: crispEdges;
  }
</style>
