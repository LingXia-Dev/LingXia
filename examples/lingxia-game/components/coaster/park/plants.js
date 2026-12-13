// Plant models: palms with true leaflets, broadleaf trees and shrubs made of leaf cards, and flower clumps.
// All of them sample one small atlas, so a whole tree (bark and leaves) is a single instanced draw.
import * as THREE from 'three/webgpu';
import { canvasTexture } from '../core/textures.js';
import { Rng } from '../core/math.js';

// atlas tiles: leaf spray, bark, solid white, and a dense ragged cluster of small leaves for crowns seen far off
const TILE = { spray: [0, 0.5, 0.5, 0.5], bark: [0.5, 0.5, 0.5, 0.5], solid: [0.1, 0.1, 0.3, 0.3], cluster: [0.5, 0, 0.5, 0.5] };

let atlasCache = null;
export function plantAtlas() {
  if (atlasCache) return atlasCache;
  atlasCache = canvasTexture(1024, 1024, (g) => {
    g.clearRect(0, 0, 1024, 1024);
    const rng = new Rng(3);
    // top-left in canvas space is uv (0..0.5, 0.5..1): a spray of leaves round a twig
    g.save();
    g.translate(256, 256);
    for (let i = 0; i < 46; i++) {
      const a = rng.range(0, Math.PI * 2), r = rng.range(12, 190);
      const x = Math.cos(a) * r, y = Math.sin(a) * r;
      const len = rng.range(56, 92), wid = len * rng.range(0.42, 0.55);
      g.save();
      g.translate(x, y);
      g.rotate(a + rng.range(-0.8, 0.8));
      const l = rng.range(66, 100);
      g.fillStyle = `rgb(${l * 2.3 | 0},${Math.min(255, l * 2.7) | 0},${l * 1.5 | 0})`;
      g.beginPath();
      g.moveTo(-len / 2, 0);
      g.quadraticCurveTo(0, -wid, len / 2, 0);
      g.quadraticCurveTo(0, wid, -len / 2, 0);
      g.fill();
      g.strokeStyle = 'rgba(255,255,230,0.55)';
      g.lineWidth = 2.5;
      g.beginPath();
      g.moveTo(-len / 2, 0);
      g.lineTo(len / 2.4, 0);
      g.stroke();
      g.restore();
    }
    g.restore();
    // bark: horizontal ridges
    g.fillStyle = '#e8e0d4';
    g.fillRect(512, 0, 512, 512);
    for (let i = 0; i < 420; i++) {
      const v = rng.range(130, 255) | 0;
      g.fillStyle = `rgba(${v},${v * 0.93 | 0},${v * 0.82 | 0},0.75)`;
      g.fillRect(512 + rng.range(0, 500), rng.range(0, 505), rng.range(20, 110), rng.range(3, 9));
    }
    g.fillStyle = '#ffffff';
    g.fillRect(0, 512, 512, 512);
    // the cluster: hundreds of small leaves in lumps, brighter toward the top, with sky showing through at the rim
    g.save();
    g.translate(768, 768);
    const lumps = [[0, 0, 150]];
    for (let i = 0; i < 11; i++) {
      const a = (i / 11) * Math.PI * 2 + rng.range(-0.25, 0.25), r = rng.range(110, 168);
      lumps.push([Math.cos(a) * r, Math.sin(a) * r, rng.range(46, 80)]);
    }
    for (const [cx, cy, radius] of lumps) {
      const leaves = Math.round((radius * radius) / 62);
      for (let i = 0; i < leaves; i++) {
        const a = rng.range(0, Math.PI * 2), r = Math.sqrt(rng.next()) * radius;
        const x = cx + Math.cos(a) * r, y = cy + Math.sin(a) * r;
        if (Math.hypot(x, y) > 238) continue;
        const len = rng.range(19, 32);
        // each lump is lit from above and shaded underneath
        const lit = 0.5 - (y - cy) / (radius * 2.2);
        const l = 38 + lit * 62 + rng.range(-14, 14);
        g.save();
        g.translate(x, y);
        g.rotate(rng.range(0, Math.PI * 2));
        g.fillStyle = `rgb(${Math.min(255, l * 2.3) | 0},${Math.min(255, l * 2.75) | 0},${Math.min(255, l * 1.5) | 0})`;
        g.beginPath();
        g.ellipse(0, 0, len / 2, len / 3.4, 0, 0, Math.PI * 2);
        g.fill();
        g.restore();
      }
    }
    g.restore();
  });
  atlasCache.anisotropy = 4;
  return atlasCache;
}

class Builder {
  constructor() { this.pos = []; this.nor = []; this.col = []; this.uv = []; this.sway = []; this.idx = []; }
  vertex(p, n, c, u, v, sway = 0) {
    this.pos.push(p.x, p.y, p.z);
    this.nor.push(n.x, n.y, n.z);
    this.col.push(c.r, c.g, c.b);
    this.uv.push(u, v);
    this.sway.push(sway);
    return this.pos.length / 3 - 1;
  }
  tri(a, b, c) { this.idx.push(a, b, c); }
  /** Adds a three.js geometry tinted with one colour, mapped to a solid or bark tile. */
  add(geometry, colour, tile = TILE.solid, sway = 0) {
    const g = geometry;
    const p = g.attributes.position, n = g.attributes.normal, uv = g.attributes.uv;
    const base = this.pos.length / 3;
    const P = new THREE.Vector3(), N = new THREE.Vector3(), c = new THREE.Color();
    for (let i = 0; i < p.count; i++) {
      P.fromBufferAttribute(p, i);
      N.fromBufferAttribute(n, i);
      c.set(colour);
      const u = uv ? ((uv.getX(i) % 1) + 1) % 1 : 0.5, v = uv ? ((uv.getY(i) % 1) + 1) % 1 : 0.5;
      this.vertex(P, N, c, tile[0] + u * tile[2], tile[1] + v * tile[3], sway);
    }
    if (g.index) for (let i = 0; i < g.index.count; i++) this.idx.push(base + g.index.getX(i));
    else for (let i = 0; i < p.count; i++) this.idx.push(base + i);
  }
  build() {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(this.nor, 3));
    g.setAttribute('color', new THREE.Float32BufferAttribute(this.col, 3));
    g.setAttribute('uv', new THREE.Float32BufferAttribute(this.uv, 2));
    g.setAttribute('sway', new THREE.Float32BufferAttribute(this.sway, 1));
    g.setIndex(this.idx);
    g.computeBoundingSphere();
    return g;
  }
}
export { Builder, TILE };

/** A tube along a curve with radius(t), mapped on the bark tile. */
function trunk(b, curve, radius, colour, rows, sides) {
  const frames = curve.computeFrenetFrames(rows, false);
  const base = b.pos.length / 3;
  const c = new THREE.Color(colour);
  const n = new THREE.Vector3(), p = new THREE.Vector3(), shade = new THREE.Color();
  for (let i = 0; i <= rows; i++) {
    const t = i / rows;
    const centre = curve.getPointAt(t);
    const r = radius(t);
    for (let s = 0; s <= sides; s++) {
      const a = (s / sides) * Math.PI * 2;
      n.set(0, 0, 0).addScaledVector(frames.normals[i], Math.cos(a)).addScaledVector(frames.binormals[i], Math.sin(a));
      p.copy(centre).addScaledVector(n, r);
      shade.copy(c).multiplyScalar(0.85 + 0.15 * t);
      b.vertex(p, n, shade, TILE.bark[0] + (s / sides) * 0.49 + 0.005, TILE.bark[1] + ((t * rows * 0.13) % 1) * 0.49 + 0.005, t * t * 0.25);
    }
  }
  for (let i = 0; i < rows; i++) {
    for (let s = 0; s < sides; s++) {
      const a = base + i * (sides + 1) + s, q = a + sides + 1;
      b.tri(a, a + 1, q);
      b.tri(q, a + 1, q + 1);
    }
  }
}

export function palmGeometry(seed, detail = 1) {
  const rng = new Rng(seed);
  const b = new Builder();
  const height = rng.range(6.2, 8.4);
  const lean = rng.range(0.5, 1.5), dir = rng.range(0, Math.PI * 2);
  const lx = Math.cos(dir) * lean, lz = Math.sin(dir) * lean;
  const curve = new THREE.CatmullRomCurve3([
    new THREE.Vector3(0, 0, 0), new THREE.Vector3(lx * 0.18, height * 0.34, lz * 0.18),
    new THREE.Vector3(lx * 0.55, height * 0.68, lz * 0.55), new THREE.Vector3(lx, height, lz),
  ]);
  trunk(b, curve, (t) => 0.23 - t * 0.1 + (t < 0.06 ? (0.06 - t) * 2 : 0) + ((t * 26) % 1 < 0.35 ? 0.018 : 0), 0xa5896a, 40, 9);
  const top = curve.getPointAt(1);
  // crownshaft and coconuts
  const shaft = new THREE.SphereGeometry(0.2, 10, 8).scale(1, 1.7, 1).translate(top.x, top.y + 0.1, top.z);
  b.add(shaft, 0x7fae3c);
  for (let i = 0; i < 5; i++) {
    const a = (i / 5) * Math.PI * 2;
    b.add(new THREE.SphereGeometry(0.12, 8, 6).translate(top.x + Math.cos(a) * 0.22, top.y - 0.14, top.z + Math.sin(a) * 0.22), i % 2 ? 0x8a6a2c : 0x6f8a2a);
  }
  const fronds = 15;
  const up = new THREE.Vector3(0, 1, 0);
  for (let f = 0; f < fronds; f++) {
    const a = (f / fronds) * Math.PI * 2 + rng.range(-0.18, 0.18);
    const young = f % 3 === 0;
    const length = rng.range(2.7, 3.6) * (young ? 0.8 : 1);
    const rise = young ? rng.range(1.4, 2.0) : rng.range(0.5, 1.3), droop = young ? rng.range(0.5, 1) : rng.range(1.7, 2.7);
    const out = new THREE.Vector3(Math.cos(a), 0, Math.sin(a));
    const side = new THREE.Vector3().crossVectors(up, out);
    const at = (t, v) => v.copy(top).addScaledVector(out, length * t * (1 - 0.12 * t)).addScaledVector(up, 0.28 + rise * t - droop * t * t);
    const leaves = Math.round(26 * detail);
    const p = new THREE.Vector3(), p2 = new THREE.Vector3(), tan = new THREE.Vector3(), nrm = new THREE.Vector3();
    const base = new THREE.Color().setHSL(0.222 + rng.range(-0.025, 0.02), 0.5, young ? 0.23 : 0.15);
    const tip = base.clone().offsetHSL(-0.032, 0.02, 0.085);
    // midrib
    let prevL = -1, prevR = -1;
    for (let i = 0; i <= 10; i++) {
      const t = i / 10;
      at(t, p);
      const w = 0.045 * (1 - t * 0.8);
      const l = b.vertex(p2.copy(p).addScaledVector(side, w), up, tip, 0.2, 0.2, 0.6 + t);
      const r = b.vertex(p2.copy(p).addScaledVector(side, -w), up, tip, 0.2, 0.2, 0.6 + t);
      if (prevL >= 0) { b.tri(prevL, prevR, l); b.tri(l, prevR, r); }
      prevL = l;
      prevR = r;
    }
    for (let i = 1; i < leaves; i++) {
      const t = i / leaves;
      at(t, p);
      at(t + 0.02, tan).sub(p).normalize();
      const len = (0.34 + 0.72 * Math.sin(Math.PI * Math.min(1, t * 0.9 + 0.06))) * (young ? 0.8 : 1);
      for (const s of [-1, 1]) {
        const end = p.clone().addScaledVector(side, s * len * 0.82).addScaledVector(tan, len * 0.55).addScaledVector(up, -len * (0.18 + t * 0.35) + rng.range(-0.06, 0.06));
        nrm.crossVectors(tan, end.clone().sub(p)).multiplyScalar(s).normalize();
        if (nrm.y < 0) nrm.negate();
        const wide = tan.clone().multiplyScalar(0.075 * (1.2 - t * 0.5));
        const c = base.clone().lerp(tip, t * 0.5 + rng.range(0, 0.25));
        const sway = 0.7 + t;
        const i0 = b.vertex(p.clone().sub(wide), nrm, c, 0.2, 0.2, sway);
        const i1 = b.vertex(p.clone().add(wide), nrm, c, 0.2, 0.2, sway);
        const i2 = b.vertex(end, nrm, c.clone().lerp(tip, 0.6), 0.2, 0.2, sway + 0.5);
        b.tri(i0, i1, i2);
      }
    }
  }
  return { geometry: b.build(), height: height + 1.6, radius: 3.0 };
}

/** One clump of leaf cards around a centre. */
function clump(b, rng, centre, radius, cards, size, colour, lift = 0) {
  const d = new THREE.Vector3(), t = new THREE.Vector3(), s = new THREE.Vector3(), p = new THREE.Vector3(), n = new THREE.Vector3();
  const up = new THREE.Vector3(0, 1, 0);
  const c = new THREE.Color();
  for (let i = 0; i < cards; i++) {
    const u = rng.next() * 2 - 1, a = rng.next() * Math.PI * 2;
    const q = Math.sqrt(1 - u * u);
    d.set(q * Math.cos(a), u, q * Math.sin(a));
    const r = radius * (0.62 + 0.42 * rng.next());
    p.copy(centre).addScaledVector(d, r);
    n.copy(d).addScaledVector(up, 0.45).normalize();
    t.set(rng.range(-1, 1), rng.range(-1, 1), rng.range(-1, 1)).addScaledVector(d, 0).normalize();
    t.addScaledVector(d, -t.dot(d)).normalize();
    s.crossVectors(d, t);
    const shade = 0.55 + 0.5 * THREE.MathUtils.smoothstep(d.y, -0.9, 0.9);
    c.copy(colour).multiplyScalar(shade * rng.range(0.86, 1.14));
    const half = size * rng.range(0.8, 1.25) * 0.5;
    const corner = (x, y) => b.vertex(p.clone().addScaledVector(t, x * half).addScaledVector(s, y * half), n, c, TILE.spray[0] + (x * 0.5 + 0.5) * 0.5, TILE.spray[1] + (y * 0.5 + 0.5) * 0.5, lift + 0.4);
    const v0 = corner(-1, -1), v1 = corner(1, -1), v2 = corner(1, 1), v3 = corner(-1, 1);
    b.tri(v0, v1, v2);
    b.tri(v0, v2, v3);
  }
}

export function broadGeometry(seed, detail = 1, hue = 0.26) {
  const rng = new Rng(seed);
  const b = new Builder();
  const h = rng.range(2.2, 2.9);
  const curve = new THREE.CatmullRomCurve3([new THREE.Vector3(0, 0, 0), new THREE.Vector3(rng.range(-0.15, 0.15), h * 0.6, rng.range(-0.15, 0.15)), new THREE.Vector3(0, h + 0.8, 0)]);
  trunk(b, curve, (t) => 0.24 - t * 0.14, 0x7c6046, 8, 8);
  const colour = new THREE.Color().setHSL(hue + 0.05, 0.42, 0.27);
  const clumps = [[0, h + 2.1, 0, 1.75]];
  const around = 5;
  for (let i = 0; i < around; i++) {
    const a = (i / around) * Math.PI * 2 + rng.range(-0.3, 0.3);
    const r = rng.range(1.05, 1.55);
    clumps.push([Math.cos(a) * r, h + rng.range(0.9, 1.9), Math.sin(a) * r, rng.range(0.9, 1.3)]);
    const branch = new THREE.CatmullRomCurve3([new THREE.Vector3(0, h * 0.75, 0), new THREE.Vector3(Math.cos(a) * r * 0.5, h + 0.5, Math.sin(a) * r * 0.5), new THREE.Vector3(Math.cos(a) * r, h + 1.2, Math.sin(a) * r)]);
    trunk(b, branch, (t) => 0.1 - t * 0.065, 0x7c6046, 4, 5);
  }
  clumps.push([rng.range(-0.5, 0.5), h + 3.2, rng.range(-0.5, 0.5), 1.15]);
  for (const [x, y, z, r] of clumps) clump(b, rng, new THREE.Vector3(x, y, z), r, Math.round(r * r * 52 * detail), 0.9 / Math.sqrt(Math.max(0.45, detail)), colour);
  return { geometry: b.build(), height: h + 4.4, radius: 2.7 };
}

export function bushGeometry(seed, detail = 1, hue = 0.27) {
  const rng = new Rng(seed);
  const b = new Builder();
  const colour = new THREE.Color().setHSL(hue + 0.025, 0.45, 0.26);
  for (let i = 0; i < 4; i++) {
    clump(b, rng, new THREE.Vector3(rng.range(-0.45, 0.45), rng.range(0.3, 0.55), rng.range(-0.45, 0.45)), rng.range(0.45, 0.65), Math.round(34 * detail), 0.45, colour, -0.3);
  }
  return { geometry: b.build(), height: 1.2, radius: 1.0 };
}

/** A flat card carrying one tile of the atlas, lit by an authored normal so a crown shades as one soft volume. */
function card(b, rng, centre, facing, normal, size, colour, tile, sway) {
  const t = new THREE.Vector3(rng.range(-1, 1), rng.range(-1, 1), rng.range(-1, 1));
  t.addScaledVector(facing, -t.dot(facing)).normalize();
  const s = new THREE.Vector3().crossVectors(facing, t);
  const half = size / 2;
  const corner = (x, y) => b.vertex(
    centre.clone().addScaledVector(t, x * half).addScaledVector(s, y * half), normal, colour,
    tile[0] + (x * 0.49 + 0.5) * tile[2], tile[1] + (y * 0.49 + 0.5) * tile[3], sway,
  );
  const v0 = corner(-1, -1), v1 = corner(1, -1), v2 = corner(1, 1), v3 = corner(-1, 1);
  b.tri(v0, v1, v2);
  b.tri(v0, v2, v3);
}

/** A far-off tree: a dark lumpy core inside a shell of leaf clusters, so the crown has holes and a ragged edge. */
export function farTreeGeometry(seed, pine = false) {
  const rng = new Rng(seed);
  const b = new Builder();
  b.add(new THREE.CylinderGeometry(0.2, 0.3, 3, 5, 1, true).translate(0, 1.5, 0), 0x5b4632);
  const base = new THREE.Color().setHSL(pine ? 0.37 : 0.29, pine ? 0.34 : 0.4, pine ? 0.2 : 0.31);
  const d = new THREE.Vector3(), p = new THREE.Vector3(), n = new THREE.Vector3(), f = new THREE.Vector3(), c = new THREE.Color();
  const up = new THREE.Vector3(0, 1, 0);
  if (pine) {
    b.add(new THREE.ConeGeometry(1.15, 5.6, 7, 1, true).translate(0, 4.6, 0), base.clone().multiplyScalar(0.55));
    for (let tier = 0; tier < 6; tier++) {
      const k = tier / 5, radius = 2.15 - k * 1.7, y = 2.6 + k * 4.7;
      const around = Math.max(3, Math.round(7 - k * 4));
      for (let i = 0; i < around; i++) {
        const a = (i / around) * Math.PI * 2 + tier * 0.9 + rng.range(-0.3, 0.3);
        d.set(Math.cos(a), 0, Math.sin(a));
        p.copy(d).multiplyScalar(radius * 0.55).setY(y);
        f.copy(up).addScaledVector(d, 0.55).normalize();
        n.copy(d).addScaledVector(up, 0.75).normalize();
        c.copy(base).multiplyScalar((0.75 + k * 0.45) * rng.range(0.88, 1.12));
        card(b, rng, p, f, n, radius * 1.35, c, TILE.cluster, 0.2);
      }
    }
    return { geometry: b.build(), height: 8, radius: 2.4 };
  }
  const core = new THREE.IcosahedronGeometry(1.6, 1);
  const at = core.attributes.position;
  for (let i = 0; i < at.count; i++) {
    const k = 1 + Math.sin(at.getX(i) * 4.1 + seed) * Math.sin(at.getY(i) * 3.7) * Math.sin(at.getZ(i) * 4.9) * 0.34;
    at.setXYZ(i, at.getX(i) * k, at.getY(i) * k * 0.85, at.getZ(i) * k);
  }
  core.computeVertexNormals();
  b.add(core.translate(0, 4.4, 0), base.clone().multiplyScalar(0.58));
  // a few big limbs of foliage, each its own cluster of cards: the crown is lumpy, not a ball
  const limbs = [[0, 5.5, 0, 1.5]];
  for (let i = 0; i < 4; i++) {
    const a = (i / 4) * Math.PI * 2 + rng.range(-0.5, 0.5), r = rng.range(1.1, 1.75);
    limbs.push([Math.cos(a) * r, rng.range(3.4, 4.9), Math.sin(a) * r, rng.range(1.05, 1.35)]);
  }
  for (const [x, y, z, r] of limbs) {
    const count = Math.round(r * 4.4);
    for (let i = 0; i < count; i++) {
      const u = rng.range(-0.45, 1), a = rng.next() * Math.PI * 2, q = Math.sqrt(1 - u * u);
      d.set(q * Math.cos(a), u, q * Math.sin(a));
      p.set(x, y, z).addScaledVector(d, r * rng.range(0.55, 0.85));
      f.set(rng.range(-1, 1), rng.range(-0.3, 1), rng.range(-1, 1)).multiplyScalar(0.7).add(d).normalize();
      n.copy(d).addScaledVector(up, 0.4).normalize();
      c.copy(base).multiplyScalar((0.62 + 0.62 * THREE.MathUtils.smoothstep(d.y, -0.5, 0.95)) * rng.range(0.86, 1.14));
      card(b, rng, p, f, n, r * rng.range(1.35, 1.75), c, TILE.cluster, 0.25);
    }
  }
  return { geometry: b.build(), height: 7.5, radius: 2.8 };
}

/** A clump of blooms on short stems; the head colour is white here and comes from the instance. */
export function flowerGeometry(seed, head = 0xffffff, tall = false) {
  const rng = new Rng(seed);
  const b = new Builder();
  const green = new THREE.Color(0x3f8f2a), petal = new THREE.Color(head), eye = new THREE.Color(1.0, 0.82, 0.12);
  const up = new THREE.Vector3(0, 1, 0), p = new THREE.Vector3();
  for (let i = 0; i < 7; i++) {
    const x = rng.range(-0.22, 0.22), z = rng.range(-0.22, 0.22);
    const h = rng.range(0.16, 0.3) * (tall ? 1.8 : 1);
    // leaf
    const a = rng.range(0, 6.3);
    const v0 = b.vertex(p.set(x, 0.02, z), up, green, 0.2, 0.2, 0);
    const v1 = b.vertex(p.set(x + Math.cos(a) * 0.16, h * 0.55, z + Math.sin(a) * 0.16), up, green, 0.2, 0.2, 0);
    const v2 = b.vertex(p.set(x + Math.cos(a + 0.9) * 0.09, h * 0.3, z + Math.sin(a + 0.9) * 0.09), up, green, 0.2, 0.2, 0);
    b.tri(v0, v1, v2);
    const tilt = new THREE.Vector3(rng.range(-0.35, 0.35), 1, rng.range(-0.35, 0.35)).normalize();
    const c0 = b.vertex(p.set(x, h + 0.012, z), tilt, eye, 0.2, 0.2, 0.2);
    const ring = [];
    for (let k = 0; k < 10; k++) {
      const q = (k / 10) * Math.PI * 2;
      const r = k % 2 ? 0.038 : 0.072;
      ring.push(b.vertex(p.set(x + Math.cos(q) * r, h - (Math.cos(q) * tilt.x + Math.sin(q) * tilt.z) * r, z + Math.sin(q) * r), tilt, petal, 0.2, 0.2, 0.2));
    }
    for (let k = 0; k < 10; k++) b.tri(c0, ring[(k + 1) % 10], ring[k]);
  }
  return b.build();
}
