import { SvelteMap } from 'svelte/reactivity'
import { Files } from './files.svelte'
import { economy, FINE, isBad, judge, layer, read, type Health, type Totals } from './connection'
import { archive, merge, overlaps } from './history'
import { manages, messageFor, type Action } from './hosting'
import { reachable } from './ice'
import { Looks } from './looks.svelte'
import type { Media } from './media.svelte'
import type {
  Blocked,
  Chat,
  ClientMessage,
  Features,
  Hello,
  InterpreterState,
  Knock,
  Line,
  MailState,
  PeerId,
  Person,
  Power,
  Quality,
  Refusal,
  RoomInfo,
  ServerMessage,
  Slot,
  Track,
  Uplink,
} from './protocol'
import { still } from './still'

export type Status = 'idle' | 'joining' | 'waiting' | 'live' | 'reconnecting' | 'over'

export type CallEvent =
  | { kind: 'joined' | 'left'; person: Person }
  | { kind: 'hand' | 'recording'; person: Person }
  | { kind: 'chat'; chat: Chat }
  | { kind: 'knock'; name: string }
  /** `by` is empty when guests may not use it at all, and null when it happened while offline */
  | { kind: 'stopped'; what: Power; by: string | null }
  | { kind: 'asked'; what: Power; by: string }
  /** Somebody tried to turn on what a host does not allow */
  | { kind: 'notAllowed'; what: Power }
  /** A host's own action was sent */
  | { kind: 'done'; action: Action; person: Person }
  | { kind: 'mutedAll' | 'loweredHands' }
  | { kind: 'chatDeleted'; id: number }
  /** An AI asks to look, and this person has to decide */
  | { kind: 'look'; by: string; screen: boolean }
  /** An AI got a picture of somebody */
  | { kind: 'looked'; agent: PeerId; by: string; person: Person; screen: boolean }
  | { kind: 'notes' }
  /** The network lets no sound or pictures through */
  | { kind: 'blocked' }

type Device = Exclude<Power, 'chat'>
const DEVICES: Device[] = ['mic', 'camera', 'screen']

/** What a page needs to sit down in the very same seat again */
export interface Seat {
  resume: string
  hello: Hello
  /** What the server knew to be on */
  had: Record<Device, boolean>
}

export interface Reaction {
  key: number
  id: PeerId
  emoji: string
}

interface Notes {
  busy: boolean
  text: string | null
  error: string | null
  /** They came, and nobody has seen them yet */
  fresh: boolean
}
const noNotes = (): Notes => ({ busy: false, text: null, error: null, fresh: false })

const noMail = (): MailState => ({ state: 'off', address: null, error: null })

const MAX_LINES = 1000
const MAX_CHAT = 500
const SCREEN_BITRATE = 2_500_000
const PING_EVERY = 10_000
/** The server answers pings, so silence means the connection is dead. */
const SILENCE = 25_000
const GIVE_UP = 120_000
const BLOCKED_AFTER = 2
const MEASURE_EVERY = 3000
/** A new connection first has to find out how much fits through. */
const WARM_UP = 10_000

/** A meeting as this browser sees it: signaling, media and everything the server reports. */
export class Call {
  status = $state<Status>('idle')
  /** Why the call is over, or why the last attempt to join was turned down */
  reason = $state<Refusal | 'left' | 'offline' | null>(null)
  me = $state<PeerId>(0)
  room = $state<RoomInfo | null>(null)
  people = $state<Person[]>([])
  lines = $state<Line[]>([])
  chat = $state<Chat[]>([])
  features = $state<Features>({
    speech: false,
    transcripts: false,
    text: false,
    mail: false,
    files: 0,
  })
  knocking = $state<Knock[]>([])
  /** Who may not come back. Only hosts know */
  blocked = $state<Blocked[]>([])
  /** Names and terms, one per line. Only hosts know */
  glossary = $state('')
  speaking = $state<PeerId[]>([])
  reactions = $state<Reaction[]>([])
  notes = $state<Notes>(noNotes())
  mail = $state.raw<MailState>(noMail())
  agentKey = $state<string | null>(null)
  /** This page was loaded again in the middle of the meeting */
  returned = $state(false)
  /** While waiting at the door: whether somebody is there who could open it */
  attended = $state(true)
  /** The person a dialog is open about */
  asking = $state<{ action: 'remove' | 'rename'; id: PeerId } | null>(null)
  /** How loud people are in this browser only. Missing means as they come */
  readonly hearing = new SvelteMap<PeerId, { volume: number; muted: boolean }>()
  /** AIs that want to see one picture */
  readonly looks: Looks
  readonly files: Files
  /** The last measurement of the connection */
  health = $state.raw<Health | null>(null)
  /** The connection has been bad for a while */
  weak = $state(false)
  /** Smaller pictures in both directions, until this meeting is over */
  saving = $state(false)
  readonly interpreters = new SvelteMap<PeerId, { state: InterpreterState | null; same: boolean }>()
  /** Incoming tracks, by person and kind */
  readonly streams = new SvelteMap<string, MediaStream>()

  /** Goes with every request for a file */
  pass = ''
  onevent: (event: CallEvent) => void = () => {}
  /** Helps to reach a server behind a home router */
  stun: string | null = null

  readonly self = $derived(this.people.find((p) => p.id === this.me))
  /** Hosts and co-hosts. Only a real host can end the meeting and choose co-hosts */
  readonly isHost = $derived(this.self?.role === 'host' || this.self?.role === 'cohost')
  readonly owns = $derived(this.self?.role === 'host')
  readonly others = $derived(this.people.filter((p) => p.id !== this.me))

  #media: Media
  #recording = false
  #url = ''
  #hello: Hello | null = null
  #resume: string | undefined
  /** Whether the server has let us in since `join` */
  #seated = false
  /** From the page before a reload */
  #had: Seat['had'] | undefined
  #socket: WebSocket | null = null
  #pc: RTCPeerConnection | null = null
  /** Media connections that failed in a row */
  #blocked = 0
  #uplink: Uplink | null = null
  #slots: Slot[] = []
  #byMid = new Map<string, MediaStream>()
  /** Offers are handled one after the other */
  #work: Promise<void> = Promise.resolve()
  #ping = 0
  #retry = 0
  #heard = 0
  #lostAt = 0
  #attempt = 0
  #want = new Map<PeerId, Quality>()
  /** Every place that shows someone's camera: tiles, and the mini window */
  #shown = new Map<object, { id: PeerId; quality: Quality }>()
  #wantTimer = 0
  #reactionKey = 0
  #measuring = 0
  #connectedAt = 0
  #totals: Totals | null = null
  #verdict = FINE

  constructor(media: Media) {
    this.#media = media
    this.files = new Files(this)
    this.looks = new Looks(
      async (screen) => {
        const track = screen
          ? media.screen?.getVideoTracks()[0]
          : media.cameraOn
            ? media.camera
            : null
        return track ? still(track, screen ? 'screen' : 'camera') : null
      },
      (token, image) => this.send({ type: 'looked', token, image }),
    )
  }

  stream(id: PeerId, track: Track): MediaStream | undefined {
    return this.streams.get(`${id}:${track}`)
  }

  /** With a seat it goes on where the page before a reload was. */
  join(room: string, hello: Hello, seat?: Seat) {
    const url = `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/rooms/${room}/ws`
    if (url !== this.#url) this.#forget()
    this.#url = url
    this.#hello = hello
    this.#resume = seat?.resume
    this.#had = seat?.had
    this.#seated = false
    this.returned = !!seat
    this.#lostAt = 0
    this.reason = null
    this.status = 'joining'
    this.asking = null
    this.hearing.clear()
    this.#media.onchange = () => this.#mediaChanged()
    this.#media.allows = (what) => {
      const inside = this.status === 'live' || this.status === 'reconnecting'
      if (!inside || this.self?.may[what] !== false) return true
      this.onevent({ kind: 'notAllowed', what })
      return false
    }
    this.#connect()
  }

  leave() {
    this.send({ type: 'leave' })
    this.#finish('left')
  }

  get seat(): Seat | null {
    const { self } = this
    if (!self || !this.#resume || !this.#hello) return null
    // The rest is a secret, or this browser knows it anyway.
    const { name, lang, spoken, interpret, captions } = this.#hello
    const { mic, camera, screen } = self
    return {
      resume: this.#resume,
      hello: { name, lang, spoken, interpret, captions },
      had: { mic, camera, screen },
    }
  }

  /** Nothing of one meeting may show up in the next. */
  #forget() {
    this.me = 0
    this.room = null
    this.people = []
    this.lines = []
    this.chat = []
    this.notes = noNotes()
    this.mail = noMail()
    this.agentKey = null
    this.knocking = []
    this.blocked = []
    this.glossary = ''
    this.reactions = []
    this.attended = true
    this.saving = false
    this.interpreters.clear()
    this.looks.forget()
    this.files.stop()
    this.files.prune()
    this.#want.clear()
    this.#recording = false
  }

  /** Returns whether it went out. Without a connection it is lost, and whoever wrote it has to know. */
  send(message: ClientMessage): boolean {
    if (this.#socket?.readyState !== WebSocket.OPEN) return false
    this.#socket.send(JSON.stringify(message))
    return true
  }

  /** Says how large someone's video is shown in one place, so the server sends no more than that. */
  want(place: object, id: PeerId, quality: Quality) {
    if (quality === 'off') this.#shown.delete(place)
    else this.#shown.set(place, { id, quality })
    const all = [...this.#shown.values()].filter((s) => s.id === id).map((s) => s.quality)
    this.#wantMost(id, (['high', 'medium', 'low'] as const).find((q) => all.includes(q)) ?? 'off')
  }

  #wantMost(id: PeerId, quality: Quality) {
    if (this.#want.get(id) === quality) return
    this.#want.set(id, quality)
    clearTimeout(this.#wantTimer)
    this.#wantTimer = window.setTimeout(() => this.#sendWants(), 150)
  }

  /** Asks for small pictures, and sends no large one. */
  saveData(on: boolean) {
    this.saving = on
    this.#sendWants()
    this.#work = this.#work.then(() => this.#shapeUplink()).catch(() => {})
  }

  setLanguage(lang: string, spoken: string | undefined, interpret: boolean) {
    if (this.#hello) Object.assign(this.#hello, { lang, spoken, interpret })
    this.interpreters.clear()
    this.send({ type: 'language', lang, spoken, interpret })
  }

  setCaptions(on: boolean) {
    if (this.#hello) this.#hello.captions = on
    this.send({ type: 'captions', on })
  }

  /** Tells everybody that this browser records the meeting. */
  setRecording(on: boolean) {
    this.#recording = on
    this.#sendMedia()
  }

  /** Does something about somebody, or opens the dialog for it. */
  act(action: Action, person: Person) {
    const message = messageFor(action, person)
    if (message) {
      if (this.send(message)) this.onevent({ kind: 'done', action, person })
    } else if (action === 'remove' || action === 'rename') {
      this.asking = { action, id: person.id }
    }
  }

  remove(person: Person, block: boolean) {
    if (!this.send({ type: 'remove', id: person.id, block })) return
    this.onevent({ kind: 'done', action: 'remove', person })
  }

  muteAll() {
    if (this.send({ type: 'stop', what: 'mic' })) this.onevent({ kind: 'mutedAll' })
  }

  lowerHands() {
    if (this.send({ type: 'lowerHand' })) this.onevent({ kind: 'loweredHands' })
  }

  setRules(change: Partial<Pick<RoomInfo, 'locked' | 'lobby' | 'allowed'>>) {
    if (!this.room) return
    const { locked, lobby, allowed } = this.room
    this.send({ type: 'settings', locked, lobby, allowed, ...change })
  }

  rename(name: string) {
    if (this.#hello) this.#hello.name = name
    this.send({ type: 'rename', name })
  }

  /** Between 0 and 1, for this browser only. */
  loudness(id: PeerId) {
    const own = this.hearing.get(id)
    return own?.muted ? 0 : (own?.volume ?? 1)
  }

  askNotes() {
    if (this.send({ type: 'notes' })) this.notes = { ...this.notes, busy: true, error: null }
  }

  // ---- Signaling ---------------------------------------------------------------------------

  #connect() {
    this.#closeConnection()
    const socket = new WebSocket(this.#url)
    this.#socket = socket
    this.#heard = Date.now()
    socket.onopen = () => {
      this.send({ type: 'join', ...this.#hello!, resume: this.#resume })
      this.#ping = window.setInterval(() => {
        if (Date.now() - this.#heard > SILENCE) this.#lost(socket)
        else this.send({ type: 'ping' })
      }, PING_EVERY)
    }
    socket.onmessage = (event) => {
      if (socket !== this.#socket) return
      this.#heard = Date.now()
      this.#receive(JSON.parse(event.data))
    }
    socket.onclose = () => this.#lost(socket)
  }

  #lost(socket: WebSocket | null) {
    if (socket !== this.#socket || this.status === 'over' || this.status === 'idle') return
    this.#closeConnection()
    this.#lostAt ||= Date.now()
    if (!this.#seated && this.status === 'joining' && this.#attempt >= 2) {
      return this.#finish('offline')
    }
    if (Date.now() - this.#lostAt > GIVE_UP) return this.#finish('offline')
    if (this.#seated) this.status = 'reconnecting'
    const wait = Math.min(500 * 2 ** this.#attempt++, 8000)
    clearTimeout(this.#retry)
    this.#retry = window.setTimeout(() => this.#connect(), wait)
  }

  /** Tries again right away, for example when the device comes back online. */
  reconnectNow() {
    if (this.status !== 'reconnecting') return
    clearTimeout(this.#retry)
    this.#connect()
  }

  /** The page closes or loads again. Otherwise the others look at a frozen picture for a while. */
  away() {
    if (this.status === 'live') this.send({ type: 'away' })
  }

  /** The browser kept this page aside and shows it again. Its connections did not survive that. */
  revive() {
    if (this.status === 'idle' || this.status === 'over') return
    if (this.status === 'live') this.status = 'reconnecting'
    clearTimeout(this.#retry)
    this.#connect()
  }

  #closeConnection() {
    clearInterval(this.#ping)
    clearInterval(this.#measuring)
    this.#totals = null
    this.#verdict = FINE
    this.health = null
    this.weak = false
    const socket = this.#socket
    this.#socket = null
    socket?.close()
    const pc = this.#pc
    this.#pc = null
    pc?.close()
    this.#uplink = null
    this.#slots = []
    this.#byMid.clear()
    this.streams.clear()
  }

  #finish(reason: Refusal | 'left' | 'offline') {
    clearTimeout(this.#retry)
    this.#closeConnection()
    this.reason = reason
    this.status = 'over'
    this.#attempt = 0
    this.speaking = []
    this.looks.forget()
    this.files.stop()
    this.#media.onchange = () => {}
    this.#media.allows = () => true
    this.asking = null
  }

  #receive(message: ServerMessage) {
    switch (message.type) {
      case 'waiting':
        this.status = 'waiting'
        this.attended = message.attended
        // The line works again, so the next time it drops counts from the start.
        this.#attempt = 0
        this.#lostAt = 0
        break
      case 'refused':
      case 'removed':
        this.#finish(message.reason)
        break
      case 'welcome': {
        // A restarted server gives the same numbers to others, so only the seat tells.
        const same = message.resume === this.#resume
        // What the server knew before the connection broke
        const before = same ? (this.#seated ? this.self : this.#had) : undefined
        // A new seat can mean a new meeting, where the same ids belong to others.
        if (!same) this.looks.forget()
        if (!same && !overlaps(this.lines, message.lines) && !overlaps(this.chat, message.chat)) {
          const { me } = this
          this.lines = archive(this.lines)
          this.chat = archive(this.chat).map((c) => ({
            ...c,
            from: c.from === me ? message.id : -Math.abs(c.from),
          }))
          this.hearing.clear()
          this.asking = null
        }
        this.me = message.id
        this.looks.drop()
        this.looks.keep(message.people.map((p) => p.id))
        this.#resume = message.resume
        this.pass = message.pass
        this.#seated = true
        this.room = message.room
        this.people = message.people
        this.lines = merge(this.lines, message.lines, MAX_LINES)
        this.chat = merge(this.chat, message.chat, MAX_CHAT)
        this.files.prune()
        // The answer may have been lost on the way.
        this.notes.busy = false
        if (!this.isHost) this.agentKey = null
        this.features = message.features
        this.mail = message.mail
        this.knocking = message.knocking
        this.blocked = message.blocked
        this.glossary = message.glossary
        this.interpreters.clear()
        this.speaking = []
        this.#followRules(before)
        this.status = 'live'
        this.#attempt = 0
        this.#lostAt = 0
        this.#newConnection()
        this.#sendMedia()
        this.#sendWants()
        break
      }
      case 'offer':
        this.#uplink = message.uplink
        this.#work = this.#work
          .then(() => this.#answer(message.sdp))
          .catch((error) => console.warn('Could not answer the offer', error))
        break
      case 'slots':
        this.#slots = message.slots
        this.#mapStreams()
        break
      case 'person':
        this.#person(message)
        break
      case 'left': {
        const person = this.people.find((p) => p.id === message.id)
        this.people = this.people.filter((p) => p.id !== message.id)
        this.interpreters.delete(message.id)
        this.#want.delete(message.id)
        this.hearing.delete(message.id)
        if (this.asking?.id === message.id) this.asking = null
        this.looks.keep(this.people.map((p) => p.id))
        if (person) this.onevent({ kind: 'left', person })
        break
      }
      case 'room':
        this.room = message
        break
      case 'speaking':
        this.speaking = message.ids
        break
      case 'interpreter':
        this.interpreters.set(message.speaker, { state: message.state, same: message.same })
        break
      case 'line':
        upsert(this.lines, message, MAX_LINES)
        break
      case 'chat': {
        const isNew = upsert(this.chat, message, MAX_CHAT)
        if (isNew) this.files.prune()
        if (isNew && message.from !== this.me) this.onevent({ kind: 'chat', chat: message })
        break
      }
      case 'reaction': {
        const key = ++this.#reactionKey
        this.reactions.push({ key, id: message.id, emoji: message.emoji })
        setTimeout(() => (this.reactions = this.reactions.filter((r) => r.key !== key)), 4000)
        break
      }
      case 'knocking': {
        const known = new Set(this.knocking.map((k) => k.id))
        const fresh = message.people.find((k) => !known.has(k.id))
        this.knocking = message.people
        if (fresh) this.onevent({ kind: 'knock', name: fresh.name })
        break
      }
      case 'stopped': {
        const { what, by } = message
        if (what === 'chat' || !this.#isOn(what)) break
        this.#turnOff(what)
        this.onevent({ kind: 'stopped', what, by })
        break
      }
      case 'asked':
        this.onevent({ kind: 'asked', what: message.what, by: message.by })
        break
      case 'chatDeleted':
        this.chat = this.chat.filter((c) => c.id !== message.id)
        this.files.prune()
        this.onevent({ kind: 'chatDeleted', id: message.id })
        break
      case 'blockedList':
        this.blocked = message.people
        break
      case 'glossary':
        this.glossary = message.text
        break
      case 'look': {
        const { type: _, ...look } = message
        if (this.looks.asked(look)) this.onevent({ kind: 'look', by: look.by, screen: look.screen })
        break
      }
      case 'lookOver':
        this.looks.over(message.token)
        break
      case 'looked': {
        const { agent, by, id, screen } = message
        const person = this.people.find((p) => p.id === id)
        if (id === this.me) this.looks.show(screen)
        if (person) this.onevent({ kind: 'looked', agent, by, person, screen })
        break
      }
      case 'notes':
        this.notes = {
          busy: false,
          text: message.text ?? this.notes.text,
          error: message.error,
          fresh: !!message.text,
        }
        if (message.text) this.onevent({ kind: 'notes' })
        break
      case 'mail': {
        const { type: _, ...mail } = message
        this.mail = mail
        break
      }
      case 'agentKey':
        this.agentKey = message.key
        break
      case 'pong':
        break
    }
  }

  #isOn(what: Device) {
    const { micOn, cameraOn, screen } = this.#media
    return { mic: micOn, camera: cameraOn, screen: !!screen }[what]
  }

  #turnOff(what: Device) {
    if (what === 'mic') void this.#media.setMic(false, false)
    else if (what === 'camera') void this.#media.setCamera(false, false)
    else this.#media.stopScreen()
  }

  /**
   * On arrival. What guests may not use starts switched off, without a word: the buttons say so.
   * After a lost connection, what the server no longer knows as on was turned off by a host in the
   * meantime, and must not come back by itself.
   */
  #followRules(before: Seat['had'] | undefined) {
    const self = this.self
    if (!self) return
    for (const what of DEVICES) {
      if (!this.#isOn(what)) continue
      const missed = !!before?.[what] && !self[what]
      if (self.may[what] && !missed) continue
      this.#turnOff(what)
      if (missed) this.onevent({ kind: 'stopped', what, by: null })
    }
  }

  #person(message: { type: 'person' } & Person) {
    const { type: _, ...person } = message
    const index = this.people.findIndex((p) => p.id === person.id)
    if (index < 0) {
      this.people.push(person)
      if (person.id !== this.me) this.onevent({ kind: 'joined', person })
      return
    }
    const before = this.people[index]!
    if (person.hand && !before.hand && person.id !== this.me) {
      this.onevent({ kind: 'hand', person })
    }
    if (person.recording && !before.recording && person.id !== this.me) {
      this.onevent({ kind: 'recording', person })
    }
    this.people[index] = person
    if (person.id === this.me && manages(before) && !manages(person)) {
      // Not a co-host any more, so none of this is kept up to date.
      this.knocking = []
      this.blocked = []
      this.glossary = ''
      this.agentKey = null
    }
  }

  #sendWants() {
    const want = this.saving ? economy(this.#want) : this.#want
    if (this.status === 'live') this.send({ type: 'view', want: [...want] })
  }

  // ---- Media -------------------------------------------------------------------------------

  #newConnection() {
    const iceServers = this.stun ? [{ urls: `stun:${this.stun}` }] : []
    const pc = new RTCPeerConnection({ bundlePolicy: 'max-bundle', iceServers })
    this.#pc = pc
    this.#connectedAt = 0
    clearInterval(this.#measuring)
    this.#measuring = window.setInterval(() => void this.#measure(pc), MEASURE_EVERY)
    pc.ontrack = (event) => {
      const mid = event.transceiver.mid
      if (!mid) return
      // Live calls need the smallest buffer the network allows.
      if ('jitterBufferTarget' in event.receiver) event.receiver.jitterBufferTarget = 0
      this.#byMid.set(mid, new MediaStream([event.track]))
      this.#mapStreams()
    }
    // The server's router only lets in who the server wrote to first, so it needs our address.
    pc.onicecandidate = ({ candidate }) => {
      if (pc === this.#pc && candidate && reachable(candidate)) {
        this.send({ type: 'candidate', candidate: candidate.candidate })
      }
    }
    pc.onconnectionstatechange = () => {
      if (pc !== this.#pc) return
      if (pc.connectionState === 'connected') {
        this.#blocked = 0
        this.#connectedAt ||= Date.now()
      }
      if (pc.connectionState !== 'failed') return
      // Chat and captions still work without sound, so do not reconnect forever.
      if (++this.#blocked < BLOCKED_AFTER) this.#lost(this.#socket)
      else this.onevent({ kind: 'blocked' })
    }
  }

  #mapStreams() {
    const now = new Map<string, MediaStream>()
    for (const slot of this.#slots) {
      const stream = this.#byMid.get(slot.mid)
      if (stream && slot.id !== null && slot.track) now.set(`${slot.id}:${slot.track}`, stream)
    }
    for (const key of [...this.streams.keys()]) if (!now.has(key)) this.streams.delete(key)
    for (const [key, stream] of now) {
      if (this.streams.get(key) !== stream) this.streams.set(key, stream)
    }
  }

  async #answer(sdp: string) {
    const pc = this.#pc
    if (!pc) return
    await pc.setRemoteDescription({ type: 'offer', sdp })
    for (const transceiver of pc.getTransceivers()) {
      const sends = Object.values(this.#uplink ?? {}).includes(transceiver.mid!)
      transceiver.direction = sends ? 'sendonly' : 'recvonly'
    }
    await this.#attachTracks()
    await pc.setLocalDescription(await pc.createAnswer())
    await this.#shapeUplink()
    this.send({ type: 'answer', sdp: pc.localDescription!.sdp })
  }

  #sender(track: keyof Uplink): RTCRtpSender | undefined {
    const mid = this.#uplink?.[track]
    return this.#pc?.getTransceivers().find((t) => t.mid !== null && t.mid === mid)?.sender
  }

  async #attachTracks() {
    const screen = this.#media.screen
    const tracks: Record<keyof Uplink, MediaStreamTrack | null> = {
      mic: this.#media.mic,
      camera: this.#media.cameraOn ? this.#media.camera : null,
      screen: screen?.getVideoTracks()[0] ?? null,
      screenAudio: screen?.getAudioTracks()[0] ?? null,
    }
    for (const [name, track] of Object.entries(tracks)) {
      const sender = this.#sender(name as keyof Uplink)
      if (sender && sender.track !== track) await sender.replaceTrack(track)
    }
  }

  async #shapeUplink() {
    const camera = this.#sender('camera')
    if (camera) {
      const parameters = camera.getParameters()
      const { encodings } = parameters
      for (const encoding of encodings) {
        const { active, scale, bitrate } = layer(encoding.rid, encodings.length, this.saving)
        encoding.active = active
        encoding.scaleResolutionDownBy = scale
        encoding.maxBitrate = bitrate
      }
      await camera.setParameters(parameters).catch(() => {})
    }
    const screen = this.#sender('screen')
    if (screen) {
      const parameters = screen.getParameters()
      parameters.degradationPreference = 'maintain-resolution'
      for (const encoding of parameters.encodings) encoding.maxBitrate = SCREEN_BITRATE
      await screen.setParameters(parameters).catch(() => {})
    }
  }

  #mediaChanged() {
    this.#work = this.#work
      .then(() => this.#attachTracks())
      .catch((error) => console.warn('Could not switch a track', error))
    this.#sendMedia()
  }

  #sendMedia() {
    const { micOn, mic, cameraOn, camera, screen } = this.#media
    this.send({
      type: 'media',
      mic: micOn && !!mic,
      camera: cameraOn && !!camera,
      screen: !!screen,
      recording: this.#recording,
    })
  }

  /** Looks at the connection, and tells the others when it stays bad. */
  async #measure(pc: RTCPeerConnection) {
    const now = Date.now()
    if (!this.#connectedAt || now - this.#connectedAt < 1000) return
    const report = await pc.getStats().catch(() => null)
    if (!report || pc !== this.#pc) return
    const found = read(report.values(), this.#totals, now)
    if (!found) return
    this.#totals = found.totals
    this.health = found.health
    if (now - this.#connectedAt < WARM_UP) return
    const bad = pc.connectionState === 'disconnected' || isBad(found.health)
    this.#verdict = judge(this.#verdict, bad, now)
    this.weak = this.#verdict.weak
    // The server remembers it across a reconnect, so its word is what to compare with.
    if (this.self && this.self.weak !== this.weak) this.send({ type: 'weak', on: this.weak })
  }
}

/** Replaces the item with the same id, or adds it. Returns whether it was new. */
function upsert<T extends { id: number }>(list: T[], item: T, max: number): boolean {
  const index = list.findLastIndex((old) => old.id === item.id)
  if (index >= 0) {
    list[index] = item
    return false
  }
  list.push(item)
  if (list.length > max) list.shift()
  return true
}
