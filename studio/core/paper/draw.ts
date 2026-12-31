import type { Drawn, PixelView } from './types';

/*
 * Draws a relief of cut paper. All sheets share one hill, and each is cut where the hill passes its
 * height, so a later sheet sits further in. The hill goes into a small texture first, then the sheets
 * are laid over each other with their shadows. Without WebGL the same sheets are painted as plain shapes.
 */

export const MAX_SHEETS = 32;
const HILL_SIZE = 512;

const VERTEX = `#version 300 es
void main() {
  vec2 a = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(a * 2. - 1., 0, 1);
}`;

const HILL = `#version 300 es
precision highp float;
uniform vec2 R, Z;      // canvas and texture size
uniform vec4 A;         // middle of the hill and how far it reaches
uniform float U, S, T;  // size of its shapes, which hill, time
out vec4 o;
float hs(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float ns(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(hs(i), hs(i + vec2(1, 0)), f.x), mix(hs(i + vec2(0, 1)), hs(i + vec2(1, 1)), f.x), f.y);
}
void main() {
  vec2 w = gl_FragCoord.xy / Z * R - A.xy, p = w / U + S * 7.3;
  float d = length(w / A.zw);
  vec2 q = p + vec2(ns(p * .8 + T * .05), ns(p * .8 + 9. - T * .04)) * 1.1 - .55;
  float n = ns(q * .95 + 3.) * .68 + ns(q * 2.0 + 7. + T * .03) * .26 + ns(q * 4.1 + 1.) * .06;
  float f = 1. - pow(d + .0001, .92) + (n - .5) * 1.05 * smoothstep(1.12, .40, d) * smoothstep(-.25, .45, d);
  o = vec4(f, 0, 0, 1);
}`;

const PAPER = `#version 300 es
precision highp float;
uniform vec2 R;
uniform float K, U, G;  // pixels per CSS pixel, size of the hill, shadow on the bare page
uniform int N;
uniform vec4 C[${MAX_SHEETS}];  // colour, lift
uniform vec4 D[${MAX_SHEETS}];  // height, slide, visible * 100 + outline / 2
uniform sampler2D H;
out vec4 o;
float hs(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float ns(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hs(i), hs(i + vec2(1, 0)), f.x), mix(hs(i + vec2(0, 1)), hs(i + vec2(1, 1)), f.x), f.y);
}
float F(vec2 p) { return texture(H, p / R).x; }
void main() {
  vec2 p = gl_FragCoord.xy, L = normalize(vec2(-.55, .83));
  float u = K * clamp(U / K / 190., .55, 1.3);
  vec4 acc = vec4(0);
  float cov = 0.;
  float gr = hs(floor(p * .7)) * .5 + ns(p * .45 / K) * .5;
  for (int k = 0; k < N; k++) {
    vec4 c = C[k], d = D[k];
    float gh = fract(d.w) * 2., v = floor(d.w) / 100.;
    if (v < .01) continue;
    vec2 q = p - d.yz * U;
    float l = c.w, f = F(q), e = 1.5 * K;
    vec2 g = vec2(F(q + vec2(e, 0)) - F(q - vec2(e, 0)), F(q + vec2(0, e)) - F(q - vec2(0, e))) / (2. * e);
    float gl = max(length(g), .10 / U);
    float sd = (f - d.x) / gl, a = smoothstep(-.7, .7, sd), so = 1. - gh;
    // three shadows: close and crisp, further off, and very soft
    float up = 1. + l * 5.;
    float s1 = smoothstep(-5. * u, 5. * u, (F(q + L * 5. * u * up) - d.x) / gl);
    float s2 = smoothstep(-20. * u * sqrt(up), 14. * u, (F(q + L * 17. * u * up) - d.x) / gl);
    float s3 = smoothstep(-52. * u, 34. * u, (F(q + L * 38. * u * up) - d.x) / gl);
    float sh = (1. - (1. - .34 * s1) * (1. - .30 * s2) * (1. - .20 * s3)) * (1. - a * so) * so * v;
    acc = vec4(acc.rgb * (1. - sh), acc.a + (1. - acc.a) * sh);
    // paper: a little grain, and a cut edge that catches the light
    vec3 b = c.rgb * (.90 + .15 * smoothstep(0., 1., (f - d.x) * 3.) + .07 * (gr - .5)
      + .06 * (ns(q / U * 2.6 + float(k) * 7.) - .5));
    float face = dot(-g / gl, L), ed = smoothstep(2.5 * u + 1., 1. * u, sd) * a;
    b = mix(b, mix(b * .62, mix(b, vec3(1), .62), smoothstep(-.3, .7, face)), ed * .85);
    float ln = smoothstep(1.35 * K, .35 * K, abs(sd - K)) * .95 + a * .07, al = mix(ln, a, so) * v;
    b = mix(mix(c.rgb, vec3(1), .12), b, so);
    acc = vec4(acc.rgb * (1. - al) + b * al, acc.a + (1. - acc.a) * al);
    cov = max(cov, al);
  }
  // a shadow on the bare page fades out before the canvas ends
  vec2 m = min(p, R - p);
  acc *= mix(G * smoothstep(1., 30. * K, min(m.x, m.y)), 1., cov);
  o = acc;
}`;

type Draw = (to: HTMLCanvasElement, sheets: Drawn[], view: PixelView) => void;
/** Says whether a place on the canvas, in its own pixels, is on a sheet. */
export type OnSheet = (sheet: Drawn, x: number, y: number) => boolean;
type Renderer = {
  draw: Draw;
  /** Measures the hill as it is now, so you can ask what's where on it. */
  measure: (width: number, height: number, view: PixelView) => Promise<OnSheet | null>;
};

/** How far a plain sheet reaches in one direction, in parts of the hill. */
const plainReach = (s: Drawn, a: number, seed: number) =>
  Math.pow(Math.max(0, 1 - s.t), 0.8) *
  (0.84 + 0.09 * Math.sin(a * 3 + seed + s.t) + 0.06 * Math.sin(a * 5 + seed * 2 - s.t * 3));

const plain: Draw = (to, sheets, view) => {
  const g = to.getContext('2d')!;
  g.clearRect(0, 0, to.width, to.height);
  for (const s of sheets) {
    if (s.visible < 0.05 || s.t > 0.93) continue;
    const color = `rgb(${s.c.map((x) => Math.round(x * 255)).join()})`;
    g.save();
    g.globalAlpha = s.visible;
    g.beginPath();
    for (let i = 0; i <= 120; i++) {
      const a = (i / 120) * Math.PI * 2;
      const wave = plainReach(s, a, view.seed);
      g.lineTo(
        view.x + s.x * view.unit + Math.cos(a) * view.rx * wave,
        view.y - s.y * view.unit + Math.sin(a) * view.ry * wave,
      );
    }
    g.closePath();
    if (s.outline > 0.5) {
      g.strokeStyle = color;
      g.lineWidth = 1.3 * view.density;
      g.stroke();
    } else {
      g.shadowColor = `rgb(0 0 0 / ${0.6 * view.ground})`;
      g.shadowBlur = (12 + 40 * s.lift) * view.density;
      g.shadowOffsetY = (6 + 34 * s.lift) * view.density;
      g.fillStyle = color;
      g.fill();
    }
    g.restore();
  }
};

const withoutWebGL: Renderer = {
  draw: plain,
  measure: async (_, __, view) => (s, x, y) => {
    const dx = (x - view.x - s.x * view.unit) / view.rx;
    const dy = (y - view.y + s.y * view.unit) / view.ry;
    return Math.hypot(dx, dy) < plainReach(s, Math.atan2(dy, dx), view.seed);
  },
};

/** The hill is measured on a grid this many points wide and high. */
const GRID = 96;

/** One hidden WebGL canvas draws every relief, because browsers only allow a few at a time. */
function withWebGL(): Renderer | null {
  const canvas = document.createElement('canvas');
  const gl = canvas.getContext('webgl2', {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false,
    preserveDrawingBuffer: true,
  });
  if (!gl) return null;
  const full = gl.getExtension('EXT_color_buffer_float');
  if (!full && !gl.getExtension('EXT_color_buffer_half_float')) return null;

  const program = <T extends string>(fragment: string, names: readonly T[]) => {
    const p = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, source);
      gl.compileShader(s);
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return null;
    const at = {} as Record<T, WebGLUniformLocation | null>;
    for (const n of names) at[n] = gl.getUniformLocation(p, n);
    return { p, at };
  };
  const hill = program(HILL, ['R', 'Z', 'A', 'U', 'S', 'T'] as const);
  const paper = program(PAPER, ['R', 'K', 'U', 'G', 'N', 'C', 'D'] as const);
  if (!hill || !paper) return null;

  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  const format = full && gl.getExtension('OES_texture_float_linear') ? gl.R32F : gl.R16F;
  gl.texStorage2D(gl.TEXTURE_2D, 1, format, HILL_SIZE, HILL_SIZE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const buffer = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
  const texture = gl.getParameter(gl.TEXTURE_BINDING_2D) as WebGLTexture;
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
  if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) return null;
  gl.bindVertexArray(gl.createVertexArray());

  const drawHill = (w: number, h: number, size: number, view: PixelView) => {
    gl.useProgram(hill.p);
    gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
    gl.viewport(0, 0, size, size);
    gl.uniform2f(hill.at.R, w, h);
    gl.uniform2f(hill.at.Z, size, size);
    gl.uniform4f(hill.at.A, view.x, h - view.y, view.rx, view.ry);
    gl.uniform1f(hill.at.U, view.unit);
    gl.uniform1f(hill.at.S, view.seed);
    gl.uniform1f(hill.at.T, view.time);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };

  // reading it back goes through a buffer, because asking for it directly would hold up the next frame
  const measure: Renderer['measure'] = async (w, h, view) => {
    if (gl.isContextLost()) return withoutWebGL.measure(w, h, view);
    const heights = new Float32Array(GRID * GRID * 4);
    const back = gl.createBuffer();
    drawHill(w, h, GRID, view);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, back);
    gl.bufferData(gl.PIXEL_PACK_BUFFER, heights.byteLength, gl.STREAM_READ);
    gl.readPixels(0, 0, GRID, GRID, gl.RGBA, gl.FLOAT, 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    const ready = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    gl.flush();
    let state: number = gl.TIMEOUT_EXPIRED;
    for (let i = 0; ready && i < 40 && state === gl.TIMEOUT_EXPIRED; i++) {
      await new Promise((done) => setTimeout(done, 5));
      state = gl.clientWaitSync(ready, 0, 0);
    }
    const arrived = state === gl.ALREADY_SIGNALED || state === gl.CONDITION_SATISFIED;
    if (arrived) {
      gl.bindBuffer(gl.PIXEL_PACK_BUFFER, back);
      gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, heights);
      gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    }
    gl.deleteSync(ready);
    gl.deleteBuffer(back);
    if (!arrived) return null;

    const at = (x: number, y: number) => {
      const inside = (n: number) => Math.min(GRID - 1.001, Math.max(0, n * GRID - 0.5));
      const [u, v] = [inside(x / w), inside(1 - y / h)];
      const [i, j] = [Math.floor(u), Math.floor(v)];
      const point = (a: number, b: number) => heights[(b * GRID + a) * 4];
      const row = (b: number) => point(i, b) + (point(i + 1, b) - point(i, b)) * (u - i);
      return row(j) + (row(j + 1) - row(j)) * (v - j);
    };
    return (s, x, y) => at(x - s.x * view.unit, y + s.y * view.unit) > s.t;
  };

  const colors = new Float32Array(MAX_SHEETS * 4);
  const places = new Float32Array(MAX_SHEETS * 4);
  const draw: Draw = (to, sheets, view) => {
    const { width: w, height: h } = to;
    if (gl.isContextLost()) return plain(to, sheets, view);
    if (canvas.width < w) canvas.width = w;
    if (canvas.height < h) canvas.height = h;

    drawHill(w, h, HILL_SIZE, view);

    const n = Math.min(MAX_SHEETS, sheets.length);
    for (let i = 0; i < n; i++) {
      const s = sheets[i];
      colors.set([...s.c, s.lift], i * 4);
      places.set(
        [s.t, s.x, s.y, Math.round(s.visible * 100) + Math.min(0.998, s.outline) * 0.5],
        i * 4,
      );
    }
    gl.useProgram(paper.p);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, w, h);
    gl.uniform2f(paper.at.R, w, h);
    gl.uniform1f(paper.at.K, view.density);
    gl.uniform1f(paper.at.U, view.unit);
    gl.uniform1f(paper.at.G, view.ground);
    gl.uniform1i(paper.at.N, n);
    gl.uniform4fv(paper.at.C, colors);
    gl.uniform4fv(paper.at.D, places);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    const c = to.getContext('2d');
    c?.clearRect(0, 0, w, h);
    c?.drawImage(canvas, 0, canvas.height - h, w, h, 0, 0, w, h);
  };
  return { draw, measure };
}

let made: Renderer | undefined;
const renderer = () => (made ??= withWebGL() ?? withoutWebGL);

export const drawRelief: Draw = (to, sheets, view) => {
  if (to.width && to.height) renderer().draw(to, sheets, view);
};
export const measureHill: Renderer['measure'] = (width, height, view) =>
  renderer().measure(width, height, view);
