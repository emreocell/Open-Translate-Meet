<script lang="ts">
  import type { Attachment } from 'svelte/attachments'
  import { settings } from '../lib/settings.svelte'
  import { THEMES, type Theme } from '../lib/themes'

  let { theme }: { theme: Theme } = $props()

  const VERTEX = `attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}`
  // Soft blobs that drift through a vertical gradient. White text sits on the left and at the bottom,
  // on a phone everywhere but in the lower middle. The bright spot never gets there.
  const FRAGMENT = `
    precision highp float;
    uniform vec2 size;
    uniform float time, night;
    uniform vec3 c[5];
    float hash(vec2 p){p=fract(p*vec2(123.34,456.21));p+=dot(p,p+45.32);return fract(p.x*p.y);}
    float noise(vec2 p){
      vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
      return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y);
    }
    float fbm(vec2 p){
      float a=.5,s=0.;
      for(int i=0;i<4;i++){s+=a*noise(p);p=p*2.03+vec2(17.3,9.1);a*=.5;}
      return s;
    }
    vec3 blob(vec3 col,vec2 p,vec2 at,vec3 color,float radius,float amount){
      return mix(col,color,smoothstep(radius,0.,length((p-at)*vec2(.72,1.)))*amount);
    }
    void main(){
      vec2 uv=gl_FragCoord.xy/size;
      float wide=size.x/size.y,t=time*.05;
      vec2 p=vec2(uv.x*wide,uv.y);
      p+=(vec2(fbm(p*1.15+4.+t*.5),fbm(p*1.15+35.-t*.5))-.5)*.62;
      vec3 col=mix(c[1],c[0],smoothstep(0.,1.,p.y));
      col=blob(col,p,vec2(wide*(.5+.4*sin(t)),.5+.4*cos(t*.8)),c[2],.8,.9);
      col=blob(col,p,vec2(wide*(.3+.25*cos(t*.7)),.25+.2*sin(t*.9)),c[3],.75,.85);
      vec2 bright=wide>1.?vec2(wide*(.86+.04*sin(t*1.1)),.74+.08*cos(t)):vec2(wide*.7,.2+.02*cos(t));
      float free=wide>1.?smoothstep(.4,.75,uv.x)*smoothstep(.04,.3,uv.y)
        :smoothstep(.13,.24,uv.y)*smoothstep(.46,.32,uv.y);
      col=blob(col,p,bright,c[4],wide>1.?.78:.24,.95*free);
      col=mix(col,c[3]*.3,night);
      gl_FragColor=vec4(col,1.);
    }`

  const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)

  /** Paints few pixels and lets the browser stretch them: the picture is blurry anyway. Without WebGL
      the plain CSS gradient behind the canvas stays. */
  const paint: Attachment<HTMLCanvasElement> = (canvas) => {
    const gl = canvas.getContext('webgl', {
      antialias: false,
      alpha: false,
      powerPreference: 'low-power',
    })
    if (!gl) return
    const program = gl.createProgram()
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, FRAGMENT],
    ] as const) {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(program, shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return
    gl.useProgram(program)
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
    gl.enableVertexAttribArray(0)
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
    const at = (name: string) => gl.getUniformLocation(program, name)
    const [size, time, night, colors] = [at('size'), at('time'), at('night'), at('c')]

    const still = matchMedia('(prefers-reduced-motion: reduce)')
    const dark = matchMedia('(prefers-color-scheme: dark)')
    let frame = 0
    let last = -Infinity
    const draw = (now: number) => {
      frame = requestAnimationFrame(draw)
      if (now - last < (still.matches ? 250 : 40)) return
      last = now
      const { clientWidth, clientHeight } = canvas
      const scale = Math.min(1, 320 / Math.max(clientWidth, clientHeight, 1))
      const width = Math.max(1, Math.round(clientWidth * scale))
      const height = Math.max(1, Math.round(clientHeight * scale))
      if (canvas.width !== width || canvas.height !== height) {
        Object.assign(canvas, { width, height })
        gl.viewport(0, 0, width, height)
      }
      gl.uniform2f(size, width, height)
      gl.uniform1f(time, still.matches ? 20 : now / 1000 + 20)
      const isNight = settings.scheme ? settings.scheme === 'dark' : dark.matches
      gl.uniform1f(night, isNight ? 0.55 : 0)
      gl.uniform3fv(colors, THEMES[theme].flatMap(rgb))
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    }
    frame = requestAnimationFrame(draw)
    return () => {
      cancelAnimationFrame(frame)
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    }
  }
</script>

<canvas
  {@attach paint}
  aria-hidden="true"
  style:background-image="linear-gradient({THEMES[theme][0]}, {THEMES[theme][1]})"
></canvas>

<style>
  canvas {
    position: absolute;
    inset: 0;
    inline-size: 100%;
    block-size: 100%;
  }
</style>
