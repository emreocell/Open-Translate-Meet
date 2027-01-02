// Puts something else behind a person. Everything from the camera's picture to the finished one
// stays on the graphics card: a small network finds the person, the picture itself sharpens that
// mask along hair and shoulders, and the room is blurred or replaced.
import type { Theme } from '../themes'
import { isMoving, isScene, type Background } from './choices'
import { Brush, discard, prepare, sheet, texture, type Gl, type Sheet } from './gl'
import type { Model } from './model'
import { Net } from './net'
import { SceneBrush } from './scenes'

/** What somebody chose, and how it should look */
export interface Setup {
  choice: Background
  theme: Theme
  /** Scenes stand still for people who asked for less motion */
  still: boolean
  /** The own picture, for the choice of that name */
  picture?: ImageBitmap | null
}

/** Cameras in front of a person are wide, those of phones are upright */
export type Format = 'wide' | 'tall'

const SIZE = { scene: 640, night: 800 }
/** How often a moving scene is painted anew. They are so slow that nobody can tell */
const EVERY = 2

// The top row of the camera's picture comes first in its texture, and the same goes for everything
// made from it. Only scenes and the canvas start at the bottom.
const SHADERS = {
  // Averages what lies between the points of the small picture, or edges would flicker.
  shrink: `uniform sampler2D photo; uniform vec2 size;
void main() {
  vec3 sum = vec3(0);
  for (int y = 0; y < 3; y++) for (int x = 0; x < 3; x++)
    sum += texture(photo, uv + (vec2(x, y) - 1.) * .32 / size).rgb;
  color = vec4(sum / 9., 1.);
}`,
  // Calms what hardly changes, and follows at once what moves.
  steady: `uniform sampler2D now, before; uniform float fresh;
void main() {
  float a = texture(now, uv).r, b = texture(before, uv).r;
  float change = smoothstep(.04, .30, abs(a - b));
  color = vec4(mix(b, a, max(fresh, mix(.38, 1., change))));
}`,
  // Each point takes the mask of those neighbors that have its color. Where person and room look
  // alike, as with dark hair in a dark room, colors say nothing and the plain mask counts.
  refine: `uniform sampler2D photo, small, mask; uniform vec2 size;
void main() {
  vec3 own = texture(photo, uv).rgb;
  float coarse = texture(mask, uv).r;
  vec2 alike = vec2(0);
  vec4 person = vec4(0), room = vec4(0);
  for (int y = -2; y <= 2; y++) for (int x = -2; x <= 2; x++) {
    vec2 at = uv + vec2(x, y) * 1.2 / size;
    vec3 c = texture(small, at).rgb;
    vec3 d = c - own;
    float m = texture(mask, at).r, near = exp(-float(x * x + y * y) * .2);
    alike += vec2(m, 1.) * near * exp(-dot(d, d) * 90.);
    person += vec4(c, 1.) * near * m;
    room += vec4(c, 1.) * near * (1. - m);
  }
  float fine = (alike.x + coarse * .02) / (alike.y + .02);
  vec3 a = room.rgb / max(room.a, .001), way = person.rgb / max(person.a, .001) - a;
  float apart = dot(way, way);
  // How far the color is on its way from the room to the person
  float share = clamp(dot(own - a, way) / max(apart, .0001), 0., 1.);
  float edge = smoothstep(.0, .5, min(person.a, room.a));
  fine = mix(fine, min(fine, share * 1.25), edge * .8);
  fine = mix(smoothstep(.15, .7, coarse), smoothstep(.25, .85, fine), smoothstep(.01, .07, apart) * edge);
  // Hair next to a face is no room, whatever its color: well inside the mask nothing is cut out.
  color = vec4(max(fine, smoothstep(.80, .98, coarse)));
}`,
  // The room without the person, who would leave a shadow in the blur. Squared, so that lamps and
  // windows stay as bright as they are.
  room: `uniform sampler2D photo, matte;
void main() {
  vec3 c = texture(photo, uv).rgb;
  float w = 1. - smoothstep(0., .45, texture(matte, uv).r);
  color = vec4(c * c * w, w);
}`,
  down: `uniform sampler2D a; uniform vec2 size;
void main() {
  vec2 h = .5 / size;
  color = (texture(a, uv) * 4. + texture(a, uv - h) + texture(a, uv + h)
    + texture(a, uv + vec2(h.x, -h.y)) + texture(a, uv + vec2(-h.x, h.y))) / 8.;
}`,
  up: `uniform sampler2D a; uniform vec2 size;
void main() {
  vec2 h = .5 / size;
  color = (texture(a, uv + vec2(-2. * h.x, 0)) + texture(a, uv + vec2(2. * h.x, 0))
    + texture(a, uv + vec2(0, -2. * h.y)) + texture(a, uv + vec2(0, 2. * h.y))
    + 2. * (texture(a, uv - h) + texture(a, uv + h)
    + texture(a, uv + vec2(h.x, -h.y)) + texture(a, uv + vec2(-h.x, h.y)))) / 12.;
}`,
  // Fills the whole picture and cuts off what is left over.
  cover: `uniform sampler2D a; uniform vec2 fit;
void main() { color = texture(a, vec2(.5) + (vec2(uv.x, 1. - uv.y) - .5) * fit); }`,
  finish: `uniform sampler2D photo, matte, room, back; uniform float blurred;
float grain(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * .1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
void main() {
  vec2 at = vec2(uv.x, 1. - uv.y);
  vec3 own = texture(photo, at).rgb;
  float a = texture(matte, at).r;
  vec4 around = texture(room, at);
  vec3 wall = sqrt(around.rgb / max(around.a, 1e-4));
  vec3 behind = blurred > .5 ? wall : texture(back, uv).rgb;
  // Hair and edges carry some color of the old room. Takes it out.
  vec3 clean = clamp((own - (1. - a) * wall) / max(a, .3), 0., 1.);
  vec3 person = mix(own, clean, blurred > .5 ? 0. : smoothstep(0., .2, around.a) * .9);
  // A little light of the new room falls on them.
  float rim = (1. - blurred) * smoothstep(0., .7, around.a) * .16;
  person = 1. - (1. - person) * (1. - behind * rim);
  // Fine grain hides the steps between dark colors.
  float speck = (grain(gl_FragCoord.xy) - .5) * (1. - a) * 2.5 / 255.;
  color = vec4(mix(behind, person, a) + speck, 1.);
}`,
}
const UNITS: Record<keyof typeof SHADERS, string[]> = {
  shrink: ['photo'],
  steady: ['now', 'before'],
  refine: ['photo', 'small', 'mask'],
  room: ['photo', 'matte'],
  down: ['a'],
  up: ['a'],
  cover: ['a'],
  finish: ['photo', 'matte', 'room', 'back'],
}

export class Painter {
  readonly canvas: HTMLCanvasElement | OffscreenCanvas
  #gl: Gl
  #load: (format: Format) => Promise<Model>
  #nets = new Map<Format, Net | 'loading'>()
  #brushes: Record<keyof typeof SHADERS, Brush>
  #photo: WebGLTexture
  #setup: Setup | null = null
  /** What comes as soon as its scene is built. Until then the last one stays */
  #next: { setup: Setup; scene: { name: Background; brush: SceneBrush } | null } | null = null
  #scene: { name: Background; brush: SceneBrush } | null = null
  #picture: { texture: WebGLTexture; width: number; height: number } | null = null
  /** Everything whose size depends on the picture */
  #made: {
    key: string
    masks: [Sheet, Sheet]
    matte: Sheet
    room: Sheet[]
    back: Sheet
  } | null = null
  #backdrop = ''
  #count = 0
  #problem: unknown = null

  /** Throws where the graphics card cannot do it. */
  constructor(
    canvas: HTMLCanvasElement | OffscreenCanvas,
    load: (format: Format) => Promise<Model>,
  ) {
    const gl = prepare(canvas)
    if (!gl) throw new Error('No WebGL 2 with floats')
    this.canvas = canvas
    this.#gl = gl
    this.#load = load
    const all = Object.entries(SHADERS) as [keyof typeof SHADERS, string][]
    this.#brushes = Object.fromEntries(
      all.map(([name, source]) => [name, new Brush(gl, source, UNITS[name])]),
    ) as Record<keyof typeof SHADERS, Brush>
    this.#photo = texture(gl)
  }

  set(setup: Setup) {
    const { choice } = setup
    let scene = null
    if (isScene(choice)) {
      const known = [this.#scene, this.#next?.scene].find((s) => s?.name === choice)
      scene = known ?? { name: choice, brush: new SceneBrush(this.#gl, choice) }
    }
    this.#next = { setup, scene }
  }

  /** Changes to what was chosen last, if it is there. Returns whether there is anything to show. */
  #change(): boolean {
    const gl = this.#gl
    if (!this.#next || this.#next.scene?.brush.ready === false) return !!this.#setup
    const { setup, scene } = this.#next
    this.#next = null
    this.#setup = setup
    this.#scene = scene
    this.#backdrop = ''
    if (this.#picture) gl.deleteTexture(this.#picture.texture)
    this.#picture = null
    if (!setup.picture) return true
    const { width, height } = setup.picture
    const made = texture(gl)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, setup.picture)
    setup.picture.close()
    gl.generateMipmap(gl.TEXTURE_2D)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    this.#picture = { texture: made, width, height }
    return true
  }

  /** The network for this format, or null while it is on its way. */
  #net(format: Format): Net | null {
    const net = this.#nets.get(format)
    if (net === 'loading') return null
    if (net) return net
    this.#nets.set(format, 'loading')
    this.#load(format).then(
      (model) => this.#nets.set(format, new Net(this.#gl, model)),
      (error) => (this.#problem = error),
    )
    return null
  }

  /**
   * Paints one picture of the camera, `edge` long at most, with a new mask for `every` second one
   * or for each. Returns whether the canvas now holds a finished one: until everything is loaded
   * it does not, and nothing may be shown.
   */
  paint(
    source: TexImageSource,
    wide: number,
    high: number,
    { edge, every }: { edge: number; every: number },
    seconds: number,
  ): boolean {
    const gl = this.#gl
    if (this.#problem) throw this.#problem
    if (gl.isContextLost()) throw new Error('The graphics card was lost')
    const net = this.#net(wide >= high ? 'wide' : 'tall')
    if (!net?.ready || !Object.values(this.#brushes).every((b) => b.ready)) return false
    if (!this.#change()) return false
    const scale = Math.min(1, edge / Math.max(wide, high))
    // Video wants even numbers.
    const width = Math.round((wide * scale) / 2) * 2
    const height = Math.round((high * scale) / 2) * 2
    const made = this.#make(width, height, net)
    const { canvas } = this
    if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height })

    const { shrink, steady, refine, room, down, up, finish } = this.#brushes
    gl.activeTexture(gl.TEXTURE0)
    gl.bindTexture(gl.TEXTURE_2D, this.#photo)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source)
    shrink.use([this.#photo]).set('size', net.input.width, net.input.height).paint(net.input)
    if (this.#count % every === 0) {
      net.run()
      made.masks.reverse()
      steady.use([net.output.texture, made.masks[1].texture])
      steady.set('fresh', this.#count ? 0 : 1).paint(made.masks[0])
    }
    this.#count++
    const [mask] = made.masks
    refine.use([this.#photo, net.input.texture, mask.texture])
    refine.set('size', mask.width, mask.height).paint(made.matte)

    const { choice } = this.#setup!
    const blurred = choice === 'soft' || choice === 'strong'
    const depth = choice === 'strong' ? 4 : 2
    const rooms = made.room
    if (!blurred) this.#paintBack(made.back, seconds)
    room.use([this.#photo, made.matte.texture]).paint(rooms[0]!)
    for (let i = 1; i <= depth; i++) {
      const from = rooms[i - 1]!
      down.use([from.texture]).set('size', from.width, from.height).paint(rooms[i]!)
    }
    for (let i = depth; i > 1; i--) {
      const from = rooms[i]!
      up.use([from.texture])
        .set('size', from.width, from.height)
        .paint(rooms[i - 1]!)
    }
    finish.use([this.#photo, made.matte.texture, rooms[1]!.texture, made.back.texture])
    finish.set('blurred', blurred ? 1 : 0).paint(null, width, height)
    gl.flush()
    return true
  }

  #paintBack(back: Sheet, seconds: number) {
    const { choice, theme, still } = this.#setup!
    const moving = isMoving(choice) && !still
    const key = `${choice} ${theme} ${back.width}x${back.height} ${moving ? Math.floor(this.#count / EVERY) : 0}`
    if (key === this.#backdrop) return
    this.#backdrop = key
    if (this.#scene) {
      this.#scene.brush.paint(back, back.width, back.height, moving ? seconds : 0, theme)
      if (choice === 'evening') this.#unfocus(back)
    } else if (this.#picture) {
      const { texture, width, height } = this.#picture
      const ratio = back.width / back.height / (width / height)
      const { cover } = this.#brushes
      cover
        .use([texture])
        .set('fit', Math.min(1, ratio), Math.min(1, 1 / ratio))
        .paint(back)
    } else throw new Error('The own picture is missing')
  }

  /** Like the room behind somebody in front of a good camera. Still scenes need it only once. */
  #unfocus(back: Sheet) {
    const { down, up } = this.#brushes
    const [, half, quarter] = this.#made!.room as [Sheet, Sheet, Sheet]
    down.use([back.texture]).set('size', back.width, back.height).paint(half)
    down.use([half.texture]).set('size', half.width, half.height).paint(quarter)
    up.use([quarter.texture]).set('size', quarter.width, quarter.height).paint(half)
    up.use([half.texture]).set('size', half.width, half.height).paint(back)
  }

  #make(width: number, height: number, net: Net) {
    const gl = this.#gl
    const { choice } = this.#setup!
    const fine = choice === 'picture' ? Infinity : choice === 'night' ? SIZE.night : SIZE.scene
    const shrunk = Math.min(1, fine / Math.max(width, height))
    const key = `${width}x${height} ${shrunk}`
    if (this.#made?.key === key) return this.#made
    this.#drop()
    const at = (scale: number) =>
      sheet(gl, Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale)))
    const { width: w, height: h } = net.output
    this.#count = 0
    this.#backdrop = ''
    return (this.#made = {
      key,
      masks: [sheet(gl, w, h), sheet(gl, w, h)],
      matte: at(1 / 2),
      room: [1 / 2, 1 / 4, 1 / 8, 1 / 16, 1 / 32].map(at),
      back: at(shrunk),
    })
  }

  #drop() {
    if (!this.#made) return
    const { masks, matte, room, back } = this.#made
    discard(this.#gl, ...masks, matte, ...room, back)
    this.#made = null
  }

  /** Waits until the card is done, so that pictures never pile up. */
  async settled(sleep: (ms: number) => Promise<void>) {
    const gl = this.#gl
    const sync = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0)
    if (!sync) return
    gl.flush()
    while (gl.getSyncParameter(sync, gl.SYNC_STATUS) === gl.UNSIGNALED) await sleep(2)
    gl.deleteSync(sync)
  }

  stop() {
    // Gives everything back at once, without waiting for the garbage collector.
    this.#gl.getExtension('WEBGL_lose_context')?.loseContext()
  }
}
