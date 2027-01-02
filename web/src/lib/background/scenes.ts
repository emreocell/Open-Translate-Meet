// The backgrounds that come with the app. They are formulas, so nothing has to be downloaded, and
// they never repeat. People sit in the middle and at the bottom: what is bright stays at the sides
// and above them.
import type { Scene } from './choices'
import { Brush, type Gl, type Sheet } from './gl'
import { THEMES, type Theme } from '../themes'

const TOOLS = `
uniform vec2 size;
uniform float time;
uniform vec3 c[5];
float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * .1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float fbm(vec2 p) {
  float a = .5, s = 0.;
  for (int i = 0; i < 4; i++) { s += a * noise(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p + 17.3; a *= .5; }
  return s;
}
float glow(vec2 p, float r) { return exp(-dot(p, p) / (r * r)); }
// A box that is out of focus by s
float box(vec2 p, vec2 half_, float s) {
  vec2 d = smoothstep(half_ + s, half_ - s, abs(p));
  return d.x * d.y;
}
// Made for 16 by 9. Upright pictures of a phone show the middle of it, a little smaller.
vec2 place() {
  float wide = size.x / size.y;
  return wide > 1. ? vec2((uv.x - .5) * wide, uv.y) : vec2((uv.x - .5) * wide * 1.45, uv.y);
}
`

const SCENES: Record<Scene, string> = {
  // A rolled-out paper background with one large soft lamp
  studio: `
vec3 scene(vec2 p) {
  float lamp = glow((p - vec2(-.34, .74)) * vec2(.8, 1.), .78);
  vec3 col = mix(vec3(.47, .435, .405), vec3(.83, .785, .725), lamp);
  col = mix(col, vec3(.36, .335, .32), smoothstep(.55, 1.35, length((p - vec2(-.25, .70)) * vec2(.95, 1.))) * .75);
  // Where the paper bends into the floor
  float bend = p.y - .13 - .025 * p.x * p.x;
  col *= 1. - .16 * smoothstep(.10, -.02, bend) + .07 * smoothstep(-.02, -.13, bend);
  return col * (.985 + .03 * fbm(p * 1.7));
}`,
  // The afternoon sun through a window, and the twigs of a tree in front of it
  daylight: `
// Two rows of leaves along a twig that starts at a point and hangs to the left
float twig(vec2 p, vec2 at, float turn, float size_, float soft) {
  p = (p - at) / size_; float s = sin(turn), k = cos(turn); p = mat2(k, -s, s, k) * p;
  p.y += .22 * p.x * p.x;
  float shade = smoothstep(.010 + soft, .0, abs(p.y)) * step(0., p.x) * smoothstep(1., .9, p.x);
  for (int i = 0; i < 7; i++) {
    float n = float(i), side = mod(n, 2.) < 1. ? 1. : -1.;
    vec2 q = p - vec2(.12 + n * .135, 0.);
    float a = side * (.85 - n * .05); q = mat2(cos(a), -sin(a), sin(a), cos(a)) * q;
    float len = .30 - .018 * n;
    vec2 e = (q - vec2(len * .5, 0.)) / vec2(len * .5, len * .17);
    shade = max(shade, smoothstep(1. + soft * 9., 1. - soft * 9., length(e)));
  }
  return shade;
}
vec3 scene(vec2 p) {
  vec3 wall = mix(vec3(.80, .765, .715), vec3(.70, .675, .65), smoothstep(-.8, .9, p.x)) * (.975 + .05 * fbm(p * 2.6));
  // The light falls in at a slant.
  vec2 q = vec2(p.x - .26 * (p.y - .5), p.y + .13 * p.x);
  float light = 0.;
  for (int i = 0; i < 2; i++) for (int j = 0; j < 3; j++) {
    vec2 at = vec2(float(i) * .245, float(j) * .262);
    light += box(q - at - vec2(.415, .36), vec2(.108, .116), .016);
    light += .7 * box(q - at - vec2(-.80, .42), vec2(.108, .116), .024);
  }
  float sway = .022 * sin(time * .33) + .014 * sin(time * .21 + 2.);
  float shade = twig(q, vec2(.86, 1.10), 3.75 + sway, .52, .024);
  shade = max(shade, twig(q, vec2(.90, .74), 3.45 - sway * .8, .46, .028));
  shade = max(shade, .9 * twig(q, vec2(-.38, 1.16), 3.9 + sway * .7, .50, .034));
  shade = max(shade, .8 * twig(q, vec2(.28, .22), .95 - sway, .36, .032));
  light *= 1. - .82 * shade;
  vec3 col = wall * vec3(.735, .745, .775) + light * vec3(.30, .225, .115);
  return col * (1. - .20 * smoothstep(.5, 1.25, length(p - vec2(.05, .55))));
}`,
  // A living room in the evening, out of focus behind the person
  evening: `
vec3 scene(vec2 p) {
  vec3 col = mix(vec3(.125, .185, .195), vec3(.085, .125, .14), p.y);
  col *= .95 + .1 * fbm(p * 2.5);
  // Lamp on the left
  vec2 lamp = p - vec2(-.62, .63);
  col += vec3(.58, .35, .16) * glow(lamp * vec2(1., .75), .46);
  col += vec3(.26, .155, .065) * glow((p - vec2(-.62, .34)) * vec2(.9, 1.1), .30);
  float shade = box(vec2(lamp.x / (1. - lamp.y * .9), lamp.y), vec2(.125, .088), .022);
  float stand = box(p - vec2(-.62, .30), vec2(.007, .25), .010);
  col = mix(col, vec3(.10, .07, .05), stand * .75);
  col = mix(col, vec3(1., .80, .52) * (.93 + .5 * (.1 - lamp.y)), shade);
  // Shelves with books on the right
  float unit = box(p - vec2(.67, .55), vec2(.27, .44), .016);
  vec3 shelf = vec3(.115, .085, .065);
  vec2 s = vec2(p.x - .40, p.y - .11);
  float row = floor(s.y / .22), up = mod(s.y, .22);
  vec3 inside = vec3(.058, .050, .048) + vec3(.16, .085, .03) * smoothstep(.0, .22, up) * .7;
  for (int i = 0; i < 18; i++) {
    float k = float(i), h = hash(vec2(k, row + 3.)), h2 = hash(vec2(k + 31., row));
    float x = .024 + k * .0285;
    float there = step(.25, hash(vec2(floor(k / 4.), row * 7. + 1.)));
    float tall = .095 + .06 * h;
    vec3 tint = mix(mix(vec3(.43, .24, .17), vec3(.16, .27, .30), step(.4, h2)), vec3(.56, .49, .38), step(.74, h2));
    inside = mix(inside, tint * (.45 + .35 * h), there * smoothstep(.016, .006, abs(s.x - x)) * smoothstep(tall + .010, tall - .010, up));
  }
  float board = smoothstep(.016, .004, min(up, .22 - up));
  inside = mix(inside, shelf * 1.3, board);
  col = mix(col, inside, unit * step(0., s.y + .02));
  // A picture on the wall, and a plant in front of the shelves
  float rim = box(p - vec2(-.16, .80), vec2(.125, .125), .012);
  float art = box(p - vec2(-.16, .80), vec2(.100, .100), .014);
  col = mix(col, vec3(.07, .06, .055), rim);
  vec2 a = p - vec2(-.16, .80);
  col = mix(col, mix(vec3(.50, .42, .33), vec3(.56, .28, .16), smoothstep(.0, .03, a.y + .03 * sin(a.x * 30.))), art * .8);
  // A sideboard below
  col = mix(col, mix(vec3(.145, .095, .062), vec3(.34, .20, .10), glow((p - vec2(-.62, .15)) * vec2(.7, 1.6), .35)), smoothstep(.135, .115, p.y) * step(p.x, .42));
  return col;
}`,
  // A niche with a round top in the colors of the theme, lit from above
  arch: `
float arch(vec2 p, float half_, float top, float soft) {
  p.y -= top - half_;
  float d = p.y > 0. ? length(p) - half_ : abs(p.x) - half_;
  return smoothstep(soft, -soft, d);
}
vec3 scene(vec2 p) {
  vec3 wall = mix(c[1], c[3], .30 + .35 * smoothstep(.1, 1., length(p - vec2(-.35, .9))));
  float way = smoothstep(.05, .98, p.y);
  vec3 inside = mix(mix(c[3], c[1], .45), mix(c[2], c[0], .35), way * way);
  inside += c[4] * .16 * glow((p - vec2(.10, .84)) * vec2(1., 1.2), .34);
  // The edge throws its shadow to the right.
  inside *= 1. - .42 * (1. - arch(p - vec2(.045, -.04), .47, .93, .07));
  vec3 col = mix(wall, inside, arch(p, .47, .93, .004));
  float rim = arch(p, .476, .936, .004) - arch(p, .470, .930, .004);
  col += c[4] * .22 * clamp(rim, 0., 1.) * smoothstep(.2, 1., p.y);
  // Calmer than the theme itself: it stands behind a face all day.
  col = mix(vec3(dot(col, vec3(.3, .55, .15))) * 1.25, col, .66);
  return col * (.985 + .03 * fbm(p * 2.2));
}`,
  // The gradient of the start page, calmer
  flow: `
vec3 blob(vec3 col, vec2 p, vec2 at, vec3 tint, float r, float amount) {
  return mix(col, tint, smoothstep(r, 0., length((p - at) * vec2(.75, 1.))) * amount);
}
vec3 scene(vec2 p) {
  float t = time * .045;
  p += (vec2(fbm(p * 1.1 + 4. + t * .6), fbm(p * 1.1 + 35. - t * .6)) - .47) * .75;
  vec3 col = mix(c[1], c[0], smoothstep(0., 1., p.y));
  col = blob(col, p, vec2(.55 * sin(t), .5 + .4 * cos(t * .8)), c[2], .85, .9);
  col = blob(col, p, vec2(-.5 + .3 * cos(t * .7), .2 + .2 * sin(t * .9)), c[3], .8, .85);
  col = blob(col, p, vec2(.72 + .10 * sin(t * 1.1), .86 + .08 * cos(t)), c[4], .72, .88);
  col = blob(col, p, vec2(-.80 + .08 * cos(t * 1.3), .94), mix(c[2], c[4], .6), .55, .6);
  return col * .94;
}`,
  // The lights of a city far behind a window
  lights: `
vec3 scene(vec2 p) {
  float t = time * .06;
  vec3 col = mix(mix(c[3], vec3(.03, .02, .05), .45), c[3] * .16, smoothstep(.2, .95, p.y));
  float low = exp(-pow((p.y - .36) / .24, 2.));
  col += low * (c[1] * .42 * glow(vec2(p.x + .8, 0.), .75) + vec3(.42, .17, .05) * glow(vec2(p.x - .8, 0.), .62));
  for (int i = 0; i < 27; i++) {
    float k = float(i), l = mod(k, 3.);
    float h = hash(vec2(k, 1.7)), h2 = hash(vec2(k, 5.1)), h3 = hash(vec2(k, 9.3));
    float way = t * (.08 + .09 * h3) * (h2 < .5 ? 1. : -1.);
    float x = mod(k * .6180 * 2.7 + h * .2 + way, 2.7) - 1.35;
    vec2 at = vec2(x, .30 + .09 * l + (.10 + .34 * smoothstep(.2, 1., abs(x))) * h2 + .012 * sin(t * (1. + h) + k));
    float r = (.030 + .021 * l) * (.8 + .5 * h3), d = length(p - at) / r;
    float disc = smoothstep(1.06, .74, d) * (.78 + .22 * smoothstep(.3, .85, d));
    vec3 tint = h3 < .70 ? mix(vec3(1., .45, .14), vec3(1., .76, .42), h) : mix(c[2], c[4], .35 + .6 * h);
    float breath = .72 + .28 * sin(t * (2. + 2. * h) + k * 2.1);
    // They fade out at the edges, so that none ever jumps.
    col += tint * disc * breath * smoothstep(1.35, 1.1, abs(x)) * (.95 - .31 * l);
  }
  return 1. - exp(-col * 1.35);
}`,
  aurora: `
vec3 scene(vec2 p) {
  float t = time * .05;
  vec3 col = mix(vec3(.030, .085, .125), vec3(.012, .022, .062), smoothstep(.05, .85, p.y));
  vec2 cell = floor(p * 95.), at = fract(p * 95.) - .5;
  float h = hash(cell);
  col += vec3(.75, .85, 1.) * step(.985, h) * smoothstep(.30, .0, length(at)) * (.3 + .4 * hash(cell + 7.)) * smoothstep(.25, .6, p.y);
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float way = p.x * (1.15 + .25 * k) + k * 2.7;
    float foot = .40 + .13 * k + .16 * (fbm(vec2(way * .9 + t * (.7 - .2 * k), k * 5. + t * .35)) - .47) * 2. + .05 * sin(way * 1.7 + t);
    float y = p.y - foot;
    float rays = .45 + .75 * fbm(vec2(way * 7. + 2.5 * y + t * 1.3, t * .7 + k * 9.));
    float band = smoothstep(-.035, .03, y) * exp(-max(y, 0.) * (4.2 - .5 * k)) * rays;
    float strong = .35 + .9 * smoothstep(.25, .75, noise(vec2(way * 1.1 - t * .8, k * 3. + t * .5)));
    vec3 tint = mix(vec3(.12, .88, .56), vec3(.30, .42, .95), smoothstep(.02, .42, y));
    tint = mix(tint, vec3(.68, .28, .80), smoothstep(.25, .6, y) * .6);
    col += tint * band * strong * (.66 - .12 * k);
  }
  col += vec3(.02, .13, .11) * glow((p - vec2(0., .25)) * vec2(.35, 1.), .35);
  float hill = .135 + .05 * noise(vec2(p.x * 2.1 + 3., 1.)) + .018 * noise(vec2(p.x * 9., 4.));
  // Not brighter than a face
  col = 1. - exp(-col * .92);
  return mix(col, vec3(.010, .022, .034), smoothstep(hill + .006, hill - .006, p.y));
}`,
  night: `
float ridge(float x, float seed, float rough) {
  return fbm(vec2(x * 1.5 + seed, seed)) * .30 + fbm(vec2(x * 6. + seed, seed + 4.)) * .05 * rough;
}
vec3 scene(vec2 p) {
  float t = time;
  vec3 col = mix(vec3(.33, .25, .40), vec3(.075, .095, .235), smoothstep(.18, .62, p.y));
  col = mix(col, vec3(.022, .032, .095), smoothstep(.5, 1.05, p.y));
  col += vec3(.24, .13, .10) * glow((p - vec2(.35, .24)) * vec2(.55, 1.5), .34);
  // The sky turns, far too slowly to see it move
  float a = t * .0012; vec2 q = mat2(cos(a), -sin(a), sin(a), cos(a)) * (p - vec2(.2, -.3));
  float milk = fbm(q * 2.6 + 3.) * glow(vec2(dot(q - vec2(-.1, 1.05), vec2(.64, .77)), 0.), .24);
  col += vec3(.17, .16, .27) * milk * 1.25;
  for (int i = 0; i < 2; i++) {
    float k = float(i), many = 46. + 52. * k;
    vec2 cell = floor(q * many), at = fract(q * many) - .5;
    float h = hash(cell + k * 40.), h2 = hash(cell + 9.);
    at -= (vec2(hash(cell + 3.), h2) - .5) * .55;
    float star = step(.915 + .02 * k, h) * smoothstep(.20 + .10 * h2 - .03 * k, 0., length(at));
    star *= .72 + .28 * sin(t * (.5 + h2) + h * 90.);
    col += mix(vec3(.72, .82, 1.), vec3(1., .88, .74), h2) * star * (.85 - .35 * k) * smoothstep(.34, .62, p.y);
  }
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float top = .36 - .095 * k + ridge(p.x * (1. + .25 * k), 3. + k * 7.7, 1. + k) - .15;
    vec3 rock = mix(vec3(.205, .165, .30), vec3(.030, .036, .075), (k + .55) / 2.6);
    // Mist lies between the mountains
    rock += vec3(.13, .10, .15) * smoothstep(.20, .0, p.y - top + .26) * (1. - k * .36) * (.7 + .5 * fbm(vec2(p.x * 1.6 + t * .008, k)));
    col = mix(col, rock, smoothstep(.0035, -.0035, p.y - top));
  }
  return col;
}`,
}

const rgb = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)

/** Paints one of the built-in backgrounds. */
export class SceneBrush {
  #gl: Gl
  #brush: Brush

  constructor(gl: Gl, scene: Scene) {
    this.#gl = gl
    const main = 'void main() { color = vec4(clamp(scene(place()), 0., 1.), 1.); }'
    this.#brush = new Brush(gl, TOOLS + SCENES[scene] + main)
  }

  get ready() {
    return this.#brush.ready
  }

  /** `time` in seconds. Starts somewhere in the middle, where every scene looks its best. */
  paint(target: Sheet | null, width: number, height: number, time: number, theme: Theme) {
    const brush = this.#brush.use()
    brush.set('size', width, height).set('time', time + 40)
    this.#gl.uniform3fv(brush.at('c'), THEMES[theme].flatMap(rgb))
    brush.paint(target, width, height)
  }
}
