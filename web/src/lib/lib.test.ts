import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { guestOrigin, onlyHere, roomIdFrom } from './api'
import { search } from './choices'
import { EMOJI, still } from './emoji'
import { reachable } from './ice'
import { pickLanguage, sameLanguage } from './languages'
import { fitGrid, loses, pageSize, qualityFor, sheet } from './layout'
import { follow, frame, NOBODY, type Floor } from './mini'
import type { Chat, Line, Person } from './protocol'
import { THEMES, themeFrom } from './themes'
import { place } from './tip'
import { chatToText, ending, fileName, shown, toSrt } from './transcript'

const line = (over: Partial<Line>): Line => ({
  id: 1,
  speaker: 1,
  name: 'Ada',
  at: 1_000_000,
  until: 1_002_500,
  text: ' Good morning',
  lang: 'en',
  translations: { tr: 'Günaydın ' },
  done: true,
  ...over,
})

describe('room links', () => {
  it('leads guests to the shared address, but only from localhost', () => {
    const shared = 'https://laptop.example.ts.net'
    expect(guestOrigin('http://localhost:8080', shared)).toBe(shared)
    expect(guestOrigin('http://localhost:8080', null)).toBe('http://localhost:8080')
    expect(guestOrigin('https://meet.example.com', shared)).toBe('https://meet.example.com')
  })

  it('knows which ones lead nowhere elsewhere', () => {
    expect(onlyHere('http://localhost:8080/r/a')).toBe(true)
    expect(onlyHere('http://127.0.0.1:8080/r/a')).toBe(true)
    expect(onlyHere('https://laptop.example.ts.net/r/a')).toBe(false)
  })

  it('reads codes and links, and nothing else', () => {
    expect(roomIdFrom(' abc-defg-hij ')).toBe('abc-defg-hij')
    expect(roomIdFrom('https://meet.example/r/abc-defg-hij#host=x')).toBe('abc-defg-hij')
    expect(roomIdFrom('https://meet.example/r/abc')).toBeNull()
    expect(roomIdFrom('evil-abc-defg-hij')).toBeNull()
  })
})

describe('themes', () => {
  /** WCAG 2 relative luminance */
  const luminance = (hex: string) => {
    const [r, g, b] = [1, 3, 5].map((i) => {
      const v = parseInt(hex.slice(i, i + 2), 16) / 255
      return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
    }) as [number, number, number]
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }

  it('keep white text readable, except on the bright spot, where there is none', () => {
    for (const [name, colors] of Object.entries(THEMES)) {
      for (const color of colors.slice(0, 4)) {
        expect(1.05 / (luminance(color) + 0.05), `${name} ${color}`).toBeGreaterThan(4.5)
      }
    }
  })

  // Without WebGL this gradient is behind all the text. The drifting colors only pass by.
  it('keep the softer text readable even on the brightest grain', () => {
    const css = readFileSync(new URL('../ui/Backdrop.svelte', import.meta.url), 'utf8')
    const grain = +css.match(/soft-light;\s+opacity: ([\d.]+)/)![1]!
    const alpha = +css.match(/--text-soft: oklch\(1 0 0 \/ ([\d.]+)\)/)![1]!
    /** The soft light of a white grain, as CSS Compositing defines it */
    const lit = (v: number) =>
      v + grain * ((v <= 0.25 ? ((16 * v - 12) * v + 4) * v : v ** 0.5) - v)
    const hex = (values: number[]) =>
      `#${values
        .map((v) =>
          Math.round(v * 255)
            .toString(16)
            .padStart(2, '0'),
        )
        .join('')}`
    for (const [name, colors] of Object.entries(THEMES)) {
      for (const color of colors.slice(0, 2)) {
        const below = [1, 3, 5].map((i) => lit(parseInt(color.slice(i, i + 2), 16) / 255))
        const text = below.map((v) => alpha + v * (1 - alpha))
        const seen = (luminance(hex(text)) + 0.05) / (luminance(hex(below)) + 0.05)
        expect(seen, `${name} ${color}`).toBeGreaterThan(4.5)
      }
    }
  })

  it('ignore names that do not exist', () => {
    expect(themeFrom('ember')).toBe('ember')
    expect(themeFrom('constructor')).toBeNull()
    expect(themeFrom(null)).toBeNull()
  })
})

describe('languages', () => {
  const supported = ['en', 'tr', 'pt-BR', 'pt-PT', 'zh-Hans', 'zh-Hant']
  it('matches what browsers send', () => {
    expect(pickLanguage(['tr-TR'], supported)).toBe('tr')
    expect(pickLanguage(['pt-PT'], supported)).toBe('pt-PT')
    expect(pickLanguage(['zh-TW'], supported)).toBe('zh-Hant')
    expect(pickLanguage(['zh-CN'], supported)).toBe('zh-Hans')
    expect(pickLanguage(['xx', 'tr'], supported)).toBe('tr')
    expect(pickLanguage([], supported)).toBe('en')
  })
  it('treats variants as one language', () => {
    expect(sameLanguage('pt-BR', 'pt-PT')).toBe(true)
  })
})

describe('layout', () => {
  it('keeps every tile inside the stage', () => {
    for (let n = 1; n <= 25; n++) {
      for (const [w, h] of [
        [1200, 700],
        [390, 700],
        [800, 300],
      ] as const) {
        const g = fitGrid(n, w, h, 12)
        expect(g.cols * g.rows).toBeGreaterThanOrEqual(n)
        expect(g.cols * g.width + (g.cols - 1) * 12).toBeLessThanOrEqual(w)
        expect(g.rows * g.height + (g.rows - 1) * 12).toBeLessThanOrEqual(h)
      }
    }
  })
  it('fills whole rows when it has the choice', () => {
    expect(fitGrid(4, 1890, 600, 12).cols).toBe(2)
  })
  it('puts two people side by side on a wide screen and on top of each other on a phone', () => {
    expect(fitGrid(2, 1200, 600, 12).cols).toBe(2)
    expect(fitGrid(2, 390, 700, 12).cols).toBe(1)
  })
  it('gives everybody in a recording a place of their own', () => {
    for (const screen of [false, true]) {
      for (let count = 1; count <= (screen ? 5 : 9); count++) {
        const { screen: big, tiles } = sheet(count, screen, 1280, 720, 12)
        const boxes = big ? [big, ...tiles] : tiles
        expect(tiles).toHaveLength(count)
        for (const [i, a] of boxes.entries()) {
          expect(a.x).toBeGreaterThanOrEqual(0)
          expect(a.y).toBeGreaterThanOrEqual(0)
          expect(a.x + a.width).toBeLessThanOrEqual(1280)
          expect(a.y + a.height).toBeLessThanOrEqual(720)
          for (const b of boxes.slice(i + 1)) {
            const apart =
              a.x + a.width <= b.x ||
              b.x + b.width <= a.x ||
              a.y + a.height <= b.y ||
              b.y + b.height <= a.y
            expect(apart, `${count} people, screen ${screen}`).toBe(true)
          }
        }
      }
    }
  })

  it('shows an upright phone whole, but fills a tile with an ordinary camera', () => {
    expect(loses(9 / 16, 16 / 9)).toBe(true)
    expect(loses(4 / 3, 2.2)).toBe(false)
    expect(loses(9 / 16, 4 / 5)).toBe(false)
  })

  it('asks for no video when nothing is shown', () => {
    expect(qualityFor(0)).toBe('off')
    expect(qualityFor(1000)).toBe('high')
    expect(pageSize(390, 700)).toBeGreaterThanOrEqual(4)
  })
})

describe('transcript', () => {
  it('shows the reader their own language and keeps the original', () => {
    expect(shown(line({}), 'tr')).toEqual({
      text: 'Günaydın',
      lang: 'tr',
      original: 'Good morning',
    })
    expect(shown(line({}), 'en')).toEqual({ text: 'Good morning', lang: 'en', original: null })
    expect(shown(line({}), 'de').text).toBe('Good morning')
  })
  it('shortens long speeches at the start of a sentence when it can', () => {
    expect(ending('Short.', 20)).toBe('Short.')
    expect(ending('This one is gone by now. The second sentence stays.', 30)).toBe(
      'The second sentence stays.',
    )
    expect(ending('one two three four five six', 14)).toBe('…four five six')
    expect(ending('A long sentence that goes on and on. Yes.', 20)).toBe('…on and on. Yes.')
  })

  it('starts subtitles at zero', () => {
    const srt = toSrt([line({}), line({ id: 2, at: 1_061_200, until: 1_061_300 })], 'tr')
    expect(srt).toContain('1\n00:00:00,000 --> 00:00:02,500\nAda: Günaydın')
    expect(srt).toContain('2\n00:01:01,200 --> 00:01:02,200')
  })

  it('keeps the chat in the language of the reader, with the names of files', () => {
    const at = new Date(2027, 0, 2, 9, 5, 7).getTime()
    const hello = { id: 1, from: 1, name: 'Ada', at, text: 'Hello', lang: 'en' }
    const file = { id: 'x', name: 'plan.pdf', mime: 'application/pdf', size: 1 }
    const chat: Chat[] = [
      { ...hello, translations: { tr: 'Merhaba' } },
      { ...hello, text: '', translations: {}, file },
    ]
    expect(chatToText(chat, 'tr')).toBe(
      '[09:05:07] Ada: Merhaba\n           (Hello)\n[09:05:07] Ada: [plan.pdf]',
    )
  })

  it('names files so that every system takes them', () => {
    expect(fileName({ id: 'abc', name: 'Q3/Q4: plan?' })).toMatch(/^Q3 Q4 plan-\d{4}-\d\d-\d\d$/)
    expect(fileName({ id: 'abc', name: '' })).toMatch(/^abc-/)
  })
})

describe('glass', () => {
  type Rgb = [number, number, number]
  /** CSS Color 4: OKLCH to linear sRGB, cut to what a screen can show */
  function linear(l: number, c: number, h: number): Rgb {
    const a = c * Math.cos((h * Math.PI) / 180)
    const b = c * Math.sin((h * Math.PI) / 180)
    const x = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3
    const y = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3
    const z = (l - 0.0894841775 * a - 1.291485548 * b) ** 3
    return [
      4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z,
      -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z,
      -0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z,
    ].map((v) => Math.min(1, Math.max(0, v))) as Rgb
  }
  const encode = (v: number) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)
  const decode = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
  /** Browsers mix layers in gamma-encoded sRGB. */
  const over = (top: Rgb, alpha: number, below: Rgb) =>
    top.map((v, i) => decode(encode(v) * alpha + encode(below[i]!) * (1 - alpha))) as Rgb
  const light = ([r, g, b]: Rgb) => 0.2126 * r + 0.7152 * g + 0.0722 * b
  const contrast = (a: Rgb, b: Rgb) => {
    const [high, low] = [light(a), light(b)].toSorted((x, y) => y - x)
    return (high! + 0.05) / (low! + 0.05)
  }

  const OKLCH = /oklch\(([\d.]+) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+))?\)/g
  const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8')
  const rule = css.slice(css.indexOf('/* Frosted glass.'))
  /** The light and the dark value of a color that cards bring along */
  const pair = (name: string) => {
    const line = rule.match(new RegExp(`--${name}: ([^;]+);`))![1]!
    return [...line.matchAll(OKLCH)].map(([, l, c, h, alpha]) => ({
      color: linear(+l!, +c!, +h!),
      alpha: +(alpha ?? 1),
    }))
  }

  it('keeps text readable over every color of every theme', () => {
    const [pane, surface, soft] = [pair('pane'), pair('surface'), pair('text-soft')]
    for (const [name, colors] of Object.entries(THEMES)) {
      for (const hex of colors) {
        const paint = [1, 3, 5].map((i) => decode(parseInt(hex.slice(i, i + 2), 16) / 255)) as Rgb
        for (const mode of [0, 1]) {
          const card = over(pane[mode]!.color, pane[mode]!.alpha, paint)
          const field = over(surface[mode]!.color, surface[mode]!.alpha, card)
          for (const below of [card, field]) {
            const seen = contrast(soft[mode]!.color, below)
            expect(seen, `${name} ${hex} ${mode ? 'dark' : 'light'}`).toBeGreaterThan(4.5)
          }
        }
      }
    }
  })
})

describe('search in a list', () => {
  const choices = [
    { value: 'en', label: 'English', detail: 'İngilizce' },
    { value: 'es', label: 'Español', detail: 'İspanyolca' },
    { value: 'tr', label: 'Türkçe' },
    { value: 'tk', label: 'Türkmen dili' },
    { value: 'crh', label: 'Kırım Türkçesi' },
  ]
  const found = (text: string) => search(choices, text).map((c) => c.value)
  it('forgives missing accents and knows both names', () => {
    expect(found('espanol')).toEqual(['es'])
    expect(found('ingiliz')).toEqual(['en'])
    expect(found('kirim')).toEqual(['crh'])
    expect(found('TÜRKÇE')).toEqual(['tr', 'crh'])
    expect(found('xyz')).toEqual([])
    expect(found(' ')).toHaveLength(5)
  })
})

describe('hints', () => {
  it('stay inside the window', () => {
    const at = (left: number, top: number) =>
      place({ left, top, bottom: top + 40, width: 40 }, { width: 120, height: 30 }, 400)
    expect(at(180, 300)).toEqual({ x: 140, y: 262, below: false })
    expect(at(0, 300).x).toBe(8)
    expect(at(360, 300).x).toBe(272)
    expect(at(180, 10)).toEqual({ x: 140, y: 58, below: true })
  })
})

describe('emoji', () => {
  it('each have a picture, once', () => {
    expect(new Set(EMOJI).size).toBe(24)
    expect(EMOJI.filter((e) => !still(e))).toEqual([])
    expect(still('🦄')).toBeUndefined()
  })
})

describe('addresses', () => {
  it('only tells the server what it can use', () => {
    const told = (type: RTCIceCandidateType, address: string | null) => reachable({ type, address })
    expect(told('srflx', '203.0.113.9')).toBe(true)
    expect(told('host', '192.168.1.20')).toBe(false)
    expect(told('host', '3f1c.local')).toBe(false)
    expect(told('host', null)).toBe(false)
    expect(told('host', '100.63.0.1')).toBe(false)
    expect(told('host', '100.64.0.1')).toBe(true)
    expect(told('host', '100.127.9.1')).toBe(true)
    expect(told('host', '100.128.0.1')).toBe(false)
  })
})

describe('mini window', () => {
  const person = (id: number, over: Partial<Person> = {}) =>
    ({ id, camera: false, screen: false, ...over }) as Person
  /** Runs the clock in steps of 200 ms, like the window does. */
  const listen = (floor: Floor, speaking: number[], from: number, to: number) => {
    for (let now = from; now < to; now += 200) floor = follow(floor, speaking, now)
    return floor
  }

  it('follows the conversation, but not a cough or a short pause', () => {
    let floor = listen(NOBODY, [2], 0, 1000)
    expect(floor.id).toBe(2)
    floor = listen(floor, [2, 3], 1000, 1600)
    expect(floor.id, 'someone coughs').toBe(2)
    floor = listen(floor, [], 1600, 9000)
    expect(floor.id, 'silence').toBe(2)
    floor = listen(floor, [3], 9000, 9300)
    expect(floor.id, 'a short word').toBe(2)
    floor = listen(floor, [3], 9300, 10000)
    expect(floor.id).toBe(3)
    floor = listen(floor, [2, 3], 10000, 14000)
    expect(floor.id, 'talks over them').toBe(2)
  })

  it('prefers a shared screen, then the speaker, then a camera', () => {
    const [me, ada, bora] = [person(1, { camera: true }), person(2), person(3, { camera: true })]
    const all = [me, ada, bora]
    expect(frame(all, 1, 2).main).toEqual({ person: ada, screen: false })
    expect(frame(all, 1, null).main?.person).toBe(bora)
    expect(frame([me], 1, null).main?.person).toBe(me)
    const sharing = person(2, { screen: true })
    expect(frame([me, sharing, bora], 1, 3)).toEqual({
      main: { person: sharing, screen: true },
      corner: bora,
    })
    // The own screen would show itself.
    expect(frame([person(1, { screen: true }), ada], 1, null).main?.person).toBe(ada)
  })
})
