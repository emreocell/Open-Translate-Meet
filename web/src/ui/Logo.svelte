<script lang="ts">
  let { size = 28 }: { size?: number } = $props()
</script>

<!-- Two half circles, two speakers, one voice between them. -->
<svg width={size} height={size} viewBox="4 3 24 26" aria-hidden="true">
  <path
    d="M15 7.5A8.500 8.500 0 0 0 6.500 16c0 3.400 2 6.400 4.900 7.700v4L15 24.500Z"
    fill="currentColor"
  />
  <path
    d="M17 24.500A8.500 8.500 0 0 0 25.500 16c0-3.400-2-6.400-4.900-7.700v-4L17 7.500Z"
    class="b"
  />
</svg>

<style>
  svg {
    flex: none;
  }
  .b {
    fill: var(--accent-text);
  }
</style>
