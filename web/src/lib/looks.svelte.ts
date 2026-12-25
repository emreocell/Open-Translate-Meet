import type { PeerId } from './protocol'

/** An AI that asks to see one picture */
export interface Question {
  token: number
  agent: PeerId
  by: string
  screen: boolean
}

/** An AI that may look without asking again, until the meeting is over */
export type Pass = Omit<Question, 'token'>

/** How long the server waits for an answer, in seconds */
export const PATIENCE = 25

/**
 * What this person lets AIs see. It lives here and nowhere else: the server only ever gets the
 * pictures, and closing the page forgets every permission.
 */
export class Looks {
  /** Questions without an answer, and when they came */
  open = $state<(Question & { at: number })[]>([])
  passes = $state<Pass[]>([])
  /** An own picture that was just taken. Changes with each one */
  taken = $state<{ key: number; screen: boolean } | null>(null)

  #take: (screen: boolean) => Promise<string | null>
  #answer: (token: number, image?: string) => void
  #timer = 0

  constructor(
    take: (screen: boolean) => Promise<string | null>,
    answer: (token: number, image?: string) => void,
  ) {
    this.#take = take
    this.#answer = answer
  }

  /** Returns whether the person has to decide. */
  asked(question: Question): boolean {
    if (this.pass(question.agent, question.screen)) {
      void this.#give(question)
      return false
    }
    this.open.push({ ...question, at: Date.now() })
    return true
  }

  pass(agent: PeerId, screen: boolean): Pass | undefined {
    return this.passes.find((p) => p.agent === agent && p.screen === screen)
  }

  allow(token: number, always = false) {
    const question = this.#close(token)
    if (!question) return
    const { agent, by, screen } = question
    if (always && !this.pass(agent, screen)) this.passes.push({ agent, by, screen })
    void this.#give(question)
  }

  refuse(token: number) {
    if (this.#close(token)) this.#answer(token)
  }

  /** The question ended without an answer. */
  over(token: number) {
    this.#close(token)
  }

  revoke({ agent, screen }: Pass) {
    this.passes = this.passes.filter((p) => p.agent !== agent || p.screen !== screen)
  }

  /** Only those who are still here keep their permission. */
  keep(people: PeerId[]) {
    this.passes = this.passes.filter((p) => people.includes(p.agent))
    this.open = this.open.filter((q) => people.includes(q.agent))
  }

  /** The connection was lost, and every open question with it. */
  drop() {
    this.open = []
  }

  forget() {
    this.open = []
    this.passes = []
  }

  /** Shows for a moment that a picture was taken. */
  show(screen: boolean) {
    this.taken = { key: (this.taken?.key ?? 0) + 1, screen }
    clearTimeout(this.#timer)
    this.#timer = window.setTimeout(() => (this.taken = null), 2600)
  }

  #close(token: number): Question | undefined {
    const question = this.open.find((q) => q.token === token)
    this.open = this.open.filter((q) => q.token !== token)
    return question
  }

  async #give({ token, screen }: Question) {
    const image = await this.#take(screen).catch(() => null)
    // Without an image the server would hear a no. An empty one says that it did not work.
    this.#answer(token, image ?? '')
  }
}
