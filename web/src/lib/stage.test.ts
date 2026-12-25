import { describe, expect, it } from 'vitest'
import {
  arrange,
  bringForward,
  cornerBox,
  CORNERS,
  moveCorner,
  nearestCorner,
  NO_ZOOM,
  zoomAt,
  type Box,
} from './layout'
import type { Person, Spot } from './protocol'
import {
  afterChange,
  choose,
  front,
  isDuo,
  pictures,
  keyOf,
  sharingOrder,
  type Situation,
} from './stage'

const ME = 1
const person = (id: number, over: Partial<Person> = {}) =>
  ({ id, camera: true, screen: false, ...over }) as Person
const cam = (id: number): Spot => ({ id, screen: false })
const screen = (id: number): Spot => ({ id, screen: true })
const at = (over: Partial<Situation> & { people?: Person[]; hidden?: boolean } = {}): Situation => {
  const { people = [person(1), person(2), person(3)], hidden = false, ...rest } = over
  return {
    pictures: pictures(people, ME, hidden),
    me: ME,
    own: null,
    spotlight: null,
    sharing: [],
    view: 'auto',
    floor: null,
    ...rest,
  }
}

describe('which picture is in front', () => {
  const two = [person(1), person(2, { screen: true }), person(3, { screen: true })]

  it('nobody, as long as nothing calls for it', () => {
    expect(front(at())).toBeNull()
    expect(front(at({ view: 'grid' }))).toBeNull()
  })
  it('goes by own choice, then the host, then a shared screen, then the speaker', () => {
    const all = { people: two, sharing: [2, 3], view: 'speaker', floor: 2 } as const
    const full = { ...all, sharing: [...all.sharing], own: cam(1), spotlight: cam(3) }
    expect(front(at(full))).toEqual({ ...cam(1), why: 'own' })
    expect(front(at({ ...full, own: null }))).toEqual({ ...cam(3), why: 'host' })
    expect(front(at({ ...full, own: null, spotlight: null }))).toEqual({
      ...screen(3),
      why: 'screen',
    })
    expect(front(at({ view: 'speaker', floor: 2 }))).toEqual({ ...cam(2), why: 'speaker' })
  })
  it('takes the newest shared screen, and the own one only when there is no other', () => {
    expect(front(at({ people: two, sharing: [3, 2] }))).toMatchObject(screen(2))
    const mine = [person(1, { screen: true }), person(2, { screen: true })]
    expect(front(at({ people: mine, sharing: [2, 1] }))).toMatchObject(screen(2))
    expect(
      front(at({ people: [person(1, { screen: true }), person(2)], sharing: [1] })),
    ).toMatchObject(screen(1))
  })
  it('knows who shared last', () => {
    expect(sharingOrder([], two)).toEqual([2, 3])
    expect(sharingOrder([3], two)).toEqual([3, 2])
    expect(sharingOrder([3, 2], [person(1), person(2, { screen: true })])).toEqual([2])
  })
  it('skips a picture that is gone', () => {
    expect(front(at({ own: cam(9), spotlight: screen(2) }))).toBeNull()
    expect(front(at({ own: screen(2), spotlight: cam(3) }))).toMatchObject({ why: 'host' })
  })
  it('has a speaker before anyone spoke, but never oneself', () => {
    const people = [person(1), person(2, { camera: false }), person(3)]
    expect(front(at({ people, view: 'speaker' }))).toMatchObject(cam(3))
    expect(front(at({ people, view: 'speaker', floor: ME }))).toMatchObject(cam(3))
    expect(front(at({ people: people.slice(0, 2), view: 'speaker' }))).toBeNull()
  })
  it('leaves the own hidden picture out', () => {
    expect(front(at({ hidden: true, spotlight: cam(1) }))).toBeNull()
    expect(pictures([person(1, { screen: true }), person(2)], ME, true).map(keyOf)).toEqual([
      '1:screen',
      '2',
    ])
    // Alone, the mirror is all there is to see.
    expect(pictures([person(1)], ME, true)).toHaveLength(1)
  })
})

describe('an own choice', () => {
  it('makes a small picture large, and another tap undoes it', () => {
    expect(choose(at(), cam(2))).toEqual(cam(2))
    expect(choose(at({ own: cam(2) }), cam(2))).toBeNull()
    expect(choose(at({ own: cam(2) }), cam(1))).toEqual(cam(1))
  })
  it('swaps two people, whichever picture was tapped', () => {
    const duo = { people: [person(1), person(2)] }
    expect(isDuo(at(duo))).toBe(true)
    for (const tapped of [1, 2]) {
      expect(choose(at(duo), cam(tapped))).toEqual(cam(1))
      expect(choose(at({ ...duo, own: cam(1) }), cam(tapped))).toBeNull()
      // The host put me in front: the swap shows the other one, and back.
      expect(choose(at({ ...duo, spotlight: cam(1) }), cam(tapped))).toEqual(cam(2))
      expect(choose(at({ ...duo, spotlight: cam(1), own: cam(2) }), cam(tapped))).toBeNull()
    }
  })
  it('returns to the host by tapping what the host shows', () => {
    expect(choose(at({ own: cam(2), spotlight: cam(3) }), cam(3))).toBeNull()
  })
  it('keeps a speaker large who would change otherwise', () => {
    expect(choose(at({ view: 'speaker', floor: 2 }), cam(2))).toEqual(cam(2))
    expect(choose(at({ view: 'speaker', floor: 2, own: cam(3) }), cam(2))).toEqual(cam(2))
  })
  it('gives way to a new spotlight, and outlives the end of one', () => {
    const now = at({ own: cam(2) })
    expect(afterChange({ ...now, spotlight: cam(3) }, null)).toBeNull()
    expect(afterChange({ ...now, spotlight: cam(3) }, cam(1))).toBeNull()
    expect(afterChange({ ...now, spotlight: cam(3) }, cam(3))).toEqual(cam(2))
    expect(afterChange(now, cam(3))).toEqual(cam(2))
  })
  it('ends with its picture', () => {
    expect(afterChange(at({ own: screen(2) }), null)).toBeNull()
    expect(afterChange(at({ own: cam(1), hidden: true }), null)).toBeNull()
  })
  it('is two people face to face only without screens and outside of the grid', () => {
    const people = [person(1), person(2)]
    expect(isDuo(at({ people, view: 'speaker' }))).toBe(true)
    expect(isDuo(at({ people, view: 'grid' }))).toBe(false)
    expect(isDuo(at({ people, view: 'grid', own: cam(1) }))).toBe(true)
    expect(isDuo(at({ people: [person(1), person(2, { screen: true })] }))).toBe(false)
    expect(isDuo(at())).toBe(false)
    expect(isDuo(at({ people: [person(1)] }))).toBe(false)
  })
})

describe('places on the stage', () => {
  const stages = [
    [1416, 700],
    [1040, 700],
    [752, 800],
    [359, 520],
    [304, 380],
    [828, 270],
  ] as const
  const inside = (box: Box, w: number, h: number) =>
    box.x >= 0 && box.y >= 0 && box.x + box.width <= w && box.y + box.height <= h
  const apart = (a: Box, b: Box) =>
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y

  it('fits everybody without overlap, in every size and on every page', () => {
    for (const [w, h] of stages) {
      for (const big of [false, true]) {
        for (const count of [1, 2, 3, 5, 9, 16, 25]) {
          const name = `${count} people, ${w} × ${h}, ${big ? 'one large' : 'grid'}`
          let seen = 0
          for (let page = 0, pages = 1; page < pages; page++) {
            const now = arrange(big, big ? count - 1 : count, page, w, h, 10)
            pages = now.pages
            seen += now.tiles.length
            const boxes = [...(now.front ? [now.front] : []), ...now.tiles]
            if (now.pager) boxes.push(...now.pager)
            for (const [i, box] of boxes.entries()) {
              expect(inside(box, w, h), name).toBe(true)
              expect(Math.min(box.width, box.height), name).toBeGreaterThanOrEqual(44)
              for (const other of boxes.slice(i + 1)) expect(apart(box, other), name).toBe(true)
            }
            if (now.front) {
              for (const t of now.tiles) {
                expect(now.front.width * now.front.height, name).toBeGreaterThan(
                  t.width * t.height * 2,
                )
              }
            }
          }
          expect(seen, name).toBe(big ? count - 1 : count)
        }
      }
    }
  })

  it('brings the speaker to the first page and moves nobody else more than needed', () => {
    const list = [1, 2, 3, 4, 5, 6]
    expect(bringForward(list, [], 3)).toEqual(list)
    expect(bringForward(list, [2], 3)).toEqual(list)
    const moved = bringForward(list, [5], 3)
    expect(moved.slice(0, 3)).toContain(5)
    expect(moved.toSorted()).toEqual(list)
    expect(moved.slice(0, 3)).toEqual(expect.arrayContaining([1, 2]))
  })

  it('keeps the own picture in one of four corners', () => {
    for (const [w, h] of stages) {
      for (const corner of CORNERS) {
        for (const shape of [1.78, 0.56]) {
          const box = cornerBox(corner, shape, w, h, 0)
          expect(inside(box, w, h)).toBe(true)
          const middle = [box.x + box.width / 2, box.y + box.height / 2] as const
          expect(nearestCorner(...middle, w, h)).toBe(corner)
        }
      }
    }
    expect(cornerBox('bottomEnd', 1.78, 800, 600, 100).y).toBeLessThan(
      cornerBox('bottomEnd', 1.78, 800, 600, 0).y,
    )
    expect(moveCorner('topEnd', 'ArrowDown', false)).toBe('bottomEnd')
    expect(moveCorner('topEnd', 'ArrowLeft', false)).toBe('topStart')
    expect(moveCorner('topEnd', 'ArrowLeft', true)).toBe('topEnd')
    expect(moveCorner('topEnd', 'Enter', false)).toBeNull()
  })

  it('zooms where the fingers are, and never past the edge', () => {
    const z = zoomAt(NO_ZOOM, 2, 50, 20, 400, 200)
    // The spot under the fingers stays there: 50 = x + 50 * scale.
    expect(z).toEqual({ scale: 2, x: -50, y: -20 })
    expect(zoomAt(z, 0.1, 0, 0, 400, 200)).toEqual(NO_ZOOM)
    expect(zoomAt(z, 100, 0, 0, 400, 200).scale).toBeLessThanOrEqual(5)
    expect(zoomAt({ scale: 2, x: 900, y: 0 }, 1, 0, 0, 400, 200).x).toBe(200)
  })
})
