// Plants the park: palms round the lake and along the promenade, shade trees on the lawns, near-miss trees close
// beside the low track, shrubs, flower beds, and woodland out to the hills.
import * as THREE from 'three/webgpu';
import {
  Fn, vec3, attribute, positionLocal, positionPrevious, positionWorld, cameraPosition, normalLocal, transformNormalToView, normalize,
  dot, pow, max, sin, texture, uv, float,
} from 'three/tsl';
import { plantAtlas, palmGeometry, broadGeometry, bushGeometry, farTreeGeometry, flowerGeometry } from './plants.js';
import { BEDS, GARDEN, LAKE, ISLET, RIDES, STALLS, TERRACES, PATHS, PLAZAS, lakeSDF, heightAt, SIGHTLINES } from './map.js';
import { Rng, fbm2, distToSegment } from '../core/math.js';
import { G, QUALITY, tunnelAO } from '../core/gpu.js';
import { debug } from '../core/debug.js';

export function plantMaterial({ wind = 1, translucency = 0.32 } = {}) {
  const atlas = plantAtlas();
  const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.78, side: THREE.DoubleSide, vertexColors: true });
  material.map = atlas;
  material.alphaTest = 0.45;
  // light the cards with their authored normals from both sides, so crowns stay soft
  material.normalNode = transformNormalToView(normalLocal).normalize();
  material.positionNode = Fn(() => {
    const p = positionLocal;
    const sway = attribute('sway', 'float').mul(0.045 * wind);
    const t = G.time;
    const x = sin(t.mul(1.35).add(p.x.mul(0.21)).add(p.z.mul(0.17))).add(sin(t.mul(3.1).add(p.y.mul(1.9)).add(p.x)).mul(0.35));
    const z = sin(t.mul(1.1).add(p.z.mul(0.23))).mul(0.7);
    const offset = vec3(x, x.mul(0.18), z).mul(sway);
    // keep the motion vectors to the camera's motion only
    positionPrevious.addAssign(offset);
    return p.add(offset);
  })();
  // sunlight coming through the leaves
  material.emissiveNode = Fn(() => {
    const v = normalize(cameraPosition.sub(positionWorld));
    const back = pow(max(dot(v.negate(), G.sunDir), 0), 3);
    return texture(atlas, uv()).rgb.mul(attribute('color', 'vec3')).mul(G.sunColor).mul(back.mul(translucency).add(0.025));
  })();
  material.aoNode = tunnelAO;
  return material;
}

export function createVegetation({ scene, map, track, camera, updates }) {
  const rng = new Rng(2024);
  const detail = QUALITY.trees;

  // ---------------------------------------------------------------- keep-outs
  const rail = [];
  const f = { pos: new THREE.Vector3(), tan: new THREE.Vector3(), up: new THREE.Vector3(), right: new THREE.Vector3() };
  for (let s = 0; s < track.length; s += 1.5) {
    track.frame(s, f);
    rail.push([f.pos.x, f.pos.y, f.pos.z, s]);
  }
  // Rail samples bucketed in 8 m columns: a test only looks at the columns its reach can touch.
  const CELL = 8;
  const columns = new Map();
  for (const sample of rail) {
    const k = `${Math.floor(sample[0] / CELL)},${Math.floor(sample[2] / CELL)}`;
    let list = columns.get(k);
    if (!list) columns.set(k, (list = []));
    list.push(sample);
  }
  const clearOfTrack = (x, z, radius, height, margin = 1.35) => {
    const top = heightAt(x, z) + height;
    const reach = radius + margin;
    const span = Math.ceil(reach / CELL), cx = Math.floor(x / CELL), cz = Math.floor(z / CELL);
    for (let i = cx - span; i <= cx + span; i++) {
      for (let j = cz - span; j <= cz + span; j++) {
        const list = columns.get(`${i},${j}`);
        if (!list) continue;
        for (const [px, py, pz] of list) {
          const dx = px - x, dz = pz - z;
          if (dx * dx + dz * dz < reach * reach && py - 1.2 < top) return false;
        }
      }
    }
    return true;
  };
  for (const r of Object.values(RIDES)) map.block(r.x, r.z, r.r);
  for (const [x, z, r] of SIGHTLINES) map.block(x, z, r);
  for (const s of STALLS) map.block(s.x, s.z, 3.4);
  for (const [x, z, r] of TERRACES) map.block(x, z, r);
  for (let x = 0; x <= 52; x += 5) map.block(x, 138, 11);
  const tun = track.sections.tunnel;
  for (let s = tun[0] - 2; s <= tun[1] + 2; s += 4) {
    track.frame(s, f);
    map.block(f.pos.x, f.pos.z, 9.5);
  }

  // ---------------------------------------------------------------- placements
  const lists = { palm: [[], [], []], broad: [[], [], [], []], bush: [[], []] };
  const sizes = { palm: { height: 9.5, radius: 3.0 }, broad: { height: 7, radius: 2.7 }, bush: { height: 1.2, radius: 1.0 } };
  const put = (kind, x, z, scale = 1, { y = heightAt(x, z), block = true } = {}) => {
    const variants = lists[kind];
    variants[rng.int(0, variants.length - 1)].push([x, y - 0.05, z, scale, rng.range(0, Math.PI * 2)]);
    if (block) map.block(x, z, sizes[kind].radius * scale * (kind === 'bush' ? 0.8 : 0.45));
  };
  const tryTree = (kind, x, z, scale = 1, opts = {}) => {
    const { radius, height } = sizes[kind];
    if (!opts.water && lakeSDF(x, z) < 1.6) return false;
    if (!map.free(x, z, 0.9, opts)) return false;
    if (!clearOfTrack(x, z, radius * scale, height * scale)) return false;
    put(kind, x, z, scale);
    return true;
  };

  // the near-miss trees: crowns brushing past the low parts of the course
  const near = [
    [track.sections.dive[0] + 52, track.sections.skim[0] + 4, 5.2],
    [track.sections.skim[0] + 66, track.sections.tunnel[0] - 2, 5.6],
    [track.sections.return[0] + 6, track.sections.brake[0], 6.5],
    [track.sections.turn1[0] + 6, track.sections.turn1[1] - 20, 8],
    [track.sections.hills[0], track.sections.hills[1], 11],
    [track.sections.turn2[0] + 10, track.sections.turn2[1], 9],
    [track.sections.feed[0] + 8, track.sections.lift[0], 7],
  ];
  for (const [a, b, spacing] of near) {
    let side = 1;
    for (let s = a; s < b; s += spacing) {
      track.frame(s, f);
      const rx = -f.tan.z, rz = f.tan.x;
      const l = Math.hypot(rx, rz) || 1;
      side = -side;
      for (const k of [side, -side]) {
        const scale = rng.range(0.85, 1.12);
        const kind = rng.chance(0.55) ? 'palm' : 'broad';
        const off = (sizes[kind].radius * scale + 1.5) * k;
        const x = f.pos.x + (rx / l) * off, z = f.pos.z + (rz / l) * off;
        if (tryTree(kind, x, z, scale)) break;
      }
    }
  }
  // palms on the islet, one leaning out toward the passing train
  put('palm', ISLET.x - 2.2, ISLET.z + 0.6, 0.86, { y: 0.2 });
  put('palm', ISLET.x + 1.2, ISLET.z - 1.8, 1.02, { y: 0.25 });
  put('palm', ISLET.x + 0.9, ISLET.z + 2.1, 0.7, { y: 0.2 });
  for (let i = 0; i < 9; i++) put('bush', ISLET.x + rng.range(-2.8, 2.8), ISLET.z + rng.range(-2.8, 2.8), rng.range(0.7, 1.1), { y: 0.15, block: false });

  // a palm in the middle of the formal garden, clipped shrubs round the outside with a gap at each walk
  put('palm', GARDEN.x, GARDEN.z, 0.92);
  for (let i = 0; i < 48; i++) {
    const a = ((i + 0.5) / 48) * Math.PI * 2;
    if (i % 12 === 0 || i % 12 === 11) continue;
    const x = GARDEN.x + Math.cos(a) * (GARDEN.r + 2.2), z = GARDEN.z + Math.sin(a) * (GARDEN.r + 2.2);
    if (clearOfTrack(x, z, 1, 1.3, 1.2)) put('bush', x, z, 0.82);
  }

  // the lake shore
  for (let i = 0; i < 70; i++) {
    const a = (i / 70) * Math.PI * 2 + rng.range(-0.03, 0.03);
    let m = 1;
    while (m < 1.8 && lakeSDF(LAKE.x + Math.cos(a) * LAKE.rx * m, LAKE.z + Math.sin(a) * LAKE.rz * m) < rng.range(3.2, 5.5)) m += 0.02;
    const x = LAKE.x + Math.cos(a) * LAKE.rx * m, z = LAKE.z + Math.sin(a) * LAKE.rz * m;
    if (rng.chance(0.62)) tryTree('palm', x, z, rng.range(0.82, 1.12), { allowPaving: false });
    else if (rng.chance(0.7)) tryTree('bush', x, z, rng.range(0.8, 1.4));
  }
  // palms lining the promenade and ringing the plazas
  for (let z = -2; z < 112; z += 10.5) {
    for (const x of [-53.4 - (z > 95 ? 2 : 0), -36.8]) {
      if (!map.occupied(x, z, 1.5) && clearOfTrack(x, z, 3, 9.5)) put('palm', x + rng.range(-0.4, 0.4), z + rng.range(-1, 1), rng.range(0.9, 1.1));
    }
  }
  for (const p of PLAZAS) {
    const n = Math.round(p.r * 0.55);
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 + 0.4;
      const x = p.x + Math.cos(a) * (p.r + 2.4), z = p.z + Math.sin(a) * (p.r + 2.4);
      tryTree(i % 3 === 0 ? 'palm' : 'broad', x, z, rng.range(0.8, 1.05));
    }
  }
  // shrubs along the paths
  for (const [width, ...pts] of PATHS) {
    for (let i = 1; i < pts.length; i++) {
      const [ax, az] = pts[i - 1], [bx, bz] = pts[i];
      const len = Math.hypot(bx - ax, bz - az);
      for (let d = 2; d < len; d += 5.2) {
        for (const side of [-1, 1]) {
          if (!rng.chance(0.4 * detail + 0.1)) continue;
          const off = (width / 2 + 1.3) * side;
          const x = ax + ((bx - ax) * d) / len + (-(bz - az) / len) * off, z = az + ((bz - az) * d) / len + ((bx - ax) / len) * off;
          if (map.free(x, z, 0.7) && clearOfTrack(x, z, 1, 1.3, 1.2)) put('bush', x, z, rng.range(0.7, 1.25));
        }
      }
    }
  }
  // shade trees across the lawns, and a thick belt round the boundary
  for (let gx = -190; gx <= 215; gx += 8.4) {
    for (let gz = -250; gz <= 225; gz += 8.4) {
      const x = gx + rng.range(-3, 3), z = gz + rng.range(-3, 3);
      const edge = Math.max(Math.abs(x - 12) - 148, Math.abs(z + 14) - 200);
      const grove = fbm2(x * 0.028, z * 0.028, 3, 12);
      const belt = edge > 0 && edge < 55;
      if (!belt && (edge > 0 || grove < 0.53)) continue;
      if (belt && rng.chance(0.18)) continue;
      // keep the entrance walk and the view from the gate open
      if (x > -84 && x < -44 && z > 140) continue;
      tryTree('broad', x, z, rng.range(0.75, 1.25));
    }
  }
  for (let i = 0; i < 900 * detail; i++) {
    const x = rng.range(-140, 160), z = rng.range(-205, 165);
    if (map.free(x, z, 0.8) && clearOfTrack(x, z, 1, 1.3, 1.2) && fbm2(x * 0.05, z * 0.05, 2, 31) > 0.55) put('bush', x, z, rng.range(0.55, 1.1), { block: false });
  }

  // close the canopy of the boundary belt: a second, offset pass between the first trees
  for (let gx = -186; gx <= 219; gx += 8.4) {
    for (let gz = -246; gz <= 229; gz += 8.4) {
      const edge = Math.max(Math.abs(gx - 12) - 148, Math.abs(gz + 14) - 200);
      if (edge < 5 || edge > 52 || (gx > -90 && gx < -40 && gz > 140)) continue;
      const x = gx + rng.range(-2, 2), z = gz + rng.range(-2, 2);
      if (clearOfTrack(x, z, 2.7, 7) && !map.occupied(x, z, 0.2) && lakeSDF(x, z) > 3) put('broad', x, z, rng.range(0.65, 1.05), { block: false });
    }
  }

  // ---------------------------------------------------------------- meshes, chunked so the camera can cull
  const material = plantMaterial();
  const geometries = {
    palm: [11, 12, 13].map((s) => palmGeometry(s, detail < 1 ? 0.65 : 1)),
    broad: [[21, 0.255], [22, 0.285], [23, 0.23], [24, 0.3]].map(([s, h]) => broadGeometry(s, detail, h)),
    bush: [[31, 0.28], [32, 0.24]].map(([s, h]) => bushGeometry(s, detail, h)),
  };
  const dummy = new THREE.Object3D();
  const DARK_GREEN = new THREE.Color().setRGB(0.55, 0.72, 0.95), OLIVE_GREEN = new THREE.Color().setRGB(1.65, 1.3, 0.62);
  const tint = new THREE.Color();
  const lods = [];
  // the variation is seeded by an item's place in its `seedCell`, fixed apart from the draw chunking
  const place = (mesh, items, cell, offset, name, seeds) => {
    cell.forEach((j, k) => {
      const [x, y, z, s, r] = items[j], i = seeds[j];
      dummy.position.set(x, y, z);
      dummy.rotation.set(0, r, 0);
      dummy.scale.set(s, s * (0.92 + ((i * 7919) % 100) / 600), s);
      dummy.updateMatrix();
      mesh.setMatrixAt(offset + k, dummy.matrix);
      const v = 0.86 + ((i * 2654435761) % 1000) / 3600;
      tint.setRGB(v * (1 + ((i % 5) - 2) * 0.025), v, v * (1 - ((i % 3) - 1) * 0.05));
      if (name === 'broad' || name === 'woods') {
        // three greens, in drifts of one kind: dark blue-green, mid green, olive
        const pick = fbm2(x * 0.021 + 11, z * 0.021 - 5, 2, 57) + (((i * 40503) % 100) / 100 - 0.5) * 0.34;
        if (pick < 0.3) tint.multiply(DARK_GREEN);
        else if (pick > 0.42) tint.multiply(OLIVE_GREEN);
      }
      mesh.setColorAt(offset + k, tint);
    });
  };
  const cellsOf = (items, chunk) => {
    const cells = new Map();
    items.forEach(([x, , z], i) => {
      const key = `${Math.floor(x / chunk)},${Math.floor(z / chunk)}`;
      if (!cells.has(key)) cells.set(key, []);
      cells.get(key).push(i);
    });
    return [...cells.values()];
  };
  const seedsOf = (items, size) => {
    const seeds = new Array(items.length);
    for (const cell of cellsOf(items, size)) cell.forEach((j, k) => { seeds[j] = k; });
    return seeds;
  };
  const instance = (geometry, items, { cast = true, mat = material, chunk = 130, seedCell = chunk, name = '', layer = 0, far = null } = {}) => {
    const seeds = seedsOf(items, seedCell);
    if (far) return lod(geometry, items, { cast, mat, chunk, name, far, seeds });
    for (const cell of cellsOf(items, chunk)) {
      const mesh = new THREE.InstancedMesh(geometry, mat, cell.length);
      place(mesh, items, cell, 0, name, seeds);
      mesh.castShadow = cast;
      mesh.receiveShadow = true;
      mesh.computeBoundingSphere();
      mesh.name = name;
      mesh.layers.set(layer);
      scene.add(mesh);
    }
  };
  // Near and far crowns are one mesh each: the chunks near the eye are copied into the first, the rest into the
  // second, so a variant costs two draws a pass however many chunks there are.
  const lod = (geometry, items, { cast, mat, chunk, name, far, seeds }) => {
    const all = new THREE.InstancedMesh(geometry, mat, items.length);
    const chunks = [];
    let offset = 0;
    for (const cell of cellsOf(items, chunk)) {
      place(all, items, cell, offset, name, seeds);
      const sub = new THREE.InstancedMesh(geometry, mat, cell.length);
      sub.instanceMatrix.array.set(all.instanceMatrix.array.subarray(offset * 16, (offset + cell.length) * 16));
      sub.computeBoundingSphere();
      chunks.push({ start: offset, count: cell.length, centre: sub.boundingSphere.center, radius: sub.boundingSphere.radius, near: null });
      sub.dispose();
      offset += cell.length;
    }
    const make = (g, m, receive) => {
      const mesh = new THREE.InstancedMesh(g, m, items.length);
      mesh.castShadow = cast;
      mesh.receiveShadow = receive;
      mesh.name = name;
      mesh.count = 0;
      mesh.userData.live = true;
      scene.add(mesh);
      return mesh;
    };
    const near = make(geometry, mat, true), low = make(far.geometry, far.material, false);
    const fill = (mesh, list) => {
      let n = 0;
      const box = new THREE.Box3();
      for (const c of list) {
        mesh.instanceMatrix.array.set(all.instanceMatrix.array.subarray(c.start * 16, (c.start + c.count) * 16), n * 16);
        mesh.instanceColor.array.set(all.instanceColor.array.subarray(c.start * 3, (c.start + c.count) * 3), n * 3);
        box.union(new THREE.Box3().setFromCenterAndSize(c.centre, new THREE.Vector3().setScalar(c.radius * 2)));
        n += c.count;
      }
      mesh.count = n;
      mesh.visible = n > 0;
      mesh.instanceMatrix.needsUpdate = true;
      mesh.instanceColor.needsUpdate = true;
      mesh.boundingSphere = box.getBoundingSphere(new THREE.Sphere());
    };
    near.setColorAt(0, tint);
    low.setColorAt(0, tint);
    lods.push({ chunks, near, low, fill });
  };
  // far crowns: the same leaf atlas, with a softer cut so the small leaves do not dissolve in the mip chain
  const woodMat = plantMaterial({ wind: 0.4, translucency: 0.2 });
  woodMat.alphaTest = 0.34;
  const stand = farTreeGeometry(71).geometry;
  for (const kind of Object.keys(lists)) {
    lists[kind].forEach((items, v) => {
      if (!items.length) return;
      instance(geometries[kind][v].geometry, items, {
        name: kind, chunk: kind === 'bush' ? 220 : kind === 'palm' ? 192 : 96, seedCell: kind === 'bush' ? 220 : 96,
        far: kind === 'broad' ? { geometry: stand, material: woodMat } : null,
      });
    });
  }
  const pickLods = () => {
    const eye = camera.position;
    for (const l of lods) {
      let changed = false;
      for (const c of l.chunks) {
        const near = Math.hypot(eye.x - c.centre.x, eye.z - c.centre.z) - c.radius < 85 && eye.y < 140;
        if (near !== c.near) changed = true;
        c.near = near;
      }
      if (!changed) continue;
      l.fill(l.near, l.chunks.filter((c) => c.near));
      l.fill(l.low, l.chunks.filter((c) => !c.near));
    }
  };
  pickLods();
  updates.push(pickLods);
  /** The baked shadow is drawn from the sun, not the eye: every crown at full detail while it renders. */
  const forBake = {
    before() {
      for (const l of lods) {
        l.fill(l.near, l.chunks);
        l.fill(l.low, []);
      }
    },
    after() {
      for (const l of lods) for (const c of l.chunks) c.near = null;
      pickLods();
    },
  };

  // ---------------------------------------------------------------- flower beds
  const colours = [0xff2f4e, 0xffd11a, 0xff62b0, 0x9a55e8, 0xffffff];
  const flowers = colours.map((c, i) => flowerGeometry(40 + i, c, i === 3));
  const blooms = colours.map(() => []);
  BEDS.forEach(([bx, bz, rx, rz, rot, ci]) => {
    const count = Math.round(rx * rz * 17 * QUALITY.flowers);
    for (let i = 0; i < count; i++) {
      const r = Math.sqrt(rng.next()), a = rng.range(0, Math.PI * 2);
      const lx = Math.cos(a) * r * rx * 0.94, lz = Math.sin(a) * r * rz * 0.94;
      const x = bx + lx * Math.cos(rot) - lz * Math.sin(rot), z = bz + lx * Math.sin(rot) + lz * Math.cos(rot);
      if (!clearOfTrack(x, z, 0.3, 0.6, 0.8)) continue;
      // rings of a second colour inside each bed
      const colour = r < 0.52 ? (ci + 2) % 5 : ci;
      blooms[colour].push([x, 0.0, z, rng.range(0.85, 1.3), rng.range(0, 6.3)]);
    }
  });
  const flowerMat = new THREE.MeshStandardNodeMaterial({ vertexColors: true, roughness: 0.7, side: THREE.DoubleSide });
  flowerMat.emissiveNode = attribute('color', 'vec3').mul(0.05);
  blooms.forEach((items, i) => { if (items.length) instance(flowers[i], items, { cast: false, mat: flowerMat, chunk: 400, seedCell: 200, name: 'flowers', layer: 1 }); });

  // ---------------------------------------------------------------- woodland beyond the park
  const far = [farTreeGeometry(51), farTreeGeometry(57), farTreeGeometry(63, true)].map((g) => g.geometry);
  const woods = far.map(() => []);
  const farRng = new Rng(9);
  const high = QUALITY.name === 'high';
  const open = (x, z) => (x > -190 && x < 80 && z > 190 && z < 330) || (x < -262 && x > -420 && z > -126 && z < 86);
  const count = Math.round(11500 * (high ? 1 : 0.42));
  let made = 0;
  for (let tries = 0; tries < count * 5 && made < count; tries++) {
    const a = farRng.range(0, Math.PI * 2), r = 205 + farRng.next() ** 1.2 * 290;
    const x = 10 + Math.cos(a) * r, z = -20 + Math.sin(a) * r;
    if (Math.abs(x - 12) < 205 && Math.abs(z + 14) < 258) continue;
    // fields, the town and the car park stay open
    const wood = fbm2(x * 0.011 + 3, z * 0.011 - 9, 3, 21);
    if (wood < 0.405 || open(x, z)) continue;
    const pine = fbm2(x * 0.006, z * 0.006, 2, 77) > 0.58;
    woods[pine ? 2 : farRng.int(0, 1)].push([x, heightAt(x, z) - 0.7, z, farRng.range(0.7, 1.55), farRng.range(0, 6.3)]);
    made++;
  }
  // gardens and street trees between the houses
  for (let i = 0; i < (high ? 420 : 150); i++) {
    const x = farRng.range(-424, -258), z = farRng.range(-132, 92);
    woods[farRng.int(0, 1)].push([x, heightAt(x, z) - 0.5, z, farRng.range(0.45, 0.9), farRng.range(0, 6.3)]);
  }
  woods.forEach((items, i) => instance(far[i], items, { cast: false, mat: woodMat, chunk: 1200, seedCell: 600, name: 'woods', layer: 1 }));

  // further out a crown is only a few pixels across: one lumpy dome of twenty faces each, the canopy running unbroken
  // into the haze
  const dome = new THREE.IcosahedronGeometry(2.7, 0);
  const at = dome.attributes.position;
  const shade = new Float32Array(at.count * 3), out = new Float32Array(at.count * 3);
  const leaf = new THREE.Color().setHSL(0.29, 0.4, 0.2), v = new THREE.Vector3();
  for (let i = 0; i < at.count; i++) {
    v.fromBufferAttribute(at, i).normalize();
    out.set([v.x, v.y * 0.7 + 0.35, v.z], i * 3);
    shade.set(leaf.clone().multiplyScalar(0.66 + 0.5 * Math.max(0, v.y)).toArray(), i * 3);
  }
  at.array.forEach((_, i) => { if (i % 3 === 1) at.array[i] *= 0.78; });
  dome.translate(0, 2.2, 0);
  dome.setAttribute('normal', new THREE.BufferAttribute(out, 3));
  dome.setAttribute('color', new THREE.BufferAttribute(shade, 3));
  const domeMat = new THREE.MeshStandardNodeMaterial({ vertexColors: true, roughness: 0.95 });
  const distant = [];
  const domes = high ? 34000 : 9000;
  for (let tries = 0; tries < domes * 5 && distant.length < domes; tries++) {
    const a = farRng.range(0, Math.PI * 2), r = 480 + farRng.next() ** 1.25 * 1000;
    const x = 10 + Math.cos(a) * r, z = -20 + Math.sin(a) * r;
    if (fbm2(x * 0.011 + 3, z * 0.011 - 9, 3, 21) < 0.4 || open(x, z)) continue;
    distant.push([x, heightAt(x, z) - 0.9, z, farRng.range(0.9, 2.1) * (high ? 1 : 1.7), farRng.range(0, 6.3)]);
  }
  instance(dome, distant, { cast: false, mat: domeMat, chunk: 1400, seedCell: 700, name: 'woods', layer: 1 });
  made += distant.length;

  debug(`[plants] ${Object.entries(lists).map(([k, v]) => `${k} ${v.flat().length}`).join(', ')}, flowers ${blooms.flat().length}, woods ${made}`);
  return { clearOfTrack, forBake };
}
