import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { covered, titled } from './attention'
import { economy, FINE, isBad, judge, layer, read, type Health, type Verdict } from './connection'
import { actionFor, type Focus, type Press } from './keys'
import type { Media } from './media.svelte'
import type { Quality } from './protocol'
import { Murmur, Talk } from './talk'

describe('connection quality', () => {
  const good: Health = { rtt: 0.05, loss: 0, up: 1e6, down: 1e6, tcp: false, reduced: false }

  /** Measures every three seconds, `true` for a bad one. */
  const watch = (measured: boolean[], from: Verdict = FINE) =>
    measured.reduce<Verdict[]>((all, bad, i) => {
      all.push(judge(all.at(-1) ?? from, bad, (i + 1) * 3000))
      return all
    }, [])

  it('knows a bad measurement', () => {
    expect(isBad(good)).toBe(false)
    expect(isBad({ ...good, rtt: null })).toBe(false)
    expect(isBad({ ...good, rtt: 0.9 })).toBe(true)
    expect(isBad({ ...good, loss: 0.12 })).toBe(true)
    expect(isBad({ ...good, reduced: true })).toBe(true)
  })

  it('calls a connection weak only after some seconds, and fine again later still', () => {
    expect(watch([true, true, false, true, true]).some((v) => v.weak)).toBe(false)
    expect(watch([true, true, true]).map((v) => v.weak)).toEqual([false, false, true])
    const weak: Verdict = { weak: true, since: null, at: 0 }
    expect(watch([false, false, false, true, false, false], weak).every((v) => v.weak)).toBe(true)
    expect(watch([false, false, false, false, false], weak).at(-1)!.weak).toBe(false)
  })

  it('does not count the time a tab was asleep', () => {
    const first = judge(FINE, true, 1000)
    const later = judge(first, true, 60_000)
    expect(later.weak).toBe(false)
    expect(judge(later, true, 66_000).weak).toBe(true)
  })

  const stats = (over: { sent?: number; lost?: number; packets?: number; room?: number } = {}) => [
    {
      type: 'candidate-pair',
      nominated: true,
      state: 'succeeded',
      localCandidateId: 'me',
      currentRoundTripTime: 0.04,
      bytesSent: over.sent ?? 0,
      bytesReceived: 0,
      availableOutgoingBitrate: over.room ?? 3e6,
    },
    { type: 'local-candidate', id: 'me', protocol: 'tcp' },
    {
      type: 'inbound-rtp',
      packetsLost: over.lost ?? 0,
      packetsReceived: over.packets ?? 0,
    },
    { type: 'outbound-rtp', kind: 'video', qualityLimitationReason: 'bandwidth' },
  ]

  it('reads what happened since the last look', () => {
    expect(read([], null, 0)).toBeNull()
    const first = read(stats({ packets: 1000, lost: 500 }), null, 0)!
    // Losses from before are not news.
    expect(first.health).toMatchObject({ rtt: 0.04, loss: 0, up: 0, tcp: true, reduced: false })
    const next = stats({ sent: 250_000, packets: 1090, lost: 510 })
    expect(read(next, first.totals, 2000)!.health).toMatchObject({ up: 1e6, loss: 0.1 })
    // One lost packet of five is no measurement.
    const few = stats({ packets: 1004, lost: 501 })
    expect(read(few, first.totals, 2000)!.health.loss).toBe(0)
    expect(read(stats({ room: 100_000 }), null, 0)!.health.reduced).toBe(true)
  })

  it('takes the loss others report as well', () => {
    const report = [...stats(), { type: 'remote-inbound-rtp', fractionLost: 0.2 }]
    expect(read(report, null, 0)!.health.loss).toBe(0.2)
  })
})

describe('saving data', () => {
  const of = (...wants: Quality[]) => [...economy(new Map(wants.map((q, i) => [i, q]))).values()]

  it('keeps a decent picture of the largest person only', () => {
    expect(of('high', 'medium', 'low', 'off')).toEqual(['medium', 'low', 'low', 'off'])
    expect(of('high')).toEqual(['medium'])
    expect(of('medium', 'medium', 'medium')).toEqual(['low', 'low', 'low'])
    expect(of('low')).toEqual(['low'])
    expect(of()).toEqual([])
  })

  it('leaves out the full picture of the own camera', () => {
    expect(['q', 'h', 'f'].map((rid) => layer(rid, 3, true).active)).toEqual([true, true, false])
    expect(['q', 'h', 'f'].map((rid) => layer(rid, 3, false).active)).toEqual([true, true, true])
    // Without simulcast there is only one, which must go on.
    expect(layer(undefined, 1, true)).toEqual({ active: true, scale: 2, bitrate: 500_000 })
    expect(layer(undefined, 1, false)).toMatchObject({ scale: 1 })
  })
})

describe('keyboard', () => {
  const press = (over: Partial<Press> & { graph?: boolean }): Press => ({
    key: '',
    code: '',
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    isComposing: false,
    keyCode: 0,
    getModifierState: (key) => key === 'AltGraph' && !!over.graph,
    ...over,
  })
  const action = (over: Parameters<typeof press>[0], focus: Focus = 'free', mac = false) =>
    actionFor(press(over), focus, mac)

  it('knows the shortcuts', () => {
    expect(action({ key: 'd', code: 'KeyD', ctrlKey: true })).toBe('mic')
    expect(action({ key: 'E', code: 'KeyE', ctrlKey: true }, 'typing')).toBe('camera')
    expect(action({ key: 'd', code: 'KeyD', ctrlKey: true, shiftKey: true })).toBeNull()
    expect(action({ key: 'h', code: 'KeyH', altKey: true })).toBe('hand')
    expect(action({ key: 'ç', code: 'KeyC', altKey: true }, 'free', true)).toBe('chat')
    expect(action({ key: ' ', code: 'Space' })).toBe('talk')
  })

  it('stays away from people who type or use the keyboard to press buttons', () => {
    for (const focus of ['typing', 'control', 'layer'] as const) {
      expect(action({ key: ' ', code: 'Space' }, focus)).toBeNull()
    }
    expect(action({ key: '?', code: 'Slash', shiftKey: true }, 'typing')).toBeNull()
    expect(action({ key: '?', code: 'Slash', shiftKey: true }, 'layer')).toBeNull()
    expect(action({ key: 'c', code: 'KeyC', altKey: true }, 'typing')).toBeNull()
    expect(action({ key: ' ', code: 'Space', isComposing: true })).toBeNull()
    // Safari, for the key that confirms a word
    expect(action({ key: ' ', code: 'Space', keyCode: 229 })).toBeNull()
  })

  it('works on Turkish and Cyrillic keyboards', () => {
    // The question mark sits next to the zero there.
    expect(action({ key: '?', code: 'Minus', shiftKey: true })).toBe('help')
    expect(action({ key: 'v', code: 'KeyV' })).toBe('view')
    expect(action({ key: 'v', code: 'KeyV' }, 'typing')).toBeNull()
    expect(action({ key: 'v', code: 'KeyV', ctrlKey: true })).toBeNull()
    // AltGr and E write €.
    expect(action({ key: '€', code: 'KeyE', ctrlKey: true, altKey: true })).toBeNull()
    expect(action({ key: '€', code: 'KeyE', altKey: true, graph: true })).toBeNull()
    // On the F layout ğ sits where others have the E, and E where others have the D.
    expect(action({ key: 'ğ', code: 'KeyE', ctrlKey: true })).toBeNull()
    expect(action({ key: 'e', code: 'KeyD', ctrlKey: true })).toBe('camera')
    expect(action({ key: 'в', code: 'KeyD', ctrlKey: true })).toBe('mic')
  })
})

describe('talking', () => {
  beforeEach(() => void vi.useFakeTimers())
  afterEach(() => void vi.useRealTimers())

  it('keeps the last syllable of push to talk', () => {
    const turns: boolean[] = []
    const talk = new Talk((on) => turns.push(on))
    talk.press()
    talk.press()
    expect(turns).toEqual([true])
    talk.release()
    vi.advanceTimersByTime(100)
    expect(turns).toEqual([true])
    // Pressed again before it was over: it just goes on.
    talk.press()
    vi.advanceTimersByTime(1000)
    expect(turns).toEqual([true])
    talk.release()
    vi.advanceTimersByTime(300)
    expect(turns).toEqual([true, false])
    talk.release()
    vi.advanceTimersByTime(300)
    expect(turns).toHaveLength(2)
  })

  it('does not switch anything after someone else did', () => {
    const turns: boolean[] = []
    const talk = new Talk((on) => turns.push(on))
    talk.press()
    talk.forget()
    talk.release()
    vi.advanceTimersByTime(1000)
    expect(turns).toEqual([true])
  })

  it('notices speech into a microphone that is off, but no cough, and not all the time', () => {
    const murmur = new Murmur()
    let now = 1_000_000
    const hear = (level: number, ms: number) => {
      let told = 0
      for (let t = 0; t < ms; t += 60) if (murmur.hear(level, (now += 60))) told++
      return told
    }
    expect(hear(0.01, 3000)).toBe(0)
    expect(hear(0.5, 300)).toBe(0)
    expect(hear(0.01, 1000)).toBe(0)
    expect(hear(0.5, 5000)).toBe(1)
    hear(0.01, 60_000)
    expect(hear(0.5, 2000)).toBe(1)
  })
})

describe('what waits', () => {
  it('is counted in the title', () => {
    expect(titled('Weekly', 0)).toBe('Weekly')
    expect(titled('Weekly', 3)).toBe('(3) Weekly')
    expect(titled('Weekly', 120)).toBe('(99+) Weekly')
  })

  it('is not covered by the keyboard of a phone', () => {
    expect(covered(800, { height: 800, offsetTop: 0, scale: 1 })).toEqual({ top: 0, bottom: 0 })
    expect(covered(800, { height: 460, offsetTop: 0, scale: 1 })).toEqual({ top: 0, bottom: 340 })
    expect(covered(800, { height: 460, offsetTop: 200, scale: 1 })).toEqual({
      top: 200,
      bottom: 140,
    })
    // Zoomed in, or only the address bar
    expect(covered(800, { height: 400, offsetTop: 0, scale: 2 })).toEqual({ top: 0, bottom: 0 })
    expect(covered(800, { height: 740, offsetTop: 0, scale: 1 })).toEqual({ top: 0, bottom: 0 })
  })
})

/** A phone that can open one camera at a time, and ends the first when a second one opens. */
class Phone {
  asked: any[] = []
  open: FakeTrack | null = null
  most = 0
  broken = new Set<string>()
  hidden = false
  #page = new EventTarget()

  constructor() {
    const page = this
    vi.stubGlobal('matchMedia', () => ({ matches: true }))
    vi.stubGlobal('document', {
      get hidden() {
        return page.hidden
      },
      addEventListener: this.#page.addEventListener.bind(this.#page),
      removeEventListener: this.#page.removeEventListener.bind(this.#page),
    })
    vi.stubGlobal('navigator', {
      mediaDevices: Object.assign(new EventTarget(), {
        getSupportedConstraints: () => ({ noiseSuppression: true }),
        enumerateDevices: async () =>
          ['front', 'back'].map((id) => ({ kind: 'videoinput', deviceId: id, label: id })),
        getUserMedia: (wanted: any) => this.#give(wanted),
      }),
    })
  }

  look(hidden: boolean) {
    this.hidden = hidden
    this.#page.dispatchEvent(new Event('visibilitychange'))
  }

  async #give(wanted: any) {
    this.asked.push(wanted)
    await new Promise((resolve) => setTimeout(resolve, 50))
    const tracks: FakeTrack[] = []
    if (wanted.audio) tracks.push(new FakeTrack('audio', {}))
    if (wanted.video) {
      const { facingMode, deviceId } = wanted.video
      const facing =
        facingMode?.exact ??
        facingMode?.ideal ??
        (deviceId.ideal === 'back' ? 'environment' : 'user')
      if (this.broken.has(facing)) throw new DOMException('', 'OverconstrainedError')
      this.open?.end()
      this.open = new FakeTrack('video', {
        facingMode: facing,
        deviceId: facing === 'user' ? 'front' : 'back',
      })
      tracks.push(this.open)
    }
    return { getTracks: () => tracks } as unknown as MediaStream
  }
}

class FakeTrack extends EventTarget {
  readyState = 'live'
  onended: ((event: Event) => void) | null = null
  enabled = true
  muted = false
  contentHint = ''
  constructor(
    public kind: string,
    public settings: MediaTrackSettings,
  ) {
    super()
  }
  getSettings = () => this.settings
  clone() {
    const copy = new FakeTrack(this.kind, this.settings)
    this.copies.push(copy)
    return copy
  }
  copies: FakeTrack[] = []
  applyConstraints = async () => {}
  stop() {
    this.readyState = 'ended'
  }
  /** The system took it away. */
  end() {
    if (this.readyState === 'ended') return
    this.readyState = 'ended'
    this.onended?.(new Event('ended'))
  }
}

describe('two cameras', () => {
  let phone: Phone
  let media: Media

  beforeEach(async () => {
    vi.useFakeTimers()
    vi.resetModules()
    phone = new Phone()
    const { Media } = await import('./media.svelte')
    media = new Media()
    await done(media.start())
    phone.asked = []
  })
  afterEach(() => {
    media.stop()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })
  const done = async (work: Promise<unknown>) => {
    await vi.advanceTimersByTimeAsync(3000)
    await work
  }

  it('start with the one in front, and take turns', async () => {
    expect(media.facing).toBe('user')
    expect(media.canFlip).toBe(true)
    const first = media.camera!
    const change = media.flip()
    // The first one is closed before the second is asked for, and its last picture stays.
    await vi.advanceTimersByTimeAsync(1)
    expect(first.readyState).toBe('ended')
    expect(media.camera).toBe(first)
    expect(media.flipping).toBe(true)
    await done(change)
    expect(media.facing).toBe('environment')
    expect(media.camera!.readyState).toBe('live')
    expect(phone.asked).toHaveLength(1)
    await done(media.flip())
    expect(media.facing).toBe('user')
    expect(media.cameraOn).toBe(true)
  })

  it('survive impatient fingers', async () => {
    await done(Promise.all([media.flip(), media.flip(), media.flip()]))
    expect(phone.asked).toHaveLength(1)
    expect(media.facing).toBe('environment')
    expect(media.flipping).toBe(false)
  })

  it('stay off when the camera was switched off meanwhile', async () => {
    const change = media.flip()
    await vi.advanceTimersByTimeAsync(10)
    void media.setCamera(false)
    await done(change)
    expect(media.camera).toBeNull()
    expect(phone.open!.readyState).toBe('ended')
    await done(media.setCamera(true))
    expect(media.camera!.readyState).toBe('live')
  })

  it('go back to the one in front when the other does not open', async () => {
    phone.broken.add('environment')
    await done(media.flip())
    expect(media.facing).toBe('user')
    expect(media.flipFailed).toBe('environment')
    expect(media.camera!.readyState).toBe('live')
    expect(media.cameraProblem).toBeNull()
  })

  it('do not carry over to the next meeting', async () => {
    const { settings } = await import('./settings.svelte')
    await done(media.useCamera('back'))
    expect(media.facing).toBe('environment')
    expect(media.cameraId).toBe('back')
    expect(settings.cameraId).toBeNull()
    media.stop()
    await done(media.start())
    expect(media.facing).toBe('user')
  })

  it('come back after the phone was locked', async () => {
    await done(media.flip())
    phone.look(true)
    phone.open!.end()
    await vi.advanceTimersByTimeAsync(5000)
    expect(media.camera).toBeNull()
    expect(media.cameraOn).toBe(true)
    phone.look(false)
    await vi.advanceTimersByTimeAsync(3000)
    expect(media.camera!.readyState).toBe('live')
    expect(media.facing).toBe('environment')
    // A call mutes the track without ending it.
    const track = media.camera as unknown as FakeTrack
    track.muted = true
    phone.look(true)
    phone.look(false)
    await vi.advanceTimersByTimeAsync(3000)
    expect(media.camera).not.toBe(track)
  })

  it('tell everybody about the microphone before it lets sound through', async () => {
    await media.setMic(false)
    const seen: boolean[] = []
    media.onchange = () => seen.push(media.mic!.enabled)
    await media.setMic(true, false)
    expect(seen).toEqual([false])
    expect(media.mic!.enabled).toBe(true)
  })
})

/** Stands in for the one that needs a graphics card. */
const effects: { lens: any; setups: any[]; track: any; stopped: boolean; trouble: any }[] = []
let effectWorks = true
vi.mock('./background/effect', () => ({
  startEffect: async (lens: any, setup: any, trouble: any) => {
    await new Promise((resolve) => setTimeout(resolve, 200))
    if (!effectWorks) throw new Error('no graphics card')
    const effect = {
      lens,
      setups: [setup],
      track: new FakeTrack('video', {}),
      stopped: false,
      trouble,
      set: (next: any) => effect.setups.push(next),
      stop: () => {
        effect.stopped = true
        effect.track.stop()
      },
    }
    effects.push(effect)
    return effect
  },
}))
vi.mock('./background/picture', () => ({ loadPicture: async () => null }))

describe('a background', () => {
  let phone: Phone
  let media: Media
  /** Everything that others could have seen so far */
  let shown: Set<unknown>
  let settings: typeof import('./settings.svelte').settings

  const wait = (ms = 3000) => vi.advanceTimersByTimeAsync(ms)
  const done = async (work: Promise<unknown>) => {
    await wait()
    await work
  }
  const raw = () => [...shown].filter((t) => t && !effects.some((e) => e.track === t))

  beforeEach(async () => {
    vi.useFakeTimers()
    vi.resetModules()
    effects.length = 0
    effectWorks = true
    shown = new Set()
    phone = new Phone()
    ;({ settings } = await import('./settings.svelte'))
    const { Media } = await import('./media.svelte')
    media = new Media()
    media.onchange = () => shown.add(media.camera)
  })
  afterEach(() => {
    media.stop()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('is there before the first picture is', async () => {
    settings.background = 'strong'
    const start = media.start()
    await wait(100)
    expect(media.camera).toBeNull()
    expect(media.preparing).toBe(true)
    await done(start)
    expect(media.preparing).toBe(false)
    expect(media.camera).toBe(effects[0]!.track)
    expect(media.camera!.contentHint).toBe('motion')
    expect(effects[0]!.setups[0].choice).toBe('strong')
    expect(raw()).toEqual([])
  })

  it('hides the room from the moment it is chosen', async () => {
    await done(media.start())
    const before = media.camera as unknown as FakeTrack
    shown.clear()
    const change = media.setBackground('night')
    expect(media.camera).toBeNull()
    // What others saw is over for good, while the camera itself stays open.
    expect(before.readyState).toBe('ended')
    await done(change)
    expect(raw()).toEqual([])
    expect(media.camera).toBe(effects[0]!.track)
    expect(effects[0]!.lens.readyState).toBe('live')
    expect(phone.asked).toHaveLength(1)
    expect(settings.background).toBe('night')
  })

  it('changes without an interruption, and goes away again', async () => {
    settings.background = 'soft'
    await done(media.start())
    const { camera } = media
    await done(media.setBackground('aurora'))
    expect(media.camera).toBe(camera)
    expect(effects).toHaveLength(1)
    expect(effects[0]!.setups.at(-1).choice).toBe('aurora')
    await done(media.setBackground('none'))
    expect(effects[0]!.stopped).toBe(true)
    expect(media.camera).toBe(effects[0]!.lens)
    expect(media.camera!.readyState).toBe('live')
  })

  it('lets go of the camera when it is switched off, ready or not', async () => {
    settings.background = 'strong'
    await done(media.start())
    await done(media.setCamera(false))
    expect(effects[0]!.stopped).toBe(true)
    expect(effects[0]!.lens.readyState).toBe('ended')
    void media.setCamera(true)
    await wait(100)
    const second = phone.open!
    void media.setCamera(false)
    expect(second.readyState).toBe('ended')
    await wait()
    expect(media.camera).toBeNull()
    expect(media.preparing).toBe(false)
    expect(effects.every((e) => e.stopped)).toBe(true)
  })

  it('that does not work turns the camera off instead of showing the room', async () => {
    effectWorks = false
    settings.background = 'strong'
    await done(media.start())
    expect(raw()).toEqual([])
    expect(media.camera).toBeNull()
    expect(media.cameraOn).toBe(false)
    expect(media.backgroundProblem).toBe('failed')
    expect(phone.open!.readyState).toBe('ended')
    // The switch itself was not touched, and neither was the choice.
    expect(settings.cameraOn).toBe(true)
    expect(settings.background).toBe('strong')
    await done(media.showRoom())
    expect(media.camera!.readyState).toBe('live')
    expect(media.backgroundProblem).toBeNull()
    expect(settings.background).toBe('none')
  })

  it('gets one more try when it breaks, and is too slow only once', async () => {
    settings.background = 'strong'
    await done(media.start())
    effects[0]!.trouble('failed')
    await wait()
    expect(media.camera).toBe(effects[1]!.track)
    expect(effects[0]!.stopped).toBe(true)
    effects[1]!.trouble('failed')
    await wait()
    expect(media.cameraOn).toBe(false)
    expect(media.backgroundProblem).toBe('failed')
    await done(media.setCamera(true))
    expect(media.backgroundProblem).toBeNull()
    effects.at(-1)!.trouble('slow')
    await wait()
    expect(media.cameraOn).toBe(false)
    expect(media.backgroundProblem).toBe('slow')
    expect(raw()).toEqual([])
  })

  it('comes along to the other camera, and back after a lock', async () => {
    settings.background = 'strong'
    await done(media.start())
    await done(media.flip())
    expect(media.facing).toBe('environment')
    expect(effects[0]!.stopped).toBe(true)
    expect(effects[1]!.lens).toBe(phone.open)
    expect(media.camera).toBe(effects[1]!.track)
    phone.look(true)
    phone.open!.end()
    await wait()
    expect(media.camera).toBeNull()
    phone.look(false)
    await wait()
    expect(media.camera).toBe(effects.at(-1)!.track)
    expect(raw()).toEqual([])
  })

  it('blurs when the own picture is gone', async () => {
    settings.background = 'picture'
    await done(media.start())
    expect(effects[0]!.setups[0].choice).toBe('strong')
  })
})
