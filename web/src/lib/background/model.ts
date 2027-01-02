// Reads the small network that tells a person from a room. It comes as a TensorFlow Lite file, which
// is a FlatBuffer: tables that point at each other. Only what these models need is understood, and
// anything else is refused. https://github.com/tensorflow/tensorflow/blob/master/tensorflow/compiler/mlir/lite/schema/schema.fbs

export interface Shape {
  width: number
  height: number
  depth: number
}

export interface Kernel {
  size: number
  stride: number
  /** Points left out on the left and at the top */
  pad: [x: number, y: number]
  /** 16-bit floats, which a graphics card takes as they are */
  weights: Uint16Array<ArrayBuffer>
  bias: Uint16Array<ArrayBuffer>
}

export type Kind = 'conv' | 'depth' | 'mean' | 'add' | 'mul' | 'resize' | 'up'
/** How a step bends its values at the end */
export type Bend = 'none' | 'relu' | 'hardSwish' | 'sigmoid'

export interface Step {
  kind: Kind
  from: number[]
  to: number
  bend: Bend
  kernel?: Kernel
}

export interface Model {
  /** By number. Holes are tensors that only existed in the file */
  shapes: Shape[]
  input: number
  output: number
  steps: Step[]
}

const KINDS: Record<number, Kind> = {
  0: 'add',
  1: 'mean',
  3: 'conv',
  4: 'depth',
  18: 'mul',
  23: 'resize',
  // The only custom one here makes the picture twice as large.
  32: 'up',
  40: 'mean',
}
const BENDS: Record<number, Bend> = { 14: 'sigmoid', 19: 'relu', 117: 'hardSwish' }
const DEQUANTIZE = 6
const HALF_FLOAT = 1

class Table {
  #view: DataView
  #at: number
  constructor(view: DataView, at: number) {
    this.#view = view
    this.#at = at
  }

  static root(view: DataView) {
    return new Table(view, view.getUint32(0, true))
  }

  #field(index: number) {
    const fields = this.#at - this.#view.getInt32(this.#at, true)
    const place = 4 + index * 2
    if (place >= this.#view.getUint16(fields, true)) return 0
    const offset = this.#view.getUint16(fields + place, true)
    return offset && this.#at + offset
  }

  #list(index: number) {
    const field = this.#field(index)
    if (!field) return { start: 0, length: 0 }
    const start = field + this.#view.getUint32(field, true)
    return { start: start + 4, length: this.#view.getUint32(start, true) }
  }

  byte(index: number) {
    const field = this.#field(index)
    return field ? this.#view.getUint8(field) : 0
  }

  int(index: number) {
    const field = this.#field(index)
    return field ? this.#view.getInt32(field, true) : 0
  }

  ints(index: number) {
    const { start, length } = this.#list(index)
    return Array.from({ length }, (_, i) => this.#view.getInt32(start + i * 4, true))
  }

  table(index: number) {
    const field = this.#field(index)
    return field ? new Table(this.#view, field + this.#view.getUint32(field, true)) : null
  }

  tables(index: number) {
    const { start, length } = this.#list(index)
    return Array.from({ length }, (_, i) => {
      const at = start + i * 4
      return new Table(this.#view, at + this.#view.getUint32(at, true))
    })
  }

  halves(index: number) {
    const { start, length } = this.#list(index)
    const bytes = this.#view.buffer.slice(start, start + length) as ArrayBuffer
    return new Uint16Array(bytes)
  }
}

function must(fine: unknown, what: string): asserts fine {
  if (!fine) throw new Error(`This model cannot be used: ${what}`)
}

export function readModel(file: ArrayBuffer): Model {
  const view = new DataView(file)
  must(file.byteLength > 8 && view.getUint32(4) === 0x54464c33, 'not TensorFlow Lite')
  const model = Table.root(view)
  const codes = model.tables(1).map((code) => Math.max(code.byte(0), code.int(3)))
  const buffers = model.tables(4)
  const [graph] = model.tables(2)
  must(graph, 'empty')
  const tensors = graph.tables(0)
  const size = (id: number) => tensors[id]!.ints(0)
  const [input] = graph.ints(1)
  let [output] = graph.ints(2)
  must(input !== undefined && output !== undefined, 'no way in or out')

  const shapes: Shape[] = []
  const shape = (id: number) => {
    const [, height, width, depth] = size(id)
    must(height && width && depth, 'an unknown shape')
    shapes[id] = { width, height, depth }
    return shapes[id]
  }
  shape(input)

  const steps: Step[] = []
  const weights = new Map<number, Uint16Array<ArrayBuffer>>()
  const maker = new Map<number, Step>()
  const operators = graph.tables(3)
  const uses = operators.flatMap((o) => o.ints(1))
  for (const operator of operators) {
    const code = codes[operator.int(0)]!
    const from = operator.ints(1)
    const [to] = operator.ints(2)
    must(to !== undefined && from[0] !== undefined, 'a step without a result')
    if (code === DEQUANTIZE) {
      const tensor = tensors[from[0]]!
      must(tensor.byte(1) === HALF_FLOAT, 'weights that are no 16-bit floats')
      weights.set(to, buffers[tensor.int(2)]!.halves(0))
      continue
    }
    const bend = BENDS[code]
    if (bend) {
      // Done by the step before it, whose own values nobody else wants.
      const before = maker.get(from[0])
      must(before?.bend === 'none' && uses.filter((u) => u === from[0]).length === 1, 'a bend')
      Object.assign(before, { bend, to })
      shape(to)
      maker.set(to, before)
      continue
    }
    const kind = KINDS[code]
    must(kind, `step ${code}`)
    const step: Step = { kind, from: from.slice(0, 1), to, bend: 'none' }
    const [before, after] = [shapes[from[0]], shape(to)]
    must(before, 'a step out of order')
    const options = operator.table(4)
    if (kind === 'conv' || kind === 'depth' || kind === 'up') {
      const [kernel, bias] = [weights.get(from[1]!), weights.get(from[2]!)]
      const length = size(from[1]!)[1]!
      must(kernel && bias && length === size(from[1]!)[2], 'a kernel that is not square')
      let stride = 2
      if (kind === 'up') {
        must(length === 2 && after.width === before.width * 2, 'a growth that is not by two')
      } else {
        const own = kind === 'conv' ? 3 : 4
        stride = options?.int(1) ?? 1
        must(stride === (options?.int(2) ?? 1) && !options?.byte(own), 'a kernel with options')
        must(length === 1 || !options?.byte(0), 'a kernel without a border')
      }
      const pad = (long: number, short: number) =>
        Math.max(0, Math.floor(((short - 1) * stride + length - long) / 2))
      step.kernel = {
        size: length,
        stride,
        pad:
          kind === 'up'
            ? [0, 0]
            : [pad(before.width, after.width), pad(before.height, after.height)],
        weights: kernel,
        bias,
      }
    } else if (kind === 'add' || kind === 'mul') {
      must(shapes[from[1]!] && !options?.byte(0), 'a sum of unknown parts')
      step.from = from.slice(0, 2)
    } else if (kind === 'resize') {
      must(!options?.byte(2) && options?.byte(3), 'another way to resize')
    } else {
      const whole = code !== 1 || options?.int(3) === before.width
      must(whole && after.width === 1 && after.height === 1, 'a mean of only a part')
    }
    steps.push(step)
    maker.set(to, step)
  }
  must(shapes[output], 'no result')
  return { shapes, input, output, steps }
}
