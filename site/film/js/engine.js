'use strict';
// ───────────────────────────────────────────────────────────────
// Launch film engine · hand-written WebGL2 (no libraries)
// Real perspective camera, textured floating modules with rounded
// SDF masks, light sweeps, rim light, mip-based depth of field,
// glossy floor reflections, volumetric background, dust motes and
// an HDR post chain (bloom pyramid + anamorphic streak + grain).
// Everything is a pure function of film time t → frame-exact export.
// ───────────────────────────────────────────────────────────────
const W = 1920, H = 1080;
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const hash = (n) => { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };
const E = {
  lin: (t) => t,
  io: (t) => (t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2),
  o3: (t) => 1 - Math.pow(1 - t, 3),
  i3: (t) => t * t * t,
  io3: (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2),
  xo: (t) => (t >= 1 ? 1 : 1 - Math.pow(2, -10 * t)),
  xio: (t) => (t <= 0 ? 0 : t >= 1 ? 1 : t < 0.5 ? Math.pow(2, 20 * t - 10) / 2 : (2 - Math.pow(2, -20 * t + 10)) / 2),
  // "cine": long, weighted ease used by real camera cranes (slow start, decisive middle, very soft landing)
  cine: (t) => { t = clamp(t); const a = t * t * t * (t * (t * 6 - 15) + 10); return a; },
  back: (t) => { const c = 1.4; return 1 + (c + 1) * Math.pow(t - 1, 3) + c * Math.pow(t - 1, 2); },
};
const seg = (t, a, b, ease = E.io) => ease(clamp((t - a) / (b - a)));
const win = (t, a, b, fi = 0.4, fo = 0.4) => Math.min(seg(t, a, a + fi, E.io), 1 - seg(t, b - fo, b, E.io));
const V = {
  add: (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]],
  sub: (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
  mul: (a, s) => [a[0] * s, a[1] * s, a[2] * s],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
  norm: (a) => { const l = Math.hypot(a[0], a[1], a[2]) || 1; return [a[0] / l, a[1] / l, a[2] / l]; },
  mix: (a, b, t) => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)],
};
const hex = (h, k = 1) => { const n = parseInt(h.slice(1), 16); return [((n >> 16) & 255) / 255 * k, ((n >> 8) & 255) / 255 * k, (n & 255) / 255 * k]; };
// orbit helper: azimuth/elevation in degrees around target
const orbit = (tgt, r, az, el) => {
  const a = (az * Math.PI) / 180, e = (el * Math.PI) / 180;
  return [tgt[0] + r * Math.cos(e) * Math.sin(a), tgt[1] + r * Math.sin(e), tgt[2] + r * Math.cos(e) * Math.cos(a)];
};

const M4 = {
  mul(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
      o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    }
    return o;
  },
  persp(fov, asp, n, f) {
    const t = 1 / Math.tan((fov * Math.PI) / 360), o = new Float32Array(16);
    o[0] = t / asp; o[5] = t; o[10] = (f + n) / (n - f); o[11] = -1; o[14] = (2 * f * n) / (n - f);
    return o;
  },
  look(e, c, u = [0, 1, 0]) {
    const z = V.norm(V.sub(e, c)), x = V.norm(V.cross(u, z)), y = V.cross(z, x);
    return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -V.dot(x, e), -V.dot(y, e), -V.dot(z, e), 1]);
  },
  // T · Ry · Rx · Rz · S(w,h,1)
  trs(p, r, w, h) {
    const [rx, ry, rz] = r, cx = Math.cos(rx), sx = Math.sin(rx), cy = Math.cos(ry), sy = Math.sin(ry), cz = Math.cos(rz), sz = Math.sin(rz);
    const m00 = cy * cz + sy * sx * sz, m01 = -cy * sz + sy * sx * cz, m02 = sy * cx;
    const m10 = cx * sz, m11 = cx * cz, m12 = -sx;
    const m20 = -sy * cz + cy * sx * sz, m21 = sy * sz + cy * sx * cz, m22 = cy * cx;
    return new Float32Array([m00 * w, m10 * w, m20 * w, 0, m01 * h, m11 * h, m21 * h, 0, m02, m12, m22, 0, p[0], p[1], p[2], 1]);
  },
};

// ── GLSL ───────────────────────────────────────────────────────
const VS_QUAD = `#version 300 es
in vec2 a; uniform mat4 uVP, uM; uniform float uRefl, uFloorY;
out vec2 vUv; out vec3 vW; out float vZ;
void main(){ vec4 w = uM * vec4(a, 0.0, 1.0); if (uRefl > 0.5) w.y = 2.0 * uFloorY - w.y;
  vUv = a + 0.5; vW = w.xyz; vec4 c = uVP * w; vZ = c.w; gl_Position = c; }`;
const FS_QUAD = `#version 300 es
precision highp float;
in vec2 vUv; in vec3 vW; in float vZ; out vec4 o;
uniform sampler2D uTex; uniform int uMode; uniform vec4 uCrop; uniform vec2 uSize; uniform float uR, uA, uEmis;
uniform float uSweep, uSweepW; uniform vec3 uSweepC; uniform float uRim; uniform vec3 uRimC; uniform vec3 uCol;
uniform float uRefl, uFloorY, uFocus, uDof, uBack; uniform vec3 uPool; uniform float uT;
float sdRR(vec2 p, vec2 b, float r){ vec2 q = abs(p) - b + r; return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r; }
void main(){
  vec2 p = (vUv - 0.5) * uSize;
  if (uMode == 4) { // glossy stage floor: grid + light pool + distance fog
    vec2 g = vW.xz / 1.2; vec2 c = abs(fract(g - 0.5) - 0.5) / fwidth(g); float line = 1.0 - min(min(c.x, c.y), 1.0);
    float d = length(vW.xz - uPool.xy); float pool = exp(-d * d / (uPool.z * uPool.z));
    float fade = exp(-length(vW.xz - uPool.xy) * 0.07);
    vec3 col = vec3(0.012, 0.016, 0.02) + uCol * pool * 0.22 + vec3(0.25, 0.42, 0.40) * line * 0.07 * fade;
    o = vec4(col * uA, uA); return;
  }
  float d = sdRR(p, uSize * 0.5, uR); float aa = fwidth(d) * 0.9; float mask = 1.0 - smoothstep(-aa, aa, d);
  vec4 c;
  if (uMode == 0) {
    bool ff = gl_FrontFacing; if (uRefl > 0.5) ff = !ff;
    bool bk = !ff && uBack > 0.5; vec2 tv = vec2(bk ? 1.0 - vUv.x : vUv.x, vUv.y);
    vec2 uv = vec2(mix(uCrop.x, uCrop.z, tv.x), 1.0 - mix(uCrop.y, uCrop.w, 1.0 - tv.y));
    float bias = clamp(abs(vZ - uFocus) * uDof, 0.0, 5.0);
    c = texture(uTex, uv, bias); c.rgb *= uCol * uEmis * (bk ? 0.5 : 1.0);
  } else if (uMode == 1) { // radial glow
    float r = length((vUv - 0.5) * 2.0); float g = exp(-r * r * 4.0) + 0.35 * exp(-r * 9.0); g *= smoothstep(1.0, 0.7, r);
    c = vec4(uCol * g * uEmis, 0.0); mask = 1.0;
  } else if (uMode == 2) { // solid glass / slab
    c = vec4(uCol * uEmis, 1.0);
  } else if (uMode == 3) { // light beam / line
    float v = (vUv.y - 0.5) * 2.0; float g = exp(-v * v * 6.0) + 0.6 * exp(-abs(v) * 20.0);
    float ends = smoothstep(0.0, 0.12, vUv.x) * smoothstep(1.0, 0.88, vUv.x);
    c = vec4(uCol * g * ends * uEmis, 0.0); mask = 1.0;
  } else { // halo ring
    float r = length((vUv - 0.5) * 2.0); float g = exp(-abs(r - 0.92) * 60.0) + 0.25 * exp(-abs(r - 0.92) * 10.0);
    g *= smoothstep(1.0, 0.95, r); // the quad's edge must carry zero light, or a hard rectangle shows when the ring is seen at an angle
    c = vec4(uCol * g * uEmis, 0.0); mask = 1.0;
  }
  // rim light just inside the rounded edge
  float rim = exp(min(d, 0.0) / max(uSize.y * 0.012, 0.004)) * uRim * mask; // min(): edge-on panels blow fwidth up → never exp(+big)
  // diagonal specular sweep
  float s = dot(vUv, normalize(vec2(1.0, 0.42))) ; float band = exp(-pow((s - uSweep) / uSweepW, 2.0));
  float body = (uMode == 0 ? c.a : 1.0) * mask;
  vec3 rgb = c.rgb * mask + uRimC * rim + uSweepC * band * body * 0.75;
  float alpha = (uMode == 1 || uMode == 3 || uMode == 5) ? 0.0 : body;
  float k = uA;
  if (uRefl > 0.5) k *= exp(-abs(vW.y - uFloorY) * 1.1) * 0.32;
  o = vec4(rgb * k, alpha * k);
}`;
const VS_FULL = `#version 300 es
in vec2 a; out vec2 vUv; void main(){ vUv = a * 0.5 + 0.5; gl_Position = vec4(a, 0.0, 1.0); }`;
const FS_BG = `#version 300 es
precision highp float; in vec2 vUv; out vec4 o;
uniform vec3 uA, uB, uGlow; uniform vec2 uGlowP; uniform float uBeam, uT, uBeamX, uFog;
float h(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float n(vec2 p){ vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + vec2(1, 1)), f.x), f.y); }
void main(){
  vec2 p = vUv; vec2 q = (p - 0.5) * vec2(1.777, 1.0);
  vec3 col = mix(uB, uA, smoothstep(0.0, 1.0, p.y));
  vec2 gp = (p - uGlowP) * vec2(1.777, 1.0); col += uGlow * exp(-dot(gp, gp) * 3.2);
  // volumetric shafts fanning down from a source above frame
  vec2 src = vec2(uBeamX, 1.35); vec2 dlt = p - src; float ang = atan(dlt.x * 1.777, -dlt.y);
  float rays = n(vec2(ang * 9.0, uT * 0.08)) * 0.6 + n(vec2(ang * 23.0, uT * 0.05 + 3.0)) * 0.4;
  rays = pow(rays, 3.0) * smoothstep(1.4, 0.2, length(dlt)) * smoothstep(0.75, 0.0, abs(ang));
  col += uGlow * rays * uBeam * 1.4;
  float f = n(q * 2.2 + vec2(uT * 0.03, 0.0)) * 0.5 + n(q * 5.0 - vec2(0.0, uT * 0.02)) * 0.5;
  col += uGlow * f * uFog * 0.10;
  o = vec4(col, 1.0);
}`;
const VS_PTS = `#version 300 es
in float a; uniform mat4 uVP; uniform float uT, uSize; uniform vec3 uC, uBox;
out float vA;
float h(float x){ return fract(sin(x * 91.17) * 43758.5453); }
void main(){
  vec3 r = vec3(h(a), h(a + 17.3), h(a + 41.9)) - 0.5;
  vec3 drift = vec3(sin(uT * 0.11 + a) * 0.4, uT * (0.02 + 0.05 * h(a + 3.1)), cos(uT * 0.09 + a * 1.7) * 0.4);
  vec3 p = r * uBox + drift; p = uC + mod(p - uC + uBox * 0.5, uBox) - uBox * 0.5;
  vec4 c = uVP * vec4(p, 1.0); gl_Position = c;
  gl_PointSize = uSize * (0.4 + h(a + 7.7)) * 1080.0 / max(c.w, 0.5);
  vA = (0.25 + 0.75 * h(a + 9.9)) * smoothstep(40.0, 4.0, c.w) * (0.6 + 0.4 * sin(uT * (0.6 + h(a)) + a));
}`;
const FS_PTS = `#version 300 es
precision highp float; in float vA; uniform vec3 uCol; uniform float uA; out vec4 o;
void main(){ vec2 d = gl_PointCoord - 0.5; float g = exp(-dot(d, d) * 18.0); o = vec4(uCol * g * vA * uA, 0.0); }`;
const FS_BRIGHT = `#version 300 es
precision highp float; in vec2 vUv; uniform sampler2D uS; uniform float uTh; out vec4 o;
void main(){ vec3 c = clamp(texture(uS, vUv).rgb, 0.0, 24.0); if (any(isnan(c))) c = vec3(0.0); float l = max(max(c.r, c.g), c.b); float k = max(l - uTh, 0.0) / max(l, 1e-4);
  o = vec4(c * k, 1.0); }`;
const FS_BLUR = `#version 300 es
precision highp float; in vec2 vUv; uniform sampler2D uS; uniform vec2 uD; out vec4 o;
void main(){ vec3 c = texture(uS, vUv).rgb * 0.227;
  c += (texture(uS, vUv + uD * 1.384).rgb + texture(uS, vUv - uD * 1.384).rgb) * 0.316;
  c += (texture(uS, vUv + uD * 3.230).rgb + texture(uS, vUv - uD * 3.230).rgb) * 0.070;
  o = vec4(c, 1.0); }`;
const FS_COMP = `#version 300 es
precision highp float; in vec2 vUv; out vec4 o;
uniform sampler2D uS, uB1, uB2, uB3, uSt, uHud; uniform float uBloom, uStreak, uT, uFade, uFlash, uCA, uVig, uHudA;
uniform vec3 uStreakC;
float h(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
vec3 soft(vec3 c){ const float k = 0.78; vec3 hi = k + (1.0 - k) * (1.0 - exp(-(c - k) / (1.0 - k))); return mix(c, hi, step(k, c)); }
void main(){
  vec2 d = (vUv - 0.5); float r2 = dot(d, d);
  vec2 ca = d * uCA * r2 * 0.035;
  vec3 s = clamp(vec3(texture(uS, vUv + ca).r, texture(uS, vUv).g, texture(uS, vUv - ca).b), 0.0, 24.0);
  vec3 b = texture(uB1, vUv).rgb * 0.55 + texture(uB2, vUv).rgb * 0.75 + texture(uB3, vUv).rgb * 1.0;
  vec3 st = texture(uSt, vUv).rgb;
  vec3 c = s + b * uBloom + st * uStreakC * uStreak;
  c = soft(c);
  c *= mix(1.0, smoothstep(1.05, 0.25, length(d * vec2(1.25, 1.0))), uVig);
  vec4 hud = texture(uHud, vec2(vUv.x, 1.0 - vUv.y)) * uHudA; // uploaded without FLIP_Y (fast GPU path)
  c = hud.rgb + c * (1.0 - hud.a);
  c = mix(c * uFade, vec3(1.0), uFlash);
  c += (h(vUv * 1920.0 + fract(uT * 7.13) * 100.0) - 0.5) * 0.028;
  o = vec4(clamp(c, 0.0, 1.0), 1.0);
}`;

// ── renderer ───────────────────────────────────────────────────
const cv = document.getElementById('c');
cv.width = W; cv.height = H;
const gl = cv.getContext('webgl2', { antialias: false, alpha: false, preserveDrawingBuffer: true, premultipliedAlpha: true });
const HDR = !!gl.getExtension('EXT_color_buffer_float');
const ANISO = gl.getExtension('EXT_texture_filter_anisotropic');

function prog(vs, fs) {
  const mk = (t, s) => { const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh); if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh)); return sh; };
  const p = gl.createProgram(); gl.attachShader(p, mk(gl.VERTEX_SHADER, vs)); gl.attachShader(p, mk(gl.FRAGMENT_SHADER, fs));
  gl.bindAttribLocation(p, 0, 'a'); gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const u = {}; const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < n; i++) { const nm = gl.getActiveUniform(p, i).name; u[nm] = gl.getUniformLocation(p, nm); }
  return { p, u };
}
const P = { quad: prog(VS_QUAD, FS_QUAD), bg: prog(VS_FULL, FS_BG), pts: prog(VS_PTS, FS_PTS), bright: prog(VS_FULL, FS_BRIGHT), blur: prog(VS_FULL, FS_BLUR), comp: prog(VS_FULL, FS_COMP) };

const vaoQuad = gl.createVertexArray(); gl.bindVertexArray(vaoQuad);
gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-0.5, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5]), gl.STATIC_DRAW);
gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
const vaoFull = gl.createVertexArray(); gl.bindVertexArray(vaoFull);
gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
const NPTS = 900;
const vaoPts = gl.createVertexArray(); gl.bindVertexArray(vaoPts);
gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(Array.from({ length: NPTS }, (_, i) => i * 1.618 + 0.37)), gl.STATIC_DRAW);
gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 1, gl.FLOAT, false, 0, 0);
gl.bindVertexArray(null);

function texFrom(src, mips = true) {
  const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  if (mips) { gl.generateMipmap(gl.TEXTURE_2D); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); }
  else gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  if (ANISO && mips) gl.texParameterf(gl.TEXTURE_2D, ANISO.TEXTURE_MAX_ANISOTROPY_EXT, 8);
  return t;
}
function updateTex(t, src, mips = true) {
  gl.bindTexture(gl.TEXTURE_2D, t);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, src);
  if (mips) gl.generateMipmap(gl.TEXTURE_2D);
}
function target(w, h) {
  const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
  gl.texImage2D(gl.TEXTURE_2D, 0, HDR ? gl.RGBA16F : gl.RGBA8, w, h, 0, gl.RGBA, HDR ? gl.HALF_FLOAT : gl.UNSIGNED_BYTE, null);
  for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0);
  return { t, f, w, h };
}
// MSAA scene buffer → resolved HDR texture
const msFbo = gl.createFramebuffer(), msRb = gl.createRenderbuffer();
gl.bindRenderbuffer(gl.RENDERBUFFER, msRb);
gl.renderbufferStorageMultisample(gl.RENDERBUFFER, Math.min(4, gl.getParameter(gl.MAX_SAMPLES)), HDR ? gl.RGBA16F : gl.RGBA8, W, H);
gl.bindFramebuffer(gl.FRAMEBUFFER, msFbo); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, msRb);
const RT = {
  scene: target(W, H), half: target(W / 2, H / 2),
  a1: target(W / 4, H / 4), b1: target(W / 4, H / 4), a2: target(W / 8, H / 8), b2: target(W / 8, H / 8),
  a3: target(W / 16, H / 16), b3: target(W / 16, H / 16), s1: target(W / 8, H / 16), s2: target(W / 8, H / 16),
};
const hudCv = document.createElement('canvas'); hudCv.width = W; hudCv.height = H;
const hud = hudCv.getContext('2d');
const hudTex = gl.createTexture();
gl.bindTexture(gl.TEXTURE_2D, hudTex);
for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
let hudWasDirty = true;
// Canvas 2D is premultiplied and top-down: upload as-is (no flip / no conversion) and only when it changed.
function uploadHud(dirty) {
  if (!dirty && !hudWasDirty) return;
  hudWasDirty = dirty;
  gl.bindTexture(gl.TEXTURE_2D, hudTex);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false); gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, hudCv);
}

function pass(p, dst, setup) {
  gl.bindFramebuffer(gl.FRAMEBUFFER, dst ? dst.f : null);
  gl.viewport(0, 0, dst ? dst.w : W, dst ? dst.h : H);
  gl.useProgram(p.p); setup(p.u); gl.bindVertexArray(vaoFull); gl.drawArrays(gl.TRIANGLES, 0, 3);
}
const bindT = (u, unit, t) => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, t); gl.uniform1i(u, unit); };
function blur(src, tmp, dirScale = 1, passes = 1) {
  for (let i = 0; i < passes; i++) {
    const k = dirScale * (1 + i);
    pass(P.blur, tmp, (u) => { bindT(u.uS, 0, src.t); gl.uniform2f(u.uD, k / src.w, 0); });
    pass(P.blur, src, (u) => { bindT(u.uS, 0, tmp.t); gl.uniform2f(u.uD, 0, k / src.h); });
  }
}

// A frame description produced by the storyboard (see shots.js)
function newFrame() {
  return {
    cam: { eye: [0, 2, 10], tgt: [0, 1.5, 0], fov: 32, roll: 0 },
    bg: { a: [0.01, 0.012, 0.016], b: [0.0, 0.0, 0.0], glow: [0.05, 0.09, 0.08], glowP: [0.5, 0.55], beam: 0, beamX: 0.5, fog: 0.5 },
    floor: { y: 0, a: 0, pool: [0, 0, 6], col: [0.3, 0.5, 0.45] },
    dust: { a: 0.6, col: [0.8, 0.95, 0.9], size: 0.035, c: [0, 2, 0], box: [26, 10, 26] },
    post: { bloom: 0.9, streak: 0.5, streakC: [0.45, 0.75, 1.0], th: 1.0, fade: 1, flash: 0, ca: 0.6, vig: 0.85, focus: 10, dof: 0, hudA: 1 },
    items: [],
  };
}
const BLANK = { crop: [0, 0, 1, 1] };
function put(F, o) { F.items.push(o); return o; }

function drawItem(u, it, VP, view, refl, F) {
  if ((it.a ?? 1) <= 0.002) return;
  const mode = it.mode ?? 0;
  let M, a = it.a ?? 1;
  if (it.bill) {
    const r = [view[0], view[4], view[8]], up = [view[1], view[5], view[9]], fw = [view[2], view[6], view[10]];
    M = new Float32Array([r[0] * it.w, r[1] * it.w, r[2] * it.w, 0, up[0] * it.h, up[1] * it.h, up[2] * it.h, 0, fw[0], fw[1], fw[2], 0, it.pos[0], it.pos[1], it.pos[2], 1]);
  } else {
    M = M4.trs(it.pos, it.rot || [0, 0, 0], it.w, it.h);
    // panels turning edge-on fade out instead of collapsing into a bright line
    if ((mode === 0 || mode === 2) && F.cam.eye) {
      const d = V.norm(V.sub(it.pos, F.cam.eye)), f = Math.abs(M[8] * d[0] + M[9] * d[1] + M[10] * d[2]);
      const k = clamp((f - 0.05) / 0.25); a *= k * k * (3 - 2 * k);
      if (a <= 0.002) return;
    }
  }
  gl.uniformMatrix4fv(u.uM, false, M);
  gl.uniform1i(u.uMode, mode);
  gl.uniform4fv(u.uCrop, (it.tex && it.tex.crop) || BLANK.crop);
  gl.uniform2f(u.uSize, it.w, it.h);
  gl.uniform1f(u.uR, Math.min(it.r ?? 0, Math.min(it.w, it.h) / 2));
  gl.uniform1f(u.uA, a);
  gl.uniform1f(u.uEmis, it.emis ?? 1);
  gl.uniform1f(u.uSweep, it.sweep ?? -9); gl.uniform1f(u.uSweepW, it.sweepW ?? 0.12);
  gl.uniform3fv(u.uSweepC, it.sweepC || [1.6, 1.6, 1.55]);
  gl.uniform1f(u.uRim, it.rim ?? 0); gl.uniform3fv(u.uRimC, it.rimC || [0.6, 1.2, 1.0]);
  gl.uniform3fv(u.uCol, it.col || [1, 1, 1]);
  gl.uniform1f(u.uRefl, refl ? 1 : 0);
  gl.uniform1f(u.uBack, it.back ?? 1);
  if (mode === 0) bindT(u.uTex, 0, it.tex.t);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  if (mode === 1 || mode === 3 || mode === 5 || it.add) gl.blendFunc(gl.ONE, gl.ONE);
  gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
}

function renderFrame(F, t) {
  const c = F.cam;
  let up = [0, 1, 0];
  const fwd = V.norm(V.sub(c.tgt, c.eye));
  if (Math.abs(fwd[1]) > 0.985) up = [0, 0, -1];
  if (c.roll) { const rt = V.norm(V.cross(fwd, up)); const u0 = V.cross(rt, fwd); up = V.add(V.mul(u0, Math.cos(c.roll)), V.mul(rt, Math.sin(c.roll))); }
  const view = M4.look(c.eye, c.tgt, up), proj = M4.persp(c.fov, W / H, 0.05, 200), VP = M4.mul(proj, view);

  gl.bindFramebuffer(gl.FRAMEBUFFER, msFbo); gl.viewport(0, 0, W, H);
  gl.disable(gl.DEPTH_TEST); gl.disable(gl.BLEND);
  const b = F.bg;
  gl.useProgram(P.bg.p);
  gl.uniform3fv(P.bg.u.uA, b.a); gl.uniform3fv(P.bg.u.uB, b.b); gl.uniform3fv(P.bg.u.uGlow, b.glow); gl.uniform2fv(P.bg.u.uGlowP, b.glowP);
  gl.uniform1f(P.bg.u.uBeam, b.beam); gl.uniform1f(P.bg.u.uBeamX, b.beamX); gl.uniform1f(P.bg.u.uFog, b.fog); gl.uniform1f(P.bg.u.uT, t);
  gl.bindVertexArray(vaoFull); gl.drawArrays(gl.TRIANGLES, 0, 3);

  gl.enable(gl.BLEND);
  const q = P.quad, u = q.u;
  gl.useProgram(q.p); gl.bindVertexArray(vaoQuad);
  gl.uniformMatrix4fv(u.uVP, false, VP);
  gl.uniform1f(u.uFloorY, F.floor.y); gl.uniform1f(u.uFocus, F.post.focus); gl.uniform1f(u.uDof, F.post.dof); gl.uniform1f(u.uT, t);
  const vz = (p) => -(view[2] * p[0] + view[6] * p[1] + view[10] * p[2] + view[14]);
  const items = F.items.filter((it) => (it.a ?? 1) > 0.002).map((it) => ({ it, z: vz(it.pos) + (it.zb || 0) })).sort((x, y) => y.z - x.z);
  if (F.floor.a > 0) {
    const fl = { mode: 4, pos: [c.tgt[0], F.floor.y, c.tgt[2]], rot: [-Math.PI / 2, 0, 0], w: 160, h: 160, a: F.floor.a, col: F.floor.col };
    gl.uniform3fv(u.uPool, F.floor.pool);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    drawItem(u, fl, VP, view, false, F);
    for (const { it } of items) if (it.refl && !it.bill) drawItem(u, it, VP, view, true, F);
  }
  // dust motes (additive)
  if (F.dust.a > 0) {
    const d = F.dust, pp = P.pts;
    gl.useProgram(pp.p); gl.blendFunc(gl.ONE, gl.ONE);
    gl.uniformMatrix4fv(pp.u.uVP, false, VP); gl.uniform1f(pp.u.uT, t); gl.uniform1f(pp.u.uSize, d.size);
    gl.uniform3fv(pp.u.uC, d.c); gl.uniform3fv(pp.u.uBox, d.box); gl.uniform3fv(pp.u.uCol, d.col); gl.uniform1f(pp.u.uA, d.a);
    gl.bindVertexArray(vaoPts); gl.drawArrays(gl.POINTS, 0, NPTS);
    gl.useProgram(q.p); gl.bindVertexArray(vaoQuad);
  }
  for (const { it } of items) drawItem(u, it, VP, view, false, F);

  // resolve MSAA → post chain
  gl.disable(gl.BLEND);
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER, msFbo); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, RT.scene.f);
  gl.blitFramebuffer(0, 0, W, H, 0, 0, W, H, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  const po = F.post;
  pass(P.bright, RT.half, (uu) => { bindT(uu.uS, 0, RT.scene.t); gl.uniform1f(uu.uTh, po.th); });
  pass(P.blur, RT.a1, (uu) => { bindT(uu.uS, 0, RT.half.t); gl.uniform2f(uu.uD, 0.5 / RT.half.w, 0.5 / RT.half.h); });
  blur(RT.a1, RT.b1, 1, 2);
  pass(P.blur, RT.a2, (uu) => { bindT(uu.uS, 0, RT.a1.t); gl.uniform2f(uu.uD, 0.5 / RT.a1.w, 0.5 / RT.a1.h); });
  blur(RT.a2, RT.b2, 1, 2);
  pass(P.blur, RT.a3, (uu) => { bindT(uu.uS, 0, RT.a2.t); gl.uniform2f(uu.uD, 0.5 / RT.a2.w, 0.5 / RT.a2.h); });
  blur(RT.a3, RT.b3, 1.2, 2);
  // anamorphic streak: horizontal-only, widening taps
  pass(P.blur, RT.s1, (uu) => { bindT(uu.uS, 0, RT.a1.t); gl.uniform2f(uu.uD, 1 / RT.s1.w, 0); });
  for (let i = 0; i < 4; i++) {
    const k = Math.pow(2.2, i + 1);
    pass(P.blur, RT.s2, (uu) => { bindT(uu.uS, 0, RT.s1.t); gl.uniform2f(uu.uD, k / RT.s1.w, 0); });
    pass(P.blur, RT.s1, (uu) => { bindT(uu.uS, 0, RT.s2.t); gl.uniform2f(uu.uD, k * 1.6 / RT.s1.w, 0); });
  }
  uploadHud(F.hudDirty !== false);
  pass(P.comp, null, (uu) => {
    bindT(uu.uS, 0, RT.scene.t); bindT(uu.uB1, 1, RT.a1.t); bindT(uu.uB2, 2, RT.a2.t); bindT(uu.uB3, 3, RT.a3.t); bindT(uu.uSt, 4, RT.s1.t); bindT(uu.uHud, 5, hudTex);
    gl.uniform1f(uu.uBloom, po.bloom); gl.uniform1f(uu.uStreak, po.streak); gl.uniform3fv(uu.uStreakC, po.streakC);
    gl.uniform1f(uu.uT, t); gl.uniform1f(uu.uFade, po.fade); gl.uniform1f(uu.uFlash, po.flash); gl.uniform1f(uu.uCA, po.ca);
    gl.uniform1f(uu.uVig, po.vig); gl.uniform1f(uu.uHudA, po.hudA);
  });
}
