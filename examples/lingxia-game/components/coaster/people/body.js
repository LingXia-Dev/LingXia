// A person, built from lofted cross-sections at real proportions: about seven and a half heads tall, shoulders wider
// than hips, thighs and calves that taper, a jaw, nose and ears. The crowd and the riders are both made from it.
// Everything faces -z, stands on y = 0 and is 1.75 m at scale 1.
import * as THREE from 'three/webgpu';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';

export const PART = {
  torso: 0, head: 1, hair: 2, thigh: 3, shin: 4, shoe: 5, upper: 6, fore: 7, hand: 8, neck: 9, skirt: 10, hat: 11, bag: 12,
};
export const JOINT = {
  shoulder: [0.193, 1.4], elbow: [0.222, 1.11], hip: [0.09, 0.93], knee: [0.092, 0.5], neck: 1.52,
};

/**
 * Rings are [y, halfWidth, halfDepth, x, z] from bottom to top. `square` above 2 makes the section boxier.
 */
export function loft(rings, sides, square = 2) {
  const pos = [], index = [];
  const e = 2 / square;
  for (const [y, rx, rz, cx = 0, cz = 0] of rings) {
    for (let k = 0; k < sides; k++) {
      const a = (k / sides) * Math.PI * 2;
      const c = Math.cos(a), s = Math.sin(a);
      pos.push(cx + rx * Math.sign(c) * Math.abs(c) ** e, y, cz + rz * Math.sign(s) * Math.abs(s) ** e);
    }
  }
  for (let i = 0; i < rings.length - 1; i++) {
    for (let k = 0; k < sides; k++) {
      const a = i * sides + k, b = i * sides + ((k + 1) % sides), c = a + sides, d = b + sides;
      index.push(a, c, b, b, c, d);
    }
  }
  for (const end of [0, rings.length - 1]) {
    const [y, , , cx = 0, cz = 0] = rings[end];
    const centre = pos.length / 3;
    pos.push(cx, y, cz);
    for (let k = 0; k < sides; k++) {
      const a = end * sides + k, b = end * sides + ((k + 1) % sides);
      if (end === 0) index.push(centre, a, b);
      else index.push(centre, b, a);
    }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setIndex(index);
  g.computeVertexNormals();
  return g;
}

/** Mirrors a geometry to the other side of the body, keeping the faces turned outward. */
export function mirrorX(geometry) {
  const g = geometry.clone();
  g.scale(-1, 1, 1);
  const index = g.index.array;
  for (let i = 0; i < index.length; i += 3) { const t = index[i + 1]; index[i + 1] = index[i + 2]; index[i + 2] = t; }
  return g;
}

const thin = (rings) => rings.filter((_, i) => i === 0 || i === rings.length - 1 || i % 2 === 0);

export const HEAD_RINGS = [
  [1.512, 0.024, 0.03, 0, -0.03], [1.53, 0.047, 0.058, 0, -0.02], [1.562, 0.064, 0.08, 0, -0.008], [1.598, 0.073, 0.09, 0, -0.002],
  [1.632, 0.076, 0.094, 0, 0], [1.668, 0.079, 0.099, 0, 0.003], [1.706, 0.075, 0.095, 0, 0.008], [1.737, 0.059, 0.076, 0, 0.012], [1.755, 0.026, 0.034, 0, 0.014],
];

export function headGeometry(near, sides = near ? 12 : 6) {
  const parts = [loft(near ? HEAD_RINGS : thin(HEAD_RINGS), sides)];
  if (near) {
    parts.push(loft([[1.586, 0.014, 0.009, 0, -0.091], [1.6, 0.012, 0.012, 0, -0.096], [1.636, 0.005, 0.006, 0, -0.089]], 6));
    for (const x of [-0.077, 0.077]) parts.push(new THREE.SphereGeometry(1, 7, 6).scale(0.011, 0.028, 0.018).translate(x, 1.615, 0.008).deleteAttribute('uv'));
  }
  return mergeGeometries(parts);
}

/** Hair as a shell that dips below the face at the front, so only the scalp, sides and back show. */
export function hairGeometry(style, near) {
  const sides = near ? 12 : 6;
  const cap = [[1.634, 0.081, 0.097, 0, 0.014], [1.678, 0.084, 0.102, 0, 0.009], [1.716, 0.079, 0.099, 0, 0.011], [1.748, 0.061, 0.08, 0, 0.012], [1.768, 0.028, 0.038, 0, 0.012]];
  const nape = [[1.55, 0.044, 0.024, 0, 0.062], [1.6, 0.072, 0.048, 0, 0.052], [1.66, 0.08, 0.07, 0, 0.036]];
  const parts = [loft(near ? cap : thin(cap), sides)];
  if (style === 'short') parts.push(loft(nape, sides));
  if (style === 'long') {
    const fall = [[1.33, 0.07, 0.022, 0, 0.1], [1.42, 0.098, 0.036, 0, 0.088], [1.52, 0.102, 0.052, 0, 0.062], [1.6, 0.094, 0.066, 0, 0.046], [1.68, 0.086, 0.082, 0, 0.028]];
    parts.push(loft(near ? fall : thin(fall), sides));
  }
  if (style === 'tail') {
    parts.push(loft(nape, sides));
    parts.push(loft([[1.4, 0.016, 0.016, 0, 0.14], [1.5, 0.036, 0.032, 0, 0.15], [1.61, 0.03, 0.03, 0, 0.12], [1.66, 0.018, 0.018, 0, 0.1]], near ? 8 : 4));
  }
  return mergeGeometries(parts);
}

const TORSO_M = [
  [0.84, 0.092, 0.08], [0.9, 0.156, 0.108], [0.98, 0.15, 0.104], [1.07, 0.133, 0.091], [1.18, 0.148, 0.104, 0, -0.004],
  [1.3, 0.168, 0.115, 0, -0.006], [1.38, 0.188, 0.102], [1.428, 0.182, 0.08, 0, 0.006], [1.462, 0.105, 0.064, 0, 0.01], [1.488, 0.058, 0.052, 0, 0.01],
];
const TORSO_F = [
  [0.84, 0.095, 0.082], [0.91, 0.17, 0.112], [0.98, 0.158, 0.105], [1.07, 0.118, 0.083], [1.17, 0.128, 0.09, 0, -0.004],
  [1.27, 0.146, 0.118, 0, -0.016], [1.36, 0.164, 0.094, 0, -0.002], [1.425, 0.16, 0.074, 0, 0.006], [1.462, 0.092, 0.058, 0, 0.01], [1.488, 0.05, 0.047, 0, 0.01],
];
export const torsoRings = (female) => (female ? TORSO_F : TORSO_M);

const SKIRT = [[0.56, 0.188, 0.152], [0.68, 0.184, 0.14], [0.82, 0.178, 0.126], [0.93, 0.173, 0.115], [1.06, 0.123, 0.088]];

const UPPER = [[1.095, 0.036, 0.037, 0.223], [1.14, 0.041, 0.042, 0.22], [1.22, 0.047, 0.049, 0.214], [1.32, 0.053, 0.056, 0.206], [1.4, 0.058, 0.062, 0.192], [1.45, 0.03, 0.034, 0.174]];
const FORE = [[0.825, 0.025, 0.03, 0.229], [0.9, 0.031, 0.033, 0.228], [1.01, 0.043, 0.043, 0.225], [1.08, 0.041, 0.042, 0.223], [1.13, 0.035, 0.036, 0.222]];
const HAND = [[0.668, 0.008, 0.014, 0.234, -0.014], [0.705, 0.012, 0.03, 0.233, -0.009], [0.765, 0.018, 0.042, 0.231, -0.004], [0.83, 0.018, 0.027, 0.229, 0]];
const THIGH = [[0.465, 0.047, 0.05, 0.092], [0.53, 0.054, 0.058, 0.092], [0.64, 0.063, 0.067, 0.092], [0.76, 0.075, 0.08, 0.09], [0.88, 0.083, 0.09, 0.086], [0.955, 0.055, 0.066, 0.072]];
const SHIN = [[0.075, 0.032, 0.036, 0.096], [0.17, 0.033, 0.036, 0.095], [0.29, 0.047, 0.051, 0.094, 0.007], [0.38, 0.052, 0.059, 0.093, 0.012], [0.46, 0.047, 0.05, 0.092, 0.003], [0.53, 0.049, 0.052, 0.092]];
const SHOE = [[0.0, 0.049, 0.128, 0.097, -0.046], [0.03, 0.054, 0.132, 0.097, -0.046], [0.062, 0.047, 0.098, 0.097, -0.026], [0.096, 0.036, 0.044, 0.096, 0.002]];

const tag = (geometry, part, side) => {
  const n = geometry.attributes.position.count;
  const data = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) { data[i * 2] = part; data[i * 2 + 1] = side; }
  geometry.setAttribute('part', new THREE.BufferAttribute(data, 2));
  if (geometry.attributes.uv) geometry.deleteAttribute('uv');
  return geometry;
};

/** A whole standing person as one geometry, every vertex tagged with the limb it belongs to. */
export function personGeometry({ female = false, hair = 'short', skirt = false, hat = false, bag = false }, near) {
  const sides = near ? 8 : 4;
  const rings = (r) => (near ? r : thin(thin(r)));
  const parts = [];
  parts.push(tag(loft(near ? torsoRings(female) : thin(torsoRings(female)), near ? 12 : 6, 2.5), PART.torso, 0));
  parts.push(tag(loft([[1.45, 0.052, 0.05, 0, 0.008], [1.55, 0.045, 0.048, 0, 0]], near ? 8 : 4), PART.neck, 0));
  parts.push(tag(headGeometry(near), PART.head, 0));
  parts.push(tag(hairGeometry(hair, near), PART.hair, 0));
  if (skirt) parts.push(tag(loft(near ? SKIRT : thin(SKIRT), near ? 12 : 6), PART.skirt, 0));
  if (hat) {
    parts.push(tag(loft([[1.69, 0.088, 0.104, 0, 0.006], [1.735, 0.081, 0.095, 0, 0.01], [1.772, 0.052, 0.062, 0, 0.012], [1.787, 0.012, 0.014, 0, 0.012]], near ? 12 : 6), PART.hat, 0));
    parts.push(tag(loft([[1.69, 0.052, 0.06, 0, -0.112], [1.699, 0.05, 0.057, 0, -0.112]], near ? 10 : 4), PART.hat, 0));
  }
  if (bag) parts.push(tag(loft([[1.04, 0.09, 0.05, 0, 0.13], [1.09, 0.125, 0.075, 0, 0.15], [1.3, 0.122, 0.07, 0, 0.152], [1.37, 0.08, 0.04, 0, 0.12]], near ? 10 : 4, 3.5), PART.bag, 0));
  const limbs = [[UPPER, PART.upper], [FORE, PART.fore], [HAND, PART.hand], [THIGH, PART.thigh], [SHIN, PART.shin], [SHOE, PART.shoe]];
  for (const [profile, part] of limbs) {
    let g = loft(rings(profile), sides);
    if (part === PART.hand && near) g = mergeGeometries([g, loft([[0.735, 0.007, 0.008, 0.224, -0.052], [0.79, 0.011, 0.012, 0.226, -0.03]], 5)]);
    parts.push(tag(mirrorX(g), part, -1));
    parts.push(tag(g, part, 1));
  }
  return mergeGeometries(parts);
}

/** A limb one unit long along y, centred, whose radius follows `profile` (values at even steps from a to b). */
export function limbUnit(profile, sides = 12) {
  return loft(profile.map((r, i) => [i / (profile.length - 1) - 0.5, r, r]), sides);
}

const SEATED_COLOURS = {
  shirt: [0xe9e7e1, 0x222328, 0x96989c, 0x222d4a, 0x4d6b92, 0xb23038, 0xc4973a, 0x2c5844, 0x2c7a80, 0xd5889e, 0xe0bd40, 0x2352aa],
  pants: [0x34486a, 0x6a84a4, 0x1d1f24, 0xa68f68, 0x696d76],
  skin: [0xefc6a7, 0xe2ad8a, 0xc88e67, 0xab744f, 0x895535, 0x603b27],
  hair: [0x17120f, 0x2e1f16, 0x4c311f, 0x9a7242, 0xc7a468, 0x793a22],
};

let seatedParts = null;
/**
 * A seated passenger for the rides and boats, facing -z with the seat surface at y = 0: a list of
 * [geometry, colour] pairs ready for the painted-parts kit.
 */
export function seatedFigure(rng) {
  if (!seatedParts) {
    const between = (a, b, ra, rb) => {
      const from = new THREE.Vector3(...a), d = new THREE.Vector3(...b).sub(from);
      const g = loft([[0, ra, ra], [1, rb, rb]], 6).scale(1, d.length(), 1);
      g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), d.clone().normalize()));
      return g.translate(from.x, from.y, from.z);
    };
    const pair = (a, b, ra, rb) => mergeGeometries([between(a, b, ra, rb), between([-a[0], a[1], a[2]], [-b[0], b[1], b[2]], ra, rb)]);
    seatedParts = {
      torso: loft(thin(TORSO_M), 8, 2.5).translate(0, -0.82, 0),
      head: headGeometry(false, 8).translate(0, -0.82, 0),
      hair: [hairGeometry('short', false).translate(0, -0.82, 0), hairGeometry('long', false).translate(0, -0.82, 0)],
      thighs: pair([0.09, 0.09, 0.02], [0.11, 0.11, -0.4], 0.082, 0.056),
      shins: pair([0.11, 0.11, -0.4], [0.11, -0.3, -0.46], 0.052, 0.036),
      upper: pair([0.19, 0.55, 0], [0.235, 0.3, -0.07], 0.054, 0.038),
      fore: pair([0.235, 0.3, -0.07], [0.13, 0.25, -0.31], 0.038, 0.027),
    };
  }
  const pick = (list) => list[rng.int(0, list.length - 1)];
  const shirt = pick(SEATED_COLOURS.shirt), pants = pick(SEATED_COLOURS.pants), skin = pick(SEATED_COLOURS.skin);
  const s = seatedParts;
  return [
    [s.torso, shirt], [s.head, skin], [s.hair[rng.int(0, 1)], pick(SEATED_COLOURS.hair)], [s.thighs, pants], [s.shins, pants],
    [s.upper, shirt], [s.fore, skin],
  ];
}
