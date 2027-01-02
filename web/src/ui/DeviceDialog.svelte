<script lang="ts">
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Media } from '../lib/media.svelte'
  import { canFloat, canFloatVideo } from '../lib/mini'
  import { settings } from '../lib/settings.svelte'
  import Backgrounds, { canPaint } from './Backgrounds.svelte'
  import Dialog from './Dialog.svelte'
  import Select from './Select.svelte'

  let {
    open = $bindable(false),
    media,
    call,
  }: {
    open: boolean
    media: Media
    /** Once in the meeting, for the details of the connection */
    call?: Call
  } = $props()

  const list = (kind: MediaDeviceKind) => media.devices.filter((d) => d.kind === kind && d.deviceId)
  const canPickSpeaker = 'setSinkId' in HTMLMediaElement.prototype

  const show = (track: MediaStreamTrack) => (video: HTMLVideoElement) => {
    video.srcObject = new MediaStream([track])
  }

  const health = $derived(call?.health)
  const megabits = (bits: number) =>
    i18n.m.megabits((bits / 1e6).toLocaleString(i18n.lang, { maximumFractionDigits: 1 }))

  $effect(() => {
    if (open && media.mic) return media.meter()
  })
</script>

{#snippet picker(
  id: string,
  label: string,
  kind: MediaDeviceKind,
  chosen: string | null,
  pick: (id: string) => void,
)}
  <div class="field">
    <label for={id}>{label}</label>
    <Select
      {id}
      value={list(kind).find((d) => d.deviceId === chosen)?.deviceId ??
        list(kind)[0]?.deviceId ??
        ''}
      choices={list(kind).map((device, i) => ({
        value: device.deviceId,
        label: device.label || `${label} ${i + 1}`,
      }))}
      placeholder={i18n.m.noDevice}
      onchange={pick}
    />
  </div>
{/snippet}

<Dialog bind:open title={i18n.m.devices}>
  {@render picker('mic-device', i18n.m.microphone, 'audioinput', settings.micId, (id) =>
    media.useMic(id),
  )}
  {#if media.mic}
    <div
      class="meter"
      role="meter"
      aria-label={i18n.m.micLevel}
      aria-valuemin="0"
      aria-valuemax="1"
      aria-valuenow={Math.round(media.level * 10) / 10}
    >
      <i style:scale="{media.level} 1"></i>
    </div>
  {/if}
  {#if media.canQuiet}
    <label class="switch">
      <span>{i18n.m.noise}<small>{i18n.m.noiseHint}</small></span>
      <input
        type="checkbox"
        role="switch"
        bind:checked={() => settings.noise, (on) => void media.setNoise(on)}
      />
    </label>
  {/if}
  {@render picker('camera-device', i18n.m.camera, 'videoinput', media.cameraId, (id) =>
    media.useCamera(id),
  )}
  {#if canPaint()}
    {#if media.camera && media.cameraOn}
      {#key media.camera}
        <video
          {@attach show(media.camera)}
          class={{ mirror: media.facing === 'user' }}
          autoplay
          muted
          playsinline
        ></video>
      {/key}
    {/if}
    <Backgrounds {media} />
  {/if}
  {#if canPickSpeaker}
    {@render picker(
      'speaker-device',
      i18n.m.speaker,
      'audiooutput',
      settings.speakerId,
      (id) => (settings.speakerId = id),
    )}
  {/if}
  <label class="switch">
    {i18n.m.sounds}
    <input type="checkbox" role="switch" bind:checked={settings.sounds} />
  </label>
  {#if canFloat || canFloatVideo}
    <label class="switch">
      <span>{i18n.m.miniAuto}<small>{i18n.m.miniHint}</small></span>
      <input type="checkbox" role="switch" bind:checked={settings.mini} />
    </label>
  {/if}
  {#if call}
    <section>
      <h3>
        {i18n.m.connection}
        {#if health}
          <span class={['state', { weak: call.weak }]}>
            {call.weak ? i18n.m.connectionWeak : i18n.m.connectionGood}
          </span>
        {/if}
      </h3>
      <label class="switch">
        <span>{i18n.m.saveData}<small>{i18n.m.saveDataHint}</small></span>
        <input
          type="checkbox"
          role="switch"
          bind:checked={() => call.saving, (on) => call.saveData(on)}
        />
      </label>
      {#if health}
        <dl>
          {#if health.rtt !== null}
            <div>
              <dt>{i18n.m.delay}</dt>
              <dd>{i18n.m.milliseconds(Math.round(health.rtt * 1000))}</dd>
            </div>
          {/if}
          <div>
            <dt>{i18n.m.lost}</dt>
            <dd>
              {health.loss.toLocaleString(i18n.lang, {
                style: 'percent',
                maximumFractionDigits: 1,
              })}
            </dd>
          </div>
          <div>
            <dt>{i18n.m.receiving}</dt>
            <dd>{megabits(health.down)}</dd>
          </div>
          <div>
            <dt>{i18n.m.sending}</dt>
            <dd>{megabits(health.up)}</dd>
          </div>
          <div class="wide">
            <dt>{i18n.m.route}</dt>
            <dd>{health.tcp ? i18n.m.routes.tcp : i18n.m.routes.udp}</dd>
          </div>
        </dl>
      {/if}
    </section>
  {/if}
</Dialog>

<style>
  .meter {
    block-size: 0.375rem;
    margin-block-start: -0.625rem;
    border-radius: var(--round);
    background: var(--fill);
    overflow: hidden;
  }
  i {
    display: block;
    block-size: 100%;
    background: var(--accent-text);
    transform-origin: 0 50%;
  }
  video {
    inline-size: 100%;
    aspect-ratio: 16 / 9;
    /* Together with the backgrounds below it fits on a screen. */
    max-block-size: 30dvb;
    border-radius: var(--radius);
    background: var(--coal-1);
    object-fit: cover;
  }
  .mirror {
    scale: -1 1;
  }
  .switch small {
    display: block;
    color: var(--text-soft);
    font-size: 0.875rem;
  }
  section {
    display: grid;
    gap: 0.75rem;
    padding-block-start: 1.25rem;
    border-block-start: 1px solid var(--border);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    font-size: 1.0625rem;
    letter-spacing: -0.01em;
  }
  .state {
    padding: 0.1875rem 0.625rem;
    border-radius: var(--round);
    background: var(--fill);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .weak {
    background: var(--danger);
    color: white;
  }
  dl {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.75rem 1rem;
    margin: 0;
    padding: 0.875rem 1rem;
    border-radius: var(--radius);
    background: var(--fill);
  }
  .wide {
    grid-column: 1 / -1;
  }
  dt {
    color: var(--text-soft);
    font-size: 0.8125rem;
  }
  dd {
    margin: 0;
    font-weight: 560;
    font-variant-numeric: tabular-nums;
  }
</style>
