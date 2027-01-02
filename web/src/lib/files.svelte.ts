import { SvelteMap } from 'svelte/reactivity'
import type { Call } from './call.svelte'
import {
  isRedrawn,
  isShown,
  MOST,
  prepare,
  problemOf,
  Refused,
  upload,
  type Problem,
} from './files'
import type { SentFile } from './protocol'
import { download } from './transcript'

/** A file on its way out. As a draft it waits next to the text box */
export interface Item {
  key: number
  source: File
  /** A small preview, for pictures */
  url: string | null
  /** What was written along with it */
  text: string
  state: 'draft' | 'waiting' | 'sending' | 'failed'
  /** How much of it arrived, from 0 to 1 */
  done: number
  problem: Problem | null
  /** What the server calls it, once it has all of it */
  id: string | null
}

/** A picture that is here, or what became of a download */
export type Got = { url: string; blob: Blob } | 'loading' | 'gone' | 'failed'

/** The message follows right after its file. */
const ECHO = 10_000
const LOOK = 100

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

/** The files of the chat: those on their way out, and the pictures that were fetched. */
export class Files {
  items = $state<Item[]>([])
  /** What could not even be chosen */
  refused = $state<{ name: string; problem: Problem }[]>([])
  readonly got = new SvelteMap<string, Got>()
  readonly drafts = $derived(this.items.filter((i) => i.state === 'draft'))
  /** Without those whose message is already there */
  readonly outgoing = $derived(
    this.items.filter((i) => i.state !== 'draft' && !this.#arrived(i.id)),
  )

  #call: Pick<Call, 'status' | 'pass' | 'room' | 'chat' | 'features' | 'send'>
  #key = 0
  #running = false
  #stops = new Map<number, AbortController>()

  constructor(call: Call) {
    this.#call = call
  }

  get #address() {
    return `/api/rooms/${this.#call.room?.id}/files`
  }

  #arrived(id: string | null) {
    return !!id && this.#call.chat.some((c) => c.file?.id === id)
  }

  choose(files: Iterable<File>) {
    this.refused = []
    for (const source of files) {
      const problem =
        this.items.length >= MOST ? 'tooMany' : problemOf(source, this.#call.features.files)
      if (problem) {
        this.refused.push({ name: source.name, problem })
        continue
      }
      const url = isRedrawn(source) || isShown(source.type) ? URL.createObjectURL(source) : null
      const key = ++this.#key
      this.items.push({
        key,
        source,
        url,
        text: '',
        state: 'draft',
        done: 0,
        problem: null,
        id: null,
      })
    }
  }

  /** Sends what was chosen, one after the other. The text goes with the first. */
  post(text: string) {
    this.refused = []
    for (const [i, item] of this.drafts.entries()) {
      Object.assign(item, { state: 'waiting', text: i ? '' : text })
    }
    void this.#run()
  }

  retry(key: number) {
    const item = this.items.find((i) => i.key === key)
    if (item) Object.assign(item, { state: 'waiting', problem: null, done: 0 })
    void this.#run()
  }

  /** Returns what was written along with it, so that it is not lost. */
  remove(key: number): string {
    this.#stops.get(key)?.abort()
    const item = this.items.find((i) => i.key === key)
    this.items = this.items.filter((i) => i.key !== key)
    if (item?.url) URL.revokeObjectURL(item.url)
    return item?.text ?? ''
  }

  async #run() {
    if (this.#running) return
    this.#running = true
    for (let item; (item = this.items.find((i) => i.state === 'waiting'));) {
      const { key } = item
      const stop = new AbortController()
      this.#stops.set(key, stop)
      try {
        await this.#deliver(item, stop.signal)
        this.remove(key)
      } catch (error) {
        const problem = error instanceof Refused ? error.problem : 'offline'
        Object.assign(item, { state: 'failed', problem })
      }
      this.#stops.delete(key)
    }
    this.#running = false
  }

  async #deliver(item: Item, signal: AbortSignal) {
    const call = this.#call
    item.state = 'sending'
    const file = await prepare(item.source, call.features.files)
    // The connection can break on the way, and after a restart the server knows nothing of a file.
    for (let tries = 0; tries < 3; tries++) {
      await this.#until(() => call.status === 'live', Infinity, signal)
      const { pass } = call
      let sent
      try {
        sent = await upload(this.#address, pass, file, signal, (done) => (item.done = done))
      } catch (error) {
        // With the seat of before it could not work.
        const moved = pass !== call.pass || call.status !== 'live'
        if (moved && !signal.aborted && (error as Refused).problem === 'offline') continue
        throw error
      }
      const { id } = sent
      item.id = id
      await this.#until(() => call.status === 'live', Infinity, signal)
      call.send({ type: 'chat', text: item.text, file: id })
      if (await this.#until(() => this.#arrived(id), ECHO, signal)) {
        // No need to fetch what is here anyway.
        if (isShown(file.blob.type)) this.#keep(id, file.blob)
        return
      }
    }
    throw new Refused('offline')
  }

  async #until(check: () => boolean, patience: number, signal: AbortSignal) {
    for (let waited = 0; waited <= patience; waited += LOOK) {
      if (signal.aborted) throw new Refused('offline')
      if (check()) return true
      await pause(LOOK)
    }
    return false
  }

  #keep(id: string, blob: Blob) {
    if (typeof this.got.get(id) === 'object') return
    this.got.set(id, { url: URL.createObjectURL(blob), blob })
  }

  /** Fetches a picture, once. */
  async show(file: SentFile) {
    const got = this.got.get(file.id)
    if (got && got !== 'failed') return
    const blob = await this.#fetch(file)
    if (blob) this.#keep(file.id, blob)
  }

  /** Puts a file into the downloads. */
  async save(file: SentFile) {
    const got = this.got.get(file.id)
    if (got === 'loading' || got === 'gone') return
    if (typeof got === 'object') return download(file.name, got.blob)
    const blob = await this.#fetch(file)
    if (!blob) return
    if (isShown(file.mime)) this.#keep(file.id, blob)
    else this.got.delete(file.id)
    download(file.name, blob)
  }

  async #fetch({ id, mime }: SentFile): Promise<Blob | null> {
    this.got.set(id, 'loading')
    const headers = { authorization: `Bearer ${this.#call.pass}` }
    let what: Got = 'failed'
    try {
      const answer = await fetch(`${this.#address}/${id}`, { headers })
      if (answer.status === 404) what = 'gone'
      // Only pictures keep their kind. Nothing else can open in the page that way.
      const type = isShown(mime) ? mime : 'application/octet-stream'
      if (answer.ok) {
        const blob = new Blob([await answer.blob()], { type })
        // It may have been deleted meanwhile.
        if (this.got.get(id) === 'loading') return blob
        return null
      }
    } catch {
      // The line broke. Pressing it again tries again.
    }
    if (this.got.has(id)) this.got.set(id, what)
    return null
  }

  /** Lets go of files whose message is gone. */
  prune() {
    const here = new Set(this.#call.chat.map((c) => c.file?.id))
    for (const [id, got] of [...this.got]) {
      if (here.has(id)) continue
      if (typeof got === 'object') URL.revokeObjectURL(got.url)
      this.got.delete(id)
    }
  }

  /** The meeting is over for us, so nothing more goes out. */
  stop() {
    for (const { key } of [...this.items]) this.remove(key)
    this.refused = []
  }
}
