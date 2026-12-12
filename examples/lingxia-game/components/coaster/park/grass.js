// Grass near the camera: a square of tufts that travels with you. Each instance owns a cell of an endless grid, so a
// tuft stays put in the world while the camera moves; it vanishes on paving, soil, sand and water.
import * as THREE from 'three/webgpu';
import {
  Fn, vec2, vec3, float, int, instanceIndex, cameraPosition, positionGeometry, positionPrevious, attribute, texture,
  floor, fract, sin, cos, dot, length, smoothstep, step, transformNormalToView, normalize, mix,
} from 'three/tsl';
import { lawnColour } from './terrain.js';
import { MAP, lakeSDF } from './map.js';
import { Rng } from '../core/math.js';
import { G, QUALITY, tunnelAO } from '../core/gpu.js';

const SPACING = 0.34;

/** Where grass may grow, one byte per square metre or so. */
function grassMask(map, size = 768) {
  const data = new Uint8Array(size * size);
  for (let j = 0; j < size; j++) {
    for (let i = 0; i < size; i++) {
      const x = MAP.x0 + ((i + 0.5) / size) * MAP.size, z = MAP.z0 + ((j + 0.5) / size) * MAP.size;
      const bare = map.paved(x, z) > 0.1 || map.bed(x, z) > 0.1 || map.gravel(x, z) > 0.1 || lakeSDF(x, z) < 1.4;
      data[j * size + i] = bare ? 0 : 255;
    }
  }
  const t = new THREE.DataTexture(data, size, size, THREE.RedFormat);
  t.magFilter = t.minFilter = THREE.LinearFilter;
  t.needsUpdate = true;
  return t;
}

/** One tuft: a few bent, tapered blades. `tip` runs 0 at the root to 1 at the point. */
function tuftGeometry() {
  const rng = new Rng(61);
  const pos = [], tip = [], index = [];
  for (let b = 0; b < 5; b++) {
    const a = rng.range(0, Math.PI * 2), r = rng.range(0, 0.13);
    const x = Math.cos(a * 2.3) * r, z = Math.sin(a * 2.3) * r;
    const h = rng.range(0.055, 0.12), w = rng.range(0.006, 0.01);
    const sx = Math.cos(a), sz = Math.sin(a), lean = rng.range(0.02, 0.055);
    const base = pos.length / 3;
    pos.push(x - sx * w, 0, z - sz * w, x + sx * w, 0, z + sz * w);
    pos.push(x - sz * lean * 0.35 - sx * w * 0.7, h * 0.65, z + sx * lean * 0.35 - sz * w * 0.7);
    pos.push(x - sz * lean * 0.35 + sx * w * 0.7, h * 0.65, z + sx * lean * 0.35 + sz * w * 0.7);
    pos.push(x - sz * lean, h, z + sx * lean);
    tip.push(0, 0, 0.65, 0.65, 1);
    index.push(base, base + 1, base + 2, base + 1, base + 3, base + 2, base + 2, base + 3, base + 4);
  }
  const g = new THREE.InstancedBufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.Float32BufferAttribute(new Array(pos.length / 3).fill([0, 1, 0]).flat(), 3));
  g.setAttribute('tip', new THREE.Float32BufferAttribute(tip, 1));
  g.setIndex(index);
  return g;
}

export function createGrass({ scene, map, terrain, camera, updates }) {
  if (QUALITY.name !== 'high') return;
  const side = 170;
  const radius = (side * SPACING) / 2;
  const mask = grassMask(map);
  const geometry = tuftGeometry();
  geometry.instanceCount = side * side;

  const cell = Fn(() => {
    const i = int(instanceIndex);
    const col = float(i.mod(int(side))), row = float(i.div(int(side)));
    return floor(cameraPosition.xz.div(SPACING)).add(vec2(col, row)).sub(side / 2);
  });
  const hash = (p, k) => fract(sin(dot(p, vec2(12.9898, 78.233)).add(k)).mul(43758.5453));

  const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.92, side: THREE.DoubleSide });
  material.positionNode = Fn(() => {
    const id = cell().toVar();
    const h1 = hash(id, 0.0), h2 = hash(id, 1.7), h3 = hash(id, 4.3);
    const at = id.add(vec2(h1, h2).mul(0.9)).mul(SPACING).toVar();
    const muv = at.sub(vec2(MAP.x0, MAP.z0)).div(MAP.size);
    const grows = step(0.75, texture(mask, muv).level(0).r)
      .mul(step(0, muv.x)).mul(step(muv.x, 1)).mul(step(0, muv.y)).mul(step(muv.y, 1));
    const fade = smoothstep(radius, radius * 0.5, length(at.sub(cameraPosition.xz)));
    const size = grows.mul(fade).mul(h3.mul(0.8).add(0.6)).toVar();
    const turn = h3.mul(31.4);
    const c = cos(turn), s = sin(turn);
    const p = positionGeometry;
    const sway = sin(G.time.mul(1.7).add(at.x.mul(0.4)).add(at.y.mul(0.23))).mul(attribute('tip', 'float')).mul(0.012);
    const local = vec3(p.x.mul(c).add(p.z.mul(s)).add(sway), p.y, p.z.mul(c).sub(p.x.mul(s))).mul(size);
    const world = vec3(at.x, 0, at.y).add(local);
    positionPrevious.assign(world);
    return world;
  })();
  material.colorNode = Fn(() => {
    const id = cell();
    const at = id.add(vec2(hash(id, 0.0), hash(id, 1.7)).mul(0.9)).mul(SPACING);
    const t = attribute('tip', 'float');
    return lawnColour(at, terrain.noise).mul(mix(float(0.82), float(1.38), t)).mul(hash(id, 9.1).mul(0.3).add(0.85));
  })();
  // lit like the ground they stand on
  material.normalNode = normalize(transformNormalToView(vec3(0, 1, 0)));
  material.aoNode = tunnelAO;

  const mesh = new THREE.Mesh(geometry, material);
  mesh.frustumCulled = false;
  mesh.receiveShadow = true;
  mesh.layers.set(1);
  mesh.name = 'grass';
  mesh.userData.live = true;
  scene.add(mesh);
  updates.push(() => { mesh.visible = camera.position.y < 22; });
}
