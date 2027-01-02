import { sameLanguage } from './languages'
import type { Chat, Line } from './protocol'

export interface Shown {
  /** What the reader should see first */
  text: string
  /** Language of `text`, when known */
  lang: string | null
  /** The speaker's own words, when `text` is a translation */
  original: string | null
}

/** Picks the reader's language when there is a translation, and the original otherwise. */
export function shown(
  item: { text: string; lang: string | null; translations: Record<string, string> },
  reader: string,
): Shown {
  const original = item.text.trim()
  if (item.lang && sameLanguage(item.lang, reader)) {
    return { text: original, lang: item.lang, original: null }
  }
  const translated = item.translations[reader]?.trim()
  if (!translated) return { text: original, lang: item.lang, original: null }
  return { text: translated, lang: reader, original: original || null }
}

const two = (n: number) => String(n).padStart(2, '0')

function srtTime(ms: number): string {
  const s = Math.floor(ms / 1000)
  const rest = String(Math.floor(ms % 1000)).padStart(3, '0')
  return `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)},${rest}`
}

const stamp = (at: number) => {
  const time = new Date(at)
  return `${two(time.getHours())}:${two(time.getMinutes())}:${two(time.getSeconds())}`
}

/** What files of this meeting are called, without the ending */
export function fileName(room: { id: string; name: string } | null): string {
  // Windows does not take these.
  const name = (room?.name || room?.id || 'meeting').replace(/[\\/:*?"<>|\s]+/g, ' ').trim()
  return `${name || 'meeting'}-${new Date().toISOString().slice(0, 10)}`
}

/** The chat, with the names of files that were sent in it */
export function chatToText(chat: Chat[], reader: string): string {
  return chat
    .map((message) => {
      const { text, original } = shown(message, reader)
      const words = [text, message.file && `[${message.file.name}]`].filter(Boolean).join(' ')
      const more = original ? `\n           (${original})` : ''
      return `[${stamp(message.at)}] ${message.name}: ${words}${more}`
    })
    .join('\n')
}

export function toText(lines: Line[], reader: string): string {
  return lines
    .map((line) => {
      const { text, original } = shown(line, reader)
      return (
        `[${stamp(line.at)}] ${line.name}: ${text}` + (original ? `\n           (${original})` : '')
      )
    })
    .join('\n')
}

/** Subtitles that start at the first spoken line. */
export function toSrt(lines: Line[], reader: string): string {
  const start = lines[0]?.at ?? 0
  return lines
    .map((line, i) => {
      const from = line.at - start
      const until = Math.max(line.until - start, from + 1000)
      const text = shown(line, reader).text
      return `${i + 1}\n${srtTime(from)} --> ${srtTime(until)}\n${line.name}: ${text}\n`
    })
    .join('\n')
}

/**
 * The end of a long speech, where the news is. It starts with a whole sentence when one fits, and
 * with a whole word otherwise.
 */
export function ending(text: string, max: number): string {
  if (text.length <= max) return text
  const from = text.length - max
  const sentence = /(?<=[.!?…؟]\s+|[。！？])\S/g
  sentence.lastIndex = from
  const start = sentence.exec(text)?.index
  // A few last words alone would tear the end from its sentence.
  if (start !== undefined && text.length - start >= max / 3) return text.slice(start)
  const cut = text.slice(from)
  return `…${cut.slice(cut.indexOf(' ') + 1)}`
}

export function download(name: string, content: string | Blob) {
  const text = { type: 'text/plain;charset=utf-8' }
  const url = URL.createObjectURL(typeof content === 'string' ? new Blob([content], text) : content)
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.click()
  // A long recording takes a while to reach the disk.
  setTimeout(() => URL.revokeObjectURL(url), 60_000)
}
