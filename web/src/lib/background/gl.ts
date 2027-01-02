export type Gl = WebGL2RenderingContext

/** A texture that can be painted into */
export interface Sheet {
  texture: WebGLTexture
  frame: WebGLFramebuffer
  width: number
  height: number
}

const VERTEX = `#version 300 es
out vec2 uv;
void main() {
  vec2 corner = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.);
  uv = corner * .5 + .5;
  gl_Position = vec4(corner, 0., 1.);
}`

export const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
in vec2 uv;
out vec4 color;
`

/**
 * Prepares a canvas, or returns null where the graphics card cannot do it. Everything between the
 * camera and the picture needs more exact numbers than 8 bits.
 */
export function prepare(canvas: HTMLCanvasElement | OffscreenCanvas): Gl | null {
  const gl = canvas.getContext('webgl2', {
    alpha: false,
    antialias: false,
    depth: false,
    powerPreference: 'high-performance',
  }) as Gl | null
  if (!gl) return null
  const half = gl.getExtension('EXT_color_buffer_half_float')
  if (!gl.getExtension('EXT_color_buffer_float') && !half) return null
  gl.disable(gl.DITHER)
  return gl
}

/** A small program that paints the whole target. Its textures keep the units they get here. */
export class Brush {
  #gl: Gl
  #program: WebGLProgram
  #places = new Map<string, WebGLUniformLocation | null>()
  #units: string[]
  #parallel: KHR_parallel_shader_compile | null

  constructor(gl: Gl, fragment: string, units: string[] = []) {
    this.#gl = gl
    this.#program = gl.createProgram()
    this.#units = units
    this.#parallel = gl.getExtension('KHR_parallel_shader_compile')
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, HEAD + fragment],
    ] as const) {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(this.#program, shader)
      gl.deleteShader(shader)
    }
    gl.linkProgram(this.#program)
  }

  /**
   * Building one takes Windows up to half a second. Whoever uses it earlier makes every page of the
   * browser wait for it.
   */
  get ready(): boolean {
    if (this.#places.size || !this.#parallel) return true
    return this.#gl.getProgramParameter(this.#program, this.#parallel.COMPLETION_STATUS_KHR)
  }

  /** Starts using it. Only here, because asking earlier would wait for every single program. */
  use(textures: (WebGLTexture | null)[] = []) {
    const gl = this.#gl
    if (!this.#places.size) {
      if (!gl.getProgramParameter(this.#program, gl.LINK_STATUS) && !gl.isContextLost()) {
        const [, shader] = gl.getAttachedShaders(this.#program) ?? []
        const why = shader && gl.getShaderInfoLog(shader)
        throw new Error(`Shader: ${why || gl.getProgramInfoLog(this.#program)}`)
      }
      gl.useProgram(this.#program)
      this.#units.forEach((name, unit) => gl.uniform1i(this.at(name), unit))
      this.#places.set('', null)
    }
    gl.useProgram(this.#program)
    textures.forEach((texture, unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit)
      gl.bindTexture(gl.TEXTURE_2D, texture)
    })
    return this
  }

  at(name: string) {
    let place = this.#places.get(name)
    if (place === undefined) {
      place = this.#gl.getUniformLocation(this.#program, name)
      this.#places.set(name, place)
    }
    return place
  }

  set(name: string, ...values: number[]) {
    const gl = this.#gl
    const place = this.at(name)
    if (values.length === 1) gl.uniform1f(place, values[0]!)
    else if (values.length === 2) gl.uniform2f(place, values[0]!, values[1]!)
    else gl.uniform4fv(place, values)
    return this
  }

  /** Without a sheet it paints the canvas, `width` and `height` large. */
  paint(sheet: Sheet | null, width = sheet!.width, height = sheet!.height) {
    const gl = this.#gl
    gl.bindFramebuffer(gl.FRAMEBUFFER, sheet?.frame ?? null)
    gl.viewport(0, 0, width, height)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }
}

export function texture(gl: Gl, smooth = true): WebGLTexture {
  const made = gl.createTexture()!
  gl.bindTexture(gl.TEXTURE_2D, made)
  const filter = smooth ? gl.LINEAR : gl.NEAREST
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
  return made
}

/** Holds 16-bit floats, or plain bytes. */
export function sheet(
  gl: Gl,
  width: number,
  height: number,
  { smooth = true, bytes = false } = {},
): Sheet {
  const made = texture(gl, smooth)
  gl.texStorage2D(gl.TEXTURE_2D, 1, bytes ? gl.RGBA8 : gl.RGBA16F, width, height)
  const frame = gl.createFramebuffer()!
  gl.bindFramebuffer(gl.FRAMEBUFFER, frame)
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, made, 0)
  return { texture: made, frame, width, height }
}

export function discard(gl: Gl, ...sheets: (Sheet | undefined)[]) {
  for (const old of sheets) {
    gl.deleteTexture(old?.texture ?? null)
    gl.deleteFramebuffer(old?.frame ?? null)
  }
}
