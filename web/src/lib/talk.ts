/** People let go of the key while the last syllable is still on its way. */
const TAIL = 250

/** Push to talk: the microphone is on for as long as a key is down. */
export class Talk {
  active = false
  #timer: ReturnType<typeof setTimeout> | undefined
  #turn: (on: boolean) => void

  constructor(turn: (on: boolean) => void) {
    this.#turn = turn
  }

  press() {
    clearTimeout(this.#timer)
    if (this.active) return
    this.active = true
    this.#turn(true)
  }

  release() {
    if (!this.active) return
    clearTimeout(this.#timer)
    this.#timer = setTimeout(() => {
      this.active = false
      this.#turn(false)
    }, TAIL)
  }

  /** Somebody used the microphone button or was muted, which counts more. */
  forget() {
    clearTimeout(this.#timer)
    this.active = false
  }
}

const LOUD = 0.12
/** A cough is shorter */
const SPEECH = 600
const PAUSE = 60_000

/** Notices when somebody talks into a microphone that is off, but does not nag. */
export class Murmur {
  #talked = 0
  #last = 0
  #quietUntil = 0

  /** Takes a loudness from 0 to 1, several times a second. */
  hear(level: number, now: number): boolean {
    const step = Math.min(100, Math.max(0, now - this.#last))
    this.#last = now
    this.#talked = level > LOUD ? this.#talked + step : Math.max(0, this.#talked - step / 2)
    if (this.#talked < SPEECH || now < this.#quietUntil) return false
    this.#talked = 0
    this.#quietUntil = now + PAUSE
    return true
  }

  /** The last word before muting does not count. */
  reset() {
    this.#talked = 0
  }
}
