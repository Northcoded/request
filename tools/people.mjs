// Sculpts the people in the video store and writes them to web/static/people.bin.
// Run from the repository root: node tools/people.mjs
//
// Every body and head is a field of smoothly joined round shapes, turned into a mesh. Colours, faces and cloth are
// painted later, by the shader, from where a point was before anybody moved. Front is -z, sizes are in metres.
import { writeFileSync } from 'node:fs';
import { MeshoptSimplifier } from '../web/node_modules/three/examples/jsm/libs/meshopt_simplifier.module.js';
await MeshoptSimplifier.ready;

const { hypot, min, max, abs, sin, cos, sqrt, floor } = Math;
const clamp = (x, a, b) => min(b, max(a, x)), mix = (a, b, t) => a + (b - a) * t;
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
// ---- Shapes: each says how far a point is from it ----
const ball = (x, y, z, r) => (p) => hypot(p[0] - x, p[1] - y, p[2] - z) - r;
const egg = (x, y, z, a, b, c) => (p) => {
  const u = (p[0] - x) / a, v = (p[1] - y) / b, w = (p[2] - z) / c, k = hypot(u, v, w), g = hypot(u / a, v / b, w / c);
  return g < 1e-9 ? -min(a, b, c) : k * (k - 1) / g;
};
/** From one round end to another. */
const limb = (a, b, ra, rb, flat = 1) => (p) => {
  const bx = b[0] - a[0], by = b[1] - a[1], bz = b[2] - a[2], px = p[0] - a[0], py = p[1] - a[1], pz = p[2] - a[2];
  const t = clamp((px * bx + py * by + pz * bz) / (bx * bx + by * by + bz * bz), 0, 1);
  return hypot(px - bx * t, py - by * t, (pz - bz * t) / flat) * min(1, flat) - mix(ra, rb, t);
};
const block = (x, y, z, a, b, c, r) => (p) => {
  const u = abs(p[0] - x) - a + r, v = abs(p[1] - y) - b + r, w = abs(p[2] - z) - c + r;
  return hypot(max(u, 0), max(v, 0), max(w, 0)) + min(max(u, v, w), 0) - r;
};
const blend = (a, b, k) => { const h = clamp(.5 + .5 * (b - a) / k, 0, 1); return mix(b, a, h) - k * h * (1 - h); };
const carve = (a, b, k) => -blend(-a, b, k);
const twin = (f) => (p) => f([abs(p[0]), p[1], p[2]]);
const wave = (p, s, o = 0) => sin(p[0] * s + 1.7 * sin(p[1] * s * .7 + o) + o) * cos(p[1] * s * .9 + 1.3 * sin(p[2] * s * .8)) * sin(p[2] * s + p[0] * s * .5 + o);

// ---- What a point belongs to. The shader paints by these ----
const SKIN = 0, HAIR = 1, TOP = 2, LEGS = 3, SHOE = 4, EXTRA = 5, GLASS = 6;
const flow = (all, k) => (p) => { let d = 1e9; for (const [f, kk] of all) d = d > 1e8 ? f(p) : blend(d, f(p), kk ?? k); return d; };

// ---- A mesh from a field (surface nets, then pulled onto the surface) ----
function mesh(field, lo, hi, cell, part) {
  const n = [0, 1, 2].map((k) => Math.ceil((hi[k] - lo[k]) / cell) + 1), at = (i, j, k) => i + n[0] * (j + n[1] * k);
  const v = new Float32Array(n[0] * n[1] * n[2]);
  for (let k = 0; k < n[2]; k++) for (let j = 0; j < n[1]; j++) for (let i = 0; i < n[0]; i++) v[at(i, j, k)] = field([lo[0] + i * cell, lo[1] + j * cell, lo[2] + k * cell]);
  const id = new Int32Array(v.length).fill(-1), pos = [], tri = [];
  for (let k = 0; k < n[2] - 1; k++) for (let j = 0; j < n[1] - 1; j++) for (let i = 0; i < n[0] - 1; i++) {
    let c = 0, x = 0, y = 0, z = 0;
    const edge = (a, b, axis, o) => { const p = v[a], q = v[b]; if (p < 0 === q < 0) return; const t = p / (p - q); c++; x += o[0] + (axis === 0 ? t : 0); y += o[1] + (axis === 1 ? t : 0); z += o[2] + (axis === 2 ? t : 0); };
    for (const a of [0, 1]) for (const b of [0, 1]) {
      edge(at(i, j + a, k + b), at(i + 1, j + a, k + b), 0, [0, a, b]);
      edge(at(i + a, j, k + b), at(i + a, j + 1, k + b), 1, [a, 0, b]);
      edge(at(i + a, j + b, k), at(i + a, j + b, k + 1), 2, [a, b, 0]);
    }
    if (c) { id[at(i, j, k)] = pos.length / 3; pos.push(lo[0] + (i + x / c) * cell, lo[1] + (j + y / c) * cell, lo[2] + (k + z / c) * cell); }
  }
  const quad = (a, b, c, d, turn) => { if (a < 0 || b < 0 || c < 0 || d < 0) return; if (turn) tri.push(a, b, c, a, c, d); else tri.push(a, c, b, a, d, c); };
  for (let k = 1; k < n[2] - 1; k++) for (let j = 1; j < n[1] - 1; j++) for (let i = 1; i < n[0] - 1; i++) {
    const s = v[at(i, j, k)] < 0;
    if (s !== v[at(i + 1, j, k)] < 0) quad(id[at(i, j - 1, k - 1)], id[at(i, j, k - 1)], id[at(i, j, k)], id[at(i, j - 1, k)], s);
    if (s !== v[at(i, j + 1, k)] < 0) quad(id[at(i - 1, j, k - 1)], id[at(i - 1, j, k)], id[at(i, j, k)], id[at(i, j, k - 1)], s);
    if (s !== v[at(i, j, k + 1)] < 0) quad(id[at(i - 1, j - 1, k)], id[at(i, j - 1, k)], id[at(i, j, k)], id[at(i - 1, j, k)], s);
  }
  const nor = [], E = cell * .3;
  const slope = (p) => { const f = (x, y, z) => field([p[0] + x, p[1] + y, p[2] + z]), g = [f(E, 0, 0) - f(-E, 0, 0), f(0, E, 0) - f(0, -E, 0), f(0, 0, E) - f(0, 0, -E)], l = hypot(...g) || 1; return [g[0] / l, g[1] / l, g[2] / l, l / (2 * E)]; };
  for (let q = 0; q < pos.length; q += 3) {
    const p = [pos[q], pos[q + 1], pos[q + 2]];
    for (let r = 0; r < 3; r++) { const g = slope(p), d = clamp(field(p) / max(.4, g[3]), -cell * .5, cell * .5); for (let a = 0; a < 3; a++) p[a] -= g[a] * d; }
    const g = slope(p);
    pos[q] = p[0]; pos[q + 1] = p[1]; pos[q + 2] = p[2]; nor.push(g[0], g[1], g[2]);
  }
  return { pos, nor, part: new Array(pos.length / 3).fill(part), tri };
}
/** Each part on its own, so that a sleeve ends in a clean line. What is deep inside something else is left out, and so
 *  are points that make no difference. `off` is how far the surface may move for that. */
function sculpt(groups, lo, hi, cell, off) {
  return join(groups.map((g, k) => {
    const m = mesh(g.f, lo, hi, cell, g.part), rest = groups.filter((_, q) => q !== k);
    const hid = Array.from({ length: m.pos.length / 3 }, (_, v) => { const p = [m.pos[v * 3], m.pos[v * 3 + 1], m.pos[v * 3 + 2]]; return rest.some((o) => o.f(p) < -.009); });
    m.tri = m.tri.flatMap((_, t, a) => t % 3 || (hid[a[t]] && hid[a[t + 1]] && hid[a[t + 2]]) ? [] : [a[t], a[t + 1], a[t + 2]]);
    return thin(m, off);
  }));
}
function thin(m, off) {
  if (!m.tri.length) return { pos: [], nor: [], part: [], tri: [] };
  const [tri] = MeshoptSimplifier.simplifyWithAttributes(new Uint32Array(m.tri), new Float32Array(m.pos), 3, new Float32Array(m.nor), 3, [off * 1.4, off * 1.4, off * 1.4], null, 0, off, ['ErrorAbsolute']);
  const to = new Map(), o = { pos: [], nor: [], part: [], tri: [] };
  for (const v of tri) {
    if (!to.has(v)) { to.set(v, to.size); o.pos.push(m.pos[v * 3], m.pos[v * 3 + 1], m.pos[v * 3 + 2]); o.nor.push(m.nor[v * 3], m.nor[v * 3 + 1], m.nor[v * 3 + 2]); o.part.push(m.part[v]); }
    o.tri.push(to.get(v));
  }
  return o;
}
function join(all) {
  const o = { pos: [], nor: [], part: [], tri: [] };
  for (const m of all) { const b = o.pos.length / 3; for (const x of m.pos) o.pos.push(x); for (const x of m.nor) o.nor.push(x); for (const x of m.part) o.part.push(x); for (const x of m.tri) o.tri.push(x + b); }
  return o;
}
const flipped = (m) => ({ pos: m.pos.map((x, k) => k % 3 ? x : -x), nor: m.nor.map((x, k) => k % 3 ? x : -x), part: m.part, tri: m.tri.map((_, k, t) => t[k - k % 3 + [0, 2, 1][k % 3]]) });

// ---- Bones, in the pose they are sculpted in ----
// Arms hang a little away from the body, so that cloth and hands don't grow into it.
const JOINTS = {
  hips: [0, .95, 0], spine: [0, 1.1, .005], chest: [0, 1.26, .01], neck: [0, 1.455, .015], head: [0, 1.55, .008],
  armL: [-.172, 1.395, .008], foreL: [-.262, 1.125, .018], handL: [-.338, .885, -.012], armR: [.172, 1.395, .008], foreR: [.262, 1.125, .018], handR: [.338, .885, -.012],
  legL: [-.088, .9, 0], shinL: [-.098, .485, -.008], footL: [-.102, .085, .012], legR: [.088, .9, 0], shinR: [.098, .485, -.008], footR: [.102, .085, .012],
};
const NAMES = Object.keys(JOINTS), J = JOINTS, bone = (n) => NAMES.indexOf(n);
/** Two bones and how much of the first. */
function weigh(p) {
  const [x, y] = p, s = x < 0 ? 'L' : 'R', ax = abs(x);
  const along = (a, b) => { const A = J[a + 'R'], B = J[b + 'R'], d = [B[0] - A[0], B[1] - A[1], B[2] - A[2]]; return ((ax - A[0]) * d[0] + (y - A[1]) * d[1] + (p[2] - A[2]) * d[2]) / (d[0] ** 2 + d[1] ** 2 + d[2] ** 2); };
  // How far out on the arm, measured across its line.
  const line = .158 + (1.4 - y) * .285;
  if (y < 1.47 && y > .6 && ax > line - .035 && ax > .1) {
    const t = along('arm', 'fore'), u = along('fore', 'hand');
    if (u > .8) return [bone('hand' + s), bone('fore' + s), smooth(.88, 1.06, u)];
    if (t > .72) return [bone('fore' + s), bone('arm' + s), smooth(.8, 1.18, t)];
    return [bone('arm' + s), bone('chest'), smooth(-.32, .2, t) * smooth(line - .035, line + .03, ax)];
  }
  if (y < .98) {
    if (y < .16) return [bone('foot' + s), bone('shin' + s), 1 - smooth(.07, .15, y)];
    if (y < .6) return [bone('shin' + s), bone('leg' + s), 1 - smooth(.42, .55, y)];
    return [bone('leg' + s), bone('hips'), (1 - smooth(.8, .97, y)) * mix(.5, 1, smooth(0, .05, ax))];
  }
  if (y < 1.18) return [bone('hips'), bone('spine'), 1 - smooth(.98, 1.12, y)];
  if (y < 1.4) return [bone('spine'), bone('chest'), 1 - smooth(1.16, 1.3, y)];
  if (y < 1.5) return [bone('chest'), bone('neck'), 1 - smooth(1.42, 1.5, y)];
  return [bone('neck'), bone('head'), 1 - smooth(1.5, 1.57, y)];
}

// ---- Bodies ----
/** Creases: they gather where cloth bends and hangs. */
const crease = (p, much) => {
  const ax = abs(p[0]), elbow = Math.exp(-(((p[1] - 1.12) / .07) ** 2)) * smooth(.18, .22, ax), waist = Math.exp(-(((p[1] - .99) / .07) ** 2)) * (1 - smooth(.16, .22, ax)), knee = Math.exp(-(((p[1] - .5) / .09) ** 2)), hem = Math.exp(-(((p[1] - .13) / .06) ** 2)), pit = Math.exp(-((hypot(ax - .15, p[1] - 1.28) / .05) ** 2));
  return much * ((elbow * .8 + waist * .5 + knee * .6 + hem + pit * .25) * .0042 * sin(p[1] * 150 + sin(p[0] * 38 + p[2] * 27) * 2.2 + p[2] * 40) + .0016 * wave(p, 42) + .0022 * wave(p, 21, 2));
};
function person({ wide = 1, waist = 1, hips = 1, belly = 0, bust = 0, sleeve = 'short', hood = false, open = false, skirt = false, loose = 0 }) {
  const L = loose, sh = J.armR, el = J.foreR, wr = J.handR, W = (x) => x * wide;
  const torso = [
    [egg(0, 1.285, .012, W(.158) + L, .175, .108 + L)], [egg(0, 1.4, .02, W(.135), .06, .068), .06],
    [egg(0, 1.1, .006, W(.134) * waist + L, .16, .1 + belly * .5 + L), .08], [egg(0, .985, .008, .142 * hips + L, .09, .104 + L), .06],
    ...(belly ? [[egg(0, 1.075, -.045 - belly * .5, .118 + belly, .11, .07 + belly), .06]] : []),
    ...(bust ? [[twin(egg(.058, 1.262, -.052, .058, .062, .052 + bust)), .07]] : []),
    [twin(limb([.05, 1.435, .022], [sh[0] - .014, sh[1] - .012, sh[2]], .04, .04 + L * .8)), .05],
  ];
  const cuff = sleeve === 'long' ? .97 : .52, end = sleeve === 'long' ? [mix(el[0], wr[0], .93), mix(el[1], wr[1], .93), mix(el[2], wr[2], .93)] : [mix(sh[0], el[0], cuff + .1), mix(sh[1], el[1], cuff + .1), mix(sh[2], el[2], cuff + .1)];
  const sleeves = sleeve === 'long'
    ? twin(flow([[limb(sh, el, .051 + L * .7, .046 + L * .7)], [limb(el, end, .048 + L * .7, .037 + L * .6), .02]], .02))
    : twin(limb(sh, end, .052 + L * .6, .06 + L * .8));
  const all = flow([...torso, [sleeves, .035]], .05);
  const top = (p) => {
    let d = all(p) - crease(p, 1);
    // It ends at the hips, and at the neck.
    d = max(d, .915 - p[1] + .006 * sin(p[0] * 22), p[1] - 1.452 - .55 * max(0, p[2] - .01) + .28 * max(0, -p[2]));
    if (sleeve === 'short') { const t = ((abs(p[0]) - sh[0]) * (el[0] - sh[0]) + (p[1] - sh[1]) * (el[1] - sh[1])) / ((el[0] - sh[0]) ** 2 + (el[1] - sh[1]) ** 2); if (abs(p[0]) > .17) d = max(d, (t - .62) * .28); }
    if (open) d = max(d, -(block(0, 1.15, -.13, .036 + .02 * smooth(1.3, 1, p[1]), .4, .075, .01)(p)));
    return d;
  };
  const arms = twin(flow([[limb(sh, el, .046, .04)], [egg(mix(el[0], wr[0], .25), mix(el[1], wr[1], .25), .006, .041, .075, .04), .03], [limb(el, wr, .037, .026), .02]], .02));
  const neck = limb([0, 1.4, .024], [0, 1.5, .018], .058, .051);
  // Under a long sleeve there is only a wrist.
  const wrist = twin(limb([mix(el[0], wr[0], .8), mix(el[1], wr[1], .8), mix(el[2], wr[2], .8)], wr, .027, .025));
  const skin = sleeve === 'long' ? (p) => min(wrist(p), neck(p)) : (p) => min(arms(p), neck(p));
  const trousers = flow([[egg(0, .945, .008, .137 * hips, .1, .1)], [twin(egg(.062, .92, .055, .078 * hips, .09, .07)), .05],
    [twin(limb([.082 * hips, .88, .004], [.097, .49, -.006], .083 * hips, .06)), .03], [twin(limb([.097, .49, -.004], [.102, .1, .014], .06, .058)), .025]], .03);
  const pants = (p) => max(trousers(p) - crease(p, 1.25), .045 - p[1], p[1] - .99);
  const dress = (p) => max(limb([0, 1, .006], [0, .52, .01], .125 * hips, .2, .8)(p) - .007 * sin(Math.atan2(p[2], p[0]) * 11) * smooth(.98, .6, p[1]), .53 - p[1], p[1] - 1.0);
  const legs = twin(flow([[limb([.082, .8, .004], [.094, .49, -.006], .07, .05)], [egg(.097, .37, .018, .048, .13, .052), .04], [limb([.097, .49, 0], [.102, .1, .014], .046, .034), .03]], .03));
  const shoe = twin((p) => {
    const q = [p[0] - .104 - .11 * -(p[2]) * .5, p[1], p[2]];
    const upper = flow([[egg(0, .06, .022, .043, .058, .062)], [egg(0, .042, -.075, .046, .036, .085), .04]], .04)(q);
    return min(max(upper, .014 - p[1]), block(0, .012, -.03, .0415, .012, .118, .011)([q[0] + .05 * (q[2] + .03) * (q[2] > .03 ? 1 : 0), q[1] - .35 * max(0, -.115 - q[2]), q[2]]));
  });
  const groups = [{ f: skin, part: SKIN }, { f: top, part: TOP }, { f: shoe, part: SHOE }, ...(skirt ? [{ f: dress, part: LEGS }, { f: legs, part: SKIN }] : [{ f: pants, part: LEGS }])];
  if (open) groups.push({ f: (p) => max(flow(torso, .05)(p) + .012, .93 - p[1], p[1] - 1.44), part: EXTRA });
  if (hood) groups.push({ f: (p) => blend(egg(0, 1.42, .1, .115, .055, .06)(p), limb([-.07, 1.45, .03], [.07, 1.45, .03], .036, .036)(p), .05) - .003 * wave(p, 50), part: TOP }, { f: (p) => max(block(0, 1.04, -.12 - belly, .1, .05, .03, .02)(p) - .002, -1), part: TOP });
  return groups;
}
/** A hand at rest: a palm, a thumb and four fingers that curl a little. */
const palm = (() => {
  const [x, y, z] = J.handR, dir = [.12, -1, -.1], at = (t, side, f = 0) => [x + dir[0] * t - f * .5, y + dir[1] * t, z + dir[2] * t + side];
  const parts = [[limb(at(-.05, 0), at(.0, 0), .025, .024)], [(p) => egg(at(.038, 0)[0], at(.038, 0)[1], at(.038, 0)[2], .0165, .047, .039)(p), .02]];
  [[-.029, .066, .0088], [-.0098, .074, .0092], [.0095, .069, .0088], [.0275, .053, .0078]].forEach(([s, l, r]) => {
    parts.push([limb(at(.066, s), at(.066 + l * .52, s * 1.03, .006), r, r * .95), .007], [limb(at(.066 + l * .52, s * 1.03, .006), at(.066 + l * .93, s * .98, .034), r * .95, r * .78), .005]);
  });
  parts.push([limb(at(.012, -.03, .004), at(.05, -.05, .012), .0125, .0105), .016], [limb(at(.05, -.05, .012), at(.078, -.054, .024), .0102, .0082), .005]);
  return flow(parts, .01);
})();

// ---- Heads ----
function head({ soft = 0, jaw = 1, nose = 1, hair, beard = 0, glasses = false, long = 1 }) {
  const y0 = 1.63, face = flow([
    [egg(0, 1.668, .014, .0765, .093, .096)], [egg(0, 1.608, -.026, .0585 * jaw, .076, .064), .045], [ball(0, 1.549, -.062, .021 * jaw), .034],
    [twin(limb([.05 * jaw, 1.585, .005], [.024, 1.552, -.05], .021, .016)), .035], [twin(ball(.042, 1.618, -.05, .025)), .04],
    [limb([-.03, 1.662, -.076], [.03, 1.662, -.076], .0135 - soft * .003, .0135 - soft * .003), .022],
    [limb([0, 1.46, .02], [0, 1.57, .018], .05 - soft * .006, .049 - soft * .006), .03],
  ], .03);
  const inner = (p) => {
    let d = face(p);
    d = carve(d, twin(egg(.0315, 1.641, -.101, .02, .0125, .017))(p), .014);
    d = blend(d, twin(ball(.0305, 1.6395, -.0735, .0148))(p), .004);
    d = blend(d, limb([0, 1.652, -.085], [0, 1.611, -.104 - .005 * nose], .0068, .0105 * nose)(p), .013);
    d = blend(d, twin(ball(.0108 * nose, 1.6075, -.0955, .0074 * nose))(p), .006);
    d = carve(d, twin(ball(.0056, 1.6005, -.1035, .0032))(p), .003);
    d = blend(d, limb([-.0155, 1.5785, -.0845], [.0155, 1.5785, -.0845], .0052 + soft * .0012, .0052 + soft * .0012)(p) + 9 * p[0] * p[0], .008);
    d = blend(d, limb([-.0125, 1.5685, -.0845], [.0125, 1.5685, -.0845], .0062 + soft * .0014, .0062 + soft * .0014)(p) + 9 * p[0] * p[0], .008);
    d = carve(d, limb([-.0215, 1.5738, -.0945], [.0215, 1.5738, -.0945], .0011, .0011)(p), .0035);
    const ear = carve(egg(.0785, 1.632, .014, .0095, .0305, .0195)([abs(p[0]) - .16 * (p[2] - .014), p[1], p[2]]), egg(.0885, 1.636, .009, .0075, .0195, .011)([abs(p[0]), p[1], p[2]]), .006);
    return blend(d, ear, .007);
  };
  const groups = [{ f: inner, part: SKIN }];
  const strands = (p, s = 1) => .0026 * s * sin(p[0] * 210 + 3 * sin(p[1] * 31) + p[2] * 60) + .0034 * s * wave(p, 58) + .004 * s * wave(p, 27, 1);
  /** Everything over the forehead and behind the ears. */
  const line = (p, brow = 1.705, side = 1.63, nape = 1.56) => { const f = smooth(.0, -.075, p[2]); const y = mix(mix(nape, side, smooth(.07, .0, p[2])), brow + .5 * abs(p[0]) * .16, f); return y - p[1]; };
  const cap = (g, l) => (p) => { let d = egg(0, 1.672, .017, .0785 + g, .0965 + g, .098 + g)(p) - strands(p); return carve(d, -line(p, ...l) * .8, .014); };
  const styles = {
    crop: () => [cap(.008, [1.713, 1.648, 1.575])],
    side: () => [(p) => blend(cap(.012, [1.708, 1.638, 1.545])(p), egg(.022, 1.755, -.055, .062, .026, .05)(p) - strands(p, 1.3), .025)],
    curtains: () => [(p) => blend(cap(.015, [1.722, 1.618, 1.53])(p), twin(limb([.012, 1.752, -.072], [.07, 1.66, -.066], .02, .013))(p) - strands(p, 1.2), .02)],
    long: () => [(p) => {
      const d = blend(cap(.013, [1.72, 1.615, 1.45])(p), twin(limb([.014, 1.75, -.07], [.081, 1.63, -.038], .018, .016))(p), .025);
      const fall = max(egg(0, 1.55, .04, .102, .2, .072)(p) - strands(p, 1.6), 1.375 + .012 * sin(p[0] * 60) - p[1], -(p[2] + .036 - .25 * max(0, 1.6 - p[1])));
      return blend(d, fall, .03);
    }],
    bob: () => [(p) => {
      const d = blend(cap(.016, [1.712, 1.6, 1.5])(p), egg(0, 1.722, -.07, .064, .024, .03)(p), .02);
      return blend(d, max(egg(0, 1.605, .022, .101, .11, .092)(p) - strands(p, 1.4), 1.525 - p[1], -(p[2] + .05)), .025);
    }],
    tail: () => [(p) => blend(cap(.009, [1.72, 1.645, 1.57])(p), flow([[ball(0, 1.7, .118, .026)], [limb([0, 1.69, .14], [0, 1.52, .155], .03, .014), .03]], .03)(p) - strands(p, 1.5), .012)],
    curls: () => [(p) => max(egg(0, 1.69, .02, .112, .118, .118)(p) - .0022 * sin(p[0] * 215 + 2 * sin(p[1] * 60)) * sin(p[1] * 205 + 1) * sin(p[2] * 210 + 2 * sin(p[0] * 50)) - .008 * wave(p, 34), line(p, 1.706, 1.605, 1.535))],
    mullet: () => [(p) => {
      const d = blend(cap(.014, [1.716, 1.64, 1.5])(p), egg(0, 1.762, -.045, .058, .024, .05)(p) - strands(p, 1.4), .025);
      return blend(d, max(egg(0, 1.52, .062, .072, .12, .04)(p) - strands(p, 1.6), 1.415 - p[1]), .03);
    }],
    bald: () => [],
  };
  const style = hair === 'hat' ? 'side' : hair;
  // Hair never grows out of a cheek.
  const bare = egg(0, 1.6, -.075, .068, .074, .056);
  for (const f0 of styles[style]()) { const f = (p) => carve(f0(p), bare(p), .008); groups.push({ f: hair === 'hat' ? (p) => max(f(p), p[1] - 1.69) : f, part: HAIR }); }
  if (hair === 'hat') groups.push({ f: (p) => min(max(egg(0, 1.692, .012, .0945, .088, .112)(p), 1.69 - .1 * p[2] - p[1]), max(egg(0, 1.692, -.105, .076, .02, .078)([p[0], p[1] + 2.2 * p[0] * p[0] + .12 * (p[2] + .1), p[2]]), 1.684 - 2.2 * p[0] * p[0] - p[1], p[2] + .07), ball(0, 1.781, .012, .008)(p)), part: EXTRA });
  if (beard) groups.push({ f: (p) => max(face(p) - .0045 * beard - .0016 * wave(p, 160), p[1] - 1.606 - .3 * abs(p[0]) * (p[2] > -.05 ? 1 : .2), 1.532 - p[1], p[2] - .012, .0095 - hypot(p[0] * .42, p[1] - 1.5735, 0), -(hypot(p[0] * .8, (p[1] - 1.6), (p[2] + .1)) - .0105)), part: HAIR });
  const m = [sculpt(groups, [-.135, hair === 'long' || hair === 'mullet' ? 1.36 : 1.475, -.19], [.135, 1.825, .2], .0045, .0005)];
  if (glasses) {
    // Too thin to grow, so bent from wire.
    const g = { pos: [], nor: [], part: [], tri: [] };
    const wire = (path, r, close) => { const b = g.pos.length / 3, S = 6; path.forEach((c, k) => { const q = path[(k + 1) % path.length], o = path[(k - 1 + path.length) % path.length], a = close || (k && k < path.length - 1) ? [q[0] - o[0], q[1] - o[1], q[2] - o[2]] : k ? [c[0] - o[0], c[1] - o[1], c[2] - o[2]] : [q[0] - c[0], q[1] - c[1], q[2] - c[2]], l = hypot(...a), t = a.map((x) => x / l), u0 = abs(t[1]) > .9 ? [1, 0, 0] : [0, 1, 0], u = [t[1] * u0[2] - t[2] * u0[1], t[2] * u0[0] - t[0] * u0[2], t[0] * u0[1] - t[1] * u0[0]], ul = hypot(...u), U = u.map((x) => x / ul), V = [t[1] * U[2] - t[2] * U[1], t[2] * U[0] - t[0] * U[2], t[0] * U[1] - t[1] * U[0]]; for (let s = 0; s < S; s++) { const A = s / S * 6.2832, n = [0, 1, 2].map((x) => U[x] * cos(A) + V[x] * sin(A)); g.pos.push(c[0] + n[0] * r, c[1] + n[1] * r, c[2] + n[2] * r); g.nor.push(...n); g.part.push(GLASS); } }); for (let k = 0; k < path.length - (close ? 0 : 1); k++) for (let s = 0; s < S; s++) { const a = b + k * S + s, c2 = b + k * S + (s + 1) % S, d = b + (k + 1) % path.length * S + s, e = b + (k + 1) % path.length * S + (s + 1) % S; g.tri.push(a, c2, d, c2, e, d); } };
    for (const s of [-1, 1]) { wire(Array.from({ length: 22 }, (_, k) => { const A = k / 22 * 6.2832, cx = cos(A), cy = sin(A); return [s * .0325 + Math.sign(cx) * abs(cx) ** .7 * .0235, 1.638 + Math.sign(cy) * abs(cy) ** .75 * .0185, -.104 + .1 * (abs(s * .0325 + cx * .0235) ** 2) * 4]; }), .0017, true); wire([[s * .0565, 1.643, -.098], [s * .076, 1.645, -.082], [s * .084, 1.645, -.02], [s * .085, 1.64, .022]], .0017); }
    wire([[-.0095, 1.641, -.1035], [0, 1.6445, -.1065], [.0095, 1.641, -.1035]], .0016);
    m.push(g);
  }
  return join(m);
}

// ---- Everybody ----
const BODIES = [
  { name: 'tee', of: {} },
  { name: 'hoodie', of: { sleeve: 'long', hood: true, loose: .012, wide: 1.04 } },
  { name: 'jacket', of: { sleeve: 'long', open: true, loose: .012, wide: 1.05 } },
  { name: 'big', of: { wide: 1.15, waist: 1.2, belly: .035, hips: 1.1, loose: .006 } },
  { name: 'blouse', of: { wide: .87, waist: .82, hips: 1.02, bust: .006 } },
  { name: 'skirt', of: { wide: .87, waist: .82, hips: 1, bust: .004, sleeve: 'long', skirt: true } },
];
const HEADS = [
  { hair: 'side', nose: 1.08 }, { hair: 'curtains', jaw: .98 }, { hair: 'crop', jaw: 1.06, nose: 1.15, beard: 1 }, { hair: 'hat', jaw: 1.03, nose: 1.1 }, { hair: 'curls', nose: 1.2, jaw: 1 }, { hair: 'mullet', jaw: 1.07, nose: 1.12, glasses: true },
  { hair: 'long', soft: 1, jaw: .92, nose: .92 }, { hair: 'bob', soft: 1, jaw: .94, nose: .95, glasses: true }, { hair: 'tail', soft: 1, jaw: .93, nose: .9 }, { hair: 'bald', jaw: 1.1, nose: 1.2, beard: 1.3 },
];
const hand = sculpt([{ f: palm, part: SKIN }], [.285, .72, -.09], [.4, .955, .06], .0045, .0007), hands = join([hand, flipped(hand)]);
const out = [], made_ = [];
for (const b of BODIES) made_.push(join([sculpt(person(b.of), [-.42, -.01, -.24], [.42, 1.56, .24], .0115, .0013), hands]));
for (const h of HEADS) made_.push(head(h));
const chunks = [], u32 = (...v) => chunks.push(Buffer.from(new Uint32Array(v).buffer));
u32(BODIES.length, HEADS.length);
for (const m of made_) {
  const n = m.pos.length / 3, isHead = made_.indexOf(m) >= BODIES.length;
  if (n > 65535) throw new Error('Too fine');
  const pos = new Int16Array(n * 4), nor = new Int8Array(n * 4), bones = new Uint8Array(n * 4);
  for (let k = 0; k < n; k++) {
    const p = [m.pos[k * 3], m.pos[k * 3 + 1], m.pos[k * 3 + 2]], [a, b, w0] = isHead ? (p[1] < 1.57 && m.part[k] !== HAIR ? weigh(p) : p[1] < 1.52 ? [bone('head'), bone('chest'), smooth(1.38, 1.52, p[1])] : [bone('head'), bone('neck'), 1]) : weigh(p);
    // A skirt swings with both legs, but only half as far.
    const w = made_.indexOf(m) === BODIES.findIndex((q) => q.of.skirt) && m.part[k] === LEGS && NAMES[a].startsWith('leg') ? w0 * .42 : w0;
    for (let c = 0; c < 3; c++) { pos[k * 4 + c] = Math.round(p[c] * 16000); nor[k * 4 + c] = Math.round(clamp(m.nor[k * 3 + c], -1, 1) * 127); }
    bones.set([a, b, Math.round(w * 255), m.part[k]], k * 4);
  }
  u32(n, m.tri.length); chunks.push(Buffer.from(pos.buffer), Buffer.from(nor.buffer), Buffer.from(bones.buffer), Buffer.from(new Uint16Array(m.tri).buffer));
  if (m.tri.length % 2) chunks.push(Buffer.alloc(2));
  out.push(n);
}
writeFileSync('web/static/people.bin', Buffer.concat(chunks));
console.log('people:', out.join(' '), 'points,', Math.round(Buffer.concat(chunks).length / 1024), 'KB');
