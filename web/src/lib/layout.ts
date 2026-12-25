import type { Quality } from './protocol'

export interface Grid {
  /** Tiles next to each other */
  cols: number
  rows: number
  width: number
  height: number
}

/** The arrangement that gives every tile the most room. */
export function fitGrid(count: number, width: number, height: number, gap: number): Grid {
  // Faces survive a crop, so tall windows may use taller tiles.
  const shape = width / height
  const ratios = shape > 1.4 ? [16 / 9] : shape > 1.1 ? [16 / 9, 4 / 3] : [16 / 9, 4 / 3, 1, 4 / 5]
  let best: Grid = { cols: 1, rows: Math.max(count, 1), width: 0, height: 0 }
  for (let cols = 1; cols <= Math.max(count, 1); cols++) {
    const rows = Math.ceil(count / cols) || 1
    const cellW = (width - gap * (cols - 1)) / cols
    const cellH = (height - gap * (rows - 1)) / rows
    for (const ratio of ratios) {
      const w = Math.min(cellW, cellH * ratio)
      const h = w / ratio
      if (w > 0 && w * h > best.width * best.height * 1.02) {
        best = { cols, rows, width: Math.floor(w), height: Math.floor(h) }
      }
    }
  }
  return best
}

export interface Box {
  x: number
  y: number
  width: number
  height: number
}

/** Puts the tiles of a grid into the middle of an area. */
function placed(grid: Grid, count: number, area: Box, gap: number): Box[] {
  const top = area.y + (area.height - grid.rows * grid.height - (grid.rows - 1) * gap) / 2
  return Array.from({ length: count }, (_, i) => {
    const row = Math.floor(i / grid.cols)
    // The last row may have fewer people. They stand in the middle.
    const inRow = Math.min(grid.cols, count - row * grid.cols)
    const start = area.x + (area.width - inRow * grid.width - (inRow - 1) * gap) / 2
    return {
      x: start + (i % grid.cols) * (grid.width + gap),
      y: top + row * (grid.height + gap),
      width: grid.width,
      height: grid.height,
    }
  })
}

/** Places for a recorded picture: a shared screen with people beside it, or people in a grid. */
export function sheet(
  count: number,
  screen: boolean,
  width: number,
  height: number,
  gap: number,
): { screen: Box | null; tiles: Box[] } {
  if (screen) {
    const h = Math.floor((height - gap * 6) / 5)
    const w = Math.floor((h * 16) / 9)
    const top = (height - count * h - (count - 1) * gap) / 2
    const x = width - gap - w
    const tiles = Array.from({ length: count }, (_, i) => ({
      x,
      y: top + i * (h + gap),
      width: w,
      height: h,
    }))
    return { screen: { x: gap, y: gap, width: x - gap * 2, height: height - gap * 2 }, tiles }
  }
  const grid = fitGrid(count, width - gap * 2, height - gap * 2, gap)
  const tiles = placed(grid, count, { x: 0, y: 0, width, height }, gap)
  return { screen: null, tiles }
}

/** Whether filling a box would cut away most of a picture, like an upright phone in a wide tile. */
export function loses(picture: number, box: number): boolean {
  return Math.min(picture / box, box / picture) < 0.5
}

/** How many tiles fit on one page before faces get too small to read. */
export function pageSize(width: number, height: number): number {
  const minimum = width < 640 ? 150 : 210
  const cols = Math.max(1, Math.floor(width / minimum))
  const rows = Math.max(1, Math.floor(height / (minimum * (width < 640 ? 0.9 : 0.62))))
  return Math.min(Math.max(cols * rows, 2), 25)
}

/** The smallest simulcast layer that still looks sharp at this size, in device pixels. */
export function qualityFor(height: number): Quality {
  if (height <= 0) return 'off'
  if (height <= 220) return 'low'
  if (height <= 460) return 'medium'
  return 'high'
}

/** Side of the buttons that turn pages */
const TURN = 44

export interface Arrangement {
  /** The large picture */
  front: Box | null
  /** The tiles of this page */
  tiles: Box[]
  /** Buttons for the page before and the page after */
  pager: [Box, Box] | null
  perPage: number
  pages: number
  page: number
}

const isWide = (width: number, height: number) => width > height * 1.15

/**
 * Places for a page of the meeting: a grid, or a large picture with a strip of small ones. The
 * buttons for pages have room of their own, so that they never cover a face.
 */
export function arrange(
  large: boolean,
  count: number,
  wantedPage: number,
  width: number,
  height: number,
  gap: number,
): Arrangement {
  const wide = isWide(width, height)
  const paged = (perPage: number) => {
    const pages = Math.max(1, Math.ceil(count / perPage))
    const page = Math.min(wantedPage, pages - 1)
    return { perPage, pages, page, shown: Math.min(perPage, count - page * perPage) }
  }
  /** Two buttons next to each other, with room for "2 / 3" between them */
  const pair = (middle: number, y: number): [Box, Box] => [
    { x: middle - TURN - 30, y, width: TURN, height: TURN },
    { x: middle + 30, y, width: TURN, height: TURN },
  ]

  if (!large) {
    let area: Box = { x: 0, y: 0, width, height }
    let pager: [Box, Box] | null = null
    if (count > pageSize(width, height)) {
      if (wide) {
        const y = (height - TURN) / 2
        area = { x: TURN + gap, y: 0, width: width - (TURN + gap) * 2, height }
        pager = [
          { x: 0, y, width: TURN, height: TURN },
          { x: width - TURN, y, width: TURN, height: TURN },
        ]
      } else {
        area = { x: 0, y: 0, width, height: height - TURN - gap }
        pager = pair(width / 2, height - TURN)
      }
    }
    const { shown, ...rest } = paged(pageSize(area.width, area.height))
    const grid =
      shown === 1
        ? { cols: 1, rows: 1, width: area.width, height: area.height }
        : fitGrid(shown, area.width, area.height, gap)
    return { front: null, tiles: placed(grid, shown, area, gap), pager, ...rest }
  }

  if (!count) {
    const front = { x: 0, y: 0, width, height }
    return { front, tiles: [], pager: null, perPage: 1, pages: 1, page: 0 }
  }
  // The strip stands on the side of a wide stage and lies below on a tall one.
  const small =
    width < 640 || height < 400
      ? { width: wide ? 150 : Math.floor((width - gap * 2) / 3), height: 88 }
      : wide
        ? { width: 200, height: 118 }
        : { width: 150, height: 110 }
  const size = (wide ? small.height : small.width) + gap
  const fits = (length: number) => Math.max(1, Math.floor((length + gap) / size))
  const turns = count > fits(wide ? height : width) ? TURN + gap : 0
  const length = wide ? height - turns : width
  const { shown, ...rest } = paged(fits(length))
  const start = (length - shown * size + gap) / 2
  const tiles = Array.from({ length: shown }, (_, i) =>
    wide
      ? { x: width - small.width, y: start + i * size, ...small }
      : { x: start + i * size, y: height - turns - small.height, ...small },
  )
  return {
    front: {
      x: 0,
      y: 0,
      width: wide ? width - small.width - gap : width,
      height: wide ? height : height - turns - small.height - gap,
    },
    tiles,
    pager: turns ? pair(wide ? width - small.width / 2 : width / 2, height - TURN) : null,
    ...rest,
  }
}

/** Somebody alone looks into a mirror, which does not need the whole of a wide stage. */
export function mirrorBox(width: number, height: number): Box {
  if (!isWide(width, height)) return { x: 0, y: 0, width, height }
  return placed(fitGrid(1, width * 0.86, height * 0.86, 0), 1, { x: 0, y: 0, width, height }, 0)[0]!
}

/** Puts some items onto the first page. Those who are there already stay, as far as there is room. */
export function bringForward<T>(all: T[], first: T[], perPage: number): T[] {
  const visible = all.slice(0, perPage)
  const missing = first.filter((v) => !visible.includes(v))
  if (!missing.length) return all
  const stay = visible.filter((v) => first.includes(v))
  const others = visible.filter((v) => !first.includes(v))
  const kept = others.slice(0, Math.max(0, perPage - stay.length - missing.length))
  const front = [...stay, ...missing, ...kept].slice(0, perPage)
  return [...front, ...all.filter((v) => !front.includes(v))]
}

/** Where the small picture of two sits. Start is left, except in languages written from the right */
export type Corner = 'topStart' | 'topEnd' | 'bottomStart' | 'bottomEnd'
export const CORNERS: Corner[] = ['topStart', 'topEnd', 'bottomStart', 'bottomEnd']
const MARGIN = 12

const corner = (bottom: boolean, end: boolean): Corner =>
  `${bottom ? 'bottom' : 'top'}${end ? 'End' : 'Start'}`

/** @param lift Keeps a picture at the bottom above the captions */
export function cornerBox(
  at: Corner,
  shape: number,
  width: number,
  height: number,
  lift: number,
): Box {
  const upright = shape < 1
  const w = upright
    ? Math.min(Math.max(88, width * 0.13), 160)
    : Math.min(Math.max(104, width * 0.22), 256)
  const h = upright ? (w * 4) / 3 : (w * 10) / 16
  return {
    x: at.endsWith('End') ? width - w - MARGIN : MARGIN,
    y: at.startsWith('bottom') ? height - h - MARGIN - lift : MARGIN,
    width: w,
    height: h,
  }
}

export const nearestCorner = (x: number, y: number, width: number, height: number): Corner =>
  corner(y > height / 2, x > width / 2)

/** The corner an arrow key leads to, or null for any other key. */
export function moveCorner(from: Corner, key: string, rtl: boolean): Corner | null {
  const [bottom, end] = [from.startsWith('bottom'), from.endsWith('End')]
  if (key === 'ArrowUp' || key === 'ArrowDown') return corner(key === 'ArrowDown', end)
  if (key === 'ArrowLeft' || key === 'ArrowRight') {
    return corner(bottom, (key === 'ArrowRight') !== rtl)
  }
  return null
}

/** A picture seen closer. It moves from its middle by x and y */
export interface Zoom {
  scale: number
  x: number
  y: number
}
export const NO_ZOOM: Zoom = { scale: 1, x: 0, y: 0 }

/** Zooms at a point, counted from the middle, and never shows what lies beyond the edge. */
export function zoomAt(
  from: Zoom,
  factor: number,
  px: number,
  py: number,
  width: number,
  height: number,
): Zoom {
  const scale = Math.min(Math.max(from.scale * factor, 1), 5)
  if (scale === 1) return NO_ZOOM
  const grown = scale / from.scale
  const keep = (value: number, point: number, size: number) => {
    const most = ((scale - 1) * size) / 2
    return Math.min(Math.max(point - (point - value) * grown, -most), most)
  }
  return { scale, x: keep(from.x, px, width), y: keep(from.y, py, height) }
}
