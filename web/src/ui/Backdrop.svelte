<script lang="ts">
  import type { Snippet } from 'svelte'
  import { look } from '../lib/look.svelte'
  import { route } from '../lib/route.svelte'
  import Mesh from './Mesh.svelte'

  let { children }: { children: Snippet } = $props()
</script>

<!-- The grainy gradient behind every page outside a meeting. -->
<div class={['backdrop', { framed: !route.now.embedded }]}>
  <div class="paint"><Mesh theme={look.theme} /></div>
  {@render children()}
</div>

<style>
  .backdrop {
    --edge: 0px;
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    min-block-size: 100dvb;
    padding: var(--edge);
    --text: white;
    --text-soft: oklch(1 0 0 / 0.92);
    --fill: oklch(1 0 0 / 0.17);
    --fill-hover: oklch(1 0 0 / 0.28);
    --border: oklch(1 0 0 / 0.26);
    --border-strong: oklch(1 0 0 / 0.7);
    --accent-text: white;
    --danger-text: white;
    --primary: light-dark(var(--coal-0), white);
    --on-primary: light-dark(white, var(--coal-0));
    color: var(--text);
  }
  .framed {
    --edge: clamp(0.375rem, 1vw, 0.625rem);
  }
  .paint {
    position: absolute;
    inset: var(--edge);
    z-index: -1;
    overflow: hidden;
    background: var(--accent);
  }
  .framed .paint {
    border-radius: clamp(1.25rem, 3vw, 1.75rem);
  }
  .paint::after {
    content: '';
    position: absolute;
    inset: 0;
    background: url('../assets/grain.svg') 0 0 / 180px;
    mix-blend-mode: soft-light;
    opacity: 0.45;
  }
  @media (forced-colors: active) {
    .paint {
      display: none;
    }
  }
</style>
