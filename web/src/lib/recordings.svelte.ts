// The recordings this browser holds: the one that runs, and those that are not saved yet. They lie in
// the private storage of this site, where nobody sees them, so the app has to offer and delete them.
import { mend } from './mend'
import { download } from './transcript'

export interface Recording {
  /** Also the name of its file in the storage */
  id: string
  /** What the saved file is called */
  name: string
  at: number
  size: number
  /** `kept` is from an earlier page and not saved yet, and `failed` could not be saved */
  state: 'running' | 'saving' | 'kept' | 'saved' | 'failed'
  /** This browser still has it, so it can be saved again. */
  here: boolean
  /** An earlier page made it */
  left: boolean
}

/** Where a recording goes while it runs */
export interface Tape {
  write(piece: Blob): void
  close(): Promise<Blob>
}

/** What the files themselves cannot say: how they are called, and when they were saved */
type Notes = Record<string, { name: string; saved?: number }>

const FOLDER = 'recordings'
const NOTES = 'otm:recordings'
const WEEK = 7 * 24 * 60 * 60 * 1000
/** So long a download may still read from a file that counts as saved. */
const GRACE = 10 * 60 * 1000

const folder = async () =>
  (await navigator.storage.getDirectory()).getDirectoryHandle(FOLDER, { create: true })

function notes(): Notes {
  try {
    return JSON.parse(localStorage.getItem(NOTES) ?? '{}')
  } catch {
    return {}
  }
}

function note(id: string, what: Notes[string] | null) {
  const all = notes()
  if (what) all[id] = what
  else delete all[id]
  try {
    localStorage.setItem(NOTES, JSON.stringify(all))
  } catch {
    // Then it only has a plain name later.
  }
}

/** Resolves with what lets go of it. While a page holds it, no other page touches that recording. */
function lock(id: string): Promise<() => void> {
  return new Promise((resolve) => {
    if (!navigator.locks) return resolve(() => {})
    navigator.locks
      .request(`${NOTES}:${id}`, () => new Promise<void>((free) => resolve(free)))
      .catch(() => resolve(() => {}))
  })
}

async function diskTape(id: string, onfull: () => void): Promise<Tape> {
  const worker = new Worker(new URL('./tape.worker.ts', import.meta.url), { type: 'module' })
  const answer = (wanted: string) =>
    new Promise<boolean>((resolve) => {
      worker.addEventListener('message', ({ data }) => {
        if (data === wanted) resolve(true)
        else if (wanted === 'open') resolve(false)
      })
      worker.addEventListener('error', () => resolve(false))
    })
  worker.postMessage([FOLDER, id])
  if (!(await answer('open'))) {
    worker.terminate()
    throw new Error('no file to write to')
  }
  let full = false
  worker.onmessage = ({ data }) => {
    if (data !== 'failed' || full) return
    full = true
    onfull()
  }
  return {
    write: (piece) => {
      // After a gap the rest would be of no use.
      if (!full) worker.postMessage(piece)
    },
    close: async () => {
      worker.postMessage(null)
      await answer('closed')
      worker.terminate()
      return (await (await folder()).getFileHandle(id)).getFile()
    },
  }
}

function memoryTape(type: string): Tape {
  const pieces: Blob[] = []
  return {
    write: (piece) => void pieces.push(piece),
    close: async () => new Blob(pieces, { type }),
  }
}

/** How many bytes still fit, when the browser says so */
export async function space(): Promise<number | null> {
  try {
    const { quota, usage = 0 } = await navigator.storage.estimate()
    return quota === undefined ? null : Math.max(0, quota - usage)
  } catch {
    return null
  }
}

class Recordings {
  list = $state<Recording[]>([])
  /** Ready to be saved, for as long as this page lives */
  #files = new Map<string, Blob>()
  #free = new Map<string, () => void>()

  /** Whether something would be lost or cut off if this page went away */
  get busy() {
    return this.list.some((r) => r.state === 'running' || r.state === 'saving')
  }

  /** What an earlier page left behind */
  get left() {
    return this.list.filter((r) => r.left)
  }

  /** Returns where to write, and whether that is on the disk. */
  async begin(name: string, type: string, onfull: () => void) {
    const at = Date.now()
    const id = `${at}.${type.split('/')[1]}`
    this.#free.set(id, await lock(id))
    note(id, { name })
    let tape: Tape
    let onDisk = true
    try {
      tape = await diskTape(id, onfull)
    } catch {
      tape = memoryTape(type)
      onDisk = false
      note(id, null)
    }
    this.list.push({ id, name, at, size: 0, state: 'running', here: true, left: false })
    return { tape, onDisk, recording: this.list.at(-1)! }
  }

  /** Makes a good file of what was written, and saves it where somebody asked for, or as a download. */
  async finish(recording: Recording, tape: Tape, target: FileSystemFileHandle | null) {
    recording.state = 'saving'
    try {
      const file = await tape.close()
      if (!file.size) return await this.remove(recording)
      recording.size = file.size
      this.#files.set(recording.id, await mend(file))
    } catch (error) {
      console.warn('The recording could not be finished', error)
      recording.state = 'failed'
      return
    }
    await this.save(recording, target)
  }

  async save(recording: Recording, target: FileSystemFileHandle | null = null) {
    const { id } = recording
    recording.state = 'saving'
    try {
      const file = await this.#file(id)
      if (target) {
        await file.stream().pipeTo(await target.createWritable())
        recording.name = target.name
        recording.here = false
        await this.#erase(id)
      } else {
        download(recording.name, file)
        note(id, { name: recording.name, saved: Date.now() })
        setTimeout(() => void this.remove(recording), GRACE)
      }
      recording.state = 'saved'
    } catch (error) {
      console.warn('The recording could not be saved', error)
      recording.state = 'failed'
    }
  }

  async remove({ id }: Recording) {
    this.list = this.list.filter((r) => r.id !== id)
    await this.#erase(id)
  }

  /** Finds what earlier pages left, and clears away what nobody needs any more. */
  async find(again = true) {
    try {
      const known = notes()
      const { held = [] } = await navigator.locks.query()
      const now = Date.now()
      let waits = false
      for await (const [id, handle] of files(await folder())) {
        if (this.list.some((r) => r.id === id)) continue
        if (held.some((l) => l.name === `${NOTES}:${id}`)) {
          waits = true
          continue
        }
        const at = Number.parseInt(id)
        const { name, saved } = known[id] ?? {}
        const { size } = await handle.getFile()
        if (!size || !(now - at < WEEK) || (saved && now - saved > GRACE)) await this.#erase(id)
        else if (!saved) {
          const plain = `meeting-${new Date(at).toISOString().slice(0, 10)}.${id.split('.')[1]}`
          this.list.push({
            id,
            name: name ?? plain,
            at,
            size,
            state: 'kept',
            here: true,
            left: true,
          })
        }
      }
      // A page that was just loaded again may not have let go of it yet.
      if (waits && again) setTimeout(() => void this.find(false), 3000)
    } catch {
      // Without this storage nothing was left.
    }
  }

  async #file(id: string): Promise<Blob> {
    const known = this.#files.get(id)
    if (known) return known
    const handle = await (await folder()).getFileHandle(id)
    const file = await mend(await handle.getFile())
    this.#files.set(id, file)
    return file
  }

  async #erase(id: string) {
    this.#files.delete(id)
    note(id, null)
    await folder()
      .then((f) => f.removeEntry(id))
      .catch(() => {})
    this.#free.get(id)?.()
    this.#free.delete(id)
  }
}

const files = (all: FileSystemDirectoryHandle) =>
  (all as unknown as { entries(): AsyncIterable<[string, FileSystemFileHandle]> }).entries()

export const recordings = new Recordings()
