// The right hand's mesh: blended round cones (palm, four curled fingers, thumb, forearm) meshed by
// surface nets, with skin tones per vertex. Seconds of work, so it is baked at build time
// (scripts/bake-meshes.mjs) and the page loads the result.
import * as THREE from 'three/webgpu';
import { limb, ellipsoid, blend, surfaceNets } from '../core/sdf.js';

const BAR_R = 0.019;

/** A right hand wrapped over a bar lying along x through the origin; +z points back toward the rider. */
export function buildRightHand() {
  const items = [];
  const knuckles = [], tips = [], creases = [];
  const fingers = [
    // x,      knuckle y, z,      lengths scale, radius
    [-0.030, 0.0345, 0.010, 1.0, 0.0108],
    [-0.0085, 0.0375, 0.008, 1.06, 0.0112],
    [0.0128, 0.0355, 0.010, 1.0, 0.0106],
    [0.0325, 0.0315, 0.014, 0.88, 0.0094],
  ];
  const wrist = [0.006, 0.030, 0.092];
  fingers.forEach(([x, y, z, len, r], i) => {
    const mcp = [x, y, z];
    const pip = [x * 1.02, 0.0285 * len, -0.0305 * len];
    const dip = [x * 1.03, 0.000, -0.0375 * len];
    const tip = [x * 1.02, -0.0245 * len, -0.0175 * len];
    items.push([limb(...mcp, ...pip, r * 1.1, r * 0.98), 0.004]);
    items.push([limb(...pip, ...dip, r * 0.98, r * 0.9), 0.0025]);
    items.push([limb(...dip, ...tip, r * 0.9, r * 0.8), 0.002]);
    // metacarpal back to the wrist
    items.push([limb(wrist[0] + x * 0.45, wrist[1], wrist[2] - 0.012, ...mcp, 0.0155, r * 1.12), 0.009]);
    items.push([ellipsoid(x, y + 0.002, z - 0.001, r * 1.02, r * 0.95, r * 1.25), 0.004]);
    knuckles.push(mcp, pip);
    tips.push(tip);
    creases.push([x, y - 0.006, z - 0.018], dip);
  });
  // thumb: out from the heel of the hand, under the bar
  const t0 = [-0.028, 0.016, 0.072], t1 = [-0.052, -0.006, 0.034], t2 = [-0.044, -0.0245, 0.004], t3 = [-0.027, -0.029, -0.012];
  items.push([limb(...t0, ...t1, 0.0195, 0.0135), 0.012]);
  items.push([limb(...t1, ...t2, 0.0132, 0.0115), 0.004]);
  items.push([limb(...t2, ...t3, 0.0115, 0.0095), 0.002]);
  knuckles.push(t1);
  tips.push(t3);
  // heel, web of the thumb, wrist and forearm
  items.push([ellipsoid(0.008, 0.019, 0.066, 0.036, 0.0175, 0.032), 0.012]);
  items.push([limb(-0.026, 0.022, 0.05, -0.034, 0.028, 0.012, 0.012, 0.009), 0.012]);
  items.push([ellipsoid(wrist[0], wrist[1] - 0.003, wrist[2] + 0.006, 0.031, 0.022, 0.03), 0.014]);
  items.push([limb(0.006, 0.028, 0.098, 0.03, 0.006, 0.17, 0.0255, 0.031), 0.016]);
  items.push([limb(0.03, 0.006, 0.17, 0.068, -0.04, 0.29, 0.031, 0.043), 0.02]);
  items.push([limb(0.068, -0.04, 0.29, 0.092, -0.07, 0.37, 0.043, 0.04), 0.02]);
  items.push([ellipsoid(0.014, 0.032, 0.108, 0.011, 0.012, 0.014), 0.012]);   // wrist bone

  const hand = blend(items);
  // the bar is carved out, so the grip never pokes through the metal
  const field = (x, y, z) => Math.max(hand(x, y, z), -(Math.hypot(y, z) - BAR_R));
  const geometry = surfaceNets(field, [-0.075, -0.115, -0.06], [0.145, 0.062, 0.385], 0.0026);

  const pos = geometry.attributes.position;
  const colours = new Float32Array(pos.count * 3);
  const skin = new THREE.Color(0xd99a73), warm = new THREE.Color(0xcf7a62), pale = new THREE.Color(0xe3ac86), tan = new THREE.Color(0xc58760), c = new THREE.Color();
  const near = (list, x, y, z, r) => {
    let best = 0;
    for (const [px, py, pz] of list) best = Math.max(best, 1 - Math.hypot(x - px, y - py, z - pz) / r);
    return Math.max(0, best);
  };
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    c.copy(skin);
    c.lerp(tan, THREE.MathUtils.smoothstep(z, 0.06, 0.2) * (y > 0 ? 0.7 : 0.2));
    c.lerp(pale, THREE.MathUtils.smoothstep(-y, 0.0, 0.03));
    c.lerp(warm, near(knuckles, x, y, z, 0.019) * 0.75 + near(tips, x, y, z, 0.017) * 0.6);
    c.lerp(warm, near(creases, x, y, z, 0.011) * 0.4);
    c.toArray(colours, i * 3);
  }
  geometry.setAttribute('color', new THREE.BufferAttribute(colours, 3));
  return geometry;
}

