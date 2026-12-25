<script lang="ts">
  import { i18n } from '../lib/i18n.svelte'
  import { look } from '../lib/look.svelte'
  import { settings } from '../lib/settings.svelte'
  import { THEMES, type Theme } from '../lib/themes'

  /** A meeting is always dark, so there the mode is not offered */
  let { modes = true }: { modes?: boolean } = $props()

  const id = $props.id()
  const names = Object.keys(THEMES) as Theme[]
</script>

<fieldset>
  <legend>{i18n.m.theme}</legend>
  <div class="themes">
    {#each names as name (name)}
      <label>
        <input
          type="radio"
          name="{id}-theme"
          value={name}
          checked={look.theme === name}
          onchange={() => (look.theme = name)}
        />
        <span
          class="swatch"
          style:background-image="radial-gradient(circle at 75% 30%, {THEMES[name][4]}, transparent
          60%), linear-gradient({THEMES[name][0]}, {THEMES[name][3]})"
        ></span>
        {i18n.m.themes[name]}
      </label>
    {/each}
  </div>
</fieldset>
{#if modes}
  <fieldset>
    <legend>{i18n.m.mode}</legend>
    <div class="modes">
      {#each [null, 'light', 'dark'] as const as mode (mode)}
        <label>
          <input
            class="sr-only"
            type="radio"
            name="{id}-mode"
            value={mode}
            bind:group={settings.scheme}
          />
          {i18n.m.modes[mode ?? 'system']}
        </label>
      {/each}
    </div>
  </fieldset>
{/if}

<style>
  fieldset + fieldset {
    margin-block-start: 1rem;
  }
  legend {
    padding: 0;
    margin-block-end: 0.5rem;
    font-weight: 600;
    font-size: 0.9375rem;
  }
  label {
    cursor: pointer;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.625rem;
  }
  .themes label {
    position: relative;
    display: grid;
    gap: 0.25rem;
    font-size: 0.8125rem;
    text-align: center;
  }
  .themes input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .swatch {
    block-size: 3rem;
    border-radius: var(--radius-s);
    outline: 2px solid transparent;
    outline-offset: 2px;
    forced-color-adjust: none;
  }
  .themes input:checked + .swatch {
    outline-color: var(--text);
  }
  .themes input:focus-visible + .swatch {
    outline: 3px solid var(--accent-text);
  }
  .modes {
    display: grid;
    grid-auto-columns: minmax(0, 1fr);
    grid-auto-flow: column;
    padding: 0.1875rem;
    border-radius: var(--round);
    background: var(--fill);
  }
  .modes label {
    position: relative;
    padding: 0.375rem 0.75rem;
    border: 1px solid transparent;
    border-radius: var(--round);
    color: var(--text-soft);
    font-size: 0.875rem;
    text-align: center;
  }
  .modes label:has(:checked) {
    border-color: var(--border-strong);
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }
  .modes label:has(:focus-visible) {
    outline: 2px solid var(--accent-text);
  }
</style>
