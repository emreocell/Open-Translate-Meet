import type { Background } from './background/choices'
import type { Effect } from './background/effect'
import type { Setup } from './background/painter'
import type { Trouble } from './background/perform'
import type { Power } from './protocol'
import { settings } from './settings.svelte'
import { Murmur } from './talk'
import type { Theme } from './themes'
import { touch } from './touch'

export type MediaProblem = 'denied' | 'missing' | 'busy' | 'insecure'
/** The camera above the screen, or the one on the back of a phone */
export type Facing = 'user' | 'environment'
type Kind = 'mic' | 'camera'

/** Phones need a moment to let go of one camera before they open the other. */
const BREATH = 400
/** Coming back to the app, a camera often wakes up by itself. */
const WAKE = 1000

function problemOf(error: unknown): MediaProblem {
  const name = error instanceof DOMException ? error.name : ''
  if (name === 'NotAllowedError' || name === 'SecurityError') return 'denied'
  if (name === 'NotFoundError' || name === 'OverconstrainedError') return 'missing'
  return 'busy'
}

const facingOf = (track: MediaStreamTrack): Facing | null => {
  const facing = track.getSettings().facingMode
  return facing === 'user' || facing === 'environment' ? facing : null
}

/** Reports how loud a track is, 0 to 1, until the returned function is called. */
function listen(track: MediaStreamTrack, report: (loudness: number) => void): () => void {
  const context = new AudioContext()
  const analyser = context.createAnalyser()
  analyser.fftSize = 512
  context.createMediaStreamSource(new MediaStream([track])).connect(analyser)
  const samples = new Float32Array(analyser.fftSize)
  const timer = setInterval(() => {
    // Without a click since the page loaded, a browser may let it sleep.
    if (context.state === 'suspended' && navigator.userActivation?.hasBeenActive) {
      void context.resume()
    }
    analyser.getFloatTimeDomainData(samples)
    const power = samples.reduce((sum, s) => sum + s * s, 0) / samples.length
    report(Math.min(1, Math.sqrt(power) * 7))
  }, 60)
  return () => {
    clearInterval(timer)
    void context.close()
  }
}

/** This device's camera, microphone and screen. */
export class Media {
  mic = $state.raw<MediaStreamTrack | null>(null)
  /** What others see: the camera, or what its background made of it */
  camera = $state.raw<MediaStreamTrack | null>(null)
  screen = $state.raw<MediaStream | null>(null)
  micOn = $state(settings.micOn)
  cameraOn = $state(settings.cameraOn)
  micProblem = $state<MediaProblem | null>(null)
  cameraProblem = $state<MediaProblem | null>(null)
  /** The background is on its way. Until then nobody sees anything */
  preparing = $state(false)
  /** The background stopped, and the camera with it: a room is never shown by accident */
  backgroundProblem = $state<Trouble | null>(null)
  devices = $state.raw<MediaDeviceInfo[]>([])
  /** 0 to 1, while a meter is watching */
  level = $state(0)
  /** Which way the camera looks. Only a picture of oneself is shown mirrored */
  facing = $state<Facing>('user')
  flipping = $state(false)
  /** The camera that did not open, so that the one before it is back */
  flipFailed = $state<Facing | null>(null)
  readonly canFlip = $derived(
    touch && this.devices.filter((d) => d.kind === 'videoinput' && d.deviceId).length > 1,
  )
  readonly canShare = !!navigator.mediaDevices?.getDisplayMedia
  readonly canQuiet = !!navigator.mediaDevices?.getSupportedConstraints().noiseSuppression

  /** Runs whenever a track was swapped or switched. */
  onchange: () => void = () => {}
  /** Whether the meeting lets this be turned on right now. Says why when it does not */
  allows: (what: Exclude<Power, 'chat'>) => boolean = () => true
  /** What the camera itself sees. With a background this leaves the class only to get one */
  #lens = $state.raw<MediaStreamTrack | null>(null)
  /** Always made from `#lens` */
  #effect: Effect | null = null
  #theme: Theme = 'sky'
  #calm = matchMedia('(prefers-reduced-motion: reduce)')
  #closed = false
  /** When a lost device was last replaced, so a broken one is not opened in a loop */
  #reopened = { mic: 0, camera: 0, effect: 0 }
  /** Tracks that are being replaced. Phones end them by themselves, which is no reason to worry */
  #leaving = new WeakSet<MediaStreamTrack>()
  /** Devices open and close one after the other, however fast someone taps */
  #turns: Record<Kind, Promise<void>> = { mic: Promise.resolve(), camera: Promise.resolve() }
  #murmur = new Murmur()
  #waking: ReturnType<typeof setTimeout> | undefined
  #refresh = () => void this.list()

  async start() {
    this.#closed = false
    this.facing = 'user'
    this.flipFailed = null
    if (!navigator.mediaDevices?.getUserMedia) {
      // Browsers hide cameras from plain HTTP, except on localhost.
      this.micProblem = this.cameraProblem = 'insecure'
      this.micOn = this.cameraOn = false
      return
    }
    navigator.mediaDevices.addEventListener('devicechange', this.#refresh)
    document.addEventListener('visibilitychange', this.#wake)
    this.#calm.onchange = () => void this.#next('camera', () => this.#dress())
    this.#turns.mic = this.#turns.camera = this.#openBoth()
    await this.#turns.camera
    await this.list()
  }

  async #openBoth() {
    if (this.micOn && this.cameraOn) {
      // One request, so the browser asks one question.
      try {
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: this.#audio(),
          video: this.#video(),
        })
        this.#take(stream)
      } catch {
        await this.#open('mic')
        await this.#open('camera')
      }
    } else {
      if (this.micOn) await this.#open('mic')
      if (this.cameraOn) await this.#open('camera')
    }
  }

  #next(kind: Kind, job: () => Promise<void>): Promise<void> {
    const turn = this.#turns[kind].then(job).catch((error) => console.warn(error))
    return (this.#turns[kind] = turn)
  }

  stop() {
    this.#closed = true
    navigator.mediaDevices?.removeEventListener('devicechange', this.#refresh)
    document.removeEventListener('visibilitychange', this.#wake)
    this.#calm.onchange = null
    clearTimeout(this.#waking)
    this.#drop('mic')
    this.#drop('camera')
    this.stopScreen()
    this.backgroundProblem = null
    this.facing = 'user'
  }

  #source(kind: Kind) {
    return kind === 'mic' ? this.mic : this.#lens
  }

  /** Turns a device off, and everything that was made from it. */
  #drop(kind: Kind) {
    this.#source(kind)?.stop()
    if (kind === 'mic') {
      this.mic = null
      return
    }
    this.#undress()
    this.camera?.stop()
    this.#lens = this.camera = null
    this.preparing = false
  }

  async list() {
    this.devices = (await navigator.mediaDevices?.enumerateDevices().catch(() => [])) ?? []
  }

  #audio(): MediaTrackConstraints {
    return {
      echoCancellation: true,
      noiseSuppression: settings.noise,
      autoGainControl: true,
      ...(settings.micId && { deviceId: { ideal: settings.micId } }),
    }
  }

  #video(which?: MediaTrackConstraints): MediaTrackConstraints {
    return {
      width: { ideal: 1280 },
      height: { ideal: 720 },
      frameRate: { ideal: 30, max: 30 },
      ...(which ??
        (settings.cameraId && this.facing === 'user'
          ? { deviceId: { ideal: settings.cameraId } }
          : { facingMode: { ideal: this.facing } })),
    }
  }

  #take(stream: MediaStream, facing = this.facing) {
    for (const track of stream.getTracks()) {
      const kind = track.kind === 'audio' ? 'mic' : 'camera'
      // The call may have ended, or the camera been switched off, while the browser was asking.
      if (this.#closed || (kind === 'camera' && !this.cameraOn)) {
        track.stop()
        continue
      }
      this.#source(kind)?.stop()
      this.#watch(track)
      if (kind === 'mic') {
        this.mic = track
        track.enabled = this.micOn
        this.micProblem = null
        continue
      }
      this.#undress()
      this.camera?.stop()
      this.#lens = track
      track.contentHint = 'motion'
      this.cameraProblem = null
      this.facing = facingOf(track) ?? facing
      if (settings.background === 'none') {
        this.camera = track
        continue
      }
      // The last picture of the camera before stays until the background is there.
      this.preparing = true
      void this.#next('camera', () => this.#dress())
    }
    this.onchange()
    // Names only show once a device was allowed.
    if (this.devices.some((d) => !d.label)) void this.list()
  }

  #watch(track: MediaStreamTrack) {
    const kind = track.kind === 'audio' ? 'mic' : 'camera'
    // Not addEventListener: Firefox 162 never calls such a listener on a track.
    track.onended = () => {
      if (this.#source(kind) !== track || this.#leaving.has(track)) return
      this.#drop(kind)
      if (document.hidden) {
        // A phone was locked or got a call. Nothing opens now, but #wake does it later.
        this.onchange()
        return
      }
      // A headset was swapped or a driver restarted: another device may do. If none does,
      // #open turns the switch off and says why.
      const again = Date.now() - this.#reopened[kind] > 5000
      this.#reopened[kind] = Date.now()
      if (again && this.#wants(kind)) {
        void this.#next(kind, () => this.#open(kind))
        return
      }
      this[kind === 'mic' ? 'micOn' : 'cameraOn'] = false
      this[kind === 'mic' ? 'micProblem' : 'cameraProblem'] = 'missing'
      this.onchange()
    }
  }

  // ---- Background --------------------------------------------------------------------------

  /** Shows something else than the room from now on, or the room again. */
  async setBackground(choice: Background) {
    settings.background = choice
    this.backgroundProblem = null
    const seen = this.camera
    if (choice !== 'none' && seen && seen === this.#lens) {
      // Others have this very track. Ending it is the only way to be sure that not one more
      // picture of the room gets out, so the camera goes on in a copy.
      this.#lens = seen.clone()
      this.#watch(this.#lens)
      seen.stop()
      this.camera = null
      this.preparing = true
      this.onchange()
    }
    await this.#next('camera', () => this.#dress())
  }

  /** Turns the camera on after all, without a background. */
  async showRoom() {
    await this.setBackground('none')
    await this.setCamera(true)
  }

  /** The colors for the backgrounds that use them */
  setTheme(theme: Theme) {
    this.#theme = theme
    if (this.#effect) void this.#next('camera', () => this.#dress())
  }

  async #setup(): Promise<Setup> {
    const { background: choice } = settings
    const look = { theme: this.#theme, still: this.#calm.matches }
    if (choice !== 'picture') return { choice, ...look }
    const { loadPicture } = await import('./background/picture')
    const file = await loadPicture()
    const picture = file && (await createImageBitmap(file).catch(() => null))
    // It was deleted with the other data of this site. The room stays hidden all the same.
    return picture ? { choice, picture, ...look } : { choice: 'strong', ...look }
  }

  /** Gives the camera the background that is chosen now. */
  async #dress() {
    const lens = this.#lens
    if (!lens) return
    if (settings.background === 'none') {
      this.#undress()
      this.preparing = false
      if (this.camera === lens) return
      this.camera = lens
      this.onchange()
      return
    }
    const setup = await this.#setup()
    if (this.#lens !== lens) return
    if (this.#effect) return this.#effect.set(setup)
    this.preparing = true
    try {
      const { startEffect } = await import('./background/effect')
      const effect = await startEffect(lens, setup, (why) => this.#broke(effect, why))
      if (this.#lens !== lens) return effect.stop()
      effect.track.contentHint = 'motion'
      this.#effect = effect
      this.camera = effect.track
      this.preparing = false
      this.onchange()
    } catch (error) {
      console.warn('No background', error)
      if (this.#lens === lens) this.#giveUp('failed')
    }
  }

  #undress() {
    this.#effect?.stop()
    this.#effect = null
  }

  #broke(effect: Effect, why: Trouble) {
    // When the camera itself ended, #watch takes care of it.
    if (this.#effect !== effect || this.#lens?.readyState !== 'live') return
    const again = why === 'failed' && Date.now() - this.#reopened.effect > 10_000
    this.#reopened.effect = Date.now()
    if (!again) return this.#giveUp(why)
    // Graphics drivers restart now and then.
    this.#undress()
    this.camera = null
    this.preparing = true
    this.onchange()
    void this.#next('camera', () => this.#dress())
  }

  #giveUp(why: Trouble) {
    this.#drop('camera')
    this.cameraOn = false
    this.backgroundProblem = why
    this.onchange()
  }

  #wants(kind: Kind) {
    return !this.#closed && (kind === 'mic' ? this.micOn : this.cameraOn)
  }

  /** Lets go of a track that is about to be replaced. Its last picture stays until then. */
  #release(track: MediaStreamTrack | null) {
    if (!track) return
    this.#leaving.add(track)
    track.stop()
  }

  async #open(kind: Kind, which?: MediaTrackConstraints) {
    try {
      if (kind === 'mic') this.micProblem = null
      else this.cameraProblem = null
      const constraints = kind === 'mic' ? { audio: this.#audio() } : { video: this.#video(which) }
      this.#take(await navigator.mediaDevices.getUserMedia(constraints))
    } catch (error) {
      if (this.#closed) return
      this.#drop(kind)
      if (kind === 'mic') {
        this.micProblem = problemOf(error)
        this.micOn = false
      } else {
        this.cameraProblem = problemOf(error)
        this.cameraOn = false
      }
      this.onchange()
    }
  }

  /** `keep` remembers the choice for the next meeting. */
  async setMic(on: boolean, keep = true) {
    if (on && !this.allows('mic')) return
    this.micOn = on
    if (keep) settings.micOn = on
    if (!this.mic) {
      if (on) {
        await this.#next('mic', async () => {
          if (this.#wants('mic') && !this.mic) await this.#open('mic')
        })
      }
    } else if (on) {
      // Everybody has to know before the first sound, or the server throws it away.
      this.onchange()
      this.mic.enabled = true
      return
    } else {
      this.mic.enabled = false
    }
    this.onchange()
  }

  /**
   * Opens the microphone, but silent, so that the first word of push to talk is not lost. Does
   * nothing where the browser would have to ask for it.
   */
  async readyMic() {
    const state = await navigator.permissions
      ?.query({ name: 'microphone' as PermissionName })
      .then((p) => p.state)
      .catch(() => null)
    if (state !== 'granted') return
    await this.#next('mic', async () => {
      if (this.mic || this.#closed) return
      await navigator.mediaDevices
        .getUserMedia({ audio: this.#audio() })
        .then((stream) => this.#take(stream))
        .catch(() => {})
    })
  }

  async setCamera(on: boolean, keep = true) {
    if (on && !this.allows('camera')) return
    this.cameraOn = on
    if (keep) settings.cameraOn = on
    if (on) {
      this.backgroundProblem = null
      await this.#next('camera', async () => {
        if (this.#wants('camera') && !this.#lens) await this.#open('camera')
      })
    } else {
      // Stopping it turns the camera's light off.
      this.#drop('camera')
    }
    this.onchange()
  }

  /** Changes between the front and the back camera of a phone. */
  async flip() {
    // A second tap while the cameras change belongs to the first.
    if (this.flipping || !this.cameraOn) return
    this.flipping = true
    this.flipFailed = null
    await this.#next('camera', async () => {
      const from = this.facing
      const to = from === 'user' ? 'environment' : 'user'
      // iPhones cannot open two cameras at once, and many other phones neither.
      this.#release(this.#lens)
      try {
        this.#take(await this.#look(to), to)
      } catch {
        if (!this.#wants('camera')) return
        await this.#open('camera', { facingMode: { ideal: from } })
        if (this.#lens) this.flipFailed = to
      }
    })
    this.flipping = false
  }

  async #look(facing: Facing): Promise<MediaStream> {
    const wanted = { video: this.#video({ facingMode: { exact: facing } }) }
    try {
      return await navigator.mediaDevices.getUserMedia(wanted)
    } catch (error) {
      if (problemOf(error) !== 'busy') throw error
      await new Promise((resolve) => setTimeout(resolve, BREATH))
      return navigator.mediaDevices.getUserMedia(wanted)
    }
  }

  #wake = () => {
    clearTimeout(this.#waking)
    if (document.hidden) return
    this.#waking = setTimeout(() => {
      this.#heal('mic')
      this.#heal('camera')
    }, WAKE)
  }

  /** Opens a device again that the phone took away while the app was out of sight. */
  #heal(kind: Kind) {
    void this.#next(kind, async () => {
      const track = this.#source(kind)
      if (!this.#wants(kind) || (track?.readyState === 'live' && !track.muted)) return
      this.#release(track)
      await this.#open(kind)
    })
  }

  async useMic(id: string) {
    settings.micId = id
    if (!this.mic) return
    await this.#next('mic', async () => {
      if (this.mic) this.#leaving.add(this.mic)
      await this.#open('mic')
    })
  }

  /** The camera in use, whether it was picked from the list or by flipping */
  get cameraId() {
    return this.#lens?.getSettings().deviceId ?? settings.cameraId
  }

  async useCamera(id: string) {
    const before = settings.cameraId
    settings.cameraId = id
    if (!this.#lens) return
    await this.#next('camera', async () => {
      if (this.canFlip) this.#release(this.#lens)
      else if (this.#lens) this.#leaving.add(this.#lens)
      this.facing = 'user'
      await this.#open('camera', { deviceId: { ideal: id } })
    })
    // The next meeting starts with a face again.
    if (this.facing === 'environment') settings.cameraId = before
  }

  /** Off for music, which sounds like noise to the filter. */
  async setNoise(on: boolean) {
    settings.noise = on
    await this.#next('mic', async () => {
      const mic = this.mic
      if (!mic) return
      await mic.applyConstraints(this.#audio()).catch(() => {})
      if (mic.getSettings().noiseSuppression === settings.noise) return
      // Some browsers only listen to this while they open a microphone.
      this.#release(mic)
      await this.#open('mic')
    })
  }

  async startScreen() {
    if (!this.allows('screen')) return
    try {
      const stream = await navigator.mediaDevices.getDisplayMedia({
        video: { frameRate: { ideal: 15, max: 30 } },
        audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      })
      const video = stream.getVideoTracks()[0]
      if (!video) return
      video.contentHint = 'detail'
      video.onended = () => this.stopScreen()
      this.screen = stream
      this.onchange()
    } catch {
      // The person closed the browser's picker.
    }
  }

  stopScreen() {
    if (!this.screen) return
    this.screen.getTracks().forEach((t) => t.stop())
    this.screen = null
    this.onchange()
  }

  /** Measures the microphone until the returned function is called. */
  meter(): () => void {
    if (!this.mic) return () => {}
    const stop = listen(this.mic, (loudness) => {
      this.level = Math.max(loudness, this.level * 0.7)
    })
    return () => {
      stop()
      this.level = 0
    }
  }

  /**
   * Notices when somebody talks although the microphone is off. A copy of the track listens, and
   * what it hears never leaves this function.
   */
  overhear(run: () => void): () => void {
    if (!this.mic) return () => {}
    const copy = this.mic.clone()
    copy.enabled = true
    this.#murmur.reset()
    const stop = listen(copy, (loudness) => {
      if (this.#murmur.hear(loudness, Date.now())) run()
    })
    return () => {
      stop()
      copy.stop()
    }
  }
}
