<script lang="ts">
  import { untrack } from 'svelte'
  import { getConfig, type ServerConfig } from './lib/api'
  import { badge, titled } from './lib/attention'
  import { attention } from './lib/attention.svelte'
  import { Call } from './lib/call.svelte'
  import { i18n } from './lib/i18n.svelte'
  import { pickLanguage } from './lib/languages'
  import { look } from './lib/look.svelte'
  import { Media } from './lib/media.svelte'
  import { route, shareAt, tellHost } from './lib/route.svelte'
  import { settings } from './lib/settings.svelte'
  import Home from './ui/Home.svelte'
  import Lobby from './ui/Lobby.svelte'
  import Over from './ui/Over.svelte'
  import Room from './ui/Room.svelte'
  import Tips from './ui/Tips.svelte'

  let config = $state.raw<ServerConfig | null>(null)
  let offline = $state(false)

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
    } catch {
      offline = true
    }
  }
  void load()

  const media = new Media()
  const call = new Call(media)
  const inCall = $derived(call.status === 'live' || call.status === 'reconnecting')
  const over = $derived(
    call.status === 'over' && call.reason !== 'password' && call.reason !== 'invalid',
  )

  // Moving to another page ends the call.
  $effect(() => {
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

<svelte:window onpagehide={() => call.away()} onpageshow={(e) => e.persisted && call.revive()} />
<svelte:head><title>{titled(title, attention.waiting)}</title></svelte:head>
<Tips />

{#if offline}
  <main class="message">
    <h1>{i18n.m.serverOffline}</h1>
    <p>{i18n.m.serverOfflineHint}</p>
    <button class="button primary" onclick={load}>{i18n.m.tryAgain}</button>
  </main>
{:else if config}
  {#if !route.now.room}
    <Home {config} />
  {:else if inCall}
    <Room {call} {media} {config} />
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
</style>
