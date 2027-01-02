<script lang="ts">
  import { untrack } from 'svelte'
  import { getConfig, getRoom, type ServerConfig } from './lib/api'
  import { badge, titled } from './lib/attention'
  import { attention } from './lib/attention.svelte'
  import { Call } from './lib/call.svelte'
  import { i18n } from './lib/i18n.svelte'
  import { pickLanguage } from './lib/languages'
  import { look } from './lib/look.svelte'
  import { Media } from './lib/media.svelte'
  import { recordings } from './lib/recordings.svelte'
  import { route, shareAt, tellHost } from './lib/route.svelte'
  import { claim, hold, keep, tabName, take, type Kept, type Panel } from './lib/seat'
  import { device, hostKeyFor, settings } from './lib/settings.svelte'
  import Home from './ui/Home.svelte'
  import Lobby from './ui/Lobby.svelte'
  import Over from './ui/Over.svelte'
  import Room from './ui/Room.svelte'
  import Tips from './ui/Tips.svelte'
  import Wave from './ui/Wave.svelte'

  let config = $state.raw<ServerConfig | null>(null)
  let offline = $state(false)
  let panel = $state<Panel | null>(null)
  let meeting = $state<Room>()
  /** What this page left for itself when it was loaded again in the middle of a meeting */
  const kept = take(route.now.room)
  let returning = $state(!!kept)

  async function load() {
    offline = false
    try {
      const loaded = await getConfig()
      const asked = route.now.lang ? [route.now.lang] : null
      if (asked || !settings.lang || !loaded.languages.includes(settings.lang)) {
        settings.lang = pickLanguage(asked ?? navigator.languages, loaded.languages)
      }
      if (route.now.name) settings.name = route.now.name
      look.suggest(loaded.theme)
      call.stun = loaded.stun
      config = loaded
      shareAt(loaded.address)
      if (kept && returning) void comeBack(kept)
    } catch {
      offline = true
    }
  }
  void load()
  void recordings.find()

  const media = new Media()
  const call = new Call(media)
  $effect(() => {
    const { theme } = look
    untrack(() => media.setTheme(theme))
  })
  const inCall = $derived(call.status === 'live' || call.status === 'reconnecting')
  const over = $derived(
    call.status === 'over' && call.reason !== 'password' && call.reason !== 'invalid',
  )

  /** While the server holds a seat for a page that went away, its door is open. */
  const HELD = 10_000

  async function comeBack(kept: Kept) {
    const { room, at, seat, mic, camera } = kept
    if (await claim(kept)) {
      const { name, lang, spoken = null, interpret, captions } = seat.hello
      Object.assign(settings, { name, lang, spoken, interpret, captions })
      media.micOn = mic
      media.cameraOn = camera
      panel = kept.panel
      const hostKey = hostKeyFor(room)
      // Later the door counts again, and the page before the meeting has what it asks for.
      const open = Date.now() - at < HELD || !!hostKey || (await isOpen(room))
      if (open && route.now.room === room) {
        void media.start()
        call.join(room, { ...seat.hello, hostKey, device }, seat)
        return
      }
    }
    returning = false
  }

  const isOpen = (room: string) =>
    getRoom(room).then(
      (r) => !r.needsPassword && !r.lobby && !r.locked,
      () => false,
    )

  $effect(() => {
    if (call.status !== 'idle' && call.status !== 'joining') returning = false
    if (call.status === 'live') hold()
  })

  function hide() {
    meeting?.settle()
    const { seat } = call
    const room = route.now.room
    // "Connection lost" is no goodbye, and a reload is what people try then.
    const stays = inCall || (over && call.reason === 'offline')
    if (stays && seat && room) {
      const { micOn: mic, cameraOn: camera } = media
      keep({ room, at: Date.now(), tab: tabName(), seat, mic, camera, panel })
    } else if (returning && kept) keep(kept)
    call.away()
  }

  function show(event: PageTransitionEvent) {
    if (!event.persisted) return
    take(null)
    call.revive()
  }

  // Moving to another page ends the call.
  $effect(() => {
    if (!route.now.room) returning = false
    if (!route.now.room && call.status !== 'idle') {
      if (call.status !== 'over') call.leave()
      media.stop()
      call.status = 'idle'
    }
  })

  $effect(() => {
    if (inCall) untrack(() => tellHost('joined', { room: route.now.room }))
    else if (over) {
      untrack(() => {
        media.stop()
        tellHost('left', { reason: call.reason })
      })
    }
  })

  const title = $derived(
    [inCall && call.room?.name, config?.brand ?? 'Open Translate Meet'].filter(Boolean).join(' · '),
  )

  $effect(() => badge(attention.waiting))

  function again() {
    call.status = 'idle'
    call.reason = null
  }
</script>

<svelte:window
  onpagehide={hide}
  onpageshow={show}
  onbeforeunload={(e) => recordings.busy && e.preventDefault()}
/>
<svelte:head><title>{titled(title, attention.waiting)}</title></svelte:head>
<Tips />

{#if offline}
  <main class="message">
    <h1>{i18n.m.serverOffline}</h1>
    <p>{i18n.m.serverOfflineHint}</p>
    <button class="button primary" onclick={load}>{i18n.m.tryAgain}</button>
  </main>
{:else if returning}
  <main class="message back">
    <Wave />
    <p role="status">{i18n.m.comingBack}</p>
  </main>
{:else if config}
  {#if !route.now.room}
    <Home {config} />
  {:else if inCall}
    <Room bind:this={meeting} {call} {media} {config} bind:panel />
  {:else if over}
    <Over {call} {again} />
  {:else}
    {#key route.now.room}
      <Lobby room={route.now.room} {call} {media} {config} />
    {/key}
  {/if}
{/if}

<style>
  .message {
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 1rem;
    min-block-size: 100dvb;
    padding: 2rem;
    text-align: center;
  }
  p {
    color: var(--text-soft);
  }
  /* Looks like the meeting, which is always dark. Most of the time it is there before this shows. */
  .back {
    color-scheme: dark;
    background: var(--bg);
    color: var(--accent-text);
    font-size: 1.125rem;
  }
  .back > :global(*) {
    animation: appear 400ms 300ms backwards;
  }
</style>
