// Browsers write a recording front to back and never come back to its beginning. So the file does not
// say how long it is, nor where in it a minute starts, and many players cannot jump in it. This puts
// a new beginning in front of the same pictures and sounds. It copies nothing: the result refers to
// the file on the disk, which may be larger than the memory. It also works for a file that was cut
// off in the middle.

/** Returns the file as it is when it has an unknown form. */
export async function mend(file: Blob): Promise<Blob> {
  try {
    const start = new DataView(await file.slice(0, 12).arrayBuffer())
    if (start.byteLength === 12 && start.getUint32(4) === code('ftyp')) return await mendMp4(file)
    if (start.byteLength === 12 && start.getUint32(0) === EBML) return await mendWebm(file)
  } catch (error) {
    console.warn('The recording stays as the browser wrote it', error)
  }
  return file
}

type Bytes = Uint8Array<ArrayBuffer>

/** Reads here and there in a file, in large pieces. */
class Reader {
  #file: Blob
  #piece: Bytes = new Uint8Array()
  #from = 0
  #most: number

  /** `most` is how much it reads at once. */
  constructor(file: Blob, most: number) {
    this.#file = file
    this.#most = most
  }

  get size() {
    return this.#file.size
  }

  /** Fewer bytes than asked for at the end of the file */
  async bytes(at: number, length: number): Promise<Bytes> {
    const from = at - this.#from
    if (from < 0 || from + length > this.#piece.length) {
      const most = Math.max(length, this.#most)
      this.#piece = new Uint8Array(await this.#file.slice(at, at + most).arrayBuffer())
      this.#from = at
    }
    const start = at - this.#from
    return this.#piece.subarray(start, start + length)
  }
}

const view = (bytes: Bytes) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)

function join(parts: Bytes[]): Bytes {
  const all = new Uint8Array(parts.reduce((sum, p) => sum + p.length, 0))
  let at = 0
  for (const part of parts) {
    all.set(part, at)
    at += part.length
  }
  return all
}

const sum = (values: number[]) => values.reduce((all, v) => all + v, 0)

// ---- MP4 -------------------------------------------------------------------------------------

const code = (name: string) => [...name].reduce((n, c) => n * 256 + c.charCodeAt(0), 0)

interface Box {
  name: string
  /** With its header */
  all: Bytes
  /** Without */
  body: Bytes
}

function boxes(bytes: Bytes): Box[] {
  const found: Box[] = []
  for (let at = 0; at + 8 <= bytes.length;) {
    const size = view(bytes).getUint32(at)
    if (size < 8 || at + size > bytes.length) throw new Error('a broken box')
    const all = bytes.subarray(at, at + size)
    const name = String.fromCharCode(...all.subarray(4, 8))
    found.push({ name, all, body: all.subarray(8) })
    at += size
  }
  return found
}

function inside(box: Box, ...path: string[]): Box {
  let found: Box | undefined = box
  for (const name of path) found = found && boxes(found.body).find((b) => b.name === name)
  if (!found) throw new Error(`no ${path.at(-1)}`)
  return found
}

function numbers(values: number[]): Bytes {
  const bytes = new DataView(new ArrayBuffer(values.length * 4))
  values.forEach((v, i) => bytes.setUint32(i * 4, v))
  return new Uint8Array(bytes.buffer)
}
const words = (...values: number[]) => numbers(values)
const long = (value: number) => words(Math.floor(value / 2 ** 32), value % 2 ** 32)

const box = (name: string, ...parts: Bytes[]) =>
  join([words(8 + sum(parts.map((p) => p.length)), code(name)), ...parts])

/** A table that begins with how many rows it has. `each` is how many numbers make one. */
const table = (name: string, values: number[], each = 1, version = 0) =>
  box(name, words(version * 2 ** 24, values.length / each), numbers(values))

/** The same values in a row become one, with how many there are */
function runs(values: number[]): number[] {
  const out: number[] = []
  for (const value of values) {
    if (out.length && out.at(-1) === value) out[out.length - 2]!++
    else out.push(1, value)
  }
  return out
}

/** Duration, size and flags of a sample */
type Sample = [number, number, number]

interface Mp4Track {
  id: number
  box: Box
  scale: number
  /** What a sample is like when a fragment does not say */
  usual: Sample
  start: number | null
  time: number
  durations: number[]
  sizes: number[]
  shifts: number[]
  /** Numbers of the pictures that need no other, from 1 */
  keys: number[]
  /** Where samples lie together, and how many */
  chunks: { at: number; count: number }[]
}

const NOT_A_KEY = 0x10000

async function mendMp4(file: Blob): Promise<Blob> {
  // What is needed are short pieces far apart.
  const reader = new Reader(file, 1 << 17)
  let head: Box | undefined
  let kind: Bytes | undefined
  let tracks: Mp4Track[] = []
  let first = 0
  for (let at = 0; at + 16 <= reader.size;) {
    const start = view(await reader.bytes(at, 16))
    const name = start.getUint32(4)
    let size = start.getUint32(0)
    if (size === 1) size = Number(start.getBigUint64(8))
    else if (size === 0) size = reader.size - at
    if (size < 8) break
    const whole = at + size <= reader.size
    if (name === code('ftyp')) kind = (await reader.bytes(at, size)).slice()
    else if (name === code('moov') && whole) {
      head = boxes((await reader.bytes(at, size)).slice())[0]!
      tracks = mp4Tracks(head)
    } else if (name === code('moof') && whole) {
      first ||= at
      fragment(boxes(await reader.bytes(at, size))[0]!, at, reader.size, tracks)
    }
    at += size
  }
  tracks = tracks.filter((t) => t.sizes.length)
  if (!kind || !head || !first || !tracks.length) return file

  const movie = inside(head, 'mvhd')
  const others = boxes(head.body).filter((b) => !['mvhd', 'trak', 'mvex'].includes(b.name))
  const scale = view(movie.body).getUint32(movie.body[0] ? 20 : 12)
  const begins = Math.min(...tracks.map((t) => t.start! / t.scale))
  const beginning = (shift: number) => {
    const made = tracks.map((t) => mp4Track(t, scale, begins, shift))
    const length = Math.max(...made.map((m) => m.length))
    const header = timed(movie, movie.body[0] ? 24 : 16, length)
    return box('moov', header, ...made.map((m) => m.box), ...others.map((b) => b.all))
  }
  // The places in the file depend on how long the beginning is, and its length not on them.
  const before = kind.length + beginning(0).length + 16
  const media = file.slice(first)
  const title = [words(1, code('mdat')), long(media.size + 16)]
  return new Blob([kind, beginning(before - first), ...title, media], { type: file.type })
}

function mp4Tracks(head: Box): Mp4Track[] {
  const usual = new Map<number, Sample>()
  for (const { name, body } of boxes(inside(head, 'mvex').body)) {
    if (name !== 'trex') continue
    const v = view(body)
    usual.set(v.getUint32(4), [v.getUint32(12), v.getUint32(16), v.getUint32(20)])
  }
  return boxes(head.body)
    .filter((b) => b.name === 'trak')
    .map((track) => {
      const title = inside(track, 'tkhd').body
      const media = inside(track, 'mdia', 'mdhd').body
      const id = view(title).getUint32(title[0] ? 20 : 12)
      return {
        id,
        box: track,
        scale: view(media).getUint32(media[0] ? 20 : 12),
        usual: usual.get(id) ?? [0, 0, 0],
        start: null,
        time: 0,
        durations: [],
        sizes: [],
        shifts: [],
        keys: [],
        chunks: [],
      }
    })
}

/** Notes where every sample of a fragment lies. Those behind the end of the file are lost. */
function fragment(moof: Box, at: number, end: number, tracks: Mp4Track[]) {
  let next = at
  for (const part of boxes(moof.body)) {
    if (part.name !== 'traf') continue
    const inner = boxes(part.body)
    const head = view(inside(part, 'tfhd').body)
    const track = tracks.find((t) => t.id === head.getUint32(4))
    if (!track) throw new Error('a track from nowhere')
    const flags = head.getUint32(0)
    let p = 8
    const base = flags & 0x1 ? Number(head.getBigUint64(p)) : at
    if (flags & 0x1) p += 8
    if (flags & 0x2) p += 4
    const usual = track.usual.map((value, i) =>
      flags & (0x8 << i) ? head.getUint32((p += 4) - 4) : value,
    ) as Sample

    const since = inner.find((b) => b.name === 'tfdt')?.body
    if (since) {
      const time = since[0] ? Number(view(since).getBigUint64(4)) : view(since).getUint32(4)
      // Without this a gap would let picture and sound drift apart.
      const gap = time - track.time
      const last = track.durations.length - 1
      if (last >= 0 && track.durations[last]! + gap > 0) track.durations[last]! += gap
      track.start ??= time
      track.time = time
    }
    track.start ??= 0

    for (const run of inner) {
      if (run.name !== 'trun') continue
      const v = view(run.body)
      const has = v.getUint32(0)
      const count = v.getUint32(4)
      let q = 8
      if (has & 0x1) next = base + v.getInt32((q += 4) - 4)
      const firstFlags = has & 0x4 ? v.getUint32((q += 4) - 4) : null
      const chunk = { at: next, count: 0 }
      for (let i = 0; i < count; i++) {
        const [duration, size, all] = usual.map((value, k) =>
          has & (0x100 << k) ? v.getUint32((q += 4) - 4) : value,
        ) as Sample
        const shift = has & 0x800 ? v.getInt32((q += 4) - 4) : 0
        next += size
        if (next > end) break
        track.sizes.push(size)
        track.durations.push(duration)
        track.shifts.push(shift)
        track.time += duration
        if (!((i ? all : (firstFlags ?? all)) & NOT_A_KEY)) track.keys.push(track.sizes.length)
        chunk.count++
      }
      if (chunk.count) track.chunks.push(chunk)
    }
  }
}

/** The same header with the right length. Version 1 has 8 bytes for it, and version 0 has 4. */
function timed(header: Box, at: number, length: number): Bytes {
  const all = header.all.slice()
  all.set(header.body[0] ? long(length) : words(length), 8 + at)
  return all
}

function mp4Track(track: Mp4Track, movie: number, begins: number, shift: number) {
  const ticks = sum(track.durations)
  // One of picture and sound may begin a little later.
  const wait = Math.round((track.start! / track.scale - begins) * movie)
  const length = Math.round((ticks / track.scale) * movie)
  const late = [0, 2, wait, 0xffffffff, 0x10000, length, 0, 0x10000]

  const perChunk: number[] = []
  track.chunks.forEach(({ count }, i) => {
    if (perChunk.at(-2) !== count) perChunk.push(i + 1, count, 1)
  })
  const samples = box(
    'stbl',
    inside(track.box, 'mdia', 'minf', 'stbl', 'stsd').all,
    table('stts', runs(track.durations), 2),
    // In version 1 they may be negative.
    ...(track.shifts.some(Boolean) ? [table('ctts', runs(track.shifts), 2, 1)] : []),
    ...(track.keys.length < track.sizes.length ? [table('stss', track.keys)] : []),
    table('stsc', perChunk, 3),
    box('stsz', words(0, 0, track.sizes.length), numbers(track.sizes)),
    box('co64', words(0, track.chunks.length), join(track.chunks.map((c) => long(c.at + shift)))),
  )
  const again = (old: Box, name: string, now: (inner: Box) => Bytes): Bytes =>
    box(old.name, ...boxes(old.body).map((b) => (b.name === name ? now(b) : b.all)))
  const title = inside(track.box, 'tkhd')
  const media = boxes(inside(track.box, 'mdia').body).map((b) => {
    if (b.name === 'mdhd') return timed(b, b.body[0] ? 24 : 16, ticks)
    return b.name === 'minf' ? again(b, 'stbl', () => samples) : b.all
  })
  return {
    length: wait + length,
    box: box(
      'trak',
      timed(title, title.body[0] ? 28 : 20, wait + length),
      ...(wait > 0 ? [box('edts', box('elst', words(...late)))] : []),
      box('mdia', ...media),
    ),
  }
}

// ---- WebM ------------------------------------------------------------------------------------

const EBML = 0x1a45dfa3
const SEGMENT = 0x18538067
const SEEK_HEAD = 0x114d9b74
const INFO = 0x1549a966
const TRACKS = 0x1654ae6b
const CLUSTER = 0x1f43b675
const CUES = 0x1c53bb6b
const VOID = 0xec

const number = (bytes: Bytes = new Uint8Array()) => bytes.reduce((n, b) => n * 256 + b, 0)

function bytesOf(value: number, length: number): Bytes {
  const bytes = new Uint8Array(length)
  for (let i = length - 1; i >= 0; i--) {
    bytes[i] = value % 256
    value = Math.floor(value / 256)
  }
  return bytes
}

/** Always 8 bytes long, so that sizes do not change when values do */
function sizeOf(length: number): Bytes {
  const bytes = bytesOf(length, 8)
  bytes[0] = 1
  return bytes
}

const element = (id: number, ...parts: Bytes[]) => {
  const name = bytesOf(id, id > 0xffffff ? 4 : id > 0xffff ? 3 : id > 0xff ? 2 : 1)
  return join([name, sizeOf(sum(parts.map((p) => p.length))), ...parts])
}

interface Element {
  id: number
  /** Where its content begins and ends. Infinity when the browser did not know yet */
  from: number
  to: number
}

/** The element whose first bytes these are. Nothing when there are too few */
function elementIn(bytes: Bytes, at: number): Element | null {
  const idLength = Math.clz32(bytes[0] ?? 0) - 23
  const sizeLength = Math.clz32(bytes[idLength] ?? 0) - 23
  const length = idLength + sizeLength
  if (idLength > 4 || sizeLength > 8 || bytes.length < length) return null
  // The first bit that is set only says how long the size is.
  const top = bytes[idLength]! - (0x80 >> (sizeLength - 1))
  const size = top * 256 ** (sizeLength - 1) + number(bytes.subarray(idLength + 1, length))
  const unknown = size === 2 ** (7 * sizeLength) - 1
  const from = at + length
  return { id: number(bytes.subarray(0, idLength)), from, to: unknown ? Infinity : from + size }
}

/** The elements in a piece that is already here */
function elements(bytes: Bytes): { id: number; all: Bytes; body: Bytes }[] {
  const found = []
  for (let at = 0; at < bytes.length;) {
    const part = elementIn(bytes.subarray(at, at + 12), at)
    if (!part || part.to > bytes.length) throw new Error('a broken element')
    const { id, from, to } = part
    found.push({ id, all: bytes.subarray(at, to), body: bytes.subarray(from, to) })
    at = to
  }
  return found
}

async function mendWebm(file: Blob): Promise<Blob> {
  // This form has to be read from one end to the other.
  const reader = new Reader(file, 1 << 22)
  const next = async (at: number) => elementIn(await reader.bytes(at, 12), at)
  const start = (await next(0))!
  const segment = await next(start.to)
  // One that knows its length was mended before.
  if (segment?.id !== SEGMENT || segment.to !== Infinity) return file

  const kept: Bytes[] = []
  let info: Bytes | null = null
  let first = 0
  let end = 0
  let cluster = { at: 0, time: 0, marked: false }
  /** In the units of the file, which are milliseconds in every browser */
  let latest = 0
  const marks: { time: number; track: number; at: number }[] = []
  const videos = new Set<number>()

  for (let at = segment.from; at < reader.size;) {
    const part = await next(at)
    if (!part) break
    if (part.id === CLUSTER) {
      first ||= at
      cluster = { at, time: 0, marked: false }
      // Its content follows, one element after the other.
      at = part.from
      continue
    }
    if (part.to > reader.size) break
    const length = part.to - part.from
    if (!first) {
      const whole = (await reader.bytes(at, part.to - at)).slice()
      const body = whole.subarray(part.from - at)
      if (part.id === INFO) info = body
      else if (![SEEK_HEAD, CUES, VOID].includes(part.id)) kept.push(whole)
      if (part.id === TRACKS) {
        for (const entry of elements(body)) {
          if (entry.id !== 0xae) continue
          const fields = elements(entry.body)
          const value = (id: number) => number(fields.find((f) => f.id === id)?.body)
          if (value(0x83) === 1) videos.add(value(0xd7))
        }
      }
    } else if (part.id === 0xe7) {
      cluster.time = number(await reader.bytes(part.from, length))
    } else if (part.id === 0xa3 || part.id === 0xa0) {
      const group = part.id === 0xa0
      const block = group
        ? elements(await reader.bytes(part.from, length)).find((e) => e.id === 0xa1)!.body
        : await reader.bytes(part.from, 4)
      // With fewer than 127 tracks their number is one byte.
      const track = block[0]! & 0x7f
      const time = cluster.time + view(block).getInt16(1)
      latest = Math.max(latest, time)
      if (!group && block[3]! & 0x80 && videos.has(track) && !cluster.marked) {
        marks.push({ time, track, at: cluster.at })
        cluster.marked = true
      }
    }
    at = end = part.to
  }
  if (!first || !info || !kept.length || end <= first) return file

  const length = new DataView(new ArrayBuffer(8))
  // The last picture stays for a moment too.
  length.setFloat64(0, latest + 20)
  const told = elements(info).filter((e) => e.id !== 0x4489)
  const about = element(INFO, ...told.map((e) => e.all), element(0x4489, numbersOf(length)))
  const cues = (shift: number) => {
    const points = marks.map(({ time, track, at }) => {
      const place = [element(0xf7, bytesOf(track, 1)), element(0xf1, bytesOf(at + shift, 8))]
      return element(0xbb, element(0xb3, bytesOf(time, 8)), element(0xb7, ...place))
    })
    return marks.length ? element(CUES, ...points) : new Uint8Array()
  }
  // Places count from the beginning of the segment.
  const before = [about, ...kept]
  const shift = sum([...before, cues(0)].map((p) => p.length)) - first
  const header = join([...before, cues(shift)])
  const media = file.slice(first, end)
  // Like its clusters, the segment does not say how long it is.
  const title = (await reader.bytes(0, segment.from)).slice()
  return new Blob([title, header, media], { type: file.type })
}

const numbersOf = (value: DataView<ArrayBuffer>) => new Uint8Array(value.buffer)
