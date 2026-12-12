// The midway's furniture: food stands with striped scalloped awnings and painted signs, cafe tables under
// umbrellas, benches, globe lamps, bins and balloon sellers.
import * as THREE from 'three/webgpu';
import { Parts, paintFaces, strut } from '../core/kit.js';
import { STALLS, TERRACES, PATHS, lakeSDF } from './map.js';
import { canvasTexture } from '../core/textures.js';
import { Rng, PI, TAU, distToSegment } from '../core/math.js';
import { moving } from '../core/gpu.js';

const WHITE = 0xf7f4ec, WOOD = 0xb98752, STEEL = 0x9aa2ad, DARK = 0x2f3540, GOLD = 0xf2b632;

const KINDS = {
  icecream: ['ICE CREAM', 0xff5fa2, '#ff4f96'], popcorn: ['POPCORN', 0xe5383b, '#d92b30'], lemonade: ['LEMONADE', 0xffc400, '#e8a400'],
  hotdogs: ['HOT DOGS', 0xe5383b, '#c9262c'], churros: ['CHURROS', 0xff7a1a, '#f06a0c'], candy: ['COTTON CANDY', 0x9a63e8, '#8a4fe0'],
  drinks: ['COLD DRINKS', 0x1f7ae0, '#1466c8'], waffles: ['WAFFLES', 0x2bb673, '#1d9a5c'], souvenirs: ['SOUVENIRS', 0x14b8c4, '#0b97a2'],
};

function signAtlas() {
  const names = Object.keys(KINDS);
  const tex = canvasTexture(1024, 1024, (g) => {
    names.forEach((name, i) => {
      const [text, , css] = KINDS[name];
      const x = (i % 2) * 512, y = Math.floor(i / 2) * 128;
      g.fillStyle = '#fff6dd';
      g.fillRect(x, y, 512, 128);
      g.strokeStyle = css;
      g.lineWidth = 12;
      g.strokeRect(x + 10, y + 10, 492, 108);
      g.fillStyle = '#ffc93c';
      for (let k = 0; k < 17; k++) { g.beginPath(); g.arc(x + 30 + k * 28.3, y + 21, 5, 0, TAU); g.arc(x + 30 + k * 28.3, y + 107, 5, 0, TAU); g.fill(); }
      g.fillStyle = css;
      g.font = '900 62px "Trebuchet MS", "Segoe UI", sans-serif';
      g.textAlign = 'center';
      g.textBaseline = 'middle';
      g.fillText(text, x + 256, y + 68, 450);
    });
  });
  const uvFor = (name) => {
    const i = names.indexOf(name);
    return [(i % 2) * 0.5, 1 - (Math.floor(i / 2) + 1) * 0.125, 0.5, 0.125];
  };
  return { tex, uvFor };
}

/** Awning: striped panel sloping out over the counter with a scalloped hem. */
function awning(parts, width, colour, at, place) {
  const n = 10, w = width / n;
  for (let i = 0; i < n; i++) {
    const c = i % 2 ? WHITE : colour;
    const x = -width / 2 + (i + 0.5) * w;
    parts.push(new THREE.BoxGeometry(w, 0.06, 1.5), c, { rough: 0.8, matrix: place.clone().multiply(at(x, 2.78, 1.62, 0.34)) });
    parts.push(new THREE.CircleGeometry(w / 2, 10, PI, PI), c, { rough: 0.8, matrix: place.clone().multiply(at(x, 2.52, 2.325, 0)) });
    parts.push(new THREE.BoxGeometry(w, 0.14, 0.04), c, { rough: 0.8, matrix: place.clone().multiply(at(x, 2.58, 2.325, 0)) });
  }
}

function stand(parts, signs, atlas, spec, rng) {
  const [, colour] = KINDS[spec.kind];
  const place = new THREE.Matrix4().makeRotationY(spec.face).setPosition(spec.x, 0, spec.z);
  const at = (x, y, z, rx = 0) => new THREE.Matrix4().makeRotationX(rx).setPosition(x, y, z);
  const add = (geo, c, x, y, z, opts = {}) => parts.push(geo, c, { rough: 0.6, ...opts, matrix: place.clone().multiply(at(x, y, z, opts.rx ?? 0)) });

  // booth with panelled front, counter, back wall and roof
  for (let i = 0; i < 8; i++) add(new THREE.BoxGeometry(0.45, 1.05, 0.16), i % 2 ? WHITE : colour, -1.575 + i * 0.45, 0.53, 0.98);
  add(new THREE.BoxGeometry(3.9, 0.1, 0.55), WOOD, 0, 1.1, 1.08);
  add(new THREE.BoxGeometry(0.12, 1.05, 2.0), WHITE, -1.8, 0.53, 0);
  add(new THREE.BoxGeometry(0.12, 1.05, 2.0), WHITE, 1.8, 0.53, 0);
  add(new THREE.BoxGeometry(3.7, 2.7, 0.14), colour, 0, 1.35, -1.0);
  add(new THREE.BoxGeometry(3.4, 1.1, 0.05), 0xfff1cf, 0, 1.85, -0.91);
  for (const x of [-1.78, 1.78]) for (const z of [-1.0, 0.98]) add(new THREE.CylinderGeometry(0.06, 0.06, 2.9, 8), WHITE, x, 1.45, z);
  add(new THREE.BoxGeometry(4.1, 0.18, 2.5), WHITE, 0, 2.95, 0);
  add(new THREE.ConeGeometry(2.5, 1.0, 4, 1).rotateY(PI / 4).scale(1.18, 1, 0.74), colour, 0, 3.54, 0);
  add(new THREE.SphereGeometry(0.16, 10, 8), GOLD, 0, 4.12, 0, { metal: 0.8, rough: 0.25 });
  awning(parts, 4.0, colour, at, place);
  // shelves and wares
  for (let i = 0; i < 9; i++) add(new THREE.CylinderGeometry(0.09, 0.07, 0.3, 10), [0xe5383b, 0x1f7ae0, 0xffc400, 0x2bb673][i % 4], -1.4 + i * 0.35, 1.62, -0.82, { rough: 0.25 });
  for (let i = 0; i < 6; i++) {
    const x = -1.35 + i * 0.54;
    if (spec.kind === 'icecream' || spec.kind === 'candy') {
      add(new THREE.ConeGeometry(0.07, 0.24, 10).rotateX(PI), 0xd9a45a, x, 1.28, 1.08);
      add(new THREE.SphereGeometry(spec.kind === 'candy' ? 0.17 : 0.09, 12, 9), [0xff9ec4, 0xfff1b0, 0xa9e5ff][i % 3], x, spec.kind === 'candy' ? 1.52 : 1.44, 1.08, { rough: 0.9 });
    } else {
      add(new THREE.CylinderGeometry(0.1, 0.075, 0.26, 10), i % 2 ? WHITE : colour, x, 1.28, 1.08);
      add(new THREE.SphereGeometry(0.095, 10, 6), spec.kind === 'popcorn' ? 0xffe9a0 : 0xffc400, x, 1.42, 1.08, { rough: 0.8 });
    }
  }
  // the vendor
  const skin = rng.pick([0xe8b48c, 0xc88a62, 0xa86a45]);
  add(new THREE.CapsuleGeometry(0.22, 0.5, 4, 10), WHITE, 0.25, 1.32, 0.35);
  add(new THREE.SphereGeometry(0.15, 14, 10), skin, 0.25, 1.9, 0.35);
  add(new THREE.CylinderGeometry(0.16, 0.16, 0.1, 14), colour, 0.25, 2.04, 0.35);
  // sign board above the awning, mapped into the sign atlas
  const board = new THREE.PlaneGeometry(2.9, 0.72);
  const [u, v, du, dv] = atlas.uvFor(spec.kind);
  const uv = board.attributes.uv;
  for (let i = 0; i < uv.count; i++) uv.setXY(i, u + uv.getX(i) * du, v + uv.getY(i) * dv);
  board.applyMatrix4(place.clone().multiply(at(0, 3.5, 1.28)));
  signs.push(board);
  add(new THREE.BoxGeometry(3.04, 0.86, 0.08), colour, 0, 3.5, 1.22);
}

function umbrella(parts, x, z, colour, rng, seats) {
  const lean = rng.range(-0.04, 0.04);
  parts.push(new THREE.CylinderGeometry(0.035, 0.035, 2.4, 8), STEEL, { metal: 0.8, rough: 0.3, at: [x, 1.2, z] });
  const canopy = new THREE.ConeGeometry(1.55, 0.55, 16, 1, true);
  parts.list.push(paintFaces(canopy, (c) => (Math.floor((Math.atan2(c.z, c.x) / TAU + 1) * 8) % 2 ? WHITE : colour), { rough: 0.75, rotate: [lean, 0, lean], at: [x, 2.42, z] }));
  parts.push(new THREE.SphereGeometry(0.07, 8, 6), colour, { at: [x, 2.72, z] });
  // table and chairs, some of them taken
  parts.push(new THREE.CylinderGeometry(0.62, 0.62, 0.06, 20), WHITE, { rough: 0.35, at: [x, 0.76, z] });
  parts.push(new THREE.CylinderGeometry(0.04, 0.3, 0.74, 8), STEEL, { metal: 0.7, rough: 0.4, at: [x, 0.38, z] });
  const turn = rng.range(0, TAU);
  for (let k = 0; k < 3; k++) {
    const a = turn + (k / 3) * TAU;
    const cx = x + Math.cos(a) * 1.0, cz = z + Math.sin(a) * 1.0;
    parts.push(new THREE.BoxGeometry(0.45, 0.06, 0.45), colour, { rotate: [0, -a], at: [cx, 0.46, cz] });
    parts.push(new THREE.BoxGeometry(0.06, 0.5, 0.45), colour, { rotate: [0, -a], at: [cx + Math.cos(a) * 0.21, 0.72, cz + Math.sin(a) * 0.21] });
    for (const [lx, lz] of [[-0.18, -0.18], [0.18, -0.18], [-0.18, 0.18], [0.18, 0.18]]) {
      parts.push(new THREE.CylinderGeometry(0.018, 0.018, 0.45, 5), STEEL, { metal: 0.7, rough: 0.35, at: [cx + lx, 0.225, cz + lz] });
    }
    if (rng.chance(0.55)) seats.push({ x: cx - Math.cos(a) * 0.06, z: cz - Math.sin(a) * 0.06, heading: Math.atan2(Math.cos(a), Math.sin(a)) });
  }
}

export function createStalls({ scene, map, updates, clearOfTrack, seats }) {
  const rng = new Rng(71);
  const atlas = signAtlas();
  const signs = [];
  // split by area so the camera can cull
  const cells = new Map();
  const partsAt = (x, z) => {
    const key = `${Math.floor(x / 90)},${Math.floor(z / 90)}`;
    if (!cells.has(key)) cells.set(key, new Parts());
    return cells.get(key);
  };

  for (const spec of STALLS) stand(partsAt(spec.x, spec.z), signs, atlas, spec, rng);

  const colours = [0xe5383b, 0x1f7ae0, 0xffc400, 0x2bb673, 0xff7a1a, 0xff5fa2, 0x14b8c4];
  for (const [tx, tz, radius, count] of TERRACES) {
    const colour = rng.pick(colours);
    for (let i = 0; i < count; i++) {
      const a = (i / count) * TAU + 0.7;
      const x = tx + Math.cos(a) * radius * 0.65, z = tz + Math.sin(a) * radius * 0.65;
      umbrella(partsAt(x, z), x, z, count > 3 && i % 2 ? rng.pick(colours) : colour, rng, seats);
    }
  }

  // benches, lamps and bins along the walks
  let lampSide = 1;
  const clearOfPaths = (x, z) => PATHS.every(([w, ...pts]) => pts.every((p, i) => !i || distToSegment(x, z, pts[i - 1][0], pts[i - 1][1], p[0], p[1]) > w / 2 - 0.2));
  for (const [width, ...pts] of PATHS) {
    let carry = 6;
    for (let i = 1; i < pts.length; i++) {
      const [ax, az] = pts[i - 1], [bx, bz] = pts[i];
      const len = Math.hypot(bx - ax, bz - az);
      const dx = (bx - ax) / len, dz = (bz - az) / len;
      for (; carry < len; carry += 11) {
        lampSide = -lampSide;
        const off = (width / 2 + 0.5) * lampSide;
        const x = ax + dx * carry - dz * off, z = az + dz * carry + dx * off;
        if (!clearOfPaths(x, z) || lakeSDF(x, z) < 1.5 || !clearOfTrack(x, z, 0.4, 4, 1.4) || map.occupied(x, z, 0.4)) continue;
        const parts = partsAt(x, z);
        parts.push(new THREE.CylinderGeometry(0.06, 0.09, 3.3, 8), 0x245a4a, { rough: 0.45, metal: 0.4, at: [x, 1.65, z] });
        parts.push(new THREE.SphereGeometry(0.24, 12, 8), 0xfff4d2, { glow: -1.4, rough: 0.25, at: [x, 3.48, z] });
        parts.push(new THREE.ConeGeometry(0.24, 0.18, 12), 0x245a4a, { rough: 0.45, at: [x, 3.74, z] });
        // a bench just along from it
        const yaw = Math.atan2(-dz * -lampSide, dx * -lampSide);
        const bxp = x + dx * 2.4, bzp = z + dz * 2.4;
        if (rng.chance(0.65) && clearOfPaths(bxp, bzp) && lakeSDF(bxp, bzp) > 1.5 && clearOfTrack(bxp, bzp, 1, 1.4, 1.3)) {
          const m = new THREE.Matrix4().makeRotationY(Math.atan2(dx, dz) + (lampSide > 0 ? PI / 2 : -PI / 2)).setPosition(bxp, 0, bzp);
          const put = (geo, c, px, py, pz) => parts.push(geo, c, { rough: 0.7, matrix: m.clone().multiply(new THREE.Matrix4().makeTranslation(px, py, pz)) });
          put(new THREE.BoxGeometry(1.7, 0.08, 0.45), WOOD, 0, 0.46, 0);
          put(new THREE.BoxGeometry(1.7, 0.4, 0.07), WOOD, 0, 0.78, 0.22);
          for (const s of [-0.75, 0.75]) put(new THREE.BoxGeometry(0.07, 0.46, 0.42), DARK, s, 0.23, 0);
          if (rng.chance(0.4)) {
            const seat = new THREE.Vector3(0.3, 0, -0.02).applyMatrix4(m);
            seats.push({ x: seat.x, z: seat.z, heading: Math.atan2(dx, dz) + (lampSide > 0 ? PI / 2 : -PI / 2) });
          }
        }
        if (rng.chance(0.3)) {
          const gx = x - dx * 1.6, gz = z - dz * 1.6;
          if (clearOfPaths(gx, gz) && lakeSDF(gx, gz) > 1.5) {
            parts.push(new THREE.CylinderGeometry(0.28, 0.24, 0.85, 12), 0x1d7f58, { at: [gx, 0.43, gz] });
            parts.push(new THREE.CylinderGeometry(0.31, 0.31, 0.12, 12), GOLD, { metal: 0.5, at: [gx, 0.92, gz] });
          }
        }
      }
      carry -= len;
    }
  }
  for (const parts of cells.values()) {
    const mesh = parts.mesh({ double: true, name: 'midway' });
    scene.add(mesh);
  }
  const signMat = new THREE.MeshStandardNodeMaterial({ map: atlas.tex, roughness: 0.5, side: THREE.DoubleSide });
  const merged = (() => {
    const g = new THREE.BufferGeometry();
    const attrs = { position: [], normal: [], uv: [] };
    const index = [];
    let base = 0;
    for (const s of signs) {
      for (const name of Object.keys(attrs)) attrs[name].push(...s.attributes[name].array);
      for (const i of s.index.array) index.push(base + i);
      base += s.attributes.position.count;
    }
    g.setAttribute('position', new THREE.Float32BufferAttribute(attrs.position, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(attrs.normal, 3));
    g.setAttribute('uv', new THREE.Float32BufferAttribute(attrs.uv, 2));
    g.setIndex(index);
    return g;
  })();
  scene.add(new THREE.Mesh(merged, signMat));

  // balloon sellers: a bunch of balloons tugging in the breeze
  const balloonGeo = new THREE.SphereGeometry(0.3, 16, 12).scale(1, 1.22, 1);
  const spots = [[-38, -12], [-52, -80], [-44, 92], [-58, 146], [-58, -160], [106, -44]];
  const per = 22;
  const bunch = new THREE.InstancedMesh(balloonGeo, new THREE.MeshStandardNodeMaterial({ roughness: 0.18, metalness: 0.05 }), spots.length * per);
  const items = [];
  const strings = new Parts();
  const c = new THREE.Color();
  spots.forEach(([x, z], s) => {
    seats.push({ x, z, heading: rng.range(0, TAU), mode: 1 });
    for (let i = 0; i < per; i++) {
      const dx = rng.range(-0.75, 0.75), dz = rng.range(-0.75, 0.75), dy = rng.range(2.5, 4.0);
      items.push({ x: x + dx, y: dy, z: z + dz, phase: rng.range(0, TAU) });
      bunch.setColorAt(s * per + i, c.set(rng.pick(colours)));
      strings.push(strut([x + 0.2, 1.2, z], [x + dx, dy - 0.35, z + dz], 0.006, 3), 0xdddddd);
    }
  });
  scene.add(strings.mesh({ cast: true }));
  const dummy = new THREE.Object3D();
  bunch.castShadow = true;
  bunch.frustumCulled = false;
  scene.add(moving(bunch));
  updates.push((dt, time) => {
    items.forEach((b, i) => {
      dummy.position.set(b.x + Math.sin(time * 1.1 + b.phase) * 0.06, b.y + Math.sin(time * 1.7 + b.phase) * 0.04, b.z + Math.cos(time * 0.9 + b.phase) * 0.06);
      dummy.updateMatrix();
      bunch.setMatrixAt(i, dummy.matrix);
    });
    bunch.instanceMatrix.needsUpdate = true;
  });
}
