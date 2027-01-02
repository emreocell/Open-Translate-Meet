import type { Call } from './call.svelte'
import { paintFace } from './faces'
import { loses, sheet, type Box } from './layout'
import type { Media } from './media.svelte'
import type { PeerId, Person, Track } from './protocol'
import { recordings, space, type Recording, type Tape } from './recordings.svelte'
import { settings } from './settings.svelte'
import { ending, fileName, shown } from './transcript'
import { volumeOf } from './volume'

const WIDTH = 1280
const HEIGHT = 720
const GAP = 12
const CAPTION_AGE = 6000

// MP4 plays everywhere, phones included. Browsers that cannot write it write WebM.
const FORMATS = [
  'video/mp4;codecs=avc1.42E01F,mp4a.40.2',
  'video/mp4;codecs=avc1.42E01F,opus',
  'video/mp4',
  'video/webm;codecs=vp9,opus',
  'video/webm;codecs=vp8,opus',
  'video/webm',
]

const mimeType =
  typeof MediaRecorder === 'undefined'
    ? undefined
    : FORMATS.find((f) => MediaRecorder.isTypeSupported(f))

export const canRecord =
  typeof MediaRecorder !== 'undefined' && 'captureStream' in HTMLCanvasElement.prototype

const VIDEO = 3_000_000
const AUDIO = 128_000
/** How much a minute takes. Saving makes a second copy. */
const MINUTE = ((VIDEO + AUDIO) / 8) * 60 * 2
/** So long a recording waits for the pictures of the others. */
const PICTURES = 2000

/** Asks where the file goes, where browsers can do that. Nothing when somebody changed their mind. */
async function pick(name: string, type: string): Promise<FileSystemFileHandle | 'nowhere' | null> {
  const ask = (window as { showSaveFilePicker?: (o: object) => Promise<FileSystemFileHandle> })
    .showSaveFilePicker
  if (!ask) return 'nowhere'
  const accept = { [type]: [`.${type.split('/')[1]}`] }
  try {
    return await ask({ suggestedName: name, startIn: 'videos', types: [{ accept }] })
  } catch (error) {
    // Inside other pages it is not allowed, and a download works as well.
    return (error as Error).name === 'AbortError' ? null : 'nowhere'
  }
}

interface Shot {
  key: string
  person: Person
  stream: MediaStream | undefined
  screen: boolean
}

/**
 * Records the meeting in this browser: everybody's picture, the shared screen, captions, and all
 * voices as this person hears them, interpreter included. Nothing goes through the server.
 */
export class Recorder {
  /** When it started, or null */
  since = $state<number | null>(null)
  /** How many bytes it has so far */
  size = $state(0)
  /** Only the memory holds it, because the browser has no storage for it. */
  inMemory = $state(false)

  #call: Call
  #media: Media
  #recorder: MediaRecorder | null = null
  #worker: Worker | null = null
  #audio: AudioContext | null = null
  #mix: MediaStreamAudioDestinationNode | null = null
  #limit: DynamicsCompressorNode | null = null
  #voices = new Map<string, { stream: MediaStream; node: AudioNode; gain: GainNode }>()
  #videos = new Map<string, HTMLVideoElement>()
  /** Stands for each person here, so the server keeps sending their picture */
  #places = new Map<PeerId, object>()
  #spoke = new Map<PeerId, number>()
  #caption = { id: 0, text: '', at: 0 }
  #own: { track: MediaStreamTrack; stream: MediaStream } | null = null
  #ticks = 0
  /** The start that is under way, so that it ends when somebody stops it */
  #starting: object | null = null
  #saved: (recording: Recording, full: boolean) => void

  /** `saved` hears when a file is ready, or could not be saved. */
  constructor(call: Call, media: Media, saved: (recording: Recording, full: boolean) => void) {
    this.#call = call
    this.#media = media
    this.#saved = saved
  }

  /** Returns how many minutes fit, if that is known, or nothing when it did not start. */
  async start(): Promise<{ minutes: number | null } | null> {
    if (this.#recorder || this.#starting) return null
    const starting = (this.#starting = {})
    const type = (mimeType ?? 'video/webm').split(';')[0]!
    const name = `${fileName(this.#call.room)}.${type.split('/')[1]}`
    const target = await pick(name, type)
    if (!target || this.#starting !== starting) {
      this.#starting = null
      return null
    }
    let full = false
    const { tape, onDisk, recording } = await recordings.begin(name, type, () => {
      full = true
      this.stop()
    })
    try {
      const minutes = onDisk ? ((await space()) ?? Infinity) / MINUTE : Infinity
      const done = async () => {
        await recordings.finish(recording, tape, target === 'nowhere' ? null : target)
        if (recording.size) this.#saved(recording, full)
      }
      if (this.#starting !== starting || !(await this.#run(starting, tape, recording, done))) {
        await tape.close()
        await recordings.remove(recording)
        return null
      }
      this.inMemory = !onDisk
      return { minutes: Number.isFinite(minutes) ? Math.floor(minutes) : null }
    } catch (error) {
      this.stop()
      await tape.close()
      await recordings.remove(recording)
      throw error
    }
  }

  async #run(starting: object, tape: Tape, recording: Recording, done: () => void) {
    const canvas = Object.assign(document.createElement('canvas'), {
      width: WIDTH,
      height: HEIGHT,
    })
    const paint = canvas.getContext('2d', { alpha: false })!
    this.#audio = new AudioContext()
    this.#mix = this.#audio.createMediaStreamDestination()
    // Several loud voices at once must not crackle.
    this.#limit = this.#audio.createDynamicsCompressor()
    this.#limit.threshold.value = -10
    this.#limit.ratio.value = 12
    this.#limit.connect(this.#mix)
    void this.#audio.resume()
    this.size = 0
    this.#sync()
    this.#draw(paint)
    this.#worker = new Worker(new URL('./tick.worker.ts', import.meta.url), { type: 'module' })
    this.#worker.onmessage = () => {
      if (++this.#ticks % 10 === 0) this.#sync()
      this.#draw(paint)
    }
    this.#call.setRecording(true)
    // It would begin with initials instead of people, and a busy computer can show those for long.
    const late = Date.now() + PICTURES
    while (Date.now() < late && this.#starting === starting && !this.#pictured()) {
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    if (this.#starting !== starting) return false
    this.#draw(paint)
    // Only now, because the first picture of a file is the one that the canvas showed here.
    const tracks = [...canvas.captureStream(25).getTracks(), ...this.#mix.stream.getTracks()]
    const options = {
      ...(mimeType && { mimeType }),
      videoBitsPerSecond: VIDEO,
      audioBitsPerSecond: AUDIO,
      // Chrome hands over nothing until the next whole picture, which may take a long time.
      videoKeyFrameIntervalDuration: 2000,
    }
    const recorder = new MediaRecorder(new MediaStream(tracks), options)
    recorder.ondataavailable = ({ data }) => {
      if (!data.size) return
      tape.write(data)
      recording.size += data.size
      this.size = recording.size
    }
    recorder.onstop = () => {
      tracks.forEach((t) => t.stop())
      if (this.#recorder === recorder) this.#release()
      done()
    }
    recorder.onerror = () => this.stop()
    this.#recorder = recorder
    // In short pieces, because what is not on the disk yet is lost in a crash.
    recorder.start(1000)
    this.#starting = null
    this.since = Date.now()
    return true
  }

  /** Whether everybody with a camera can be seen */
  #pictured() {
    const { screen, faces } = this.#shots()
    return [screen, ...faces].every((shot) => !shot?.stream || this.#video(shot))
  }

  /** Ends the recording and saves the file. */
  stop() {
    this.#starting = null
    const recorder = this.#recorder
    if (!recorder && !this.#audio) return
    this.#release()
    if (recorder && recorder.state !== 'inactive') recorder.stop()
  }

  #release() {
    this.#recorder = null
    this.since = null
    this.#worker?.terminate()
    this.#worker = null
    for (const id of this.#places.keys()) this.#show(id, false)
    this.#videos.forEach((v) => (v.srcObject = null))
    this.#videos.clear()
    this.#voices.clear()
    // The last sounds are still on their way into the file.
    const audio = this.#audio
    setTimeout(() => void audio?.close(), 1000)
    this.#audio = this.#mix = this.#limit = null
    this.#call.setRecording(false)
  }

  #show(id: PeerId, on: boolean) {
    const place = this.#places.get(id) ?? {}
    this.#call.want(place, id, on ? 'medium' : 'off')
    if (on) this.#places.set(id, place)
    else this.#places.delete(id)
  }

  /** Follows who came, left, and switched something. */
  #sync() {
    const { others } = this.#call
    const ids = new Set(others.map((p) => p.id))
    for (const id of [...this.#places.keys()]) if (!ids.has(id)) this.#show(id, false)
    for (const id of ids) if (!this.#places.has(id)) this.#show(id, true)

    const voices = new Map<string, { stream: MediaStream; volume: number }>()
    const { mic, screen } = this.#media
    if (mic) {
      if (this.#own?.track !== mic) this.#own = { track: mic, stream: new MediaStream([mic]) }
      voices.set('mine', { stream: this.#own.stream, volume: 1 })
    }
    if (screen?.getAudioTracks().length) voices.set('my screen', { stream: screen, volume: 1 })
    for (const { id } of others) {
      for (const track of ['mic', 'interpreter', 'screenAudio'] satisfies Track[]) {
        const stream = this.#call.stream(id, track)
        if (stream) {
          voices.set(`${id}:${track}`, { stream, volume: volumeOf(this.#call, id, track) })
        }
      }
    }
    const [audio, limit] = [this.#audio!, this.#limit!]
    for (const [key, voice] of this.#voices) {
      if (voices.get(key)?.stream === voice.stream) continue
      voice.node.disconnect()
      voice.gain.disconnect()
      this.#voices.delete(key)
    }
    for (const [key, { stream, volume }] of voices) {
      let voice = this.#voices.get(key)
      if (!voice) {
        const node = audio.createMediaStreamSource(stream)
        const gain = audio.createGain()
        node.connect(gain).connect(limit)
        this.#voices.set(key, (voice = { stream, node, gain }))
      }
      voice.gain.gain.setTargetAtTime(volume, audio.currentTime, 0.05)
    }
  }

  #shots(): { screen: Shot | null; faces: Shot[] } {
    const { people, me } = this.#call
    const shot = (person: Person, screen: boolean): Shot => {
      const mine = person.id === me
      const stream = mine
        ? screen
          ? (this.#media.screen ?? undefined)
          : this.#media.cameraOn && this.#media.camera
            ? this.#camera(this.#media.camera)
            : undefined
        : (screen ? person.screen : person.camera)
          ? this.#call.stream(person.id, screen ? 'screen' : 'camera')
          : undefined
      return { key: `${person.id}:${screen}`, person, stream, screen }
    }
    const sharing = people.findLast((p) => p.screen)
    const screen = sharing ? shot(sharing, true) : null
    // With more people than fit, those who spoke last stay in the picture.
    for (const id of this.#call.speaking) this.#spoke.set(id, Date.now())
    const room = screen ? 5 : 9
    const chosen = people
      .toSorted((a, b) => (this.#spoke.get(b.id) ?? 0) - (this.#spoke.get(a.id) ?? 0))
      .slice(0, room)
    const faces = people.filter((p) => chosen.includes(p)).map((p) => shot(p, false))
    return { screen, faces }
  }

  #ownCamera: { track: MediaStreamTrack; stream: MediaStream } | null = null
  #camera(track: MediaStreamTrack) {
    if (this.#ownCamera?.track !== track) {
      this.#ownCamera = { track, stream: new MediaStream([track]) }
    }
    return this.#ownCamera.stream
  }

  #video({ key, stream }: Shot): HTMLVideoElement | null {
    let video = this.#videos.get(key)
    if (!stream) {
      if (video) video.srcObject = null
      this.#videos.delete(key)
      return null
    }
    if (!video) {
      video = Object.assign(document.createElement('video'), { muted: true, playsInline: true })
      this.#videos.set(key, video)
    }
    if (video.srcObject !== stream) {
      video.srcObject = stream
      void video.play().catch(() => {})
    }
    return video.readyState >= 2 && video.videoWidth ? video : null
  }

  // ---- Picture -----------------------------------------------------------------------------

  #draw(paint: CanvasRenderingContext2D) {
    const { screen, faces } = this.#shots()
    paint.fillStyle = '#10131b'
    paint.fillRect(0, 0, WIDTH, HEIGHT)
    const places = sheet(faces.length, !!screen, WIDTH, HEIGHT, GAP)
    if (screen && places.screen) this.#tile(paint, screen, places.screen)
    faces.forEach((face, i) => this.#tile(paint, face, places.tiles[i]!))
    if (settings.captions) this.#subtitles(paint)
  }

  #tile(paint: CanvasRenderingContext2D, shot: Shot, box: Box) {
    const { x, y, width, height } = box
    const { person, screen } = shot
    const name = person.name
    paint.save()
    paint.beginPath()
    paint.roundRect(x, y, width, height, 16)
    paint.clip()
    paint.fillStyle = '#1c212d'
    paint.fillRect(x, y, width, height)
    const video = this.#video(shot)
    if (video) {
      const ratio = video.videoWidth / video.videoHeight
      const whole = screen || loses(ratio, width / height)
      const scale = (whole ? Math.min : Math.max)(
        width / video.videoWidth,
        height / video.videoHeight,
      )
      const [w, h] = [video.videoWidth * scale, video.videoHeight * scale]
      paint.drawImage(video, x + (width - w) / 2, y + (height - h) / 2, w, h)
    } else {
      paintFace(paint, person, x + width / 2, y + height / 2, Math.min(width, height) * 0.2)
    }
    const small = width < 320
    this.#type(paint, small ? 14 : 18, 500, 'start')
    const label = name.length > 28 ? `${name.slice(0, 27)}…` : name
    const wide = paint.measureText(label).width + (small ? 18 : 26)
    const high = small ? 24 : 32
    paint.fillStyle = 'rgb(16 19 27 / 0.75)'
    paint.beginPath()
    paint.roundRect(x + 10, y + 10, wide, high, high / 2)
    paint.fill()
    paint.fillStyle = 'white'
    paint.fillText(label, x + 10 + (small ? 9 : 13), y + 10 + high / 2 + 1)
    paint.restore()
    if (!screen && person.mic && this.#call.speaking.includes(person.id)) {
      paint.strokeStyle = '#7fb2ff'
      paint.lineWidth = 4
      paint.beginPath()
      paint.roundRect(x + 2, y + 2, width - 4, height - 4, 14)
      paint.stroke()
    }
  }

  #subtitles(paint: CanvasRenderingContext2D) {
    const line = this.#call.lines.at(-1)
    if (!line) return
    const { text } = shown(line, settings.lang ?? 'en')
    if (line.id !== this.#caption.id || text !== this.#caption.text) {
      // Lines from before the recording are history.
      const old = this.#caption.id === 0 && line.done
      this.#caption = { id: line.id, text, at: old ? 0 : Date.now() }
    }
    if (!text || Date.now() - this.#caption.at > CAPTION_AGE) return
    this.#type(paint, 26, 500, 'center')
    const rows: string[] = []
    let row = ''
    for (const word of ending(`${line.name}: ${text}`, 130).split(' ')) {
      if (row && paint.measureText(`${row} ${word}`).width > WIDTH * 0.72) {
        rows.push(row)
        row = word
      } else row = row ? `${row} ${word}` : word
    }
    rows.push(row)
    const last = rows.slice(-3)
    const wide = Math.max(...last.map((r) => paint.measureText(r).width)) + 44
    const high = last.length * 36 + 20
    const top = HEIGHT - high - 26
    paint.fillStyle = 'rgb(16 19 27 / 0.82)'
    paint.beginPath()
    paint.roundRect((WIDTH - wide) / 2, top, wide, high, 18)
    paint.fill()
    paint.fillStyle = 'white'
    last.forEach((r, i) => paint.fillText(r, WIDTH / 2, top + 28 + i * 36))
  }

  #type(paint: CanvasRenderingContext2D, size: number, weight: number, align: CanvasTextAlign) {
    paint.font = `${weight} ${size}px 'Manrope Variable', system-ui, sans-serif`
    paint.textAlign = align
    paint.textBaseline = 'middle'
  }
}
