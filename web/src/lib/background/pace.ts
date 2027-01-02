/**
 * What slow devices do without: first some of the size, then every other mask. Finding the person
 * takes the same time at every size.
 */
export const LEVELS = [
  { edge: 1280, every: 1 },
  { edge: 960, every: 1 },
  { edge: 960, every: 2 },
  { edge: 640, every: 2 },
]
/** More milliseconds than this, and a picture comes too late for 30 in a second */
const TIGHT = 30
/** So few that one level more will fit too */
const EASY = 13
/** With fewer than 7 pictures in a second it is better to stop */
const HOPELESS = 150
/** Pictures that are not judged, and how many it takes to judge */
const WARM_UP = 12
const ENOUGH = 45
/** As many milliseconds are enough too, for both. Else help would come last where it is needed most */
const WARM_UP_MS = 1500
const ENOUGH_MS = 2500

/** Watches how long the pictures take, and asks for less when a device cannot keep up. */
export class Pace {
  #level = 0
  #seen = 0
  #spent = 0
  #last = 0
  #times: number[] = []
  #easy = 0
  /** How many easy rounds it takes to go back up. Doubles each time, or it would never settle */
  #patience = 4

  get level() {
    return LEVELS[this.#level]!
  }

  /** Takes the milliseconds of one picture. */
  took(ms: number): 'less' | 'more' | 'slow' | null {
    // Together with the one before, as only every other one may have a new mask.
    const both = (ms + this.#last) / 2
    this.#last = ms
    this.#spent += ms
    if (this.#seen < WARM_UP) {
      this.#seen = this.#spent < WARM_UP_MS ? this.#seen + 1 : WARM_UP
      if (this.#seen === WARM_UP) this.#spent = 0
      return null
    }
    this.#times.push(both)
    const last = this.#level === LEVELS.length - 1
    if (this.#times.length < ENOUGH && (last || this.#spent < ENOUGH_MS)) return null
    // The middle one, so that a hiccup of the computer does not count.
    const middle = this.#times.sort((a, b) => a - b)[this.#times.length >> 1]!
    this.#times = []
    this.#spent = 0
    if (last && middle > HOPELESS) return 'slow'
    if (!last && middle > TIGHT) return this.#go(1)
    this.#easy = middle < EASY ? this.#easy + 1 : 0
    if (!this.#level || this.#easy < this.#patience) return null
    this.#patience *= 2
    return this.#go(-1)
  }

  #go(step: 1 | -1) {
    this.#level += step
    this.#seen = this.#spent = this.#easy = 0
    return step > 0 ? 'less' : 'more'
  }
}
