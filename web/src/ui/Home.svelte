<script lang="ts">
  import { ArrowRight, CalendarDays, History, SlidersHorizontal, Video, X } from '@lucide/svelte'
  import { createRoom, roomIdFrom, type ApiError, type ServerConfig } from '../lib/api'
  import { i18n } from '../lib/i18n.svelte'
  import { route } from '../lib/route.svelte'
  import { forgetRoom, ownRooms, rememberRoom } from '../lib/settings.svelte'
  import Backdrop from './Backdrop.svelte'
  import Interpretation from './Interpretation.svelte'
  import Menu from './Menu.svelte'
  import Password from './Password.svelte'
  import TopBar from './TopBar.svelte'

  let { config }: { config: ServerConfig } = $props()

  let name = $state('')
  let password = $state('')
  let lobby = $state(false)
  let createKey = $state('')
  let busy = $state(false)
  let error = $state<string | null>(null)
  let link = $state('')
  let linkError = $state(false)

  async function start(event: SubmitEvent) {
    event.preventDefault()
    if (config.needsCreateKey && !createKey) {
      error = i18n.m.needPassword
      document.getElementById('create-key')?.focus()
      return
    }
    busy = true
    error = null
    try {
      const room = await createRoom({ name, password, lobby, createKey })
      rememberRoom({ id: room.id, name: name.trim(), hostKey: room.hostKey, at: Date.now() })
      route.go(`/r/${room.id}`)
    } catch (e) {
      error = i18n.m.createErrors[(e as Error).message as ApiError] ?? i18n.m.createErrors.offline
    } finally {
      busy = false
    }
  }

  function join(event: SubmitEvent) {
    event.preventDefault()
    const id = roomIdFrom(link)
    linkError = !id
    if (id) route.go(`/r/${id}`)
  }
</script>

<Backdrop>
  <TopBar {config} />
  <main>
    <section>
      <div class="intro">
        <h1>{i18n.m.headline}</h1>
        <p class="lead">{i18n.m.lead}</p>
      </div>

      <div class="card">
        <form onsubmit={start} novalidate>
          {#if config.needsCreateKey}
            <div class="field">
              <label for="create-key">{i18n.m.createKey}</label>
              <Password
                id="create-key"
                autocomplete="off"
                aria-invalid={!!error}
                aria-describedby={error ? 'start-error' : undefined}
                bind:value={createKey}
              />
            </div>
          {/if}
          <div class="row">
            <button class="button primary start" disabled={busy}>
              <Video />{i18n.m.startMeeting}
            </button>
            <Menu label={i18n.m.options} menu={false} class="button square" below="end">
              {#snippet trigger()}<SlidersHorizontal />{/snippet}
              {#snippet children()}
                <div class="options">
                  <div class="field">
                    <label for="room-name">{i18n.m.meetingName}</label>
                    <input
                      class="input"
                      id="room-name"
                      maxlength="80"
                      autocomplete="off"
                      bind:value={name}
                    />
                  </div>
                  <div class="field">
                    <label for="room-password">{i18n.m.passwordOptional}</label>
                    <Password
                      id="room-password"
                      autocomplete="new-password"
                      bind:value={password}
                    />
                  </div>
                  <label class="switch">
                    {i18n.m.approveGuests}
                    <input type="checkbox" role="switch" bind:checked={lobby} />
                  </label>
                </div>
              {/snippet}
            </Menu>
          </div>
          {#if error}<p class="error" id="start-error" role="alert">{error}</p>{/if}
        </form>

        <p class="or" aria-hidden="true">{i18n.m.or}</p>

        <form onsubmit={join} novalidate>
          <label class="sr-only" for="link">{i18n.m.haveLink}</label>
          <div class="row">
            <input
              class="input"
              id="link"
              placeholder={i18n.m.linkOrCode}
              autocomplete="off"
              autocapitalize="none"
              spellcheck="false"
              aria-invalid={linkError}
              aria-describedby={linkError ? 'link-error' : undefined}
              bind:value={link}
              oninput={() => (linkError = false)}
            />
            <button class="button">{i18n.m.join}</button>
          </div>
          {#if linkError}<p class="error" id="link-error" role="alert">{i18n.m.badLink}</p>{/if}
        </form>
      </div>

      {#if ownRooms.length || config.booking}
        <div class="more">
          {#if config.booking}
            <a class="button small own" href={config.booking}>
              <CalendarDays size={17} />{i18n.m.book}
            </a>
          {/if}
          {#if ownRooms.length}
            <Menu label={i18n.m.yourMeetings} menu={false} class="button small own" hint={false}>
              {#snippet trigger()}<History size={17} />{i18n.m.yourMeetings}{/snippet}
              {#snippet children()}
                <ul>
                  {#each ownRooms as room (room.id)}
                    <li>
                      <a
                        href="/r/{room.id}"
                        onclick={(e) => {
                          e.preventDefault()
                          route.go(`/r/${room.id}`)
                        }}
                      >
                        <span>{room.name || room.id}</span>
                        <ArrowRight size={16} />
                      </a>
                      <button
                        class="icon-button"
                        aria-label="{i18n.m.forget} {room.name || room.id}"
                        data-tip={i18n.m.forget}
                        onclick={() => forgetRoom(room.id)}
                      >
                        <X size={17} />
                      </button>
                    </li>
                  {/each}
                </ul>
              {/snippet}
            </Menu>
          {/if}
        </div>
      {/if}
    </section>
    <div class="show"><Interpretation /></div>
  </main>
  <footer>
    {#if !config.speech}
      <p>{i18n.m.noSpeech}</p>
    {/if}
    <p>
      <a href="https://github.com/emreocell/Open-Translate-Meet">
        Open Translate Meet {config.version}
      </a>
    </p>
  </footer>
</Backdrop>

<style>
  /* Everything fits on one screen. Text gets smaller with the height of the window as well as with
     its width, and the example conversation takes what is left. */
  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr);
    grid-template-rows: minmax(0, 1fr);
    flex: 1;
    gap: clamp(2rem, 6vw, 5.5rem);
    inline-size: min(78rem, 100%);
    margin-inline: auto;
    padding: clamp(0.5rem, 2dvb, 2rem) clamp(1rem, 4vw, 2.5rem);
  }
  section {
    display: grid;
    gap: clamp(0.875rem, 3dvb, 1.75rem);
    align-content: center;
    justify-items: start;
  }
  .intro {
    display: grid;
    gap: clamp(0.5rem, 1.8dvb, 1.125rem);
  }
  h1 {
    font-size: clamp(1.75rem, min(1.2rem + 2.7vw, 7.4dvb), 3.75rem);
    line-height: 1.06;
    letter-spacing: -0.045em;
    text-wrap: balance;
  }
  .lead {
    max-inline-size: 34rem;
    color: var(--text-soft);
    font-size: clamp(1rem, 2.4dvb, 1.1875rem);
    font-weight: 500;
  }
  .card {
    display: grid;
    gap: 0.75rem;
    inline-size: min(29rem, 100%);
    padding: clamp(0.875rem, 2.4dvb, 1.25rem);
    border-radius: var(--radius-l);
  }
  form {
    display: grid;
    gap: 0.625rem;
  }
  .more {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
  }
  .start {
    flex: 1;
    min-block-size: 3.375rem;
    font-size: 1.0625rem;
  }
  .row :global(.square) {
    flex: none;
    inline-size: 3.375rem;
    min-block-size: 3.375rem;
    padding: 0;
  }
  .or {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    color: var(--text-soft);
    font-size: 0.875rem;
    line-height: 1;
  }
  .or::before,
  .or::after {
    content: '';
    flex: 1;
    border-block-start: 1px solid var(--border);
  }
  .options {
    display: grid;
    gap: 1rem;
    inline-size: 20rem;
    max-inline-size: 100%;
    padding: 0.75rem;
  }
  ul {
    display: grid;
    inline-size: 20rem;
    max-inline-size: 100%;
    max-block-size: min(18rem, 50dvb);
    overflow: auto;
    overscroll-behavior: contain;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.25rem;
  }
  li a {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    min-inline-size: 0;
    padding: 0.625rem 0.75rem;
    border-radius: var(--radius-s);
    text-decoration: none;
  }
  li a:hover {
    background: var(--fill);
  }
  li a span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .show {
    min-block-size: 0;
  }
  footer {
    display: flex;
    justify-content: space-between;
    gap: 0.25rem 2rem;
    inline-size: min(78rem, 100%);
    margin-inline: auto;
    padding: clamp(0.5rem, 1.6dvb, 1.125rem) clamp(1rem, 4vw, 2.5rem);
    color: var(--text-soft);
    font-size: 0.8125rem;
    line-height: 1.35;
  }
  footer p:last-child {
    flex: none;
    margin-inline-start: auto;
  }
  @media (width < 56rem) {
    main {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: auto minmax(0, 1fr);
      gap: 1.25rem;
    }
    .card {
      inline-size: 100%;
    }
  }
  @media (36rem <= width < 56rem) {
    h1 {
      font-size: clamp(1.75rem, min(6.6vw, 7.4dvb), 3.5rem);
    }
  }
  @media (width < 34rem) {
    footer:has(p + p) p:last-child {
      display: none;
    }
  }
  /* A phone on its side has room for the words next to the form, and for nothing else. */
  @media (height < 32rem) and (width >= 36rem) {
    main {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
    }
    section {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      column-gap: 2rem;
      align-items: center;
    }
    .show {
      display: none;
    }
  }
</style>
