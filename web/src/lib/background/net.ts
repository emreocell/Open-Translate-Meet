// Runs the network of model.ts on the graphics card. Four values of a point share one texel, and the
// layers of four stand below each other. So every step is one small picture painted from another,
// and the result never has to leave the card.
import { Brush, discard, sheet, texture, type Gl, type Sheet } from './gl'
import type { Bend, Kind, Model, Shape, Step } from './model'

const BENDS: Bend[] = ['none', 'relu', 'hardSwish', 'sigmoid']
const layers = (shape: Shape) => Math.ceil(shape.depth / 4)

const COMMON = `
uniform sampler2D a, b, w, bias;
// 0: size of the result and of the input. 1: kernel, stride, padding. 2: layers in, bend, size of b
uniform ivec4 u[3];
vec4 bend(vec4 v) {
  if (u[2].y == 1) return max(v, 0.);
  if (u[2].y == 2) return v * clamp(v + 3., 0., 6.) / 6.;
  if (u[2].y == 3) return 1. / (1. + exp(-v));
  return v;
}
// The point that is painted, and its layer
ivec3 here() {
  ivec2 at = ivec2(gl_FragCoord.xy);
  return ivec3(at.x, at.y % u[0].y, at.y / u[0].y);
}
vec4 look(sampler2D from, int height, ivec2 at, int layer) {
  return texelFetch(from, ivec2(at.x, at.y + layer * height), 0);
}
`
const kernel = (body: string) => `${COMMON}
void main() {
  ivec3 p = here();
  vec4 sum = texelFetch(bias, ivec2(p.z, 0), 0);
  for (int y = 0; y < u[1].x; y++) for (int x = 0; x < u[1].x; x++) {
    ivec2 at = p.xy * u[1].y + ivec2(x, y) - u[1].zw;
    if (any(lessThan(at, ivec2(0))) || any(greaterThanEqual(at, u[0].zw))) continue;
    int k = y * u[1].x + x;
    ${body}
  }
  color = bend(sum);
}`
const SOURCES: Record<Kind, string> = {
  conv: kernel(`for (int i = 0; i < u[2].x; i++) {
      vec4 v = look(a, u[0].w, at, i);
      int c = (k * u[2].x + i) * 4;
      sum += v.x * texelFetch(w, ivec2(c, p.z), 0) + v.y * texelFetch(w, ivec2(c + 1, p.z), 0)
        + v.z * texelFetch(w, ivec2(c + 2, p.z), 0) + v.w * texelFetch(w, ivec2(c + 3, p.z), 0);
    }`),
  depth: kernel(`sum += look(a, u[0].w, at, p.z) * texelFetch(w, ivec2(k, p.z), 0);`),
  mean: `${COMMON}
void main() {
  ivec3 p = here();
  vec4 sum = vec4(0);
  for (int y = 0; y < u[0].w; y++) for (int x = 0; x < u[0].z; x++) sum += look(a, u[0].w, ivec2(x, y), p.z);
  color = bend(sum / float(u[0].z * u[0].w));
}`,
  // One value for a whole layer counts for each of its points.
  add: `${COMMON}
void main() {
  ivec3 p = here();
  color = bend(look(a, u[0].w, min(p.xy, u[0].zw - 1), p.z) + look(b, u[2].w, min(p.xy, u[2].zw - 1), p.z));
}`,
  mul: `${COMMON}
void main() {
  ivec3 p = here();
  color = bend(look(a, u[0].w, min(p.xy, u[0].zw - 1), p.z) * look(b, u[2].w, min(p.xy, u[2].zw - 1), p.z));
}`,
  resize: `${COMMON}
void main() {
  ivec3 p = here();
  vec2 at = max((vec2(p.xy) + .5) * vec2(u[0].zw) / vec2(u[0].xy) - .5, 0.);
  ivec2 low = ivec2(at), high = min(low + 1, u[0].zw - 1);
  vec2 f = at - vec2(low);
  color = bend(mix(
    mix(look(a, u[0].w, low, p.z), look(a, u[0].w, ivec2(high.x, low.y), p.z), f.x),
    mix(look(a, u[0].w, ivec2(low.x, high.y), p.z), look(a, u[0].w, high, p.z), f.x), f.y));
}`,
  // Every point becomes four, each with weights of its own.
  up: `${COMMON}
void main() {
  ivec3 p = here();
  int k = (p.y % 2) * 2 + p.x % 2;
  float sum = texelFetch(bias, ivec2(0), 0).x;
  for (int i = 0; i < u[2].x; i++) sum += dot(look(a, u[0].w, p.xy / 2, i), texelFetch(w, ivec2(k, i), 0));
  color = bend(vec4(sum));
}`,
}

interface Job {
  brush: Brush
  textures: WebGLTexture[]
  numbers: Int32Array
  to: Sheet
}

export class Net {
  /** To be painted with the picture, the top row first */
  readonly input: Sheet
  /** How much of each point is a person, from 0 to 1 */
  readonly output: Sheet
  #gl: Gl
  #jobs: Job[] = []
  #sheets: Sheet[] = []
  #weights: WebGLTexture[] = []

  constructor(gl: Gl, model: Model) {
    this.#gl = gl
    const brushes = new Map<Kind, Brush>()
    const sheets = new Map<number, Sheet>()
    const make = (id: number) => {
      const shape = model.shapes[id]!
      const made = sheet(gl, shape.width, shape.height * layers(shape), {
        smooth: id === model.input || id === model.output,
      })
      sheets.set(id, made)
      this.#sheets.push(made)
      return made
    }
    this.input = make(model.input)
    for (const step of model.steps) {
      const { kind, from, to, bend, kernel } = step
      let brush = brushes.get(kind)
      if (!brush) brushes.set(kind, (brush = new Brush(gl, SOURCES[kind], ['a', 'b', 'w', 'bias'])))
      const [a, b] = from.map((id) => model.shapes[id]!)
      const shape = model.shapes[to]!
      const input = sheets.get(from[0]!)!.texture
      const textures = [input, b ? sheets.get(from[1]!)!.texture : input]
      if (kernel) textures.push(...this.#store(step, a!, shape))
      // prettier-ignore
      const numbers = new Int32Array([
        shape.width, shape.height, a!.width, a!.height,
        kernel?.size ?? 0, kernel?.stride ?? 0, ...(kernel?.pad ?? [0, 0]),
        layers(a!), BENDS.indexOf(bend), b?.width ?? 0, b?.height ?? 0,
      ])
      this.#jobs.push({ brush, textures, numbers, to: make(to) })
    }
    this.output = sheets.get(model.output)!
  }

  get ready() {
    return this.#jobs.every((job) => job.brush.ready)
  }

  /** Puts weights into an order in which each texel holds what goes to four values of the result. */
  #store({ kind, kernel }: Step, a: Shape, shape: Shape): WebGLTexture[] {
    const { size, weights, bias } = kernel!
    const points = size * size
    if (kind !== 'conv') {
      // Here every value only has its own weights.
      const rows = layers(a)
      const sorted = new Uint16Array(points * rows * 4)
      for (let c = 0; c < a.depth; c++) {
        for (let k = 0; k < points; k++) {
          sorted[((c >> 2) * points + k) * 4 + (c & 3)] = weights[k * a.depth + c]!
        }
      }
      return [this.#numbers(points, rows, sorted), this.#line(bias)]
    }
    const wide = points * layers(a) * 4
    const sorted = new Uint16Array(wide * layers(shape) * 4)
    for (let o = 0; o < shape.depth; o++) {
      for (let k = 0; k < points; k++) {
        for (let i = 0; i < a.depth; i++) {
          const texel = (o >> 2) * wide + k * layers(a) * 4 + i
          sorted[texel * 4 + (o & 3)] = weights[(o * points + k) * a.depth + i]!
        }
      }
    }
    return [this.#numbers(wide, layers(shape), sorted), this.#line(bias)]
  }

  #line(values: Uint16Array) {
    const wide = Math.ceil(values.length / 4)
    const padded = new Uint16Array(wide * 4)
    padded.set(values)
    return this.#numbers(wide, 1, padded)
  }

  #numbers(width: number, height: number, values: Uint16Array) {
    const gl = this.#gl
    const made = texture(gl, false)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, width, height, 0, gl.RGBA, gl.HALF_FLOAT, values)
    this.#weights.push(made)
    return made
  }

  run() {
    for (const { brush, textures, numbers, to } of this.#jobs) {
      brush.use(textures)
      this.#gl.uniform4iv(brush.at('u'), numbers)
      brush.paint(to)
    }
  }

  stop() {
    discard(this.#gl, ...this.#sheets)
    for (const made of this.#weights) this.#gl.deleteTexture(made)
  }
}
