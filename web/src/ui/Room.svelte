<script lang="ts">
  import {
    Captions as CaptionsIcon,
    CaptionsOff,
    CircleDot,
    CircleStop,
    Copy as CopyIcon,
    Ellipsis,
    Hand,
    Keyboard,
    Languages,
    Leaf,
    LayoutDashboard,
    LogOut,
    Maximize,
    MessageSquare,
    Mic,
    MicOff,
    MonitorUp,
    MonitorX,
    Palette,
    PictureInPicture2,
    ScrollText,
    Settings,
    SmilePlus,
    Users,
    Video,
    VideoOff,
    X,
  } from '@lucide/svelte'
  import { mount, tick, unmount, untrack } from 'svelte'
  import { MediaQuery } from 'svelte/reactivity'
  import type { ServerConfig } from '../lib/api'
  import { attention } from '../lib/attention.svelte'
  import { covered } from '../lib/attention'
  import type { Call, CallEvent } from '../lib/call.svelte'
  import { EMOJI } from '../lib/emoji'
  import { sizeText } from '../lib/files'
  import { day, i18n } from '../lib/i18n.svelte'
  import { actionFor, cap, focusOf } from '../lib/keys'
  import { nativeName } from '../lib/languages'
  import type { Media } from '../lib/media.svelte'
  import { canFloat, canFloatVideo } from '../lib/mini'
  import type { Power } from '../lib/protocol'
  import { Notices } from '../lib/notices.svelte'
  import { page } from '../lib/page.svelte'
  import { canRecord, Recorder } from '../lib/recorder.svelte'
  import { recordings, type Recording } from '../lib/recordings.svelte'
  import { roomLink, route } from '../lib/route.svelte'
  import type { Panel } from '../lib/seat'
  import { settings } from '../lib/settings.svelte'
  import { chime } from '../lib/sounds'
  import { same } from '../lib/stage'
  import { Talk } from '../lib/talk'
  import { touch } from '../lib/touch'
  import Captions from './Captions.svelte'
  import Chat from './Chat.svelte'
  import DeviceDialog from './DeviceDialog.svelte'
  import Dialog from './Dialog.svelte'
  import LeaveDialog from './LeaveDialog.svelte'
  import PersonDialogs from './PersonDialogs.svelte'
  import Picture from './Picture.svelte'
  import Emoji from './Emoji.svelte'
  import FlipButton from './FlipButton.svelte'
  import InviteDialog from './InviteDialog.svelte'
  import Look from './Look.svelte'
  import LanguagePanel from './LanguagePanel.svelte'
  import LookCard from './LookCard.svelte'
  import LookPasses from './LookPasses.svelte'
  import Logo from './Logo.svelte'
  import Menu from './Menu.svelte'
  import Mini from './Mini.svelte'
  import People from './People.svelte'
  import Shortcuts from './Shortcuts.svelte'
  import Sound from './Sound.svelte'
  import Stage from './Stage.svelte'
  import Transcript from './Transcript.svelte'
  import ViewDialog from './ViewDialog.svelte'
  import Wave from './Wave.svelte'

  let {
    call,
    media,
    config,
    panel = $bindable(),
  }: { call: Call; media: Media; config: ServerConfig; panel: Panel | null } = $props()

  /** So many bytes of a recording are a lot for the memory. */
  const HEAVY = 500 << 20

  const notices = new Notices()
  // Whoever comes first sees the way in for the others, where it does not cover the picture.
  const returned = untrack(() => call.returned)
  const first =
    !returned && untrack(() => !call.others.length) && innerWidth >= 1000 && !route.now.embedded
  // After a reload the one that was open before is open again.
  if (!returned) panel = first ? 'people' : null
  let side = $state<HTMLElement>()
  const openers: Partial<Record<Panel, HTMLElement>> = {}
  /** The newest message this person has had in front of them */
  let seen = $state(untrack(() => call.chat.at(-1)?.id ?? 0))
  const unread = $derived(call.chat.filter((c) => c.id > seen && c.from !== call.me).length)
  let inviting = $state(false)
  let showDevices = $state(false)
  let showLook = $state(false)
  let showKeys = $state(false)
  let ending = $state(false)
  let showView = $state(false)
  /** Only this browser leaves out the own picture */
  let hideMe = $state(false)
  /** One picture fills the window */
  let full = $state(false)
  /** As in the styles below: a panel covers the whole meeting then */
  const narrow = new MediaQuery('width < 53rem')
  const behind = $derived(!!panel && !full && narrow.current)
  let mini = $state.raw<Window | null>(null)
  /** Where only a video can float */
  let picture = $state<Picture>()
  let pictured = $state(false)
  const floats = canFloat || canFloatVideo
  const floating = $derived(!!mini || pictured)
  let clockNow = $state(Date.now())
  /** The emoji someone points at, which then moves */
  let lively = $state('')

  const hand = $derived(call.self?.hand ?? false)
  const interpreting = $derived(
    settings.interpret &&
      call.features.speech &&
      [...call.interpreters.values()].some((i) => i.state === 'live' && !i.same),
  )
  const trouble = $derived([...call.interpreters.values()].some((i) => i.state === 'failed'))
  const sharing = $derived(call.people.some((p) => p.screen))

  const recorder = untrack(() => new Recorder(call, media, kept))
  const recording = $derived(call.people.find((p) => p.recording))
  const taped = $derived.by(() => {
    if (!recorder.since) return ''
    const seconds = Math.max(0, Math.floor((clockNow - recorder.since) / 1000))
    const two = (n: number) => String(n).padStart(2, '0')
    const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    return `${h ? `${h}:` : ''}${two(m)}:${two(s)}`
  })
  $effect(() => {
    if (!recorder.since) return
    const timer = setInterval(() => (clockNow = Date.now()), 500)
    return () => clearInterval(timer)
  })
  $effect(() => () => recorder.stop())

  async function record() {
    if (recorder.since) recorder.stop()
    else {
      try {
        const started = await recorder.start()
        if (!started) return
        const { minutes } = started
        notices.add(i18n.m.recordingStarted)
        if (minutes !== null && minutes < 60) {
          notices.add(i18n.m.recordingRoom(minutes), { sticky: true })
        }
      } catch (error) {
        console.warn('Could not record', error)
        notices.add(i18n.m.somethingWrong)
        return
      }
    }
    chime('record')
  }

  /** The recording is over, and its file is ready or could not be saved. */
  function kept(recording: Recording, full: boolean) {
    const { state, here, name } = recording
    if (full) notices.add(i18n.m.recordingFull, { sticky: true })
    if (state === 'failed') {
      const action = { label: i18n.m.saveAgain, run: () => void recordings.save(recording) }
      notices.add(i18n.m.recordingUnsaved, { sticky: true, action })
    } else notices.add(here ? i18n.m.recordingSaved : i18n.m.recordingKept(name))
  }

  // In memory it gets heavy, so the advice comes back while it grows.
  const heavy = $derived(recorder.inMemory ? Math.floor(recorder.size / HEAVY) : -1)
  $effect(() => {
    if (recorder.since && heavy >= 0) {
      untrack(() => notices.add(i18n.m.recordingMemory, { sticky: true }))
    }
  })

  // After a crash or a reload this is where the host is again.
  const offered = new Set<string>()
  $effect(() => {
    for (const recording of recordings.left) {
      if (offered.has(recording.id)) continue
      offered.add(recording.id)
      const action = { label: i18n.m.save, run: () => void recordings.save(recording) }
      const text = i18n.m.recordingLeft(day(recording.at))
      untrack(() => notices.add(text, { sticky: true, action, later: i18n.m.notNow }))
    }
  })

  // A co-host may record until they are none any more.
  $effect(() => {
    if (!call.self || call.isHost || !recorder.since) return
    recorder.stop()
    untrack(() => notices.add(i18n.m.recordingEnded))
  })

  // What a host asked for is done, whichever way.
  $effect(() => {
    if (media.micOn) untrack(() => notices.drop('asked:mic'))
    if (media.cameraOn) untrack(() => notices.drop('asked:camera'))
    if (media.screen) untrack(() => notices.drop('asked:screen'))
  })

  /** Runs in the press itself, because browsers only ask for a microphone or a screen then. */
  async function turnOn(what: Power) {
    if (what === 'chat') return panel === 'chat' || open('chat')
    if (what === 'screen') return media.screen || media.startScreen()
    if (what === 'mic') {
      await media.setMic(true)
      if (media.micProblem) notices.add(i18n.m.mediaProblems[media.micProblem])
    } else {
      await media.setCamera(true)
      if (media.cameraProblem) notices.add(i18n.m.cameraProblems[media.cameraProblem])
    }
  }

  let role = untrack(() => call.self?.role)
  // Becoming a co-host is easy to miss, and only useful to those who know it.
  $effect(() => {
    const now = call.self?.role
    if (now === 'cohost' && role === 'guest') untrack(() => notices.add(i18n.m.youAreCohost))
    if (now === 'guest' && role === 'cohost') untrack(() => notices.add(i18n.m.notCohostAnymore))
    role = now
  })

  const offLimits = (what: Power) => call.self?.may[what] === false

  /** Whoever was just removed does not have to be reported as gone, too */
  let removed = 0

  // The panel for the first one steps aside when the meeting begins.
  let greeting = first
  $effect(() => {
    if (!greeting || !call.others.length) return
    greeting = false
    untrack(() => panel === 'people' && shut())
  })

  function open(next: Panel) {
    greeting = false
    if (panel === next) return shut()
    panel = next
    // The panel itself, not its text field: the space bar keeps opening the microphone, and a phone
    // keeps its keyboard down. The next Tab is in the panel either way.
    void tick().then(() => side?.focus({ preventScroll: true }))
  }

  /** Whoever was in the panel goes back to the button that opens it. */
  function shut() {
    const opener = side?.contains(document.activeElement) && panel ? openers[panel] : undefined
    panel = null
    if (opener) void tick().then(() => opener.focus())
  }

  function announce(event: CallEvent) {
    const m = i18n.m
    switch (event.kind) {
      case 'joined':
        notices.add(m.joinedNotice(event.person.name))
        chime('join')
        break
      case 'left':
        if (event.person.id === removed) break
        notices.add(m.leftNotice(event.person.name))
        chime('leave')
        break
      case 'hand':
        notices.add(m.handNotice(event.person.name))
        chime('hand')
        break
      case 'recording':
        notices.add(m.recordingBy(event.person.name))
        chime('record')
        break
      case 'knock':
        chime('knock')
        break
      case 'stopped':
        notices.drop(`asked:${event.what}`)
        if (event.what === 'chat') break
        notices.add(
          event.by === null
            ? m.stoppedAway[event.what]
            : event.by
              ? m.stoppedNotice[event.what](event.by)
              : m.notAllowed[event.what],
          { tag: `stopped:${event.what}` },
        )
        break
      case 'notAllowed':
        notices.add(m.notAllowed[event.what])
        break
      case 'asked': {
        const { what, by } = event
        if ({ mic: media.micOn, camera: media.cameraOn, screen: !!media.screen, chat: false }[what])
          break
        if (what === 'screen' && !media.canShare) break
        notices.drop(`stopped:${what}`)
        notices.add(m.askedNotice[what](by), {
          sticky: true,
          tag: `asked:${what}`,
          action: { label: what === 'chat' ? m.open : m.turnItOn, run: () => void turnOn(what) },
          later: m.notNow,
        })
        chime('asked')
        break
      }
      case 'done':
        // Everybody is told who is in front now, so this person knows already.
        if (event.action === 'spotlightCamera' || event.action === 'spotlightScreen') break
        if (event.action === 'rename') break
        if (event.action === 'remove') removed = event.person.id
        notices.add(m.done[event.action](event.person.name))
        break
      case 'mutedAll':
        notices.add(m.mutedAll)
        break
      case 'loweredHands':
        notices.add(m.loweredHands)
        break
      case 'chatDeleted':
        notices.drop(`chat:${event.id}`)
        break
      case 'look':
        chime('knock')
        break
      case 'looked': {
        const { agent, by, person, screen } = event
        if (person.id !== call.me) {
          notices.add(m.lookedAt(by, person.name, screen))
          break
        }
        const pass = call.looks.pass(agent, screen)
        const action = pass && { label: m.askAgain, run: () => call.looks.revoke(pass) }
        notices.add(m.lookedAtYou(by, screen), { action })
        break
      }
      case 'blocked':
        notices.add(m.blocked, { sticky: true })
        break
      case 'notes':
        // The open panel shows them by itself.
        if (panel === 'transcript') break
        notices.add(m.notesReady, {
          action: {
            label: m.open,
            run: () => panel !== 'transcript' && open('transcript'),
          },
        })
        break
      case 'chat':
        if (panel === 'chat' && !page.hidden) break
        chime('chat')
        if (panel === 'chat') break
        const { text, file } = event.chat
        notices.add(`${event.chat.name}: ${text.slice(0, 90) || file?.name}`, {
          tag: `chat:${event.chat.id}`,
          action: { label: m.open, run: () => panel !== 'chat' && open('chat') },
        })
        break
    }
  }

  $effect.pre(() => {
    call.onevent = announce
  })

  $effect(() => {
    const last = call.chat.at(-1)?.id ?? 0
    // A server that starts over counts its messages from one again.
    if ((panel === 'chat' && !page.hidden) || last < untrack(() => seen)) seen = last
    // They would only cover the very messages they are about.
    if (panel === 'chat') untrack(() => notices.drop('chat:'))
  })
  $effect(() => {
    attention.waiting = unread + call.knocking.length
    return () => (attention.waiting = 0)
  })

  /** Shows a notice for as long as something lasts. */
  function during(text: string, action?: { label: string; run: () => void }) {
    notices.add(text, { sticky: true, ...(action && { action }) })
    return () => {
      const mine = notices.list.find((n) => n.text === text)
      if (mine) notices.close(mine.key)
    }
  }

  let weakAt = 0
  $effect(() => {
    if (!call.weak || call.saving || Date.now() - weakAt < 300_000) return
    weakAt = Date.now()
    return during(i18n.m.weakSelf, { label: i18n.m.saveData, run: () => saveData(true) })
  })
  function saveData(on: boolean) {
    call.saveData(on)
    if (on) notices.add(i18n.m.savingData)
  }

  // Failing is a surprise in the middle of a meeting. The page before it shows this next to the
  // picture.
  $effect(() => {
    if (media.flipFailed) notices.add(i18n.m.flipFailed[media.flipFailed])
  })
  // There is no such page after a reload.
  let known = returned
    ? { mic: null, camera: null }
    : untrack(() => ({ mic: media.micProblem, camera: media.cameraProblem }))
  $effect(() => {
    const { micProblem: mic, cameraProblem: camera } = media
    const before = known
    known = { mic, camera }
    untrack(() => {
      if (mic && mic !== before.mic) {
        if (mic !== 'missing' && waits()) blocked(() => void turnOn('mic'))
        else notices.add(i18n.m.mediaProblems[mic])
      }
      if (camera && camera !== before.camera) {
        if (camera !== 'missing' && waits()) blocked(() => void turnOn('camera'))
        else notices.add(i18n.m.cameraProblems[camera])
      }
    })
  })

  // The camera went off by itself, so somebody has to say so until it is settled.
  $effect(() => {
    if (!media.backgroundProblem) return
    return during(i18n.m.backgroundProblems[media.backgroundProblem], {
      label: i18n.m.backgroundWithout,
      run: () => void media.showRoom(),
    })
  })

  // Talking without being heard is the most common accident in meetings.
  const mayTalk = $derived(call.self?.may.mic ?? false)
  const unheard = $derived(!media.micOn && !!media.mic && mayTalk && call.others.length > 0)
  $effect(() => {
    if (!unheard) return
    let hide = () => {}
    const stop = media.overhear(() => {
      const run = () => void media.setMic(true)
      hide = during(i18n.m.mutedHint, { label: i18n.m.turnOnMic, run })
      setTimeout(hide, 10_000)
    })
    return () => {
      stop()
      hide()
    }
  })

  // Everybody hears who a host put in front. Whoever comes later sees the sign on the picture.
  let spotlight = untrack(() => call.room?.spotlight ?? null)
  $effect(() => {
    const now = call.room?.spotlight ?? null
    untrack(() => {
      const before = spotlight
      spotlight = now
      const m = i18n.m
      const mine = now?.id === call.me
      if (!now) {
        if (before?.id === call.me) notices.add(m.notInFront)
      } else if (!same(now, before)) {
        const name = call.people.find((p) => p.id === now.id)?.name ?? ''
        if (mine) notices.add(now.screen ? m.yourScreenInFront : m.youInFront)
        else notices.add(now.screen ? m.screenInFront(name) : m.someoneInFront(name))
      }
    })
  })

  /** Whether the browser may still want a click on a page that was loaded again */
  const waits = () => returned && !navigator.userActivation?.hasBeenActive

  let unblock: (() => void)[] = []
  /** One button for all that the browser holds back */
  function blocked(retry: () => void) {
    unblock.push(retry)
    const run = () => {
      unblock.forEach((r) => r())
      unblock = []
    }
    const text = waits() ? i18n.m.needsClick : i18n.m.soundBlocked
    notices.add(text, { sticky: true, action: { label: i18n.m.turnOn, run } })
  }

  async function shareScreen() {
    if (media.screen) media.stopScreen()
    else await media.startScreen()
  }

  async function copyLink() {
    await navigator.clipboard.writeText(roomLink(call.room!.id)).catch(() => (inviting = true))
    if (!inviting) notices.add(i18n.m.linkCopied)
  }

  function leave() {
    if (call.owns && call.others.some((p) => p.role !== 'agent')) ending = true
    else call.leave()
  }

  function unfloat() {
    mini?.close()
    void picture?.close().catch(() => {})
  }

  /** The mini window: the speaker or the shared screen, above every other window. */
  async function float() {
    if (floating) return unfloat()
    if (!canFloat) return picture?.float()
    const api = (window as any).documentPictureInPicture
    const opened: Window = await api.requestWindow({ width: 400, height: 300 })
    for (const sheet of document.querySelectorAll('style, link[rel="stylesheet"]')) {
      opened.document.head.append(sheet.cloneNode(true))
    }
    const { documentElement: html } = opened.document
    html.lang = i18n.lang
    html.dataset.theme = document.documentElement.dataset.theme
    opened.document.title = document.title
    const view = mount(Mini, {
      target: opened.document.body,
      props: {
        call,
        media,
        leave: () => {
          window.focus()
          leave()
        },
      },
    })
    mini = opened
    opened.addEventListener('pagehide', () => {
      void unmount(view)
      mini = null
    })
  }

  // The browser asks for the mini window when someone goes to another tab during a call. Only then
  // may it open without a click, and only for pages with https that use a microphone or camera.
  // Coming back closes it.
  $effect(() => {
    if (!floats || !settings.mini) return
    let byItself = false
    const set = (handler: (() => void) | null) => {
      try {
        const action = 'enterpictureinpicture' as MediaSessionAction
        navigator.mediaSession.setActionHandler(action, handler)
      } catch {
        // Older versions have the window but not this. The menu still opens it.
      }
    }
    set(() => {
      if (floating) return
      byItself = true
      void float().catch(() => (byItself = false))
    })
    let left = 0
    let offered = false
    const back = () => {
      if (document.hidden) {
        left = Date.now()
        return
      }
      if (byItself) {
        byItself = false
        unfloat()
      } else if (!floating && !offered && Date.now() - left > 1500) {
        // It did not ask, so here it takes a click.
        offered = true
        const run = () => void float().catch(() => {})
        notices.add(i18n.m.miniOffer, { action: { label: i18n.m.open, run } })
      }
    }
    document.addEventListener('visibilitychange', back)
    return () => {
      set(null)
      document.removeEventListener('visibilitychange', back)
    }
  })

  // Holding the space bar opens the microphone for as long as it is down.
  const talk = new Talk((on) => void media.setMic(on, false))
  let spoke = false
  $effect(() => {
    if (!touch && mayTalk) void untrack(() => media.readyMic())
  })

  /**
   * For the moment before the page goes. It must not come back with a microphone that only the space
   * bar had opened.
   */
  export function settle() {
    if (!talk.active) return
    talk.forget()
    void media.setMic(false, false)
  }

  let pointed = false
  function keydown(event: KeyboardEvent) {
    if (/^(Tab|Arrow|Home|End)/.test(event.key)) pointed = false
    // A key that is held down repeats itself, and would scroll or press something.
    if (talk.active && event.code === 'Space') event.preventDefault()
    const action = actionFor(event, focusOf(event.target, pointed))
    if (!action || (action === 'talk' && (media.micOn || !mayTalk) && !talk.active)) return
    event.preventDefault()
    if (event.repeat) return
    switch (action) {
      case 'mic':
        talk.forget()
        return void media.setMic(!media.micOn)
      case 'camera':
        return void media.setCamera(!media.cameraOn)
      case 'talk':
        return talk.press()
      case 'hand':
        return call.send({ type: 'hand', up: !hand })
      case 'chat':
      case 'people':
        return open(action)
      case 'view':
        showView = true
        break
      case 'help':
        showKeys = true
    }
  }
  function keyup(event: KeyboardEvent) {
    if (event.code !== 'Space' || !talk.active) return
    // Firefox presses a button that has the focus when the key comes up.
    event.preventDefault()
    talk.release()
  }

  // Hears whichever way they were switched: button, shortcut, mini window or host.
  let was = { mic: untrack(() => media.micOn), camera: untrack(() => media.cameraOn) }
  $effect(() => {
    const { micOn: mic, cameraOn: camera } = media
    if (!mic) talk.forget()
    if (mic !== was.mic && !talk.active && !spoke) chime(mic ? 'micOn' : 'micOff')
    if (camera !== was.camera) chime(camera ? 'cameraOn' : 'cameraOff')
    spoke = talk.active
    was = { mic, camera }
  })
  if (!returned) chime('enter')
  $effect(() => () => chime('exit'))

  // Screens must not go dark in the middle of a meeting.
  $effect(() => {
    let lock: WakeLockSentinel | undefined
    const hold = async () => {
      if (document.visibilityState !== 'visible') return
      lock = await navigator.wakeLock?.request('screen').catch(() => undefined)
    }
    void hold()
    document.addEventListener('visibilitychange', hold)
    return () => {
      document.removeEventListener('visibilitychange', hold)
      void lock?.release()
    }
  })
  $effect(() => () => untrack(() => mini)?.close())

  // The keyboard of an iPhone lies over the page. The meeting moves into what is left.
  let keyboard = $state.raw({ top: 0, bottom: 0 })
  $effect(() => {
    const view = window.visualViewport
    if (!touch || !view) return
    const look = () => (keyboard = covered(innerHeight, view))
    view.addEventListener('resize', look)
    view.addEventListener('scroll', look)
    return () => {
      view.removeEventListener('resize', look)
      view.removeEventListener('scroll', look)
    }
  })
</script>

<svelte:window
  onkeydown={keydown}
  onkeyup={keyup}
  onblur={() => talk.release()}
  onpointerdown={() => (pointed = true)}
  ononline={() => call.reconnectNow()}
/>

{#each call.others as person (person.id)}
  <Sound {call} id={person.id} track="mic" onblocked={blocked} />
  <Sound {call} id={person.id} track="interpreter" onblocked={blocked} />
  {#if person.screen}
    <Sound {call} id={person.id} track="screenAudio" onblocked={blocked} />
  {/if}
{/each}

{#snippet reactions(close: () => void)}
  <div class="emoji">
    {#each EMOJI as emoji (emoji)}
      <button
        role="menuitem"
        onpointerenter={(e) => (lively = e.pointerType === 'touch' ? '' : emoji)}
        onpointerleave={() => (lively = '')}
        onfocus={() => (lively = emoji)}
        onclick={() => {
          call.send({ type: 'react', emoji })
          close()
        }}
      >
        <Emoji {emoji} moving={lively === emoji} />
      </button>
    {/each}
  </div>
{/snippet}

<div
  class={['room', { 'with-panel': panel, typing: keyboard.bottom, full }]}
  style:inset-block="{keyboard.top}px {keyboard.bottom}px"
>
  <header inert={behind}>
    <Logo size={24} />
    <h1>{call.room?.name || i18n.m.meeting}</h1>
    <button class="code" onclick={copyLink} data-tip={i18n.m.copyLink}>
      {call.room?.id}<CopyIcon size={14} aria-hidden="true" />
      <span class="sr-only">{i18n.m.copyLink}</span>
    </button>
    {#if recording}
      <span class="recording" data-tip={i18n.m.recordingBy(recording.name)}>
        <i></i>{i18n.m.recording}
        {#if taped}
          <time>{taped}</time>
          <bdi class="size">{sizeText(recorder.size, i18n.lang)}</bdi>
        {:else}
          <span class="sr-only">{i18n.m.recordingBy(recording.name)}</span>
        {/if}
      </span>
    {/if}
    <LookPasses looks={call.looks} />
    {#if interpreting}
      <span class="interpreting">
        <Wave />{i18n.m.interpretingInto(nativeName(settings.lang!))}
      </span>
    {:else if trouble}
      <span class="interpreting trouble">{i18n.m.interpreterFailed}</span>
    {/if}
  </header>

  <main inert={behind}>
    <Stage
      {call}
      {media}
      invite={() => (inviting = true)}
      invited={panel === 'people'}
      bind:hidden={hideMe}
      bind:full
    />
    {#if settings.captions && call.features.speech && call.others.length}
      <div class={['subtitles', { over: full || (call.others.length === 1 && !sharing) }]}>
        <Captions {call} />
      </div>
    {/if}
  </main>

  {#if panel}
    <aside bind:this={side} class="card" tabindex="-1" aria-label={i18n.m[panel]}>
      <div class="panel-title">
        <h2>{i18n.m[panel]}</h2>
        <button
          class="icon-button"
          aria-label={i18n.m.close}
          data-tip={i18n.m.close}
          onclick={shut}
        >
          <X />
        </button>
      </div>
      {#if panel === 'people'}<People {call} invite={() => (inviting = true)} />
      {:else if panel === 'chat'}<Chat {call} />
      {:else}<Transcript {call} />{/if}
    </aside>
  {/if}

  <footer inert={behind}>
    <div class="side">
      <Menu
        label="{nativeName(settings.lang!)}, {i18n.m.languageAndSound}"
        menu={false}
        class="language"
      >
        {#snippet trigger()}
          <Languages size={20} /><span>{nativeName(settings.lang!)}</span>
        {/snippet}
        {#snippet children()}<LanguagePanel {call} {config} />{/snippet}
      </Menu>
    </div>

    <div class="controls card" role="group" aria-label={i18n.m.controls}>
      <button
        class="round"
        aria-pressed={media.micOn}
        aria-disabled={offLimits('mic')}
        aria-label={i18n.m.microphone}
        data-tip={offLimits('mic') ? i18n.m.notAllowed.mic : i18n.m.microphone}
        data-keys="{cap('Ctrl')} D"
        aria-keyshortcuts="Control+D"
        onclick={() => media.setMic(!media.micOn)}
      >
        {#if media.micOn}<Mic />{:else}<MicOff />{/if}
      </button>
      <button
        class="round"
        aria-pressed={media.cameraOn}
        aria-disabled={offLimits('camera')}
        aria-label={i18n.m.camera}
        data-tip={offLimits('camera') ? i18n.m.notAllowed.camera : i18n.m.camera}
        data-keys="{cap('Ctrl')} E"
        aria-keyshortcuts="Control+E"
        onclick={() => media.setCamera(!media.cameraOn)}
      >
        {#if media.cameraOn}<Video />{:else}<VideoOff />{/if}
      </button>
      <FlipButton {media} />
      {#if media.canShare}
        <button
          class="round plain wide-only"
          aria-pressed={!!media.screen}
          aria-disabled={offLimits('screen')}
          aria-label={i18n.m.shareScreen}
          data-tip={offLimits('screen') ? i18n.m.notAllowed.screen : i18n.m.shareScreen}
          onclick={shareScreen}
        >
          {#if media.screen}<MonitorX />{:else}<MonitorUp />{/if}
        </button>
      {/if}
      {#if call.features.speech}
        <button
          class={['round plain', { 'wide-only': media.canFlip }]}
          aria-pressed={settings.captions}
          aria-label={i18n.m.captions}
          data-tip={i18n.m.captions}
          onclick={() => call.setCaptions((settings.captions = !settings.captions))}
        >
          {#if settings.captions}<CaptionsIcon />{:else}<CaptionsOff />{/if}
        </button>
      {/if}
      <button
        class="round plain"
        aria-pressed={hand}
        aria-label={i18n.m.raiseHand}
        data-tip={i18n.m.raiseHand}
        data-keys="{cap('Alt')} H"
        aria-keyshortcuts="Alt+H"
        onclick={() => call.send({ type: 'hand', up: !hand })}
      >
        <Hand />
      </button>
      <Menu label={i18n.m.react} class="round plain wide-only">
        {#snippet trigger()}<SmilePlus />{/snippet}
        {#snippet children(close)}
          {@render reactions(close)}
        {/snippet}
      </Menu>
      {#if floats}
        <button
          class="round plain wide-only"
          aria-pressed={floating}
          aria-label={i18n.m.miniWindow}
          data-tip={i18n.m.miniWindow}
          onclick={() => void float().catch(() => {})}
        >
          <PictureInPicture2 />
        </button>
      {/if}
      <Menu label={i18n.m.more} class="round plain">
        {#snippet trigger()}<Ellipsis />{/snippet}
        {#snippet children(close)}
          {const item = (run: () => void) => () => {
            close()
            run()
          }}
          <div class="narrow-only">{@render reactions(close)}</div>
          <button role="menuitem" onclick={item(() => (inviting = true))}>
            <Users />{i18n.m.invite}
          </button>
          {#if media.canFlip && call.features.speech}
            <div class="compact">
              <button
                role="menuitemcheckbox"
                aria-checked={settings.captions}
                onclick={item(() => call.setCaptions((settings.captions = !settings.captions)))}
              >
                <CaptionsIcon />{i18n.m.captions}
              </button>
            </div>
          {/if}
          {#if floats}
            <div class="narrow-only">
              <button
                role="menuitemcheckbox"
                aria-checked={floating}
                onclick={item(() => void float().catch(() => {}))}
              >
                <PictureInPicture2 />{i18n.m.miniWindow}
              </button>
            </div>
          {/if}
          <button role="menuitem" onclick={item(() => (showView = true))} aria-keyshortcuts="V">
            <LayoutDashboard />{i18n.m.view}
          </button>
          <button role="menuitem" onclick={item(() => (showDevices = true))}>
            <Settings />{i18n.m.devices}
          </button>
          <button
            role="menuitemcheckbox"
            aria-checked={call.saving}
            onclick={item(() => saveData(!call.saving))}
          >
            <Leaf />{i18n.m.saveData}
          </button>
          <button role="menuitem" onclick={item(() => (showLook = true))}>
            <Palette />{i18n.m.look}
          </button>
          {#if canRecord && call.isHost}
            <button role="menuitem" onclick={item(record)}>
              {#if recorder.since}<CircleStop />{i18n.m.stopRecording}
              {:else}<CircleDot />{i18n.m.record}{/if}
            </button>
          {/if}
          {#if document.fullscreenEnabled}
            <button
              role="menuitem"
              onclick={item(() =>
                document.fullscreenElement
                  ? document.exitFullscreen()
                  : document.documentElement.requestFullscreen(),
              )}
            >
              <Maximize />{i18n.m.fullscreen}
            </button>
          {/if}
          {#if !touch}
            <button role="menuitem" onclick={item(() => (showKeys = true))}>
              <Keyboard />{i18n.m.shortcuts}<kbd>?</kbd>
            </button>
          {/if}
        {/snippet}
      </Menu>
      <button class="round leave" aria-label={i18n.m.leave} data-tip={i18n.m.leave} onclick={leave}>
        <LogOut />
      </button>
    </div>

    <div class="side end">
      <button
        class="round plain"
        aria-pressed={panel === 'people'}
        aria-label="{i18n.m.people}, {call.people.length}"
        data-tip={i18n.m.people}
        data-keys="{cap('Alt')} P"
        aria-keyshortcuts="Alt+P"
        bind:this={openers.people}
        onclick={() => open('people')}
      >
        <Users /><span class="count">{call.people.length}</span>
      </button>
      <button
        class="round plain"
        aria-pressed={panel === 'chat'}
        aria-label={unread ? i18n.m.chatUnread(unread) : i18n.m.chat}
        data-tip={i18n.m.chat}
        data-keys="{cap('Alt')} C"
        aria-keyshortcuts="Alt+C"
        bind:this={openers.chat}
        onclick={() => open('chat')}
      >
        <MessageSquare />{#if unread}<span class="count new">{unread}</span>{/if}
      </button>
      {#if call.features.speech}
        <button
          class="round plain"
          aria-pressed={panel === 'transcript'}
          aria-label={i18n.m.transcript}
          data-tip={i18n.m.transcript}
          bind:this={openers.transcript}
          onclick={() => open('transcript')}
        >
          <ScrollText />
        </button>
      {/if}
    </div>
  </footer>

  {#if !canFloat && canFloatVideo}
    <Picture {call} {media} bind:this={picture} bind:open={pictured} />
  {/if}

  <div class="notices" role="region" aria-label={i18n.m.notifications}>
    {#if call.status === 'reconnecting'}
      <div class="notice card" role="alert"><Wave />{i18n.m.reconnecting}</div>
    {/if}
    <LookCard looks={call.looks} {media} />
    <!-- The people panel has the same question, and asking twice helps nobody. -->
    {#each panel === 'people' ? [] : call.knocking as guest (guest.id)}
      <div class="notice card">
        <span>{i18n.m.wantsToJoin(guest.name)}</span>
        <button
          class="button quiet small"
          onclick={() => call.send({ type: 'admit', id: guest.id, ok: false })}
        >
          {i18n.m.deny}
        </button>
        <button
          class="button primary small"
          onclick={() => call.send({ type: 'admit', id: guest.id, ok: true })}
        >
          {i18n.m.admit}
        </button>
      </div>
    {/each}
    <div role="status" class="passing">
      {#each notices.list as notice (notice.key)}
        <div class="notice card">
          <span>{notice.text}</span>
          {#if notice.action}
            <button
              class="button small"
              onclick={() => {
                notice.action?.run()
                notices.close(notice.key)
              }}
            >
              {notice.action.label}
            </button>
          {/if}
          {#if notice.later}
            <button class="button quiet small later" onclick={() => notices.close(notice.key)}>
              {notice.later}
            </button>
          {:else}
            <button
              class="icon-button"
              aria-label={i18n.m.close}
              onclick={() => notices.close(notice.key)}
            >
              <X size={16} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
  </div>
  <InviteDialog bind:open={inviting} {call} />
  <DeviceDialog bind:open={showDevices} {media} {call} />
  <Shortcuts bind:open={showKeys} />
  <Dialog bind:open={showLook} title={i18n.m.look}><Look modes={false} /></Dialog>
  <ViewDialog bind:open={showView} bind:hidden={hideMe} two={call.others.length === 1} />
  <LeaveDialog bind:open={ending} {call} recording={!!recorder.since} />
  <PersonDialogs {call} />
</div>

<style>
  .room {
    color-scheme: dark;
    position: fixed;
    inset: 0;
    display: grid;
    grid-template: auto minmax(0, 1fr) auto / minmax(0, 1fr) auto;
    background:
      radial-gradient(
        60rem 40rem at 8% -12%,
        color-mix(in oklab, var(--accent) 34%, transparent),
        transparent
      ),
      radial-gradient(
        56rem 42rem at 100% 112%,
        color-mix(in oklab, var(--accent) 26%, transparent),
        transparent
      ),
      var(--bg);
    color: var(--text);
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom)
      env(safe-area-inset-left);
  }
  /* The home bar is under the keyboard then. */
  .typing {
    padding-block-end: 0;
  }
  header {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-block-size: 3.25rem;
    padding-inline: 1rem;
  }
  h1 {
    overflow: hidden;
    font-size: 1.0625rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .code {
    display: flex;
    align-items: center;
    gap: 0.4375rem;
    min-block-size: 1.875rem;
    padding: 0 0.625rem;
    border: 0;
    border-radius: var(--round);
    background: none;
    color: var(--text-soft);
    font-size: 0.875rem;
    white-space: nowrap;
  }
  .code:hover {
    background: var(--fill);
    color: var(--text);
  }
  .recording {
    display: flex;
    align-items: center;
    gap: 0.4375rem;
    min-block-size: 1.875rem;
    padding-inline: 0.75rem;
    border-radius: var(--round);
    background: color-mix(in oklab, var(--danger) 24%, transparent);
    color: var(--text);
    font-size: 0.875rem;
    font-weight: 560;
    white-space: nowrap;
  }
  .recording i {
    inline-size: 0.5625rem;
    block-size: 0.5625rem;
    border-radius: 50%;
    background: var(--danger-text);
  }
  .recording :is(time, .size) {
    font-variant-numeric: tabular-nums;
  }
  .size {
    font-weight: 400;
  }
  .interpreting {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-inline-start: auto;
    color: var(--accent-text);
    font-size: 0.875rem;
    white-space: nowrap;
  }
  .trouble {
    color: var(--danger-text);
  }
  /* The space stays reserved, so tiles do not jump whenever someone starts to speak. */
  .subtitles {
    display: grid;
    align-content: end;
    container: subtitles / size;
    block-size: clamp(6.25rem, 14dvb, 9rem);
  }
  /* With one other person the captions sit on the picture, like subtitles in a film. */
  .over {
    position: absolute;
    inset-inline: 1.5rem;
    inset-block-end: 1rem;
    container: none;
    block-size: auto;
    pointer-events: none;
  }
  main {
    position: relative;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 0.75rem;
    padding: 0 0.75rem 0.25rem;
    min-inline-size: 0;
  }
  main:has(> .over) {
    gap: 0;
  }
  /* One picture has the window. Captions and notices stay on top of it. */
  .full :is(header, footer, aside) {
    display: none;
  }
  .full main {
    grid-area: 1 / 1 / -1 / -1;
    padding: 0;
  }
  aside {
    display: flex;
    flex-direction: column;
    inline-size: clamp(19rem, 30vw, 23rem);
    margin-inline-end: 0.75rem;
    border-radius: var(--radius-l);
    overflow: hidden;
  }
  aside:focus-visible {
    outline-offset: -2px;
  }
  .panel-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.75rem 0.625rem 0.5rem 1rem;
  }
  h2 {
    font-size: 1.1875rem;
  }
  aside > :global(.scroll) {
    flex: 1;
  }
  footer {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 0.75rem;
    padding: 0.625rem 1rem 0.875rem;
  }
  .side,
  .controls {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .controls {
    padding: 0.4375rem;
    border-radius: var(--round);
  }
  .end {
    justify-content: flex-end;
  }
  footer :global(.language) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-inline-size: 0;
    min-block-size: 3rem;
    padding: 0 1rem 0 0.8125rem;
    border: 1px solid var(--border);
    border-radius: var(--round);
    background: none;
    font-weight: 560;
  }
  footer :global(.language svg) {
    flex: none;
    color: var(--accent-text);
  }
  footer :global(.language span) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  footer :global(.language[aria-expanded='true']) {
    background: var(--fill-hover);
  }
  @media (hover: hover) {
    footer :global(.language:hover) {
      background: var(--fill);
    }
  }
  .count {
    position: absolute;
    inset-block-start: -0.125rem;
    inset-inline-end: -0.125rem;
    min-inline-size: 1.25rem;
    padding-inline: 0.3125rem;
    border-radius: var(--round);
    background: var(--coal-4);
    color: white;
    font-size: 0.75rem;
    font-weight: 600;
    line-height: 1.25rem;
  }
  .new {
    background: var(--accent);
    color: var(--on-accent);
  }
  .emoji {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
  }
  .emoji > button {
    display: grid;
    justify-content: center;
    place-items: center;
    inline-size: 3.25rem;
    max-inline-size: 100%;
    aspect-ratio: 1;
    min-block-size: 0;
    padding: 0;
  }
  .emoji :global(.emoji) {
    font-size: min(2.125rem, 10vw);
  }
  .narrow-only,
  .compact {
    display: none;
  }
  .notices {
    position: absolute;
    inset-block-start: 3.5rem;
    inset-inline: 1rem;
    /* A question or a warning must not hide behind a small picture or an open panel. */
    z-index: 6;
    display: grid;
    justify-items: center;
    gap: 0.5rem;
    pointer-events: none;
  }
  .passing {
    display: grid;
    justify-items: center;
    gap: 0.5rem;
    max-inline-size: 100%;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    max-inline-size: 100%;
    min-block-size: 3rem;
    padding: 0.375rem 0.5rem 0.375rem 1.125rem;
    border-radius: var(--round);
    pointer-events: auto;
  }
  .notice span {
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }
  .notice[role='alert'] {
    padding-inline-end: 1.25rem;
    color: var(--accent-text);
  }
  /* A question with two answers: on a phone they go below it. */
  @media (width < 40rem) {
    .notice:has(.later) {
      flex-wrap: wrap;
      justify-content: flex-end;
      padding-block: 0.75rem 0.5rem;
      border-radius: var(--radius-l);
    }
    .notice:has(.later) span {
      flex: 1 0 100%;
    }
  }
  @media (prefers-reduced-motion: no-preference) {
    .recording i {
      animation: glow 1.6s ease-in-out infinite;
    }
    .emoji button {
      transition: scale var(--quick);
    }
    .emoji button:is(:hover, :focus-visible) {
      scale: 1.16;
    }
    .notice {
      animation: rise 200ms cubic-bezier(0.2, 0.8, 0.3, 1);
    }
  }
  @keyframes glow {
    50% {
      opacity: 0.3;
    }
  }
  @media (width < 53rem) {
    .size {
      display: none;
    }
    aside {
      position: absolute;
      inset: 0;
      z-index: 5;
      inline-size: auto;
      margin: 0;
      padding: inherit;
      border: 0;
      border-radius: 0;
      background: var(--bg);
    }
    .notices {
      inset-block-start: calc(3.5rem + env(safe-area-inset-top));
    }
    header {
      gap: 0.5rem;
    }
    .code {
      display: none;
    }
    main {
      padding-inline: 0.5rem;
    }
    footer {
      grid-template-columns: auto minmax(0, 1fr);
      gap: 0.5rem;
      padding: 0.5rem 0.75rem 0.75rem;
    }
    .controls {
      grid-area: 2 / 1 / auto / -1;
      justify-content: space-between;
      gap: 0.25rem;
    }
    .over {
      inset-block-end: 0.75rem;
      inset-inline: 1rem;
    }
  }
  /* Reactions move into the menu, and phones cannot share their screen. */
  @media (width < 36rem) or ((height < 30rem) and (width < 52rem)) {
    footer :global(.wide-only) {
      display: none;
    }
    .narrow-only {
      display: block;
      margin-block-end: 0.375rem;
      padding-block-end: 0.375rem;
      border-block-end: 1px solid var(--border);
    }
    .compact {
      display: contents;
    }
  }
  /* Six buttons fit next to each other on the smallest phone too. */
  @media (width < 30rem) {
    footer :global(.round) {
      --size: min(3rem, (100vw - 3.75rem) / 6.4);
      inline-size: var(--size);
      block-size: var(--size);
    }
    footer :global(.round.leave) {
      inline-size: calc(var(--size) * 1.33);
    }
  }
  @media (53rem > width >= 36rem) {
    .controls {
      justify-content: center;
      justify-self: center;
      gap: 0.5rem;
    }
  }
  /* A phone on its side keeps everything in one row, so that the picture gets the height. */
  @media (height < 30rem) and (width >= 36rem) {
    header {
      min-block-size: 2.5rem;
    }
    footer {
      grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
      padding-block: 0.375rem 0.5rem;
    }
    footer :global(.round),
    footer :global(.language) {
      block-size: 2.5rem;
      min-block-size: 0;
    }
    footer :global(.round:not(.leave)) {
      inline-size: 2.5rem;
    }
    .controls {
      grid-area: 1 / 2;
      padding: 0.3125rem;
    }
    .end {
      grid-column: 3;
    }
    /* Low enough to show that there is more below. */
    .emoji > button {
      block-size: 2.75rem;
      aspect-ratio: auto;
    }
  }
  /* Fingers need more than the smallest buttons of a low window. */
  @media (height < 30rem) and (width >= 36rem) and (pointer: coarse) {
    footer :global(.round),
    footer :global(.language) {
      block-size: 2.75rem;
    }
    footer :global(.round:not(.leave)) {
      inline-size: 2.75rem;
    }
    .controls {
      padding: 0.25rem;
    }
  }
</style>
