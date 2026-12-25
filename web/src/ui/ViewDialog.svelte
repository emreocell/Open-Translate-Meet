<script lang="ts">
  import { i18n } from '../lib/i18n.svelte'
  import { CORNERS } from '../lib/layout'
  import { settings } from '../lib/settings.svelte'
  import { VIEWS } from '../lib/stage'
  import Dialog from './Dialog.svelte'

  let {
    open = $bindable(false),
    hidden = $bindable(false),
    two,
  }: {
    open: boolean
    /** The own picture is left out on this device */
    hidden: boolean
    /** Two people talk, so one of them sits in a corner */
    two: boolean
  } = $props()

  const id = $props.id()
</script>

<Dialog bind:open title={i18n.m.view}>
  <fieldset>
    <legend class="sr-only">{i18n.m.view}</legend>
    <div class="views">
      {#each VIEWS as view (view)}
        <label>
          <input
            class="sr-only"
            type="radio"
            name="{id}-view"
            value={view}
            bind:group={settings.view}
          />
          <span class={['sketch', view]} aria-hidden="true">
            {#each { length: view === 'speaker' ? 4 : view === 'grid' ? 9 : 4 }}<i></i>{/each}
          </span>
          <b>{i18n.m.views[view]}</b>
          <small>{i18n.m.viewHints[view]}</small>
        </label>
      {/each}
    </div>
    <p class="hint">{i18n.m.viewNote}</p>
  </fieldset>
  <label class="switch">
    <span>{i18n.m.showMe}<small>{i18n.m.showMeHint}</small></span>
    <input
      type="checkbox"
      role="switch"
      checked={!hidden}
      onchange={(e) => (hidden = !e.currentTarget.checked)}
    />
  </label>
  {#if two && settings.view !== 'grid'}
    <fieldset>
      <legend>{i18n.m.smallPicture}</legend>
      <div class="places">
        {#each CORNERS as corner (corner)}
          <label>
            <input
              class="sr-only"
              type="radio"
              name="{id}-corner"
              value={corner}
              bind:group={settings.corner}
            />
            <span class={['sketch', corner]} aria-hidden="true"><i></i></span>
            <small>{i18n.m.corners[corner]}</small>
          </label>
        {/each}
      </div>
    </fieldset>
  {/if}
</Dialog>

<style>
  legend {
    padding: 0;
    margin-block-end: 0.625rem;
    font-weight: 600;
  }
  .views {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.625rem;
  }
  .places {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.625rem;
  }
  .views label,
  .places label {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    justify-items: center;
    gap: 0.25rem;
    padding: 0.625rem 0.25rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    text-align: center;
    line-height: 1.3;
    cursor: pointer;
  }
  .views label:hover,
  .places label:hover {
    background: var(--fill);
  }
  .views label:has(:checked),
  .places label:has(:checked) {
    border-color: var(--accent-text);
    background: var(--fill);
    box-shadow: inset 0 0 0 1px var(--accent-text);
  }
  .views label:has(:focus-visible),
  .places label:has(:focus-visible) {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }
  b {
    font-size: 0.9375rem;
    font-weight: 600;
  }
  small,
  .hint {
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  .hint {
    margin-block-start: 0.625rem;
  }
  .switch small {
    display: block;
  }
  .sketch {
    display: grid;
    gap: 3px;
    inline-size: min(100% - 0.5rem, 5.5rem);
    aspect-ratio: 16 / 10;
    margin-block-end: 0.25rem;
    padding: 4px;
    border-radius: 0.5rem;
    background: var(--fill-hover);
  }
  .sketch i {
    border-radius: 3px;
    background: var(--text-soft);
    opacity: 0.6;
  }
  .auto {
    grid-template: 1fr 1fr / 1fr 1fr;
  }
  .grid {
    grid-template: repeat(3, 1fr) / repeat(3, 1fr);
  }
  .speaker {
    grid-template: repeat(3, 1fr) / 3fr 1fr;
  }
  .speaker i:first-child {
    grid-row: 1 / -1;
  }
  .speaker i:first-child,
  label:has(:checked) i {
    background: var(--accent-text);
    opacity: 1;
  }
  .places .sketch i {
    inline-size: 38%;
    block-size: 46%;
  }
  .topEnd i {
    justify-self: end;
  }
  .bottomStart i {
    align-self: end;
  }
  .bottomEnd i {
    place-self: end;
  }
</style>
