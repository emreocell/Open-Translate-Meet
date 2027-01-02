export interface Notice {
  key: number
  text: string
  /** Something to press, such as "Open" */
  action?: { label: string; run: () => void } | undefined
  /** Stays until somebody closes it */
  sticky: boolean
  /** What closes it is not a cross but these words, such as "Not now" */
  later?: string | undefined
  /** What it is about, to take it back when that is over */
  tag?: string | undefined
}

let key = 0

export class Notices {
  list = $state<Notice[]>([])

  add(text: string, options: Partial<Omit<Notice, 'key' | 'text'>> = {}) {
    if (this.list.some((n) => n.text === text)) return
    const notice: Notice = {
      key: ++key,
      text,
      action: options.action,
      sticky: options.sticky ?? false,
      later: options.later,
      tag: options.tag,
    }
    // Three fit. What still needs an answer outlasts what passes by itself.
    const old = this.list.length < 3 ? null : (this.list.find((n) => !n.sticky) ?? this.list[0])
    this.list = [...this.list.filter((n) => n !== old), notice]
    if (!notice.sticky) setTimeout(() => this.close(notice.key), 5000)
  }

  /** With a colon at the end, everything of that kind goes. */
  drop(tag: string) {
    const gone = (n: Notice) => (tag.endsWith(':') ? n.tag?.startsWith(tag) : n.tag === tag)
    this.list = this.list.filter((n) => !gone(n))
  }

  close(id: number) {
    this.list = this.list.filter((n) => n.key !== id)
  }
}
