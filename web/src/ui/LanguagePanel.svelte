<script lang="ts">
  import type { ServerConfig } from '../lib/api'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'
  import LanguageSelect from './LanguageSelect.svelte'
  import Slider from './Slider.svelte'

  let { call, config }: { call: Call; config: ServerConfig } = $props()

  const id = $props.id()
  let differs = $state(settings.spoken !== null)

  const update = () =>
    call.setLanguage(settings.lang!, (differs && settings.spoken) || undefined, settings.interpret)
</script>

<div class="panel">
  <div class="field">
    <label for="{id}-lang">{i18n.m.yourLanguage}</label>
    <LanguageSelect
      id="{id}-lang"
      languages={config.languages}
      bind:value={settings.lang!}
      onchange={update}
    />
  </div>
  {#if call.features.speech}
    <label class="switch">
      {i18n.m.hearInterpreter}
      <input type="checkbox" role="switch" bind:checked={settings.interpret} onchange={update} />
    </label>
    <div class={['field', { dim: !settings.interpret }]}>
      <label for="{id}-original">{i18n.m.originalVolume}</label>
      <Slider
        id="{id}-original"
        min={0}
        max={1}
        step={0.05}
        disabled={!settings.interpret}
        bind:value={settings.original}
      />
    </div>
    <label class="switch">
      {i18n.m.speakAnother}
      <input
        type="checkbox"
        role="switch"
        bind:checked={
          () => differs,
          (on) => {
            differs = on
            settings.spoken = on ? settings.lang : null
            update()
          }
        }
      />
    </label>
    {#if differs}
      <div class="field">
        <label for="{id}-spoken">{i18n.m.iSpeak}</label>
        <LanguageSelect
          id="{id}-spoken"
          languages={config.languages}
          bind:value={() => settings.spoken ?? settings.lang!, (v) => (settings.spoken = v)}
          onchange={update}
        />
      </div>
    {/if}
  {:else}
    <p>{i18n.m.noSpeech}</p>
  {/if}
  <div class="field">
    <label for="{id}-size">{i18n.m.captionSize}</label>
    <Slider id="{id}-size" min={0.8} max={1.8} step={0.1} bind:value={settings.captionSize} />
  </div>
</div>

<style>
  .panel {
    display: grid;
    gap: 0.875rem;
    inline-size: 19rem;
    max-inline-size: 100%;
    padding: 0.75rem;
  }
  .dim {
    opacity: 0.5;
  }
</style>
