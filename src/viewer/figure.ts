// 3D figure of the cosmetic studio: a Minecraft player with skin, cosmetics and emotes, built from the same models,
// textures and animation rules as the client (CosmeticAnimator.java, tools/viewer in the client sources). Model space as in the game: units are pixels, y points down.
import * as THREE from "three";

/** Folder with models, textures and emotes; the website shop uses the same viewer from its own address. */
let BASE = "viewer/";
export const setViewerBase = (b: string) => { BASE = b; };
export type Slot = "cape" | "head" | "back" | "wings" | "shoulder" | "aura";
export type Looks = Partial<Record<Slot, string>>;
export const SLOTS: Slot[] = ["wings", "head", "back", "shoulder", "aura", "cape"];

interface Node { n: string; p?: number[]; r?: number[]; b?: number[][]; c?: Node[] }
interface Mesh { tw: number; th: number; parts: Node[] }
interface Model { attach: "head" | "body" | "shoulder" | "float"; anim: string; params: Record<string, number>; translucent?: boolean; base?: Mesh; glow?: Mesh }
export interface CapeInfo { name: string; col: string; frames: number }

const ANIMATED = ["bob", "spin", "squash", "orbit", "o_", "sway", "rsway", "flick", "flap", "flutter", "pulse", "flame", "fan", "rfan", "l_fan", "r_fan", "lv", "bolt"];
const JOINTS = ["l_arm", "l_hand", "l_tip", "l_low", "r_arm", "r_hand", "r_tip", "r_low", "look", "flash"];
const moves = (n: string) => JOINTS.includes(n) || ANIMATED.some((a) => n.startsWith(a));

// same numbers as in the game: String.hashCode, the trailing number and the side of a part name
const hash = (s: string) => { let h = 0; for (let i = 0; i < s.length; i++) h = (Math.imul(h, 31) + s.charCodeAt(i)) | 0; return h; };
const phaseOf = (n: string) => ((hash(n) & 0xffff) / 65535) * Math.PI * 2;
const indexOf = (n: string) => Number(/(\d+)$/.exec(n)?.[1] ?? 0);
const rightSide = (n: string) => n.startsWith("r_") || n.startsWith("rfan") || n.startsWith("rsway") || n.endsWith("_r") || (n.endsWith("r") && n.startsWith("flutter"));

const VERT = `
attribute vec2 uvs; varying vec2 vUv; varying float vLight; uniform float glow; uniform vec4 uvt;
void main() {
  vUv = uvs * uvt.xy + uvt.zw;
  vec3 n = normalize(mat3(modelMatrix) * normal);
  float l = 0.46 + 0.56 * (max(0.0, dot(n, normalize(vec3(-0.35, 1.0, 0.9)))) + max(0.0, dot(n, normalize(vec3(0.5, 0.75, -0.7)))));
  vLight = mix(min(1.0, l), 1.0, glow);
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;
const FRAG = `
uniform sampler2D map; varying vec2 vUv; varying float vLight; uniform float cut;
void main() { vec4 c = texture2D(map, vUv); if (c.a < cut) discard; gl_FragColor = vec4(c.rgb * vLight, c.a); }`;

const textures = new Map<string, Promise<THREE.Texture>>();
function texture(url: string): Promise<THREE.Texture> {
  let t = textures.get(url);
  if (!t) {
    t = new THREE.TextureLoader().loadAsync(url).then((x) => {
      x.flipY = false; x.magFilter = THREE.NearestFilter; x.minFilter = THREE.NearestFilter; x.generateMipmaps = false; x.colorSpace = THREE.NoColorSpace;
      return x;
    });
    t.catch(() => textures.delete(url));
    textures.set(url, t);
    if (textures.size > 48) {                                        // browsing the whole catalogue must not fill the graphics memory;
      const old = textures.keys().next().value!;                     // a texture that is still shown is uploaded again by itself
      void textures.get(old)!.then((x) => x.dispose()).catch(() => {});
      textures.delete(old);
    }
  } else { textures.delete(url); textures.set(url, t); }             // used last = kept longest
  return t;
}
const models = new Map<string, Promise<Model>>();
function model(id: string): Promise<Model> {
  let m = models.get(id);
  if (!m) {
    m = fetch(`${BASE}models/${id}.json`).then((r) => { if (!r.ok) throw new Error("model"); return r.json(); });
    m.catch(() => models.delete(id));
    models.set(id, m);
    if (models.size > 60) models.delete(models.keys().next().value!);
  }
  return m;
}

function material(map: THREE.Texture, kind: "cut" | "translucent" | "glow", uvt = new THREE.Vector4(1, 1, 0, 0)) {
  return new THREE.ShaderMaterial({
    vertexShader: VERT, fragmentShader: FRAG,
    uniforms: { map: { value: map }, glow: { value: kind === "glow" ? 1 : 0 }, cut: { value: kind === "cut" ? 0.5 : 0.02 }, uvt: { value: uvt } },
    transparent: kind !== "cut", side: kind === "cut" ? THREE.FrontSide : THREE.DoubleSide, depthWrite: kind !== "glow",
  });
}

class Geo {
  pos: number[] = []; nor: number[] = []; uv: number[] = [];
  /** One box with the standard Minecraft texture layout (u, v = texture offset in model pixels). */
  box(b: number[], tw: number, th: number, m: THREE.Matrix4, grow = 0) {
    const [bx, by, bz, w, h, d, u, v] = b;
    const x0 = bx - grow, y0 = by - grow, z0 = bz - grow, x1 = bx + w + grow, y1 = by + h + grow, z1 = bz + d + grow;
    const e1 = new THREE.Vector3(), e2 = new THREE.Vector3(), nm = new THREE.Vector3();
    // a = first texel of the face, q = its right end, r = its lower end; the outside is given by the normal
    const f = (a: number[], q: number[], r: number[], n: number[], U: number, V: number, W: number, H: number) => {
      if (W <= 0 || H <= 0) return;
      const s = [q[0] + r[0] - a[0], q[1] + r[1] - a[1], q[2] + r[2] - a[2]];
      const out = e1.set(r[0] - a[0], r[1] - a[1], r[2] - a[2]).cross(e2.set(s[0] - a[0], s[1] - a[1], s[2] - a[2])).dot(nm.set(n[0], n[1], n[2])) > 0;
      const nn = nm.set(n[0], n[1], n[2]).transformDirection(m).clone();
      const P = [a, q, s, r], T = [[U, V], [U + W, V], [U + W, V + H], [U, V + H]];
      for (const i of out ? [0, 3, 2, 0, 2, 1] : [0, 2, 3, 0, 1, 2]) {
        const p = new THREE.Vector3(P[i][0], P[i][1], P[i][2]).applyMatrix4(m);
        this.pos.push(p.x, p.y, p.z); this.nor.push(nn.x, nn.y, nn.z); this.uv.push(T[i][0] / tw, T[i][1] / th);
      }
    };
    f([x0, y0, z0], [x1, y0, z0], [x0, y1, z0], [0, 0, -1], u + d, v + d, w, h);
    f([x1, y0, z1], [x0, y0, z1], [x1, y1, z1], [0, 0, 1], u + 2 * d + w, v + d, w, h);
    f([x0, y0, z1], [x0, y0, z0], [x0, y1, z1], [-1, 0, 0], u, v + d, d, h);
    f([x1, y0, z0], [x1, y0, z1], [x1, y1, z0], [1, 0, 0], u + d + w, v + d, d, h);
    f([x0, y0, z1], [x1, y0, z1], [x0, y0, z0], [0, -1, 0], u + d, v, w, d);
    f([x0, y1, z1], [x1, y1, z1], [x0, y1, z0], [0, 1, 0], u + d + w, v, w, d);
  }
  build() {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.Float32BufferAttribute(this.pos, 3));
    g.setAttribute("normal", new THREE.Float32BufferAttribute(this.nor, 3));
    g.setAttribute("uvs", new THREE.Float32BufferAttribute(this.uv, 2));
    return g;
  }
}

type Track = Record<string, number[]>;                                // channel (0-2 move, 3-5 turn, 6-8 size, 9 visible) -> value per frame
interface Part { o: THREE.Object3D; n: string; p: number[]; r: number[]; track?: Track }
interface Built { root: THREE.Group; parts: Part[]; model: Model; wing: { phase: number; open?: number; speed?: number } }
/** What the wearer does: 0 = stands, 0.5 = walks, 1 = sprints, glides or plays an emote (Azure Storm, unfolding wings). */
const live = { action: 0.5 };
const rnd = (a: number, b: number) => { const x = Math.sin(a * 12.9898 + b * 78.233) * 43758.5453; return x - Math.floor(x); };

/** Parts that never move are merged into the part they hang on: a wing with 120 parts becomes a few draw calls. */
function buildMesh(mesh: Mesh, mat: THREE.Material, parts: Part[], tracks: Record<string, Track> = {}): THREE.Group {
  const root = new THREE.Group();
  const make = (nodes: Node[], holder: THREE.Object3D) => {
    const geo = new Geo();
    const walk = (list: Node[], m: THREE.Matrix4) => {
      for (const n of list) {
        const p = n.p ?? [0, 0, 0], r = n.r ?? [0, 0, 0];
        const local = new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(r[0], r[1], r[2], "ZYX")).setPosition(p[0], p[1], p[2]);
        if (moves(n.n) || tracks[n.n]) {
          const o = new THREE.Object3D();
          o.rotation.order = "ZYX";
          const frame = new THREE.Group();                         // the still parts above it
          frame.matrixAutoUpdate = false; frame.matrix.copy(m);
          frame.add(o); holder.add(frame);
          parts.push({ o, n: n.n, p, r, track: tracks[n.n] });
          make([{ n: "", b: n.b, c: n.c }], o);
        } else {
          const w = m.clone().multiply(local);
          for (const b of n.b ?? []) geo.box(b, mesh.tw, mesh.th, w);
          if (n.c) walk(n.c, w);
        }
      }
    };
    walk(nodes, new THREE.Matrix4());
    if (geo.pos.length) holder.add(new THREE.Mesh(geo.build(), mat));
  };
  make(mesh.parts, root);
  return root;
}

/** `frame` = position inside the emote that moves this model (props only). */
function animate(b: Built, t: number, dt: number, frame = 0) {
  const { anim, params } = b.model;
  const get = (k: string, d: number) => params[k] ?? d;
  const amp = get("amp", 0.1), speed = get("speed", 0.1), qc = get("qcanim", 0) > 0;
  const sin = Math.sin, cos = Math.cos;
  const wing: Record<string, Part[]> = {};
  for (const q of b.parts) {
    const { o, n } = q;
    let [x, y, z] = q.p, [rx, ry, rz] = q.r, sx = 1, sy = 1, sz = 1, visible = true;
    const ph = phaseOf(n), side = rightSide(n) ? -1 : 1;
    if (n.startsWith("bob")) {
      y += sin(t * speed + ph) * (qc ? amp : get("float", 0) > 0 || anim === "float" ? amp * 1.6 : amp * 0.35);
      if (anim === "float" && n.startsWith("bob_")) rz += sin(t * speed * 0.7 + ph) * 0.05;
    } else if (n.startsWith("spinr")) ry -= t * get("spinr", 0.05);
    else if (n.startsWith("squash")) {
      const c = sin(t * speed), hop = Math.max(0, c);
      y -= hop * hop * 1.6;
      const k = 1 + (c < -0.6 ? (-c - 0.6) * 0.35 : -hop * 0.06);
      sy = 2 - k; sx = sz = k;
    } else if (n.startsWith("spin")) ry += t * (n.endsWith("2") && "spin2" in params ? get("spin2", 0.04) : get("spin", 0.05));
    else if (n.startsWith("orbit")) ry += t * get("orbit", 0.03) * (qc && n.endsWith("b") ? -1 : 1);
    else if (n.startsWith("o_")) y += sin(t * speed + indexOf(n) * 2.1) * amp;
    else if (n.startsWith("sway") || n.startsWith("rsway")) {
      const i = indexOf(n);
      rz += sin(t * speed + ph + i * 0.6) * amp;
      rx += cos(t * speed * 0.8 + ph + i * 0.6) * amp * 0.6;
    } else if (n.startsWith("flick")) {
      const c = (t * 0.03 + ph / (Math.PI * 2)) % 1;
      if (c < 0.05) rx -= sin((c / 0.05) * Math.PI) * 0.35;
      rz += sin(t * 0.05 + ph) * 0.03;
    } else if (n.startsWith("flap")) rz += sin(t * get("flap", 0.25) * 4) * 0.35 * side;
    else if (n.startsWith("flutter")) ry += (0.6 + sin(t * 1.3 + indexOf(n.slice(0, -1)) * 1.7) * 0.6) * side;
    else if (n.startsWith("pulse")) {
      sx = sy = sz = 1 + sin(t * 0.15 + ph) * 0.07;
      if (n.startsWith("pulse_e")) y += sin(t * 0.08 + indexOf(n) * 1.3) * 0.35;
    } else if (n.startsWith("flame")) {
      sy = 0.7 + 0.3 * Math.abs(sin(t * 1.7 + ph)) + 0.15 * sin(t * 3.1 + ph * 2);
      sx = sz = 0.85 + 0.15 * sin(t * 2.3 + ph);
    } else if (n === "look") { ry += sin(t * 0.031) * 0.35 + sin(t * 0.011) * 0.2; rx += sin(t * 0.05) * 0.08; }
    else if (n === "flash") { const c = (t / 20) % 6; visible = c < 0.15 || (c > 0.3 && c < 0.4); }
    else if (n.startsWith("fan") || n.startsWith("rfan")) rz += sin(t * 0.08 + indexOf(n) * 0.5) * 0.025 * side;
    if (get("storm", 0) > 0) {
      if (n === "lv1" || n === "lv2") { const k = Math.max(0, Math.min(1, n === "lv1" ? (live.action - 0.15) / 0.35 : (live.action - 0.6) / 0.35)); visible = k > 0.02; sx = sz = 0.55 + 0.45 * k; sy = 0.3 + 0.7 * k; y += 16 * (1 - sy); }
      else if (n.startsWith("bolt")) { const k = Math.floor(t / 3), i = indexOf(n); visible = t % 3 < 2 && rnd(k, i) < 0.015 + 0.1 * live.action * live.action; ry += rnd(k, i + 9) * Math.PI * 2; }
    }
    if (anim === "wings" && /^[lr]_/.test(n)) (wing[n] ??= []).push(q);
    if (q.track) {
      const k = (c: number, d: number) => { const v = q.track![c]; if (!v) return d; const i = Math.floor(frame), f = frame - i, a = v[Math.min(i, v.length - 1)], e = v[Math.min(i + 1, v.length - 1)]; return a + (e - a) * f; };
      x += k(0, 0); y += k(1, 0); z += k(2, 0); rx += k(3, 0); ry += k(4, 0); rz += k(5, 0); sx *= k(6, 1); sy *= k(7, 1); sz *= k(8, 1);
      if (q.track[9]) visible = visible && q.track[9][Math.min(Math.floor(frame), q.track[9].length - 1)] > 0;
    }
    o.position.set(x, y, z); o.rotation.set(rx, ry, rz); o.scale.set(sx || 1e-4, sy || 1e-4, sz || 1e-4); o.visible = visible;
  }
  if (anim !== "wings") return;
  b.wing.phase += get("flap", 0.1) * dt;
  const f = b.wing.phase, style = get("style", 0);
  if (style === 5) { unfold(b, wing, f, amp, dt); return; }
  for (const [pre, s] of [["l_", 1], ["r_", -1]] as const) {
    const each = (n: string, fn: (o: THREE.Object3D) => void) => wing[pre + n]?.forEach((q) => fn(q.o));
    if (style === 3) {
      each("arm", (o) => { o.rotation.y -= Math.abs(sin(f)) * amp * s; });
      each("low", (o) => { o.rotation.y -= Math.abs(sin(f - 0.35)) * amp * 0.85 * s; });
      continue;
    }
    each("arm", (o) => { o.rotation.z += sin(f) * amp * (style === 4 ? 0.6 : 1) * s; });
    each("hand", (o) => { o.rotation.z += sin(f - 0.8) * amp * 0.8 * (style === 4 ? 0.4 : 1) * s; });
    each("tip", (o) => { o.rotation.z += sin(f - 1.4) * amp * 0.6 * s; });
  }
}

/** Signature Wings: folded they lie on the back like a mantle; the arms open first, then blade after blade (CosmeticAnimator.unfold). */
const BONE_OPEN = [-58, -20, 12], BONE_FOLD = [-80, 58, 76];
function unfold(b: Built, wing: Record<string, Part[]>, f: number, amp: number, dt: number) {
  const w = b.wing, target = live.action > 0.8 ? 1.12 : 0.8 + 0.1 * live.action;
  w.open ??= 0; w.speed ??= 0;
  for (let left = Math.min(dt, 4); left > 0; left -= 0.5) { const h = Math.min(0.5, left); w.speed += ((target - w.open) * 0.05 - w.speed * 0.3) * h; w.open += w.speed * h; }
  const D = Math.PI / 180, o = w.open, sin = Math.sin;
  const bone = BONE_OPEN.map((a, i) => (BONE_FOLD[i] + (a - BONE_FOLD[i]) * o - a) * D);   // turn of each bone compared with the open wing
  for (const [pre, s] of [["l_", 1], ["r_", -1]] as const) {
    const each = (n: string, fn: (o: THREE.Object3D) => void) => wing[pre + n]?.forEach((q) => fn(q.o));
    each("arm", (x) => { x.rotation.z += (bone[0] + sin(f) * amp) * s; x.rotation.y -= 0.5 * Math.max(0, 1 - o) * s; });
    each("hand", (x) => { x.rotation.z += (bone[1] - bone[0] + sin(f - 0.8) * amp * 0.8) * s; });
    each("tip", (x) => { x.rotation.z += (bone[2] - bone[1] + sin(f - 1.4) * amp * 0.6) * s; });
    for (let i = 0; i < 14; i++) each("fan" + i, (x) => {
      const k = Math.max(0, Math.min(1.08, o * 1.42 - 0.4 * (i / 13)));
      x.rotation.z += (-(1 + 1.1 * i + (3 + 7.1 * i) * k) * D + (4 + 8.2 * i) * D - bone[i < 5 ? 0 : i < 10 ? 1 : 2] + sin(f * 1.3 - i * 0.42) * 0.04) * s;
    });
  }
}

// ---------------------------------------------------------------------------------------------- the player
type Limb = "head" | "body" | "ra" | "la" | "rl" | "ll";
const LIMBS: Record<Limb, { pivot: number[]; box: (slim: boolean) => number[]; over: number[] }> = {
  head: { pivot: [0, 0, 0], box: () => [-4, -8, -4, 8, 8, 8, 0, 0], over: [32, 0] },
  body: { pivot: [0, 0, 0], box: () => [-4, 0, -2, 8, 12, 4, 16, 16], over: [16, 32] },
  ra: { pivot: [-5, 2, 0], box: (s) => (s ? [-2, -2, -2, 3, 12, 4, 40, 16] : [-3, -2, -2, 4, 12, 4, 40, 16]), over: [40, 32] },
  la: { pivot: [5, 2, 0], box: (s) => [-1, -2, -2, s ? 3 : 4, 12, 4, 32, 48], over: [48, 48] },
  rl: { pivot: [-1.9, 12, 0], box: () => [-2, 0, -2, 4, 12, 4, 0, 16], over: [0, 32] },
  ll: { pivot: [1.9, 12, 0], box: () => [-2, 0, -2, 4, 12, 4, 16, 48], over: [0, 48] },
};


// ---------------------------------------------------------------------------------------------- emotes
interface EmoteInfo { len: number; loop: boolean; icon: string }
interface PropTrack { at: number[]; parts?: Record<string, Track> }
interface EmoteData { info: EmoteInfo; pose: Int16Array; props: Record<string, PropTrack>; fx: { kinds: string[]; ev: number[] } }
const FPS = 20, STRIDE = 49;
let emoteIndex: Promise<Record<string, EmoteInfo>> | null = null;
export function loadEmotes(): Promise<Record<string, EmoteInfo>> {
  emoteIndex ??= fetch(`${BASE}emotes/index.json`).then((r) => r.json()).then((x) => x.emotes);
  emoteIndex.catch(() => { emoteIndex = null; });
  return emoteIndex;
}
const emotes = new Map<string, Promise<EmoteData>>();
function emote(id: string): Promise<EmoteData> {
  let e = emotes.get(id);
  if (!e) {
    e = Promise.all([loadEmotes(), fetch(`${BASE}emotes/${id}.json`).then((r) => r.json()), fetch(`${BASE}emotes/${id}.bin`).then((r) => r.arrayBuffer())])
      .then(([all, j, b]) => ({ info: all[id], pose: new Int16Array(b), props: j.props, fx: j.fx }));
    e.catch(() => emotes.delete(id));
    emotes.set(id, e);
    if (emotes.size > 12) emotes.delete(emotes.keys().next().value!);  // the biggest one has 300 KB; keep only the last ones
  }
  return e;
}

/** Look of the game's particles: colour, size (pixels), life (s), pull downwards, slowing down. */
const LOOKS: Record<string, [number, number, number, number, number]> = {
  end_rod: [0xffffff, 1.5, 2.2, 0.02, 0.91], firework: [0xfff6d8, 1.4, 1.6, 0.12, 0.91], flame: [0xffa53a, 1.8, 0.8, 0, 0.96], crit: [0xf2e2b0, 1.3, 0.6, 0.5, 0.7],
  heart: [0xff4a5e, 2.4, 1.0, 0, 0.86], cloud: [0xf2f5fa, 3.2, 0.9, 0, 0.96], poof: [0xe8e8ea, 2.6, 0.8, -0.1, 0.9], large_smoke: [0x55504e, 4, 1.4, -0.1, 0.96],
  white_smoke: [0xe9edf2, 2, 1.2, -0.1, 0.96], lava: [0xff7a1e, 1.8, 0.9, 0.75, 0.99], splash: [0x8ec6ff, 1.2, 0.7, 0.6, 0.98], bubble_pop: [0xc8e6ff, 1.6, 0.4, 0, 0.9],
  totem_of_undying: [0x9ef05a, 1.6, 2, 0.5, 0.6], glow: [0x7ff5e0, 1.8, 1.5, 0, 0.96], snowflake: [0xffffff, 1.6, 1.4, 0.22, 0.98], item: [0xffffff, 1.2, 0.8, 1, 0.98],
  item_snowball: [0xffffff, 1.2, 0.8, 1, 0.98], leaf: [0xd9792b, 3.4, 2.4, 0.07, 0.95], composter: [0x6fd66a, 1.6, 0.9, 0, 0.9], firefly: [0xf6f0a0, 1.2, 1.8, 0, 0.96], cherry_leaves: [0xffb7cf, 1.6, 3.2, 0.06, 0.95], note: [0x6fe07a, 2.4, 0.5, 0, 0.66],
};
const MAX = 700;

/** Small square particles in one draw call. */
class Sparks {
  points: THREE.Points;
  private pos = new Float32Array(MAX * 3); private col = new Float32Array(MAX * 4); private size = new Float32Array(MAX); private form = new Float32Array(MAX);
  private v = new Float32Array(MAX * 3); private life = new Float32Array(MAX); private full = new Float32Array(MAX); private pull = new Float32Array(MAX); private drag = new Float32Array(MAX);
  private next = 0; private alive = 0;
  constructor() {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(this.pos, 3)); g.setAttribute("tint", new THREE.BufferAttribute(this.col, 4)); g.setAttribute("size", new THREE.BufferAttribute(this.size, 1)); g.setAttribute("form", new THREE.BufferAttribute(this.form, 1));
    const m = new THREE.ShaderMaterial({
      uniforms: { px: { value: 1 } }, transparent: true, depthWrite: false,
      vertexShader: "attribute vec4 tint; attribute float size; attribute float form; varying vec4 vT; varying float vF; uniform float px; void main() { vT = tint; vF = form; vec4 p = modelViewMatrix * vec4(position, 1.0); gl_Position = projectionMatrix * p; gl_PointSize = size * px / -p.z; }",
       // form 0 = square, otherwise a small pixel leaf turned by that angle
      fragmentShader: "varying vec4 vT; varying float vF; void main() { if (vT.a <= 0.0) discard; vec4 c = vT; if (vF != 0.0) { vec2 p = gl_PointCoord - 0.5; float s = sin(vF), k = cos(vF); p = vec2(p.x * k - p.y * s, p.x * s + p.y * k) * 1.25; p = (floor(p * 11.0) + 0.5) / 11.0; float a = abs(p.x), y = p.y + 0.5; float w = y < 0.0 ? -1.0 : y < 0.25 ? y * 0.75 : y < 0.45 ? 0.19 + (y - 0.25) * 1.5 : y < 0.75 ? 0.42 - (y - 0.45) * 1.05 : 0.0; if (a > w && !(a < 0.06 && y < 1.0 && y > 0.3)) discard; c.rgb *= a < 0.06 ? 0.72 : 1.0 + 0.25 * (0.5 - y); } gl_FragColor = c; }",
    });
    this.points = new THREE.Points(g, m); this.points.frustumCulled = false; this.points.renderOrder = 5; this.points.visible = false;
  }
  scale(px: number) { (this.points.material as THREE.ShaderMaterial).uniforms.px.value = px; }
  /** x, y, z in blocks from the feet (y up), speed in blocks per tick. */
  add(kind: string, x: number, y: number, z: number, vx: number, vy: number, vz: number) {
    const [name, hex, s] = kind.split(":");
    const l = LOOKS[name] ?? (name === "dust" ? [parseInt(hex, 16), 1.9 * Number(s) / 10, 0.9, 0, 0.96] as const : LOOKS.end_rod);
    const i = this.next; this.next = (i + 1) % MAX;
    this.form[i] = name === "leaf" ? 0.01 + Math.random() * 6.28 : 0;
    const tone = name === "leaf" ? [0xd9792b, 0xc8361e, 0xe8a92c, 0xa8391c][Math.floor(Math.random() * 4)] : l[0];
    // same rule as EmoteFx.spawn in the client: slow dust and leaves only hang in the air
    if (name === "dust" || name === "leaf") {
      const v = Math.hypot(vx, vy, vz);
      if (v > 0.045) { vx *= 0.7; vy *= 0.7; vz *= 0.7; }
      else { vx = (Math.random() - 0.5) * 0.02; vy = name === "dust" ? 0.01 : -0.02; vz = (Math.random() - 0.5) * 0.02; }
    }
    this.pos.set([x * 16, 24 - y * 16, z * 16], i * 3); this.v.set([vx * 16, -vy * 16, vz * 16], i * 3);
    this.col.set([(tone >> 16 & 255) / 255, (tone >> 8 & 255) / 255, (tone & 255) / 255, 1], i * 4);
    this.size[i] = l[1] * (0.8 + Math.random() * 0.4); this.life[i] = this.full[i] = name === "dust" ? Math.min(2, Number(s) / 10 * 0.4 / (0.2 + Math.random() * 0.8)) : l[2] * (0.7 + Math.random() * 0.6); this.pull[i] = l[3]; this.drag[i] = l[4];
    this.alive = Math.max(this.alive, name === "dust" ? 2 : l[2] * 1.4);
  }
  step(sec: number) {
    if (this.alive <= 0) { this.points.visible = false; return; }
    this.alive -= sec; this.points.visible = true;
    const k = sec * 20;
    for (let i = 0; i < MAX; i++) {
      if (this.life[i] <= 0) { this.col[i * 4 + 3] = 0; continue; }
      this.life[i] -= sec; if (this.form[i]) this.form[i] += sec * 2.2 + 0.0001;
      const d = Math.pow(this.drag[i], k), a = i * 3;
      this.v[a + 1] += this.pull[i] * 0.04 * 16 * k;
      for (let c = 0; c < 3; c++) { this.pos[a + c] += this.v[a + c] * k; this.v[a + c] *= d; }
      if (this.pos[a + 1] > 23.8) { this.pos[a + 1] = 23.8; this.v[a + 1] = 0; }
      this.col[i * 4 + 3] = Math.min(1, Math.max(0, this.life[i] / this.full[i]) * 2.2);
    }
    const g = this.points.geometry;
    for (const n of ["position", "tint", "size", "form"]) g.attributes[n].needsUpdate = true;
  }
  clear() { this.life.fill(0); this.alive = 0; this.points.visible = false; }
}

export type View = "front" | "back" | "left" | "right" | "face" | "above" | "free";
/** Turn, tilt, centre (y down) and half height that has to fit. */
const VIEWS: Record<Exclude<View, "free">, { yaw: number; pitch: number; y: number; h: number }> = {
  front: { yaw: 0.35, pitch: 0.07, y: 6, h: 21 }, back: { yaw: Math.PI + 0.3, pitch: 0.07, y: 6, h: 21 }, left: { yaw: -Math.PI / 2, pitch: 0.04, y: 6, h: 21 }, right: { yaw: Math.PI / 2, pitch: 0.04, y: 6, h: 21 },
  face: { yaw: 0.3, pitch: 0.03, y: -4.5, h: 10 }, above: { yaw: 0.55, pitch: 0.75, y: 6, h: 22 },
};
export type Surface = "light" | "texture" | "wire";
interface PropShown { key: string; track: PropTrack; holder: THREE.Group; built: Built[]; cursor: number }
interface Playing { room: { up: number; side: number }; id: string; d: EmoteData; t: number; play: boolean; props: PropShown[]; fxAt: number }
const FRAMES = ["head", "ra", "la", "body", "root", "ground"] as const;  // same order as EmoteFx.Frame

/** Matrix of the whole-body movement (turn, tilt, lift) in model space: the inverse of EmotePropLayer.unpose. */
function bodyMatrix(turn: number, pitch: number, pivot: number, rise: number, lean: number, bounce: number, sit: number, out: THREE.Matrix4) {
  const flip = new THREE.Matrix4().makeTranslation(0, 1.501, 0).scale(new THREE.Vector3(-1 / 0.9375, -1 / 0.9375, 1 / 0.9375));
  const D = Math.PI / 180, m = new THREE.Matrix4();
  const inner = new THREE.Matrix4().makeRotationX(lean * D)
    .multiply(m.clone().makeTranslation(0, pivot, 0)).multiply(m.clone().makeRotationX(pitch * D)).multiply(m.clone().makeTranslation(0, -pivot, 0))
    .multiply(m.clone().makeTranslation(0, -rise, 0)).multiply(m.clone().makeRotationY(turn * D)).multiply(m.clone().makeTranslation(0, 0.62 * sit - bounce, 0)).invert();
  out.copy(flip).multiply(inner).multiply(flip.invert());
  const e = out.elements; e[12] *= 16; e[13] *= 16; e[14] *= 16;        // blocks -> pixels
  return out;
}

export class Figure {
  private gl: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private cam = new THREE.PerspectiveCamera(26, 1, 1, 900);
  private turn = new THREE.Group();
  private space = new THREE.Group();                                // model space (y down)
  private root = new THREE.Group();                                 // moves with the emote
  private limbs = {} as Record<Limb, THREE.Group>;
  private items = new Map<Slot, { id: string; built: Built[]; holder: THREE.Group; box?: THREE.Box3; cape?: { mat: THREE.ShaderMaterial; frames: number; group: THREE.Group } }>();
  private wanted: Looks = {};
  private yaw = 0.35; private yawTo = 0.35; private pitch = 0.07; private pitchTo = 0.07; private spin = 0;
  private cy = 6; private cyTo = 6; private h = 21; private hTo = 21; private zoom = 1; private zoomTo = 1;
  private view: View = "front";
  private raf = 0; private last = 0; private t = 200; private alive = true; private running = false; private due = 0;
  private drag: { id: number; x: number; y: number; t: number } | null = null;
  private shadow: THREE.Mesh; private sparks = new Sparks();
  private skinTurn = 0; private playing: Playing | null = null; private emoteTurn = 0;
  private from: { p: THREE.Vector3; q: THREE.Quaternion }[] | null = null; private blend = 1;
  private far = 0;
  private capeSwing = 0; private capeSpeed = 0; private lastTurn = 0; private lastLift = 0;
  private surface: Surface = "light";
  onReady?: () => void;
  /** time and length in seconds, whether it plays; null = no emote */
  onEmote?: (s: { id: string; t: number; len: number; play: boolean; loop: boolean } | null) => void;
  onView?: (v: View) => void;
  onError?: (what: string) => void;

  constructor(private canvas: HTMLCanvasElement, private capes: Record<string, CapeInfo>) {
    this.gl = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, powerPreference: "low-power" });
    this.gl.outputColorSpace = THREE.LinearSRGBColorSpace;         // colours are mixed like in the game (no conversion)
    this.gl.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.space.rotation.z = Math.PI; this.space.rotation.y = Math.PI;
    this.turn.add(this.space); this.scene.add(this.turn); this.space.add(this.root); this.root.matrixAutoUpdate = false;
    const c = document.createElement("canvas"); c.width = c.height = 64;
    const x = c.getContext("2d")!, g = x.createRadialGradient(32, 32, 0, 32, 32, 32);
    g.addColorStop(0, "rgba(0,0,0,.6)"); g.addColorStop(0.5, "rgba(0,0,0,.28)"); g.addColorStop(1, "rgba(0,0,0,0)"); x.fillStyle = g; x.fillRect(0, 0, 64, 64);
    this.shadow = new THREE.Mesh(new THREE.PlaneGeometry(30, 30), new THREE.MeshBasicMaterial({ map: new THREE.CanvasTexture(c), transparent: true, depthWrite: false, side: THREE.DoubleSide }));
    this.shadow.rotation.x = Math.PI / 2; this.shadow.position.y = 24.05; this.shadow.renderOrder = -1;
    this.space.add(this.shadow, this.sparks.points);
    canvas.addEventListener("pointerdown", this.down); canvas.addEventListener("pointermove", this.move);
    canvas.addEventListener("pointerup", this.up); canvas.addEventListener("pointercancel", this.up);
    canvas.addEventListener("wheel", this.wheel, { passive: false });
  }

  // ------------------------------------------------------------------ camera
  private down = (e: PointerEvent) => { this.drag = { id: e.pointerId, x: e.clientX, y: e.clientY, t: e.timeStamp }; this.spin = 0; this.canvas.setPointerCapture(e.pointerId); };
  private move = (e: PointerEvent) => {
    const D = this.drag;
    if (!D || D.id !== e.pointerId) return;
    const dx = (e.clientX - D.x) * 0.0095, dy = (e.clientY - D.y) * 0.006;
    this.spin = dx / Math.max(8, e.timeStamp - D.t) * 16;
    this.yaw += dx; this.yawTo = this.yaw;
    this.pitchTo = this.pitch = Math.max(-0.5, Math.min(1.35, this.pitch + dy));
    D.x = e.clientX; D.y = e.clientY; D.t = e.timeStamp;
    if (this.view !== "free") { this.view = "free"; this.onView?.("free"); }
  };
  private up = () => { this.drag = null; };
  private wheel = (e: WheelEvent) => { e.preventDefault(); this.zoomBy(Math.exp(-e.deltaY * 0.0012)); };
  zoomBy(f: number) { this.zoomTo = Math.max(0.55, Math.min(4, this.zoomTo * f)); }
  turnBy(a: number) { this.yawTo += a; this.spin = 0; }
  setView(v: Exclude<View, "free">, jump = false) {
    const c = VIEWS[v];
    this.view = v; this.spin = 0; this.zoomTo = 1;
    const d = ((c.yaw - this.yaw + Math.PI) % (Math.PI * 2) + Math.PI * 2) % (Math.PI * 2) - Math.PI;   // the short way round
    this.yawTo = this.yaw + d; this.pitchTo = c.pitch; this.cyTo = c.y; this.hTo = c.h;
    if (v === "face") {                                              // tall hats: move the picture up
      const top = this.items.get("head")?.box?.min.y;
      if (top !== undefined && top < -14) { this.cyTo = (top - 2 + 5.5) / 2; this.hTo = (5.5 - top + 2) / 2; }
    }
    if (jump) { this.far = 0; this.yaw = this.yawTo; this.pitch = this.pitchTo; this.cy = this.cyTo; this.h = this.hTo; this.zoom = 1; }
    this.onView?.(v);
  }
  /** The feet always touch the lower edge of the picture (figure on the home page). */
  stands = false;
  level() { this.pitch = this.pitchTo = 0; }
  private distance() {
    const t = Math.tan((this.cam.fov * Math.PI) / 360), tx = t * Math.max(0.2, this.cam.aspect);
    let d = Math.max(this.h / t, 13 / tx);
    const w = this.items.get("wings")?.box;
    if (w && this.hTo > 15) d = Math.max(d, Math.min(44, Math.max(-w.min.x, w.max.x)) * 1.04 / tx);     // wide wings: step back
    if (this.hTo > 15) for (const s of ["head", "aura", "back"] as const) { const b = this.items.get(s)?.box; if (b) d = Math.max(d, (this.cy - b.min.y + 2) / t); }
    const e = this.playing?.room;                                      // big props and high jumps
    const hat = this.items.get("head")?.box, tall = hat ? Math.max(0, -hat.min.y - 8.5) : 0;
    if (e && this.hTo > 15) d = Math.max(d, (this.cy + e.up + 3 + tall) / t, e.side * 0.9 / tx);
    return Math.min(d, 330) + 8;
  }

  /** How much the wearer does (0-1): the Azure Storm grows with it and the Signature Wings open wider. */
  setAction(v: number) { this.action = v; }
  private action = 0.5;
  /** Light = as in the game, texture = plain colours of the texture, wire = the boxes of the models. */
  setSurface(s: Surface) { this.surface = s; this.applySurface(this.space); }
  private applySurface(o: THREE.Object3D) {
    o.traverse((x) => {
      const m = x instanceof THREE.Mesh && x.material instanceof THREE.ShaderMaterial ? x.material : null;
      if (!m) return;
      m.userData.glow ??= m.uniforms.glow.value;
      m.uniforms.glow.value = this.surface === "light" ? m.userData.glow : 1;
      m.wireframe = this.surface === "wire";
    });
  }

  // ------------------------------------------------------------------ skin and cosmetics
  async setSkin(url: string, slim: boolean) {
    const my = ++this.skinTurn;
    const tex = await texture(url);
    if (!this.alive || my !== this.skinTurn) return;
    const h = (tex.image as { height: number }).height === 32 ? 32 : 64;
    const cut = material(tex, "cut"), over = material(tex, "translucent");
    over.uniforms.cut.value = 0.1; over.side = THREE.DoubleSide;
    for (const k of Object.keys(LIMBS) as Limb[]) {
      const L = LIMBS[k];
      const g = this.limbs[k] ?? new THREE.Group();
      for (const c of [...g.children]) if (c instanceof THREE.Mesh) { c.geometry.dispose(); (c.material as THREE.Material).dispose(); g.remove(c); }
      g.position.set(L.pivot[0], L.pivot[1], L.pivot[2]);
      const b = [...L.box(slim)];
      if (h === 32 && (k === "la" || k === "ll")) { b[6] = k === "la" ? 40 : 0; b[7] = 16; }   // old skins have one arm and one leg
      const base = new Geo(); base.box(b, 64, h, new THREE.Matrix4()); g.add(new THREE.Mesh(base.build(), cut));
      if (h === 64 || k === "head") {
        const o = new Geo(); o.box([...b.slice(0, 6), L.over[0], L.over[1]], 64, h, new THREE.Matrix4(), k === "head" ? 0.5 : 0.25);
        g.add(new THREE.Mesh(o.build(), over));
      }
      if (!this.limbs[k]) { this.limbs[k] = g; this.root.add(g); }
    }
    for (const [slot] of this.items) this.attach(slot);
    this.applySurface(this.root);
    this.onReady?.();
  }

  private attach(slot: Slot) {
    const it = this.items.get(slot);
    if (!it) return;
    const at = it.built[0]?.model.attach ?? "body";
    (at === "head" ? this.limbs.head : at === "float" ? this.root : this.limbs.body)?.add(it.holder);
  }

  setLooks(looks: Looks) {
    this.wanted = { ...looks };
    for (const slot of SLOTS) {
      const id = looks[slot] || "";
      if ((this.items.get(slot)?.id ?? "") !== id) void this.load(slot, id);
    }
  }

  private drop(o?: { holder: THREE.Group }) {
    if (!o) return;
    o.holder.removeFromParent();
    o.holder.traverse((x) => { if (x instanceof THREE.Mesh) { x.geometry.dispose(); (x.material as THREE.Material).dispose(); } });
  }

  private async load(slot: Slot, id: string) {
    const drop = () => { this.drop(this.items.get(slot)); this.items.delete(slot); };
    if (!id) { drop(); return; }
    try {
      const holder = new THREE.Group();
      if (slot === "cape") {
        const frames = this.capes[id]?.frames ?? 1;
        const tex = await texture(`${BASE}cos/cape_${id}.png`);
        if (!this.alive || this.wanted[slot] !== id) return;
        const mat = material(tex, "cut", new THREE.Vector4(1, 1 / frames, 0, 0));
        const g = new Geo(); g.box([-5, 0, -1, 10, 16, 1, 0, 0], 22, 17, new THREE.Matrix4());
        const group = new THREE.Group(); group.rotation.order = "ZYX"; group.position.z = 2; group.rotation.y = Math.PI; group.add(new THREE.Mesh(g.build(), mat));
        holder.add(group);
        drop();
        this.items.set(slot, { id, built: [], holder, cape: { mat, frames, group } });
      } else {
        const built = await this.build(id, holder);
        if (!this.alive || this.wanted[slot] !== id) { this.drop({ holder }); return; }
        drop();
        holder.updateMatrixWorld(true);
        for (const b of built) { b.wing.open = 1; animate(b, 200, 0); }                  // moving parts only get their place here
        this.items.set(slot, { id, built, holder, box: new THREE.Box3().setFromObject(holder) });
        for (const b of built) b.wing.open = 0;                     // put on: the Signature Wings unfold
      }
      this.applySurface(holder);
      this.attach(slot);
    } catch { this.onError?.(id); /* model of a newer client version: the figure is shown without it */ }
  }

  private async build(id: string, holder: THREE.Group, tracks?: Record<string, Track>): Promise<Built[]> {
    const m = await model(id);
    const [base, glow] = await Promise.all([m.base ? texture(`${BASE}cos/${id}.png`) : null, m.glow ? texture(`${BASE}cos/${id}_glow.png`) : null]);
    const built: Built[] = [];
    for (const [mesh, tex, kind] of [[m.base, base, m.translucent ? "translucent" : "cut"], [m.glow, glow, "glow"]] as const) {
      if (!mesh || !tex) continue;
      const parts: Part[] = [];
      const root = buildMesh(mesh, material(tex, kind), parts, tracks);
      root.traverse((x) => { if (x instanceof THREE.Mesh) x.renderOrder = kind === "cut" ? 0 : kind === "translucent" ? 1 : 2; });
      holder.add(root);
      built.push({ root, parts, model: m, wing: { phase: 0 } });
    }
    return built;
  }

  // ------------------------------------------------------------------ emotes
  async play(id: string) {
    const my = ++this.emoteTurn;
    try {
      const d = await emote(id);
      const props = await Promise.all(Object.entries(d.props).map(async ([key, track]): Promise<PropShown> => {
        const holder = new THREE.Group(); holder.rotation.order = "YXZ"; holder.visible = false;
        return { key, track, holder, built: await this.build(key.split("#")[0], holder, track.parts), cursor: 0 };
      }));
      if (!this.alive || my !== this.emoteTurn) { props.forEach((p) => this.drop(p)); return; }
      this.remember(); this.clearProps(); this.sparks.clear();
      props.forEach((p) => this.applySurface(p.holder));
      this.playing = { id, d, t: 0, play: true, props, fxAt: 0, room: this.room(d, props) };
      this.tell();
    } catch { this.onError?.(id); }
  }
  /** How much space the emote needs above the shoulders and to the sides (pixels). */
  private room(d: EmoteData, props: PropShown[]) {
    let up = 8, side = 12;
    for (let a = 0; a < d.pose.length; a += STRIDE * 4) up = Math.max(up, 9 + (d.pose[a + 45] + d.pose[a + 47]) / 1000 * 15);
    const jump = up - 9;
    for (const p of props) {
      const b = new THREE.Box3().setFromObject(p.holder), at = p.track.at, inv = p.holder.children.length > 0 && !b.isEmpty();
      if (!inv) continue;
      for (let i = 0; i < at.length; i += 45) {
        const s = at[i + 8], at0 = FRAMES[at[i + 1]], limb = at0 !== "ground" && at0 !== "root";
        up = Math.max(up, Math.min(limb ? 20 : 40, -(at[i + 3] + b.min.y * s) * (limb ? 0.6 : 1)) + (at0 === "ground" ? 0 : jump)); side = Math.max(side, Math.min(limb ? 18 : 34, Math.abs(at[i + 2]) + Math.max(-b.min.x, b.max.x) * s));
      }
    }
    return { up, side };
  }
  stop() { this.emoteTurn++; if (!this.playing) return; this.remember(); this.clearProps(); this.playing = null; this.tell(); }
  pause(on: boolean) { if (this.playing) { this.playing.play = !on; this.tell(); } }
  replay() { const p = this.playing; if (p) { this.sparks.clear(); p.t = 0; p.fxAt = 0; p.play = true; p.props.forEach((x) => { x.cursor = 0; }); this.tell(); } }
  seek(t: number) { const p = this.playing; if (p) { p.t = Math.max(0, Math.min(t, p.d.info.len / FPS)); p.fxAt = this.eventAt(p); p.props.forEach((x) => { x.cursor = 0; }); this.sparks.clear(); this.tell(); } }
  private eventAt(p: Playing) { const e = p.d.fx.ev; let i = 0; while (i < e.length && e[i] < p.t * FPS) i += 8; return i; }
  private tell() { const p = this.playing; this.onEmote?.(p ? { id: p.id, t: p.t, len: p.d.info.len / FPS, play: p.play, loop: p.d.info.loop } : null); }
  private clearProps() { this.playing?.props.forEach((p) => this.drop(p)); }
  /** Keeps the shown pose, so the next one is blended in instead of jumping. */
  private remember() {
    if (!this.limbs.head) return;
    this.from = (Object.keys(LIMBS) as Limb[]).map((k) => ({ p: this.limbs[k].position.clone(), q: this.limbs[k].quaternion.clone() })); this.blend = 0;
  }

  private step(sec: number) {
    const p = this.playing, L = this.limbs;
    if (!L.head) return;
    if (!p) {
      const t = this.t, a = Math.cos(t * 0.09) * 0.05 + 0.05, b = Math.sin(t * 0.067) * 0.05;   // calm breathing, as in the game
      for (const k of Object.keys(LIMBS) as Limb[]) { const v = LIMBS[k].pivot; L[k].position.set(v[0], v[1], v[2]); L[k].rotation.set(0, 0, 0); }
      L.ra.rotation.set(b, 0, a, "ZYX"); L.la.rotation.set(-b, 0, -a, "ZYX"); L.head.rotation.y = Math.sin(t * 0.021) * 0.08;
      this.root.matrix.identity(); this.lastTurn = this.lastLift = 0;
    } else {
      const len = p.d.info.len / FPS;
      if (p.play) p.t += sec;
      if (p.t >= len) {
        if (p.d.info.loop) { p.t = 1 + ((p.t - 1) % (len - 1)); p.fxAt = this.eventAt(p); p.props.forEach((x) => { x.cursor = 0; }); }
        else { p.t = len; if (p.play) { p.play = false; this.tell(); } }
      }
      const f = Math.min(p.t * FPS, p.d.info.len), i = Math.min(Math.floor(f), p.d.info.len - 1), k = f - i, A = i * STRIDE, B = A + STRIDE, d = p.d.pose;
      const lerp = (o: number, s: number) => (d[A + o] + (d[B + o] - d[A + o]) * k) / s;
      (["head", "body", "ra", "la", "rl", "ll"] as Limb[]).forEach((n, l) => {
        const o = l * 7, g = L[n];
        g.position.set(lerp(o, 500), lerp(o + 1, 500), lerp(o + 2, 500));
        g.quaternion.set(lerp(o + 3, 32000), lerp(o + 4, 32000), lerp(o + 5, 32000), lerp(o + 6, 32000)).normalize();
      });
      const turn = lerp(42, 10), pitch = lerp(43, 100), rise = lerp(45, 1000), bounce = lerp(47, 1000), sit = lerp(48, 1000);
      bodyMatrix(turn, pitch, lerp(44, 1000), rise, lerp(46, 100), bounce, sit, this.root.matrix);
      // the cape swings when the body turns or jumps
      const w = (turn - this.lastTurn) * Math.PI / 180 / Math.max(sec, 0.001), lift = (rise + bounce - this.lastLift) / Math.max(sec, 0.001);
      if (p.play && Math.abs(turn - this.lastTurn) < 90) this.capeSpeed += (Math.min(1.1, Math.abs(w) * 0.12) + Math.max(-0.4, Math.min(1.2, -lift * 0.25))) * sec * 30;
      this.lastTurn = turn; this.lastLift = rise + bounce;
      for (const x of p.props) this.placeProp(x, f, sec);
      const e = p.d.fx.ev;
      while (p.play && p.fxAt < e.length && e[p.fxAt] <= f) { const a = p.fxAt; this.sparks.add(p.d.fx.kinds[e[a + 1]], e[a + 2], e[a + 3], e[a + 4], e[a + 5], e[a + 6], e[a + 7]); p.fxAt += 8; }
    }
    if (this.from && this.blend < 1) {
      this.blend = Math.min(1, this.blend + sec / 0.22);
      const w = this.blend * this.blend * (3 - 2 * this.blend);
      (Object.keys(LIMBS) as Limb[]).forEach((n, l) => { L[n].position.lerpVectors(this.from![l].p, L[n].position, w); const q = L[n].quaternion.clone(); L[n].quaternion.copy(this.from![l].q).slerp(q, w); });
    }
    this.root.matrixWorldNeedsUpdate = true;
  }

  private placeProp(x: PropShown, f: number, sec: number) {
    const a = x.track.at, i = Math.floor(f);
    while (x.cursor + 9 < a.length && a[x.cursor + 9] <= i) x.cursor += 9;
    const c = x.cursor, on = a[c] === i;
    x.holder.visible = on;
    if (!on) return;
    const n = c + 9 < a.length && a[c + 9] === i + 1 && a[c + 10] === a[c + 1] ? c + 9 : c, k = f - i;
    const v = (o: number) => a[c + o] + (a[n + o] - a[c + o]) * k;
    const at = FRAMES[a[c + 1]], parent = at === "root" ? this.root : at === "ground" ? this.space : this.limbs[at];
    if (x.holder.parent !== parent) parent.add(x.holder);
    x.holder.position.set(v(2), v(3), v(4)); x.holder.rotation.set(v(5), v(6), v(7), "YXZ"); x.holder.scale.setScalar(Math.max(1e-4, v(8)));
    for (const b of x.built) animate(b, this.t, sec * 20, f);
  }

  // ------------------------------------------------------------------ loop
  resize() {
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    if (!w || !h) return;
    this.gl.setSize(w, h, false); this.cam.aspect = w / h; this.cam.updateProjectionMatrix();
    this.sparks.scale(h * this.gl.getPixelRatio() / (2 * Math.tan((this.cam.fov * Math.PI) / 360)));
  }

  run(on: boolean) {
    if (on === this.running || !this.alive) return;
    this.running = on;
    if (on) { this.last = performance.now(); this.raf = requestAnimationFrame(this.frame); } else cancelAnimationFrame(this.raf);
  }

  /** 60 pictures a second while something happens, 30 while the figure only breathes. */
  private frame = (now: number) => {
    if (!this.alive || !this.running) return;
    this.raf = requestAnimationFrame(this.frame);
    const busy = !!this.drag || !!this.playing?.play || Math.abs(this.yawTo - this.yaw) + Math.abs(this.spin) + Math.abs(this.zoomTo - this.zoom) + Math.abs(this.cyTo - this.cy) > 0.003;
    if (!busy && now < this.due) return;
    this.due = now + 31;
    this.draw(now);
  };

  draw(now = performance.now()) {
    const ms = Math.min(100, Math.max(0, now - this.last)); this.last = now;
    const sec = ms / 1000, dt = ms / 50; this.t += dt;
    const k = 1 - Math.exp(-ms / 150);
    if (!this.drag) { this.yaw += this.spin; this.yawTo += this.spin; this.spin *= Math.pow(0.94, ms / 16); this.yaw += (this.yawTo - this.yaw) * k; this.pitch += (this.pitchTo - this.pitch) * k; }
    this.cy += (this.cyTo - this.cy) * k; this.h += (this.hTo - this.h) * k; this.zoom += (this.zoomTo - this.zoom) * k;
    this.turn.rotation.y = this.yaw;
    const want = this.distance();
    this.far = this.far ? this.far + (want - this.far) * (1 - Math.exp(-ms / 260)) : want;
    const dist = this.far / this.zoom;
    if (this.stands) this.cy = this.cyTo = 24.4 - dist * Math.tan((this.cam.fov * Math.PI) / 360);
    this.cam.position.set(0, -this.cy + Math.sin(this.pitch) * dist, Math.cos(this.pitch) * dist);
    this.cam.lookAt(0, -this.cy, 0);
    live.action += ((this.playing ? 1 : this.action) - live.action) * (1 - Math.exp(-ms / 500));
    this.step(sec); this.sparks.step(sec);
    this.capeSpeed += (-this.capeSwing * 60 - this.capeSpeed * 7) * sec; this.capeSwing = Math.max(-0.1, Math.min(1.5, this.capeSwing + this.capeSpeed * sec));
    for (const it of this.items.values()) {
      for (const b of it.built) animate(b, this.t, dt);
      if (it.cape) {
        (it.cape.mat.uniforms.uvt.value as THREE.Vector4).w = (Math.floor(now / 150) % it.cape.frames) / it.cape.frames;
        it.cape.group.rotation.x = -(0.1 + Math.sin(this.t * 0.06) * 0.025 + this.capeSwing);
      }
    }
    if (this.playing) this.onTime?.(this.playing.t);
    this.gl.render(this.scene, this.cam);
  }
  onTime?: (t: number) => void;
  /** Numbers for the performance check. */
  stats() { const i = this.gl.info; return { calls: i.render.calls, triangles: i.render.triangles, geometries: i.memory.geometries, textures: i.memory.textures }; }

  dispose() {
    this.alive = false; this.running = false; cancelAnimationFrame(this.raf);
    this.scene.traverse((x) => { if (x instanceof THREE.Mesh || x instanceof THREE.Points) { x.geometry.dispose(); (Array.isArray(x.material) ? x.material : [x.material]).forEach((m: THREE.Material) => m.dispose()); } });
    for (const t of textures.values()) void t.then((x) => x.dispose()).catch(() => {});
    textures.clear();
    this.gl.dispose(); this.gl.forceContextLoss();
  }
}
