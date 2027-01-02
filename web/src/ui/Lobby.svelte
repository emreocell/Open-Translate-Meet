<script lang="ts">
  import {
    Languages,
    Mic,
    MicOff,
    Settings,
    SlidersHorizontal,
    Sparkles,
    Video,
    VideoOff,
  } from '@lucide/svelte'
  import { tick, untrack } from 'svelte'
  import { getRoom, type Preview, type ServerConfig } from '../lib/api'
  import type { Call } from '../lib/call.svelte'
  import { i18n } from '../lib/i18n.svelte'
  import type { Media } from '../lib/media.svelte'
  import { route } from '../lib/route.svelte'
  import { device, forgetRoom, hostKeyFor, rememberRoom, settings } from '../lib/settings.svelte'
  import Avatar from './Avatar.svelte'
  import Backdrop from './Backdrop.svelte'
  import Backgrounds, { canPaint } from './Backgrounds.svelte'
  import DeviceDialog from './DeviceDialog.svelte'
  import FlipButton from './FlipButton.svelte'
  import LanguageSelect from './LanguageSelect.svelte'
  import Menu from './Menu.svelte'
  import Password from './Password.svelte'
  import TopBar from './TopBar.svelte'
  import Wave from './Wave.svelte'

  let {
    room,
    call,
    media,
    config,
  }: { room: string; call: Call; media: Media; config: ServerConfig } = $props()

  let preview = $state.raw<Preview | null>(null)
  let problem = $state<string | null>(null)
  let password = $state('')
  let differs = $state(settings.spoken !== null)
  let showDevices = $state(false)
  let noName = $state(false)
  let noPassword = $state(false)
  const host = $derived(hostKeyFor(room))
  const waiting = $derived(call.status === 'waiting')
  const joining = $derived(call.status === 'joining')
  /** The server asked for a password, whatever this page knew before */
  let refused = $state(false)
  const needsPassword = $derived(refused || (!!preview?.needsPassword && !host))
  const passwordError = $derived(
    noPassword && !password
      ? refused
        ? i18n.m.passwordNow
        : i18n.m.needPassword
      : call.reason === 'password'
        ? i18n.m.wrongPassword
        : null,
  )

  // A host can set a password while somebody is still on this page.
  $effect(() => {
    if (call.reason !== 'password') return
    untrack(() => {
      noPassword = !password
      refused = true
    })
    void tick().then(() => document.getElementById('password')?.focus())
  })

  async function load() {
    problem = null
    try {
      preview = await getRoom(room)
      if (host) rememberRoom({ id: room, name: preview.name, hostKey: host, at: Date.now() })
    } catch (e) {
      problem = (e as Error).message
      if (problem === 'notFound') forgetRoom(room)
    }
  }

  $effect(() => {
    // Only once per visit: neither the switches nor the room's details may restart the camera.
    untrack(() => {
      void load()
      void media.start()
    })
    return () => {
      // The call takes over the camera. Anyone else leaving this page gives it back.
      if (call.status === 'idle' || call.status === 'over') media.stop()
    }
  })

  $effect(() => {
    if (!media.mic) return
    return media.meter()
  })

  const show = (track: MediaStreamTrack) => (video: HTMLVideoElement) => {
    video.srcObject = new MediaStream([track])
  }

  async function join(event: SubmitEvent) {
    event.preventDefault()
    settings.name = settings.name.trim()
    noName = !settings.name
    if (!noName && needsPassword && !password) {
      // It may be gone again by now.
      const now = await getRoom(room).catch(() => preview)
      if (call.status === 'joining' || call.status === 'waiting') return
      preview = now
      refused &&= !!now?.needsPassword
    }
    noPassword = needsPassword && !password
    if (noName || noPassword) {
      document.getElementById(noName ? 'name' : 'password')?.focus()
      return
    }
    call.join(room, {
      name: settings.name,
      lang: settings.lang!,
      spoken: (differs && settings.spoken) || undefined,
      interpret: settings.interpret,
      captions: settings.captions,
      hostKey: host,
      password: password || undefined,
      device,
    })
  }
</script>

<Backdrop>
  {#if !route.now.embedded}<TopBar {config} />{/if}

  {#if problem}
    <main class="problem">
      <h1>{problem === 'notFound' ? i18n.m.roomNotFound : i18n.m.serverOffline}</h1>
      <p>{problem === 'notFound' ? i18n.m.roomNotFoundHint : i18n.m.serverOfflineHint}</p>
      {#if problem === 'notFound'}
        <button class="button primary" onclick={() => route.go('/')}>{i18n.m.backHome}</button>
      {:else}
        <button class="button primary" onclick={load}>{i18n.m.tryAgain}</button>
      {/if}
    </main>
  {:else if preview}
    <main class="lobby">
      <div class="view">
        <div class="picture">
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
          {:else}
            <Avatar name={settings.name || '?'} seed={0} size="6rem" />
          {/if}
          <div class="controls">
            <button
              type="button"
              class="round"
              aria-pressed={media.micOn}
              aria-label={i18n.m.microphone}
              data-tip={i18n.m.microphone}
              onclick={() => media.setMic(!media.micOn)}
            >
              {#if media.micOn}<Mic />{:else}<MicOff />{/if}
            </button>
            <button
              type="button"
              class="round"
              aria-pressed={media.cameraOn}
              aria-label={i18n.m.camera}
              data-tip={i18n.m.camera}
              onclick={() => media.setCamera(!media.cameraOn)}
            >
              {#if media.cameraOn}<Video />{:else}<VideoOff />{/if}
            </button>
            <FlipButton {media} />
            {#if canPaint()}
              <Menu label={i18n.m.background} menu={false} class="round" beside="--picture">
                {#snippet trigger()}<Sparkles />{/snippet}
                {#snippet children()}
                  <div class="backgrounds"><Backgrounds {media} /></div>
                {/snippet}
              </Menu>
            {/if}
            <button
              type="button"
              class="round"
              aria-label={i18n.m.devices}
              data-tip={i18n.m.devices}
              onclick={() => (showDevices = true)}
            >
              <Settings />
            </button>
          </div>
          <div class={['level', { off: !media.micOn, asks: media.backgroundProblem }]}>
            <Wave on={media.level > 0.08} bars={5} />
            {#if media.flipFailed}
              <span class="error">{i18n.m.flipFailed[media.flipFailed]}</span>
            {:else if media.micProblem}
              <span class="error">{i18n.m.mediaProblems[media.micProblem]}</span>
            {:else if media.cameraProblem}
              <span class="error">{i18n.m.cameraProblems[media.cameraProblem]}</span>
            {:else if media.backgroundProblem}
              <span class="error">{i18n.m.backgroundProblems[media.backgroundProblem]}</span>
              <button type="button" class="button small" onclick={() => media.showRoom()}>
                {i18n.m.backgroundWithout}
              </button>
            {:else if media.preparing}
              {i18n.m.backgroundStarting}
            {:else if !media.micOn}
              {i18n.m.micIsOff}
            {:else}
              {media.level > 0.08 ? i18n.m.micHeard : i18n.m.saySomething}
            {/if}
          </div>
        </div>
      </div>

      <form class="card" onsubmit={join} novalidate>
        <div class="title">
          <h1>{preview.name || i18n.m.joinMeeting}</h1>
          {#if preview.locked && !host}<p>{i18n.m.lockedHint}</p>{/if}
        </div>
        <fieldset disabled={waiting || joining}>
          <div class="field">
            <label for="name">{i18n.m.yourName}</label>
            <input
              class="input"
              id="name"
              maxlength="60"
              autocomplete="off"
              aria-invalid={noName}
              aria-describedby={noName ? 'name-error' : undefined}
              bind:value={settings.name}
              oninput={() => (noName = false)}
            />
            {#if noName}<p class="error" id="name-error" role="alert">{i18n.m.needName}</p>{/if}
          </div>
          <div class="field main">
            <label for="lang"><Languages size={18} />{i18n.m.yourLanguage}</label>
            <LanguageSelect id="lang" languages={config.languages} bind:value={settings.lang!} />
            <p class="hint">
              {config.speech ? i18n.m.yourLanguageHint : i18n.m.noSpeech}
            </p>
          </div>
          {#if config.speech}
            <Menu
              label={i18n.m.interpreterOptions}
              menu={false}
              class="button small more"
              below="start"
              hint={false}
            >
              {#snippet trigger()}<SlidersHorizontal size={17} />{i18n.m
                  .interpreterOptions}{/snippet}
              {#snippet children()}
                <div class="options">
                  <label class="switch">
                    {i18n.m.hearInterpreter}
                    <input type="checkbox" role="switch" bind:checked={settings.interpret} />
                  </label>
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
                        }
                      }
                    />
                  </label>
                  {#if differs}
                    <div class="field">
                      <label for="spoken">{i18n.m.iSpeak}</label>
                      <LanguageSelect
                        id="spoken"
                        languages={config.languages}
                        bind:value={
                          () => settings.spoken ?? settings.lang!, (v) => (settings.spoken = v)
                        }
                      />
                    </div>
                  {/if}
                </div>
              {/snippet}
            </Menu>
          {/if}
          {#if needsPassword}
            <div class="field">
              <label for="password">{i18n.m.password}</label>
              <Password
                id="password"
                autocomplete="off"
                aria-invalid={!!passwordError}
                aria-describedby={passwordError ? 'password-error' : undefined}
                bind:value={password}
              />
              {#if passwordError}
                <p class="error" id="password-error" role="alert">{passwordError}</p>
              {/if}
            </div>
          {/if}
        </fieldset>
        {#if waiting}
          <div class="waiting" role="status">
            <Wave />
            <p>
              <strong>
                {call.attended ? i18n.m.waitingTitle : i18n.m.nobodyAtDoorTitle}
              </strong><br />{call.attended ? i18n.m.waitingHint : i18n.m.nobodyAtDoorHint}
            </p>
            <button type="button" class="button small" onclick={() => call.leave()}>
              {i18n.m.cancel}
            </button>
          </div>
        {:else}
          <button class="button primary go" disabled={joining}>
            {joining ? i18n.m.joining : preview.lobby && !host ? i18n.m.askToJoin : i18n.m.joinNow}
          </button>
        {/if}
        {#if call.reason === 'invalid'}
          <p class="error" role="alert">{i18n.m.somethingWrong}</p>
        {/if}
      </form>
    </main>
    <DeviceDialog bind:open={showDevices} {media} />
  {/if}
</Backdrop>

<style>
  .problem {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 1rem;
    flex: 1;
    padding: 2rem;
    text-align: center;
  }
  .problem p {
    color: var(--text-soft);
  }
  .lobby {
    display: grid;
    grid-template-columns: minmax(0, 1.45fr) minmax(0, 1fr);
    align-items: center;
    gap: clamp(1.5rem, 5vw, 4rem);
    flex: 1;
    inline-size: min(72rem, 100%);
    margin-inline: auto;
    padding: clamp(0.5rem, 2dvb, 1.5rem) clamp(0.75rem, 4vw, 2.5rem) clamp(0.625rem, 3dvb, 2rem);
  }
  .picture {
    anchor-name: --picture;
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 16 / 10;
    inline-size: 100%;
    max-block-size: calc(100dvb - 7rem);
    border-radius: var(--radius-l);
    background: var(--coal-1);
    overflow: hidden;
    color-scheme: dark;
    color: var(--text);
  }
  video {
    position: absolute;
    /* One pixel more on each side hides the seam that rounding leaves. */
    inset: -1px;
    inline-size: calc(100% + 2px);
    block-size: calc(100% + 2px);
    object-fit: cover;
  }
  .mirror {
    scale: -1 1;
  }
  .controls {
    position: absolute;
    inset-block-end: clamp(0.625rem, 2dvb, 1rem);
    display: flex;
    gap: 0.75rem;
  }
  .controls :global(.round) {
    inline-size: 3.25rem;
    block-size: 3.25rem;
  }
  .controls :global(.round:not([aria-pressed='false'])) {
    background: oklch(0.2 0.014 262 / 0.72);
    backdrop-filter: blur(14px);
  }
  .backgrounds {
    inline-size: 22rem;
    max-inline-size: 100%;
    padding: 0.625rem 0.75rem;
  }
  .level {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    position: absolute;
    inset-block-start: 0.75rem;
    inset-inline-start: 0.75rem;
    max-inline-size: calc(100% - 1.5rem);
    padding: 0.375rem 0.875rem;
    border-radius: 1.125rem;
    background: oklch(0.2 0.014 262 / 0.76);
    font-size: 0.875rem;
    line-height: 1.35;
    backdrop-filter: blur(14px);
  }
  .level :global(.wave) {
    color: var(--accent-text);
    font-size: 1.125rem;
  }
  .level.off :global(.wave) {
    color: inherit;
  }
  .level.asks {
    flex-wrap: wrap;
    padding-block: 0.625rem;
  }
  .level.asks :global(.wave) {
    display: none;
  }
  .level.asks .error {
    flex: 1 1 11rem;
  }
  form,
  fieldset {
    display: grid;
    gap: clamp(0.75rem, 2.2dvb, 1.25rem);
  }
  form {
    padding: clamp(1rem, min(3vw, 3.4dvb), 2rem);
    border-radius: var(--radius-l);
  }
  h1 {
    font-size: clamp(1.25rem, min(1.3rem + 1vw, 4.4dvb), 2.125rem);
    overflow-wrap: anywhere;
  }
  .title p {
    margin-block-start: 0.375rem;
    color: var(--text-soft);
  }
  .main label {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .main label :global(svg) {
    color: var(--accent-text);
  }
  form :global(.more) {
    justify-self: start;
  }
  .options {
    display: grid;
    gap: 0.75rem;
    inline-size: 19rem;
    max-inline-size: 100%;
    padding: 0.625rem 0.75rem;
  }
  .go {
    min-block-size: 3.25rem;
    font-size: 1.0625rem;
  }
  .waiting {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 1rem;
    padding: 1rem;
    border-radius: var(--radius);
    background: var(--fill);
  }
  .waiting p {
    flex: 1 1 10rem;
  }
  .waiting :global(.wave) {
    color: var(--accent-text);
    font-size: 1.375rem;
  }
  /* On a phone the camera takes the height that the form leaves, so that nothing scrolls. */
  @media (width < 52rem) and (height >= 32rem) {
    .lobby {
      display: flex;
      flex-direction: column;
      align-items: stretch;
      justify-content: center;
      gap: 0.75rem;
    }
    .view {
      flex: 1 1 0;
      min-block-size: 8.5rem;
      max-block-size: 30rem;
    }
    .picture {
      aspect-ratio: auto;
      block-size: 100%;
    }
  }
  @media (width < 52rem) and (32rem <= height < 38rem) {
    .lobby {
      gap: 0.5rem;
    }
    .view {
      min-block-size: 6.5rem;
    }
  }
  @media (height < 46rem) {
    .controls :global(.round) {
      inline-size: 2.75rem;
      block-size: 2.75rem;
    }
  }
  @media (height < 42rem) {
    .hint {
      display: none;
    }
  }
  /* A phone on its side, or a low window */
  @media (height < 36rem) and (width >= 36rem) {
    .lobby {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      gap: 1rem;
    }
    fieldset {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
    fieldset > :global(.more) {
      justify-self: start;
    }
  }
</style>
