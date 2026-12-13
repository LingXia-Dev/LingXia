// The ground: mown lawns, pale paving with kerbs, flower-bed soil and sand, painted from the park map, then
// meadows and woodland out to the blue hills.
import * as THREE from 'three/webgpu';
import {
  Fn, vec2, vec3, float, texture, positionWorld, mix, smoothstep, fract, floor, abs, max, min, sin, dot, length,
  fwidth, step, normalWorld,
} from 'three/tsl';
import { heightAt, paintMap, createGroundMap, MAP, lakeSDF } from './map.js';
import { noiseTexture } from '../core/textures.js';

const lin = (hex) => { const c = new THREE.Color(hex); return vec3(c.r, c.g, c.b); };

/** The mown lawn at a ground position: drifts of deeper and yellower grass, clover, worn dry patches, stripes and
 *  blade-sized speckle. The grass blades near the camera take the same colour, so they grow out of the ground. */
export const lawnColour = (xz, noise) => {
  const n1 = texture(noise, xz.div(61)).r.toVar();
  // bent coordinates, so the patches have ragged outlines instead of round blobs
  const bent = xz.add(texture(noise, xz.div(19).add(vec2(0.19, 0.67))).rg.sub(0.5).mul(11)).add(texture(noise, xz.div(4.3)).gb.sub(0.5).mul(2.6));
  const n2 = texture(noise, bent.div(13)).g.toVar();
  const n3 = texture(noise, xz.div(3.1)).b.toVar();
  const n4 = texture(noise, xz.div(0.9)).a;
  const n5 = texture(noise, xz.div(0.27).add(vec2(0.31, 0.77))).b;
  const wide = texture(noise, xz.div(173).add(vec2(0.57, 0.13))).g;
  const patchy = texture(noise, bent.div(27).add(vec2(0.83, 0.41))).r;
  const grass = mix(lin(0x55733a), lin(0x80944c), smoothstep(0.3, 0.72, n1)).toVar();
  grass.assign(mix(grass, lin(0x8f8d43), smoothstep(0.52, 0.78, wide).mul(0.55)));
  grass.assign(mix(grass, lin(0x9c9250), smoothstep(0.55, 0.9, n2).mul(smoothstep(0.34, 0.76, patchy)).mul(0.55)));
  grass.assign(mix(grass, lin(0x3c5a2c), smoothstep(0.6, 0.88, n3).mul(smoothstep(0.62, 0.34, patchy)).mul(0.75)));
  grass.assign(mix(grass, lin(0x77683f), smoothstep(0.72, 0.95, patchy).mul(smoothstep(0.45, 0.85, n3)).mul(0.45)));
  const stripeCoord = xz.x.mul(0.8).add(xz.y.mul(0.6)).div(3.4);
  const stripe = smoothstep(-0.12, 0.12, sin(stripeCoord.mul(Math.PI)));
  grass.mulAssign(mix(float(0.95), float(1.065), stripe));
  grass.mulAssign(n4.mul(0.36).add(0.82));
  grass.mulAssign(n5.mul(0.34).add(0.83));
  return grass;
};

function axis() {
  const list = [];
  for (let x = -250; x <= 250.01; x += 1.7) list.push(x);
  let step = 1.7;
  const outer = [];
  let x = list[list.length - 1];
  while (x < 3400) { step *= 1.16; x += step; outer.push(x); }
  const neg = outer.map((v) => -v - (list[list.length - 1] - 250)).reverse();
  return [...neg, ...list, ...outer];
}

/** The ground's mesh over the height field: rows of heights in four tasks, normals and the mesh in one each. */
async function heightField(stage) {
  const xs = axis(), zs = axis();
  const nx = xs.length, nz = zs.length;
  const pos = new Float32Array(nx * nz * 3);
  const SLABS = 4;
  for (let slab = 0; slab < SLABS; slab++) {
    const j0 = Math.floor((slab * nz) / SLABS), j1 = Math.floor(((slab + 1) * nz) / SLABS);
    await stage(`lawns heights ${slab + 1}/${SLABS}`, () => {
      for (let j = j0; j < j1; j++) {
        for (let i = 0; i < nx; i++) {
          const k = (j * nx + i) * 3;
          pos[k] = xs[i];
          pos[k + 1] = heightAt(xs[i], zs[j]);
          pos[k + 2] = zs[j];
        }
      }
    });
  }
  // Normals from the grid's slopes: the general per-triangle pass costs a second on a phone.
  const normal = await stage('lawns normals', () => {
    const out = new Float32Array(nx * nz * 3);
    const h = (i, j) => pos[(j * nx + i) * 3 + 1];
    for (let j = 0; j < nz; j++) {
      const j0 = Math.max(0, j - 1), j1 = Math.min(nz - 1, j + 1);
      for (let i = 0; i < nx; i++) {
        const i0 = Math.max(0, i - 1), i1 = Math.min(nx - 1, i + 1);
        const dx = (h(i1, j) - h(i0, j)) / (xs[i1] - xs[i0]);
        const dz = (h(i, j1) - h(i, j0)) / (zs[j1] - zs[j0]);
        const l = Math.hypot(dx, 1, dz), k = (j * nx + i) * 3;
        out[k] = -dx / l;
        out[k + 1] = 1 / l;
        out[k + 2] = -dz / l;
      }
    }
    return out;
  });
  return stage('lawns mesh', () => {
    const index = new Uint32Array((nx - 1) * (nz - 1) * 6);
    let o = 0;
    for (let j = 0; j < nz - 1; j++) {
      for (let i = 0; i < nx - 1; i++) {
        const a = j * nx + i, b = a + 1, c = a + nx, d = c + 1;
        index[o++] = a; index[o++] = c; index[o++] = b;
        index[o++] = b; index[o++] = c; index[o++] = d;
      }
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.BufferAttribute(pos, 3));
    geometry.setAttribute('normal', new THREE.BufferAttribute(normal, 3));
    geometry.setIndex(new THREE.BufferAttribute(index, 1));
    return geometry;
  });
}

/** The ground: its height field, then the painted map, each a task of its own through `stage(label, fn)`. */
export async function createTerrain({ scene, stage }) {
  const geometry = await heightField(stage);

  const canvas = await stage('lawns map', () => paintMap(2048));
  const mask = new THREE.CanvasTexture(canvas);
  mask.flipY = false;
  mask.colorSpace = THREE.NoColorSpace;
  mask.anisotropy = 8;
  const noise = noiseTexture();

  const material = new THREE.MeshStandardNodeMaterial({ roughness: 0.93, metalness: 0 });
  material.colorNode = Fn(() => {
    const p = positionWorld;
    const xz = p.xz;
    const muv = xz.sub(vec2(MAP.x0, MAP.z0)).div(MAP.size);
    const inside = step(0, muv.x).mul(step(muv.x, 1)).mul(step(0, muv.y)).mul(step(muv.y, 1));
    const m = texture(mask, muv).rgb.mul(inside).toVar();

    const n1 = texture(noise, xz.div(61)).r;
    const n2 = texture(noise, xz.div(13)).g;
    const n3 = texture(noise, xz.div(3.1)).b;
    const n4 = texture(noise, xz.div(0.9)).a;

    const grass = lawnColour(xz, noise).toVar();

    // beyond the park: meadows, hay fields and darker woods
    const far = smoothstep(260, 420, length(xz.sub(vec2(10, -20))));
    const field = texture(noise, xz.div(420)).r;
    const field2 = texture(noise, xz.div(150).add(vec2(0.3, 0.7))).g;
    const wild = mix(lin(0x4d6a34), lin(0x8f8850), smoothstep(0.62, 0.72, field)).toVar();
    wild.assign(mix(wild, lin(0x213d28), smoothstep(0.4, 0.54, field2)));
    // clumps the size of tree crowns, so the distance reads as canopy rather than a painted map
    const crowns = texture(noise, xz.div(31).add(vec2(0.11, 0.53))).g;
    wild.mulAssign(n2.mul(0.3).add(0.85).mul(crowns.mul(0.7).add(0.65)));
    const col = mix(grass, wild, far).toVar();

    // paving: pale warm slabs in a basket pattern with grout and a kerb
    const cell = xz.div(1.15);
    const row = floor(cell.y);
    const shifted = vec2(cell.x.add(fract(row.mul(0.5))), cell.y);
    const id = floor(shifted);
    const h = fract(sin(dot(id, vec2(12.9898, 78.233))).mul(43758.5453));
    const f = fract(shifted);
    const edge = min(min(f.x, float(1).sub(f.x)), min(f.y, float(1).sub(f.y)));
    const aa = fwidth(cell.x).max(0.001);
    const grout = smoothstep(0.015, float(0.015).add(aa.mul(1.4)), edge);
    const groutFade = smoothstep(0.35, 0.08, aa);
    const slab = mix(lin(0xe9d6b4), lin(0xd7b995), h).toVar();
    slab.assign(mix(slab, lin(0xcf9f86), step(0.86, h).mul(0.7)));
    slab.mulAssign(mix(float(1), mix(float(0.78), float(1), grout), groutFade));
    slab.mulAssign(n3.mul(0.12).add(0.94));
    const paved = smoothstep(0.42, 0.58, m.r);
    const kerb = smoothstep(0.12, 0.36, m.r).mul(smoothstep(0.78, 0.55, m.r));
    col.assign(mix(col, slab, paved));
    col.assign(mix(col, lin(0xb4977a), kerb));

    // sand and gravel
    const sand = lin(0xe3cd9c).mul(n4.mul(0.3).add(0.85)).mul(n2.mul(0.15).add(0.92));
    col.assign(mix(col, sand, smoothstep(0.4, 0.6, m.b).mul(paved.oneMinus())));
    // dark soil under the flowers, with a green ragged edge
    const soil = mix(lin(0x5c3a22), lin(0x3f6b22), smoothstep(0.45, 0.75, n4.add(n3).mul(0.5)));
    col.assign(mix(col, soil, smoothstep(0.35, 0.65, m.g)));

    // wet bank and the lake bed
    const under = smoothstep(-0.2, -0.75, p.y);
    col.assign(mix(col, lin(0x8c8a52).mul(n3.mul(0.4).add(0.75)), under));
    col.assign(mix(col, lin(0x27615a), smoothstep(-1.1, -2.7, p.y)));
    return col;
  })();

  const mesh = new THREE.Mesh(geometry, material);
  mesh.name = 'terrain';
  mesh.receiveShadow = true;
  mesh.castShadow = false;
  scene.add(mesh);

  return { mesh, map: createGroundMap(canvas), heightAt, lakeSDF, noise };
}
