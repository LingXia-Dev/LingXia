// Draw-call saver: paint colour, roughness, metalness and glow into vertices, then merge everything that stands
// still into a few meshes sharing one material.
import * as THREE from 'three/webgpu';
import { attribute } from 'three/tsl';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { G, tunnelAO } from './gpu.js';

let shared = null, sharedDouble = null;
const GLOW_RANGE = 4;
function makeMaterial(side) {
  const m = new THREE.MeshStandardNodeMaterial({ side });
  const colour = attribute('color', 'vec3');
  const surf = attribute('surf', 'vec3');
  m.colorNode = colour;
  m.roughnessNode = surf.x;
  m.metalnessNode = surf.y;
  // glow: > 0 lamps that burn all day, < 0 lamps that come on toward evening
  const glow = surf.z.mul(GLOW_RANGE);
  m.emissiveNode = colour.mul(glow.max(0).add(glow.negate().max(0).mul(G.lamps.mul(0.9).add(0.12))));
  m.aoNode = tunnelAO;
  return m;
}
export function kitMaterial(double = false) {
  if (double) return (sharedDouble ??= makeMaterial(THREE.DoubleSide));
  return (shared ??= makeMaterial(THREE.FrontSide));
}

const tmp = new THREE.Color();

/** Returns a copy of `geometry` carrying only what the kit material needs. Optional transform. */
export function paint(geometry, colour, { rough = 0.6, metal = 0, glow = 0, at = null, rotate = null, scale = null, matrix = null } = {}) {
  const g = new THREE.BufferGeometry();
  const count = geometry.attributes.position.count;
  g.setAttribute('position', geometry.attributes.position.clone());
  if (!geometry.attributes.normal) geometry.computeVertexNormals();
  const normal = geometry.attributes.normal;
  g.setAttribute('normal', normal.array instanceof Float32Array ? normal.clone() : float32(normal));
  if (geometry.index) g.setIndex(new THREE.BufferAttribute(Uint32Array.from(geometry.index.array), 1));
  else {
    const idx = new Uint32Array(count);
    for (let i = 0; i < count; i++) idx[i] = i;
    g.setIndex(new THREE.BufferAttribute(idx, 1));
  }
  if (scale) g.scale(...scale);
  if (rotate) {
    if (rotate[0]) g.rotateX(rotate[0]);
    if (rotate[1]) g.rotateY(rotate[1]);
    if (rotate[2]) g.rotateZ(rotate[2]);
  }
  if (at) g.translate(...at);
  if (matrix) g.applyMatrix4(matrix);
  const colours = new Float32Array(count * 3), surf = new Float32Array(count * 3);
  const perVertex = typeof colour === 'function' ? colour : null;
  if (!perVertex) tmp.set(colour);
  const pos = geometry.attributes.position;
  const v = new THREE.Vector3();
  for (let i = 0; i < count; i++) {
    if (perVertex) tmp.set(perVertex(v.fromBufferAttribute(pos, i), i));
    colours[i * 3] = tmp.r;
    colours[i * 3 + 1] = tmp.g;
    colours[i * 3 + 2] = tmp.b;
    surf[i * 3] = rough;
    surf[i * 3 + 1] = metal;
    surf[i * 3 + 2] = glow;
  }
  g.setAttribute('color', new THREE.BufferAttribute(colours, 3));
  g.setAttribute('surf', new THREE.BufferAttribute(surf, 3));
  return g;
}

// per-component accessors, so a normalized source converts too
const AXES = ['X', 'Y', 'Z', 'W'];
const float32 = (a) => {
  const out = new THREE.Float32BufferAttribute(a.count * a.itemSize, a.itemSize);
  for (let i = 0; i < a.count; i++) for (let c = 0; c < a.itemSize; c++) out[`set${AXES[c]}`](i, a[`get${AXES[c]}`](i));
  return out;
};
// 16-bit normalized: an x3 attribute pads to 8 bytes a vertex on the GPU instead of 12
const packed = (a, Type, scales = [1, 1, 1]) => {
  const from = a.array, to = new Type(from.length);
  const max = Type === Int16Array ? 32767 : 65535, lo = Type === Int16Array ? -1 : 0;
  for (let i = 0; i < from.length; i++) to[i] = Math.round(Math.min(1, Math.max(lo, from[i] * scales[i % 3])) * max);
  return new THREE.BufferAttribute(to, 3, true);
};

/** Merges painted parts, packing normals, colours and surface values. Glow is stored divided by GLOW_RANGE. */
export function bake(list) {
  const g = mergeGeometries(list);
  const { normal, color, surf } = g.attributes;
  g.setAttribute('normal', packed(normal, Int16Array));
  // a colour above 1 would clip in unorm16, so such a mesh keeps its floats
  if (!color.array.some((v) => v > 1)) g.setAttribute('color', packed(color, Uint16Array));
  if (surf) g.setAttribute('surf', packed(surf, Int16Array, [1, 1, 1 / GLOW_RANGE]));
  g.computeBoundingSphere();
  return g;
}

export function kitMesh(list, { cast = true, receive = true, double = false, name = '' } = {}) {
  const mesh = new THREE.Mesh(bake(list), kitMaterial(double));
  mesh.castShadow = cast;
  mesh.receiveShadow = receive;
  mesh.name = name;
  return mesh;
}

/** Collects painted parts, then emits one mesh. `push` takes the same options as paint(). */
export class Parts {
  constructor() { this.list = []; }
  push(geometry, colour, options) { this.list.push(paint(geometry, colour, options)); return this; }
  mesh(options) { return kitMesh(this.list, options); }
  geometry() { return bake(this.list); }
}

/** Colours whole triangles by their centroid, for crisp stripes. */
export function paintFaces(geometry, colourAt, options = {}) {
  const flat = geometry.index ? geometry.toNonIndexed() : geometry.clone();
  const pos = flat.attributes.position;
  const centroid = new THREE.Vector3(), v = new THREE.Vector3();
  const faces = [];
  for (let i = 0; i < pos.count; i += 3) {
    centroid.set(0, 0, 0);
    for (let k = 0; k < 3; k++) centroid.add(v.fromBufferAttribute(pos, i + k));
    faces.push(colourAt(centroid.divideScalar(3)));
  }
  return paint(flat, (p, i) => faces[Math.floor(i / 3)], options);
}

/** A tube between two points, for frames and railings. */
export function strut(a, b, radius, sides = 8) {
  const from = new THREE.Vector3(...a), d = new THREE.Vector3(...b).sub(from);
  const len = d.length();
  const g = new THREE.CylinderGeometry(radius, radius, len, sides, 1, false);
  g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.normalize()));
  g.translate(from.x + d.x * len / 2, from.y + d.y * len / 2, from.z + d.z * len / 2);
  return g;
}
